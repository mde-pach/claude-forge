//! `Session`: drives `claude-forge hook <event>` as Claude Code does (spec 09): one process per call, the event's
//! JSON on stdin, the response parsed from stdout and the exit code.

use std::cell::Cell;
use std::fmt;
use std::process::Command;
use std::rc::Rc;

use serde_json::{Map, Value, json};

use crate::project::Project;
use crate::run::{Run, run_command};

/// One Claude Code session in a project. Cheap to clone; clones share the session id and the tool-use counter.
///
/// ```ignore
/// let s = p.session();
/// s.session_start("startup").has_context("main");
/// s.prompt("add a greeting");
/// s.pre_tool(&s.bash("pip install requests")).denies("uv add");
/// let cycle = s.write_through("app.py", "print('hi')\n");
/// cycle.batch.has_context("app.py:1");
/// s.stop().blocks("app.py");
/// ```
#[derive(Clone)]
pub struct Session<'p> {
    project: &'p Project,
    id: String,
    counter: Rc<Cell<u32>>,
    agent: Option<(String, String)>,
    user_level: bool,
    permission_mode: String,
    env: Vec<(String, Option<String>)>,
}

/// One tool call: its tool, input, and `tool_use_id` (None for a call Claude Code gives no id).
#[derive(Debug, Clone)]
pub struct ToolCall {
    /// `tool_name`.
    pub name: String,
    /// `tool_input`.
    pub input: Value,
    /// `tool_use_id`.
    pub id: Option<String>,
}

/// The three responses of a tool call carried through: PreToolUse, PostToolUse, PostToolBatch.
#[derive(Debug)]
pub struct Cycle {
    /// The PreToolUse response.
    pub pre: HookResponse,
    /// The PostToolUse response.
    pub post: HookResponse,
    /// The PostToolBatch response.
    pub batch: HookResponse,
}

