//! Claude Code's session transcript (JSON lines): the last turn the capability digest reads (05.29–05.32).

use forge_capabilities::{LastTurn, RawAction, RawTarget};
use serde_json::Value;

use crate::host::is_claude_code_message;

/// What a tool call names: a shell call's command line, else the file its input names.
fn raw_target(tool: &str, input: &Value) -> Option<RawTarget> {
    if tool == super::SHELL {
        return super::command(input).map(|c| RawTarget::Command(c.to_owned()));
    }
    super::paths(input).first().map(|p| RawTarget::Path((*p).to_owned()))
}

/// The text of a user record when it is a person's prompt.
fn person_prompt(message: &Value) -> Option<String> {
    let text = match message.get("content")? {
        Value::String(s) => s.clone(),
        Value::Array(blocks) => {
            if blocks.iter().any(|b| b.get("type").and_then(Value::as_str) == Some("tool_result")) {
                return None;
            }
            blocks
                .iter()
                .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|b| b.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("\n")
        }
        _ => return None,
    };
    (!text.trim().is_empty() && !is_claude_code_message(&text)).then_some(text)
}

/// Record flags whose records the digest never reads (05.32).
const SKIPPED_RECORDS: &[&str] = &["isSidechain", "isMeta", "isCompactSummary"];

/// The last turn, as far as the records are read.
#[derive(Default)]
struct Reading {
    answer: Option<String>,
    actions: Vec<RawAction>,
    /// The ids of the tool calls read: a call recorded twice is one call.
    seen: Vec<String>,
}

impl Reading {
    fn tool_use(&mut self, b: &Value) {
        let id = b.get("id").and_then(Value::as_str).unwrap_or("");
        if !id.is_empty() {
            if self.seen.iter().any(|s| s == id) {
                return;
            }
            self.seen.push(id.to_owned());
        }
        let Some(tool) = b.get("name").and_then(Value::as_str).filter(|t| !t.is_empty()) else {
            return;
        };
        let input = b.get("input").unwrap_or(&Value::Null);
        self.actions.push(RawAction { tool: tool.to_owned(), target: raw_target(tool, input) });
    }

    /// An assistant record: its tool calls, and its text as the answer when it has some.
    fn assistant(&mut self, msg: &Value) {
        let mut text = Vec::new();
        for b in msg.get("content").and_then(Value::as_array).into_iter().flatten() {
            match b.get("type").and_then(Value::as_str) {
                Some("text") => text.extend(b.get("text").and_then(Value::as_str)),
                Some("tool_use") => self.tool_use(b),
                _ => {}
            }
        }
        let text = text.join("\n");
        if !text.trim().is_empty() {
            self.answer = Some(text);
        }
    }
}

/// The agent's last message and the tool calls since the last person's prompt.
pub(crate) fn last_turn(transcript: &str) -> LastTurn {
    let mut r = Reading::default();
    let records = transcript
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|rec| !SKIPPED_RECORDS.iter().any(|f| rec.get(f).and_then(Value::as_bool) == Some(true)));
    for rec in records {
        let Some(msg) = rec.get("message") else {
            continue;
        };
        match rec.get("type").and_then(Value::as_str) {
            Some("user") if person_prompt(msg).is_some() => {
                r.answer = None;
                r.actions.clear();
            }
            Some("assistant") => r.assistant(msg),
            _ => {}
        }
    }
    LastTurn { answer: r.answer, actions: r.actions }
}
