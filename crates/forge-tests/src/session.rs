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
        let mut input = Map::new();
        input.insert("session_id".into(), json!(self.id));
        input.insert(
            "transcript_path".into(),
            json!(
                self.project
                    .sandbox()
                    .join("transcript.jsonl")
                    .display()
                    .to_string()
            ),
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
        let stdin = Value::Object(input).to_string().into_bytes();
        self.hook_raw(hook_event, stdin)
    }

    /// A hook given these exact stdin bytes (spec 09.4: input that is not JSON).
    pub fn hook_raw(&self, hook_event: &str, stdin: Vec<u8>) -> HookResponse {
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
        let input = String::from_utf8_lossy(&stdin).into_owned();
        let run = run_command(cmd, Some(stdin), format!("claude-forge {}", args.join(" ")));
        HookResponse { run, input }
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
