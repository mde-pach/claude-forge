//! Claude Code, the host: the one module that knows its tool names, its tools' input keys, its hook JSON
//! ([`wire`]), the hook entries Forge registers in its settings ([`hooks`]), its transcript ([`transcript`]) and
//! the reviewer agent. Everything else reads Forge's own types.

pub(crate) mod hooks;
pub(crate) mod transcript;
pub(crate) mod wire;

use serde_json::{Value, json};

/// Claude Code's shell tool.
pub(crate) const SHELL: &str = "Bash";
/// Its tool that starts a subagent.
pub(crate) const AGENT: &str = "Agent";
/// Its tool a subagent hands its result back with.
pub(crate) const HANDBACK: &str = "SubagentHandback";
/// Its tool that sends a message to another agent.
pub(crate) const MESSAGE: &str = "SendMessage";
/// The Claude Code event of a tool call that failed.
pub(crate) const TOOL_FAILED: &str = "PostToolUseFailure";

/// The input key holding the shell tool's command line.
const COMMAND_KEY: &str = "command";
/// The input keys naming a file tool's file (`Read`, `Edit`, `Write`, the notebook tools), then the path a search
/// tool searches (`Grep`, `Glob`): resolution 158.
const PATH_KEYS: [&str; 3] = ["file_path", "notebook_path", "path"];

/// Its own messages, sent as prompts: never a request, never the start of a turn (05.22).
const CLAUDE_CODE_MESSAGES: &[&str] = &[
    "<local-command",
    "<command-name>",
    "<command-message>",
    "<task-notification>",
    "<agent-message",
    "<system-reminder>",
];

/// Whether a prompt is its own message rather than the person's (05.22).
pub(crate) fn is_claude_code_message(text: &str) -> bool {
    let t = text.trim_start();
    CLAUDE_CODE_MESSAGES.iter().any(|m| t.starts_with(m))
}

/// The input of a shell call running `command`.
pub(crate) fn shell_input(command: &str) -> Value {
    json!({ COMMAND_KEY: command })
}

/// The input of a file tool's call on `path`.
pub(crate) fn file_input(path: &str) -> Value {
    json!({ PATH_KEYS[0]: path })
}

/// The command line of a shell call's input.
pub(crate) fn command(input: &Value) -> Option<&str> {
    input.get(COMMAND_KEY).and_then(Value::as_str)
}

/// The paths a file tool's input names, in key order, the empty ones left out.
pub(crate) fn paths(input: &Value) -> Vec<&str> {
    PATH_KEYS.iter().filter_map(|k| input.get(*k)?.as_str()).filter(|p| !p.is_empty()).collect()
}

/// Forge's reviewer agent type (spec 09 "Reviewer").
pub(crate) const REVIEWER: &str = "quality-reviewer";

/// The reviewer's definition (`agents/quality-reviewer.md`) with this machine's model and effort (10.37).
pub(crate) fn reviewer_definition(model: &str, effort: &str) -> String {
    format!(
        "---\nname: {REVIEWER}\ndescription: Forge's reviewer. Answers one question Forge asks about a tool call in a session nobody attends.\nmodel: {model}\neffort: {effort}\nbackground: false\n---\nYou review one tool call for Forge. Read the question, look at what you need, and answer with the verdict it asks for (allow or deny) and one short paragraph saying why. Never edit files or run commands.\n"
    )
}