impl<'p> Session<'p> {
    pub(crate) fn new(project: &'p Project) -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Session {
            project,
            id: format!("test-session-{n}"),
            counter: Rc::new(Cell::new(0)),
            agent: None,
            user_level: false,
            permission_mode: "default".into(),
            env: Vec::new(),
        }
    }

    // ----- configuration -----

    /// The session id.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The same session under another id.
    pub fn with_id(mut self, id: &str) -> Self {
        self.id = id.to_string();
        self
    }

    /// The hooks of the user level (`claude-forge hook --user <event>`).
    pub fn user_level(mut self) -> Self {
        self.user_level = true;
        self
    }

    /// An unattended session (`CLAUDE_CODE_ENTRYPOINT=sdk-cli`, spec 09 "Attended").
    pub fn unattended(self) -> Self {
        self.env("CLAUDE_CODE_ENTRYPOINT", "sdk-cli")
    }

    /// `permission_mode` of every input (`default`, `acceptEdits`, `plan`, `dontAsk`, `bypassPermissions`).
    pub fn permission_mode(mut self, mode: &str) -> Self {
        self.permission_mode = mode.to_string();
        self
    }

    /// A variable for every hook process of this session.
    pub fn env(mut self, key: &str, value: &str) -> Self {
        self.env.push((key.to_string(), Some(value.to_string())));
        self
    }

    /// Removes a variable the session sets (e.g. `CLAUDE_ENV_FILE`).
    pub fn env_remove(mut self, key: &str) -> Self {
        self.env.push((key.to_string(), None));
        self
    }

    /// The same session, its calls made by subagent `agent_id` of type `agent_type`.
    pub fn as_subagent(&self, agent_id: &str, agent_type: &str) -> Self {
        let mut s = self.clone();
        s.agent = Some((agent_id.to_string(), agent_type.to_string()));
        s
    }

    /// The same session, its calls made by the main agent.
    pub fn as_main(&self) -> Self {
        let mut s = self.clone();
        s.agent = None;
        s
    }

    // ----- tool calls -----

    /// A tool call with a fresh `tool_use_id`.
    pub fn call(&self, tool: &str, input: Value) -> ToolCall {
        let n = self.counter.get() + 1;
        self.counter.set(n);
        ToolCall {
            name: tool.to_string(),
            input,
            id: Some(format!("toolu_{n:04}")),
        }
    }

    /// A tool call without a `tool_use_id`.
    pub fn call_without_id(&self, tool: &str, input: Value) -> ToolCall {
        ToolCall {
            name: tool.to_string(),
            input,
            id: None,
        }
    }

    /// A Bash call.
    pub fn bash(&self, command: &str) -> ToolCall {
        self.call("Bash", json!({"command": command}))
    }

    /// A Write call of `rel` (below the project root; an absolute path is kept).
    pub fn write(&self, rel: &str, content: &str) -> ToolCall {
        self.call(
            "Write",
            json!({"file_path": self.abs(rel), "content": content}),
        )
    }

    /// An Edit call of `rel`.
    pub fn edit(&self, rel: &str, old: &str, new: &str) -> ToolCall {
        self.call(
            "Edit",
            json!({"file_path": self.abs(rel), "old_string": old, "new_string": new}),
        )
    }

    /// A Read call of `rel`.
    pub fn read(&self, rel: &str) -> ToolCall {
        self.call("Read", json!({"file_path": self.abs(rel)}))
    }

    fn abs(&self, rel: &str) -> String {
        if rel.starts_with('/') {
            rel.to_string()
        } else {
            self.project.path(rel).display().to_string()
        }
    }

    // ----- events -----

    /// SessionStart with `source` (`startup`, `resume`, `clear`, `compact`). Creates `CLAUDE_ENV_FILE` empty.
    pub fn session_start(&self, source: &str) -> HookResponse {
        let _ = std::fs::write(self.project.env_file(), "");
        self.hook("session-start", "SessionStart", json!({"source": source}))
    }

    /// UserPromptSubmit.
    pub fn prompt(&self, text: &str) -> HookResponse {
        self.hook("prompt", "UserPromptSubmit", json!({"prompt": text}))
    }

    /// PreToolUse.
    pub fn pre_tool(&self, call: &ToolCall) -> HookResponse {
        self.hook("pre-tool", "PreToolUse", call_fields(call, None))
    }

    /// PostToolUse with what the tool returned.
    pub fn post_tool(&self, call: &ToolCall, response: Value) -> HookResponse {
        self.hook(
            "post-tool",
            "PostToolUse",
            call_fields(call, Some(response)),
        )
    }

    /// PostToolUseFailure with the tool's error.
    pub fn post_tool_failure(
        &self,
        call: &ToolCall,
        error: &str,
        interrupted: bool,
    ) -> HookResponse {
        let mut fields = call_fields(call, None);
        fields["error"] = json!(error);
        fields["is_interrupt"] = json!(interrupted);
        self.hook("post-tool", "PostToolUseFailure", fields)
    }

    /// The asynchronous type check after a call (`post-tool-types`).
    pub fn post_tool_types(&self, call: &ToolCall, response: Value) -> HookResponse {
        self.hook(
            "post-tool-types",
            "PostToolUse",
            call_fields(call, Some(response)),
        )
    }

    /// PostToolBatch of `calls`, in the order they ran.
    pub fn batch_end(&self, calls: &[&ToolCall]) -> HookResponse {
        let calls: Vec<Value> = calls
            .iter()
            .map(|c| call_fields(c, Some(json!({}))))
            .collect();
        self.hook("batch-end", "PostToolBatch", json!({"tool_calls": calls}))
    }

    /// Stop (`stop_hook_active` false).
    pub fn stop(&self) -> HookResponse {
        self.hook("stop", "Stop", json!({"stop_hook_active": false}))
    }

    /// Stop continuing a blocked stop (`stop_hook_active` true).
    pub fn stop_again(&self) -> HookResponse {
        self.hook("stop", "Stop", json!({"stop_hook_active": true}))
    }

    /// PermissionRequest for `call`.
    pub fn permission(&self, call: &ToolCall) -> HookResponse {
        self.hook("permission", "PermissionRequest", call_fields(call, None))
    }

    /// SubagentStart of `agent_id` of type `agent_type`.
    pub fn subagent_start(&self, agent_id: &str, agent_type: &str) -> HookResponse {
        self.as_subagent(agent_id, agent_type)
            .hook("subagent-start", "SubagentStart", json!({}))
    }

    /// SubagentStop of `agent_id` with its last message.
    pub fn subagent_stop(
        &self,
        agent_id: &str,
        agent_type: &str,
        last_message: &str,
    ) -> HookResponse {
        self.as_subagent(agent_id, agent_type).hook(
            "subagent-stop",
            "SubagentStop",
            json!({"last_assistant_message": last_message, "stop_hook_active": false}),
        )
    }

    /// Notification (user level).
    pub fn notification(&self, message: &str, notification_type: &str) -> HookResponse {
        self.hook(
            "notification",
            "Notification",
            json!({"message": message, "notification_type": notification_type}),
        )
    }

    /// SessionEnd.
    pub fn session_end(&self, reason: &str) -> HookResponse {
        self.hook("session-end", "SessionEnd", json!({"reason": reason}))
    }

    /// A capability trigger's entry on Claude Code event `event` with its own fields.
    pub fn trigger(&self, event: &str, fields: Value) -> HookResponse {
        self.hook("trigger", event, fields)
    }

    /// Any hook: `hook_event` is the argument of `forge hook`, `claude_event` the input's `hook_event_name`,
    /// `fields` merged over the common ones (`session_id`, `transcript_path`, `cwd`, `permission_mode`, the agent).
    pub fn hook(&self, hook_event: &str, claude_event: &str, fields: Value) -> HookResponse {
        self.hook_raw(hook_event, self.input(claude_event, fields))
    }

    /// The stdin of a hook of Claude Code event `claude_event`: the common fields, `fields` merged over them.
    pub fn input(&self, claude_event: &str, fields: Value) -> Vec<u8> {
        let mut input = Map::new();
        input.insert("session_id".into(), json!(self.id));
        input.insert(
            "transcript_path".into(),
            json!(self.transcript_path().display().to_string()),
        );
        input.insert(
            "cwd".into(),
            json!(self.project.root().display().to_string()),
        );
        input.insert("hook_event_name".into(), json!(claude_event));
        input.insert("permission_mode".into(), json!(self.permission_mode));
        if let Some((id, kind)) = &self.agent {
            input.insert("agent_id".into(), json!(id));
            input.insert("agent_type".into(), json!(kind));
        }
        if let Value::Object(extra) = fields {
            input.extend(extra);
        }
        Value::Object(input).to_string().into_bytes()
    }

    /// The transcript every input names (`<sandbox>/transcript.jsonl`; absent until written).
    pub fn transcript_path(&self) -> std::path::PathBuf {
        self.project.sandbox().join("transcript.jsonl")
    }

    /// Writes the transcript: one JSON record per line, as Claude Code keeps it.
    pub fn write_transcript(&self, records: &[Value]) -> &Self {
        let text: String = records.iter().map(|r| format!("{r}\n")).collect();
        std::fs::write(self.transcript_path(), text)
            .unwrap_or_else(|e| panic!("cannot write the transcript: {e}"));
        self
    }

    /// A hook given these exact stdin bytes (spec 09.4: input that is not JSON).
    pub fn hook_raw(&self, hook_event: &str, stdin: Vec<u8>) -> HookResponse {
        let (cmd, shown) = self.hook_command(hook_event);
        let input = String::from_utf8_lossy(&stdin).into_owned();
        let run = run_command(cmd, Some(stdin), shown);
        HookResponse { run, input }
    }

    /// Several hooks run at the same moment, as Claude Code runs the hooks of parallel tool calls: each
    /// `(hook_event, claude_event, fields)` is one process, all started together; the responses come back in order.
    pub fn hooks_at_once(&self, hooks: &[(&str, &str, Value)]) -> Vec<HookResponse> {
        let jobs: Vec<(Command, String, Vec<u8>)> = hooks
            .iter()
            .map(|(hook_event, claude_event, fields)| {
                let (cmd, shown) = self.hook_command(hook_event);
                (cmd, shown, self.input(claude_event, fields.clone()))
            })
            .collect();
        let barrier = std::sync::Barrier::new(jobs.len());
        std::thread::scope(|scope| {
            let handles: Vec<_> = jobs
                .into_iter()
                .map(|(cmd, shown, stdin)| {
                    let barrier = &barrier;
                    scope.spawn(move || {
                        let input = String::from_utf8_lossy(&stdin).into_owned();
                        barrier.wait();
                        HookResponse {
                            run: run_command(cmd, Some(stdin), shown),
                            input,
                        }
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().unwrap_or_else(|_| panic!("a concurrent hook's thread panicked")))
                .collect()
        })
    }

    /// PostToolUse of each call with its response, all at the same moment ([`Session::hooks_at_once`]).
    pub fn post_tools_at_once(&self, calls: &[(&ToolCall, Value)]) -> Vec<HookResponse> {
        let hooks: Vec<(&str, &str, Value)> = calls
            .iter()
            .map(|(call, response)| ("post-tool", "PostToolUse", call_fields(call, Some(response.clone()))))
            .collect();
        self.hooks_at_once(&hooks)
    }

    /// Claude Code's dispatch of one event: runs every Forge hook entry the applied settings hold for
    /// `claude_event` whose matcher matches the input's `tool_name` (the project's `.claude/settings.json` and
    /// `.claude/settings.local.json`, then the user level's `settings.json`), each with the same input, in that order.
    /// The responses come back in order; [`contexts`] joins their added context.
    pub fn dispatch(&self, claude_event: &str, fields: Value) -> Vec<HookResponse> {
        let tool = fields
            .get("tool_name")
            .and_then(Value::as_str)
            .map(str::to_string);
        let files = [
            self.project.path(".claude/settings.json"),
            self.project.path(".claude/settings.local.json"),
            self.project.user_claude_dir().join("settings.json"),
        ];
        let mut out = Vec::new();
        for file in files {
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            let settings: Value = serde_json::from_str(&text)
                .unwrap_or_else(|e| panic!("{} is not JSON: {e}", file.display()));
            for group in settings["hooks"][claude_event]
                .as_array()
                .into_iter()
                .flatten()
            {
                if !matcher_matches(group["matcher"].as_str(), tool.as_deref()) {
                    continue;
                }
                for hook in group["hooks"].as_array().into_iter().flatten() {
                    let command = hook["command"].as_str().unwrap_or_default();
                    let Some((user, hook_event)) = forge_hook_of(command) else {
                        continue;
                    };
                    let mut s = self.clone();
                    s.user_level = user;
                    out.push(s.hook(&hook_event, claude_event, fields.clone()));
                }
            }
        }
        out
    }

    /// [`Session::dispatch`] of a tool call's event: its fields, with `response` as `tool_response` when given.
    pub fn dispatch_call(
        &self,
        claude_event: &str,
        call: &ToolCall,
        response: Option<Value>,
    ) -> Vec<HookResponse> {
        self.dispatch(claude_event, call_fields(call, response))
    }

    /// The `claude-forge hook [--user] <hook_event>` process of this session, and how it is shown.
    fn hook_command(&self, hook_event: &str) -> (Command, String) {
        let mut cmd = Command::new(self.project.sandbox_bin().join("claude-forge"));
        let mut args = vec!["hook".to_string()];
        if self.user_level {
            args.push("--user".into());
        }
        args.push(hook_event.to_string());
        cmd.args(&args).current_dir(self.project.root()).env_clear();
        for (k, v) in self.project.base_env() {
            cmd.env(k, v);
        }
        cmd.env("CLAUDE_PROJECT_DIR", self.project.root());
        cmd.env("CLAUDE_ENV_FILE", self.project.env_file());
        cmd.env("CLAUDE_CODE_ENTRYPOINT", "cli");
        for (k, v) in &self.env {
            match v {
                Some(v) => cmd.env(k, v),
                None => cmd.env_remove(k),
            };
        }
        (cmd, format!("claude-forge {}", args.join(" ")))
    }

    // ----- whole calls -----

    /// A Write carried through as Claude Code would: PreToolUse (which must not deny or ask), the file written on
    /// disk, PostToolUse, PostToolBatch.
    #[track_caller]
    pub fn write_through(&self, rel: &str, content: &str) -> Cycle {
        let call = self.write(rel, content);
        let pre = self.pre_tool(&call);
        pre.not_refused();
        self.project.file(rel, content);
        let post = self.post_tool(&call, json!({"type": "create", "filePath": self.abs(rel)}));
        let batch = self.batch_end(&[&call]);
        Cycle { pre, post, batch }
    }

    /// A Bash command carried through: PreToolUse (which must not deny or ask), the command run with `sh -c` in the
    /// project with the sandbox's environment, PostToolUse (or PostToolUseFailure when it fails), PostToolBatch.
    #[track_caller]
    pub fn bash_through(&self, command: &str) -> Cycle {
        let call = self.bash(command);
        let pre = self.pre_tool(&call);
        pre.not_refused();
        let mut sh = Command::new("/bin/sh");
        sh.args(["-c", command])
            .current_dir(self.project.root())
            .env_clear();
        for (k, v) in self.project.base_env() {
            sh.env(k, v);
        }
        sh.env("CLAUDECODE", "1");
        let ran = run_command(sh, None, format!("sh -c {command:?}"));
        let post = if ran.code == 0 {
            self.post_tool(
                &call,
                json!({"stdout": ran.stdout, "stderr": ran.stderr, "interrupted": false}),
            )
        } else {
            self.post_tool_failure(
                &call,
                &format!("Exit code {}\n{}", ran.code, ran.stderr),
                false,
            )
        };
        let batch = self.batch_end(&[&call]);
        Cycle { pre, post, batch }
    }
}

/// The added context of every response, joined by newlines (what Claude Code gives the agent from one event).
pub fn contexts(responses: &[HookResponse]) -> String {
    responses
        .iter()
        .filter_map(HookResponse::context)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Whether a settings matcher matches `tool`: absent, empty and `*` match everything; otherwise the matcher is a
/// regular expression the whole tool name must match (`Write|Edit` included).
fn matcher_matches(matcher: Option<&str>, tool: Option<&str>) -> bool {
    match matcher {
        None | Some("" | "*") => true,
        Some(m) => {
            let tool = tool.unwrap_or_default();
            regex::Regex::new(&format!("^(?:{m})$")).map_or_else(
                |_| m.split('|').any(|t| t == tool),
                |re| re.is_match(tool),
            )
        }
    }
}

/// `(user level, hook event)` of a settings command that runs `claude-forge hook [--user] <event>`.
fn forge_hook_of(command: &str) -> Option<(bool, String)> {
    let at = command.rfind("claude-forge hook ")?;
    let rest = command[at + "claude-forge hook ".len()..]
        .trim_end_matches('\'')
        .trim();
    let (user, rest) = match rest.strip_prefix("--user ") {
        Some(rest) => (true, rest.trim()),
        None => (false, rest),
    };
    let event = rest.split_whitespace().next()?.to_string();
    Some((user, event))
}

fn call_fields(call: &ToolCall, response: Option<Value>) -> Value {
    let mut fields = json!({"tool_name": call.name, "tool_input": call.input});
    if let Some(id) = &call.id {
        fields["tool_use_id"] = json!(id);
    }
    if let Some(response) = response {
        fields["tool_response"] = response;
    }
    fields
}

/// One hook process's answer (spec 09, "Responses"). Assertions panic with the input and the whole run shown.
#[derive(Clone)]
pub struct HookResponse {
    /// The process run.
    pub run: Run,
    /// The JSON it was given.
    pub input: String,
}

impl fmt::Debug for HookResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}\n--- input\n{}", self.run, self.input)
    }
}

