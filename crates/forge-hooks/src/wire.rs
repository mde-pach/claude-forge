//! Claude Code's hook JSON: the only module that knows it (ARCHITECTURE invariant 7). The input on stdin becomes an
//! [`Envelope`] once; a [`Response`] becomes stdout, stderr and the exit code once.
//!
//! Every field is optional: a field Claude Code leaves out never fails a hook (09.5), and input that is not JSON is
//! read as an empty input (09.4).

use std::path::PathBuf;

use forge_apply::desired::hooks::{CLAUDE_TOOLS, REVIEWER, ToolKind};
use forge_core::ids::SessionId;
use forge_guard::ToolCall;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::event::{
    Actor, AgentKind, Call, Continuing, EditChange, Ended, Envelope, EventName, Every, HookEvent,
    PermissionMode, Prompt, Replacement, StartSource, Tool, ToolUseId,
};
use crate::response::{AllowDeny, Pre, Response};

/// The input as Claude Code writes it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Input {
    session_id: Option<String>,
    cwd: Option<String>,
    hook_event_name: Option<String>,
    permission_mode: Option<String>,
    tool_name: Option<String>,
    tool_input: Value,
    tool_use_id: Option<String>,
    prompt: Option<String>,
    stop_hook_active: bool,
    message: Option<String>,
    source: Option<String>,
    agent_id: Option<String>,
    agent_type: Option<String>,
    last_assistant_message: Option<String>,
    transcript_path: Option<String>,
    tool_calls: Vec<Value>,
    is_interrupt: Option<bool>,
}

/// The exit code that wakes the agent after an asynchronous check (09.8).
const WAKE_EXIT: i32 = 2;

/// What a hook process prints and exits with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Emitted {
    /// stdout.
    pub stdout: Vec<u8>,
    /// stderr.
    pub stderr: Vec<u8>,
    /// The exit code: 0, or 2 for a wake (09.8).
    pub code: i32,
}

/// `s` as one safe path component: characters outside `[A-Za-z0-9_-]` replaced by `_` (09.105).
fn safe(s: &str) -> Option<String> {
    let out: String = s
        .chars()
        .take(120)
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    (!out.is_empty()).then_some(out)
}

const DEFAULT_SESSION: &str = "default";

/// The session's id as a directory name; `default` when absent (09.105).
fn session(id: Option<&str>) -> Option<SessionId> {
    let id = id
        .and_then(safe)
        .unwrap_or_else(|| DEFAULT_SESSION.to_owned());
    SessionId::parse(&id).ok()
}

