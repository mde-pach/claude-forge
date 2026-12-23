//! Claude Code, the host: the one module that knows its tool names, its tools' input keys, its hook JSON
//! ([`wire`]), the hook entries Forge registers in its settings ([`hooks`]), its transcript ([`transcript`]) and
//! the reviewer agent. Everything else reads Forge's own types.

pub(crate) mod hooks;
pub(crate) mod transcript;
pub(crate) mod wire;

use forge_project::packs::model::permission::FileTool;
use serde_json::{Value, json};
use strum::IntoEnumIterator as _;

/// The class the hook edge gives a tool call (spec 09 "Tool kind").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ToolKind {
    /// Bash.
    Shell,
    /// Tools that read or search files.
    Read,
    /// Tools that edit files.
    Edit,
    /// Any other tool of a tool's server.
    ServerOther,
    /// The Agent tool.
    Agent,
    /// SubagentHandback.
    Handback,
    /// SendMessage.
    Message,
}

/// Claude Code's shell tool.
pub(crate) const SHELL: &str = "Bash";

/// Claude Code's tools other than the file tools ([`FileTool`]), by kind.
const OTHER_TOOLS: &[(&str, ToolKind)] = &[
    (SHELL, ToolKind::Shell),
    ("Agent", ToolKind::Agent),
    ("Task", ToolKind::Agent),
    ("SubagentHandback", ToolKind::Handback),
    ("SendMessage", ToolKind::Message),
];

/// The kind of a file tool.
fn file_kind(tool: FileTool) -> ToolKind {
    if tool.edits() { ToolKind::Edit } else { ToolKind::Read }
}

/// The kind of Claude Code's tool `name`; `None` for a tool Forge does not classify.
pub(crate) fn kind_of(name: &str) -> Option<ToolKind> {
    match name.parse::<FileTool>() {
        Ok(t) => Some(file_kind(t)),
        Err(_) => OTHER_TOOLS.iter().find(|(n, _)| *n == name).map(|(_, k)| *k),
    }
}

/// Claude Code's own tools of `kind`, in table order.
pub(crate) fn tools_of(kind: ToolKind) -> Vec<String> {
    let files = FileTool::iter().filter(|t| file_kind(*t) == kind).map(|t| t.to_string());
    let others = OTHER_TOOLS.iter().filter(|(_, k)| *k == kind).map(|(n, _)| (*n).to_owned());
    others.chain(files).collect()
}

/// The input key holding the shell tool's command line.
const COMMAND_KEY: &str = "command";
/// The input keys naming a file tool's file (`Read`, `Edit`, `Write`, the notebook tools), then the path a search
/// tool searches (`Grep`, `Glob`): resolution 158.
const PATH_KEYS: [&str; 3] = ["file_path", "notebook_path", "path"];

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

/// The paths a file tool's input names, in key order.
pub(crate) fn paths(input: &Value) -> Vec<&str> {
    PATH_KEYS.iter().filter_map(|k| input.get(*k).and_then(Value::as_str)).collect()
}

/// Forge's reviewer agent type (spec 09 "Reviewer").
pub(crate) const REVIEWER: &str = "quality-reviewer";

/// The reviewer's definition (`agents/quality-reviewer.md`) with this machine's model and effort (10.37).
pub(crate) fn reviewer_definition(model: &str, effort: &str) -> String {
    format!(
        "---\nname: {REVIEWER}\ndescription: Forge's reviewer. Answers one question Forge asks about a tool call in a session nobody attends.\nmodel: {model}\neffort: {effort}\nbackground: false\n---\nYou review one tool call for Forge. Read the question, look at what you need, and answer with the verdict it asks for (allow or deny) and one short paragraph saying why. Never edit files or run commands.\n"
    )
}