impl HookResponse {
    #[track_caller]
    fn fail(&self, what: &str) -> ! {
        panic!("{what}\n{self:?}")
    }

    /// stdout as JSON; None when stdout is empty (no opinion).
    #[track_caller]
    pub fn json(&self) -> Option<Value> {
        if self.run.stdout.trim().is_empty() {
            return None;
        }
        Some(
            serde_json::from_str(&self.run.stdout)
                .unwrap_or_else(|e| self.fail(&format!("stdout is not JSON: {e}"))),
        )
    }

    fn specific(&self, key: &str) -> Option<Value> {
        self.json()?.get("hookSpecificOutput")?.get(key).cloned()
    }

    fn specific_str(&self, key: &str) -> Option<String> {
        self.specific(key)?.as_str().map(str::to_string)
    }

    /// `permissionDecision` (`allow`, `deny`, `ask`).
    pub fn decision(&self) -> Option<String> {
        self.specific_str("permissionDecision")
    }

    /// `permissionDecisionReason`.
    pub fn reason(&self) -> Option<String> {
        self.specific_str("permissionDecisionReason")
    }

    /// `updatedInput` of a rewrite.
    pub fn updated_input(&self) -> Option<Value> {
        self.specific("updatedInput")
    }

    /// `additionalContext`.
    pub fn context(&self) -> Option<String> {
        self.specific_str("additionalContext")
    }