/// The server and tool of an MCP tool name (`mcp__<server>__<tool>`).
fn server_tool(name: &str) -> Option<(String, String)> {
    let rest = name.strip_prefix("mcp__")?;
    let (server, tool) = rest.split_once("__")?;
    Some((server.to_owned(), tool.to_owned()))
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// The paths a tool input names, by the keys Claude Code's tools and servers' tools use.
fn paths(input: &Value, keys: &[&str]) -> Vec<String> {
    keys.iter()
        .filter_map(|k| text(input, k))
        .filter(|p| !p.is_empty())
        .collect()
}

/// Claude Code's own tools' path and command keys are forge-guard's [`ToolCall`]'s (resolution 158); these are the
/// keys tool servers' tools use.
const SERVER_KEYS: &[&str] = &["file_path", "relative_path", "path"];

/// The paths a Claude Code tool's input names (forge-guard's keys), the empty ones left out.
fn claude_paths(input: &Value) -> Vec<String> {
    ToolCall::paths(input)
        .into_iter()
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect()
}

fn tool_of(name: &str, input: &Value) -> Tool {
    if let Some((server, tool)) = server_tool(name) {
        return Tool::Server {
            server,
            tool,
            paths: paths(input, SERVER_KEYS),
        };
    }
    let Some((_, kind)) = CLAUDE_TOOLS.iter().find(|(n, _)| *n == name) else {
        return Tool::Other;
    };
    match kind {
        ToolKind::Shell => Tool::Shell {
            command: ToolCall::command(input).unwrap_or_default().to_owned(),
        },
        ToolKind::Read => Tool::Read {
            paths: claude_paths(input),
        },
        ToolKind::Edit => Tool::Edit {
            path: claude_paths(input).into_iter().next(),
            change: edit_change(input),
        },
        ToolKind::Agent => Tool::Agent {
            subagent_type: text(input, "subagent_type"),
        },
        ToolKind::Handback => Tool::Handback {
            message: text(input, "message")
                .or_else(|| text(input, "result"))
                .unwrap_or_default(),
        },
        ToolKind::Message => Tool::Message {
            to: text(input, "to").or_else(|| text(input, "recipient")),
        },
        ToolKind::ServerOther => Tool::Other,
    }
}

/// One replacement of an Edit or MultiEdit input (`old_string`, `new_string`, `replace_all`).
fn replacement(v: &Value) -> Option<Replacement> {
    Some(Replacement {
        old: text(v, "old_string")?,
        new: text(v, "new_string")?,
        every: if v.get("replace_all").and_then(Value::as_bool) == Some(true) {
            Every::All
        } else {
            Every::First
        },
    })
}

/// What an edit tool's input writes: Write's `content`, Edit's replacement, MultiEdit's `edits`.
fn edit_change(input: &Value) -> EditChange {
    if let Some(content) = text(input, "content") {
        return EditChange::Whole(content);
    }
    if let Some(edits) = input.get("edits").and_then(Value::as_array) {
        let steps: Option<Vec<Replacement>> = edits.iter().map(replacement).collect();
        return steps.map_or(EditChange::Unknown, EditChange::Replace);
    }
    replacement(input).map_or(EditChange::Unknown, |r| EditChange::Replace(vec![r]))
}

fn call(input: &Input) -> Option<Call> {
    let name = input.tool_name.clone().filter(|n| !n.is_empty())?;
    let tool_input = if input.tool_input.is_object() {
        input.tool_input.clone()
    } else {
        json!({})
    };
    Some(Call {
        id: input.tool_use_id.as_deref().and_then(safe).map(ToolUseId),
        tool: tool_of(&name, &tool_input),
        name,
        input: tool_input,
    })
}

fn call_of(v: &Value) -> Option<ToolUseId> {
    v.get("tool_use_id")
        .and_then(Value::as_str)
        .and_then(safe)
        .map(ToolUseId)
}

/// Claude Code's command-line words that stream its input (`claude -p --input-format stream-json`, the SDK's
/// `--sdk-url`): then it runs an asynchronous hook in the background (09.68).
const STREAMED_INPUT: &[&str] = &[
    " --input-format stream-json ",
    " --input-format=stream-json ",
    " --sdk-url",
];

/// Whether a process's command line is Claude Code reading its input as a stream.
pub(crate) fn streams_input(args: &str) -> bool {
    let padded = format!(" {args} ");
    STREAMED_INPUT.iter().any(|w| padded.contains(w))
}

/// Whether a subagent agent type is the reviewer's.
pub(crate) fn is_reviewer_type(agent_type: Option<&str>) -> bool {
    agent_type == Some(REVIEWER)
}

fn event(name: EventName, input: &Input, claude_event: &str) -> HookEvent {
    let incomplete = HookEvent::Incomplete;
    match name {
        EventName::SessionStart => HookEvent::SessionStart(match input.source.as_deref() {
            Some("resume") => StartSource::Resume,
            Some("clear") => StartSource::Clear,
            Some("compact") => StartSource::Compact,
            _ => StartSource::Startup,
        }),
        EventName::Prompt => match &input.prompt {
            Some(p) if forge_capabilities::is_claude_code_message(p) => {
                HookEvent::Prompt(Prompt::Delivered)
            }
            Some(p) => HookEvent::Prompt(Prompt::Person(p.clone())),
            None => incomplete,
        },
        EventName::PreTool => call(input).map_or(incomplete, HookEvent::PreTool),
        EventName::PostTool => {
            let ended = match (claude_event, input.is_interrupt) {
                (_, Some(true)) => Ended::Interrupted,
                ("PostToolUseFailure", _) => Ended::Failed,
                _ => Ended::Ran,
            };
            call(input).map_or(incomplete, |c| HookEvent::PostTool(c, ended))
        }
        EventName::PostToolTypes => call(input).map_or(incomplete, HookEvent::PostToolTypes),
        EventName::BatchEnd => {
            HookEvent::BatchEnd(input.tool_calls.iter().filter_map(call_of).collect())
        }
        EventName::Stop => HookEvent::Stop(if input.stop_hook_active {
            Continuing::AfterBlock
        } else {
            Continuing::Fresh
        }),
        EventName::Permission => call(input).map_or(incomplete, HookEvent::Permission),
        EventName::SubagentStart => HookEvent::SubagentStart,
        EventName::SubagentStop => {
            HookEvent::SubagentStop(input.last_assistant_message.clone().unwrap_or_default())
        }
        EventName::Trigger => HookEvent::Trigger(call(input)),
        EventName::Notification => {
            HookEvent::Notification(input.message.clone().unwrap_or_default())
        }
        EventName::SessionEnd => HookEvent::SessionEnd,
    }
}

/// Reads stdin into an [`Envelope`]; `None` only when no session id can be made of it.
pub(crate) fn parse(name: EventName, stdin: &[u8]) -> Option<Envelope> {
    let raw: Value = serde_json::from_slice(stdin).unwrap_or_else(|_| json!({}));
    let input: Input = serde_json::from_value(raw.clone()).unwrap_or_default();
    let claude_event = input
        .hook_event_name
        .clone()
        .filter(|e| !e.is_empty())
        .unwrap_or_else(|| name.default_claude_event().to_owned());
    let actor = match input.agent_id.as_deref().and_then(safe) {
        None => Actor::Main,
        Some(id) => Actor::Subagent {
            id,
            kind: if is_reviewer_type(input.agent_type.as_deref()) {
                AgentKind::Reviewer
            } else {
                AgentKind::Other
            },
        },
    };
    Some(Envelope {
        name,
        session: session(input.session_id.as_deref())?,
        cwd: input
            .cwd
            .as_deref()
            .map(PathBuf::from)
            .filter(|p| p.is_absolute()),
        actor,
        permission_mode: match input.permission_mode.as_deref() {
            Some("dontAsk") => PermissionMode::DontAsk,
            _ => PermissionMode::Other,
        },
        transcript: input
            .transcript_path
            .as_deref()
            .map(PathBuf::from)
            .filter(|p| p.is_absolute()),
        event: event(name, &input, &claude_event),
        claude_event,
        raw,
    })
}

/// The Agent tool's input rewritten for the reviewer (09.87): the prompt replaced, the model removed, in the
/// foreground.
pub(crate) fn reviewer_input(input: &Value, prompt: &str) -> Value {
    let mut v = input.clone();
    if let Some(o) = v.as_object_mut() {
        o.insert("prompt".into(), Value::String(prompt.to_owned()));
        o.remove("model");
        o.insert("run_in_background".into(), Value::Bool(false));
    }
    v
}

fn json_out(v: &Value) -> Emitted {
    Emitted {
        stdout: format!("{v}\n").into_bytes(),
        stderr: Vec::new(),
        code: 0,
    }
}

/// Writes `response` as Claude Code reads it for `claude_event` (spec 09 Formats, "Responses").
pub(crate) fn render(response: &Response, claude_event: &str) -> Emitted {
    let specific = |fields: Value| {
        let mut o = json!({ "hookEventName": claude_event });
        if let (Some(m), Value::Object(f)) = (o.as_object_mut(), fields) {
            m.extend(f);
        }
        json_out(&json!({ "hookSpecificOutput": o }))
    };
    match response {
        Response::NoOpinion => Emitted::default(),
        Response::Pre(pre) => {
            let (decision, field) = match pre {
                Pre::Allow(r) => ("allow", json!({ "permissionDecisionReason": r })),
                Pre::Deny(r) => ("deny", json!({ "permissionDecisionReason": r })),
                Pre::Ask(r) => ("ask", json!({ "permissionDecisionReason": r })),
                Pre::Rewrite(input) => ("allow", json!({ "updatedInput": input })),
            };
            let mut fields = json!({ "permissionDecision": decision });
            if let (Some(m), Value::Object(f)) = (fields.as_object_mut(), field) {
                m.extend(f);
            }
            specific(fields)
        }
        Response::Context(text) | Response::Block(text) => {
            specific(json!({ "additionalContext": text }))
        }
        Response::Start { context, message } => {
            let mut out = serde_json::Map::new();
            if let Some(c) = context {
                out.insert(
                    "hookSpecificOutput".into(),
                    json!({ "hookEventName": claude_event, "additionalContext": c }),
                );
            }
            if let Some(m) = message {
                out.insert("systemMessage".into(), Value::String(m.clone()));
            }
            if out.is_empty() {
                Emitted::default()
            } else {
                json_out(&Value::Object(out))
            }
        }
        Response::BlockSubagent(reason) => {
            json_out(&json!({ "decision": "block", "reason": reason }))
        }
        Response::Verdict(v) => {
            let decision = match v.decision {
                AllowDeny::Allow => json!({ "behavior": "allow" }),
                AllowDeny::Deny => json!({ "behavior": "deny", "message": v.reason }),
            };
            specific(json!({ "decision": decision }))
        }
        Response::Terminal(seq) => json_out(&json!({ "terminalSequence": seq })),
        Response::Wake(text) => Emitted {
            stdout: Vec::new(),
            stderr: format!("{text}\n").into_bytes(),
            code: WAKE_EXIT,
        },
    }
}