    /// `systemMessage`.
    pub fn system_message(&self) -> Option<String> {
        self.json()?
            .get("systemMessage")?
            .as_str()
            .map(str::to_string)
    }

    /// A subagent block's `reason` (`{"decision": "block", "reason": …}`).
    pub fn block_reason(&self) -> Option<String> {
        let json = self.json()?;
        if json.get("decision")? != "block" {
            return None;
        }
        json.get("reason")?.as_str().map(str::to_string)
    }

    /// A permission request's verdict (`hookSpecificOutput.decision`: `{behavior, message}`).
    pub fn verdict(&self) -> Option<Value> {
        self.specific("decision")
    }

    /// `terminalSequence` of a notification.
    pub fn terminal_sequence(&self) -> Option<String> {
        self.json()?
            .get("terminalSequence")?
            .as_str()
            .map(str::to_string)
    }

    // ----- assertions -----

    /// Asserts the hook exited 0 with nothing on stdout.
    #[track_caller]
    pub fn no_opinion(&self) -> &Self {
        if self.run.code != 0 || !self.run.stdout.trim().is_empty() {
            self.fail("expected no opinion (exit 0, empty stdout)");
        }
        self
    }

    #[track_caller]
    fn permission_is(&self, decision: &str, reason_has: &str) -> &Self {
        self.exit0();
        if self.decision().as_deref() != Some(decision) {
            self.fail(&format!("expected permission {decision}"));
        }
        if !self.reason().unwrap_or_default().contains(reason_has) {
            self.fail(&format!("the reason lacks {reason_has:?}"));
        }
        self
    }

    /// Asserts a deny whose reason contains `reason_has`.
    #[track_caller]
    pub fn denies(&self, reason_has: &str) -> &Self {
        self.permission_is("deny", reason_has)
    }

    /// Asserts an ask whose reason contains `reason_has`.
    #[track_caller]
    pub fn asks(&self, reason_has: &str) -> &Self {
        self.permission_is("ask", reason_has)
    }

    /// Asserts an allow.
    #[track_caller]
    pub fn allows(&self) -> &Self {
        self.exit0();
        if self.decision().as_deref() != Some("allow") {
            self.fail("expected permission allow");
        }
        self
    }

    /// Asserts neither deny nor ask.
    #[track_caller]
    pub fn not_refused(&self) -> &Self {
        self.exit0();
        if matches!(self.decision().as_deref(), Some("deny" | "ask")) {
            self.fail("the call was refused");
        }
        self
    }

    /// Asserts added context containing `text`.
    #[track_caller]
    pub fn has_context(&self, text: &str) -> &Self {
        self.exit0();
        if !self.context().unwrap_or_default().contains(text) {
            self.fail(&format!("no context with {text:?}"));
        }
        self
    }

    /// Asserts the context, if any, does not contain `text`.
    #[track_caller]
    pub fn context_lacks(&self, text: &str) -> &Self {
        if self.context().unwrap_or_default().contains(text) {
            self.fail(&format!("the context has {text:?}"));
        }
        self
    }

    /// Asserts a Stop block (the main agent's: added context at Stop) containing `text`.
    #[track_caller]
    pub fn blocks(&self, text: &str) -> &Self {
        self.has_context(text)
    }

    /// Asserts a subagent block whose reason contains `text`.
    #[track_caller]
    pub fn blocks_subagent(&self, text: &str) -> &Self {
        self.exit0();
        if !self.block_reason().unwrap_or_default().contains(text) {
            self.fail(&format!("no subagent block with {text:?}"));
        }
        self
    }

    /// Asserts a message for the person containing `text`.
    #[track_caller]
    pub fn has_message(&self, text: &str) -> &Self {
        self.exit0();
        if !self.system_message().unwrap_or_default().contains(text) {
            self.fail(&format!("no systemMessage with {text:?}"));
        }
        self
    }

    /// Asserts a wake: exit 2 with `text` on stderr (spec 09.70).
    #[track_caller]
    pub fn wakes(&self, text: &str) -> &Self {
        if self.run.code != 2 || !self.run.stderr.contains(text) {
            self.fail(&format!("expected a wake (exit 2) with {text:?} on stderr"));
        }
        self
    }

    #[track_caller]
    fn exit0(&self) {
        if self.run.code != 0 {
            self.fail("the hook did not exit 0");
        }
    }
}
