//! The digest (05.29–05.32): what the capability selector reads about the task. The request, the agent's last
//! message, and the newest tool calls of the last turn (the host reads them from its transcript), each as its tool
//! and its target: a file path, or a command's program and subcommand. Never a file's content, a command's arguments
//! beyond its subcommand, or a tool's output.

use std::path::Path;

use forge_guard::CommandModels;
use forge_guard::line::{Line, Start, Word};
use serde::Serialize;

/// The numbers of the digest (PLAN §6 rule 13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DigestLimits {
    /// Characters of the request kept.
    pub request_chars: usize,
    /// Characters of the agent's last message kept.
    pub answer_chars: usize,
    /// The newest tool calls kept.
    pub actions: usize,
    /// Commands named per Bash call.
    pub commands: usize,
}

impl DigestLimits {
    /// The limits of 05.29 and 05.30, the ones the disclosure names.
    pub const STANDARD: DigestLimits =
        DigestLimits { request_chars: 8000, answer_chars: 2000, actions: 30, commands: 5 };
}

/// One tool call of the last turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Action {
    /// The tool's name.
    pub tool: String,
    /// Its target, when it has one (05.30).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

/// What the selector reads about the task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Digest {
    /// The request, cut to its limit.
    pub request: String,
    /// The agent's last message, cut to its limit; absent on a first prompt (05.31).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_answer: Option<String>,
    /// The newest tool calls of the last turn, oldest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub recent_actions: Vec<Action>,
}

impl Digest {
    /// The digest of a first prompt: the request alone (05.31; capability tests, 05.62).
    pub fn first_prompt(request: &str, limits: &DigestLimits) -> Digest {
        Digest { request: first(request, limits.request_chars), previous_answer: None, recent_actions: Vec::new() }
    }

    /// The digest of `request` and the session's last turn, when the host could read one.
    pub fn of(request: &str, last: Option<LastTurn>, places: &Places<'_>, limits: &DigestLimits) -> Digest {
        let mut digest = Digest::first_prompt(request, limits);
        if let Some(LastTurn { answer, mut actions }) = last {
            if actions.len() > limits.actions {
                actions.drain(..actions.len() - limits.actions);
            }
            digest.previous_answer = answer.map(|a| first(&a, limits.answer_chars));
            digest.recent_actions = actions
                .into_iter()
                .map(|a| Action { tool: a.tool, target: a.target.and_then(|t| t.resolve(places, limits)) })
                .collect();
        }
        digest
    }
}

/// Where paths are shown from, and how Bash calls are read.
#[derive(Debug, Clone, Copy)]
pub struct Places<'a> {
    /// The repository root (absolute): paths inside it are shown relative.
    pub root: &'a Path,
    /// The home directory: paths under it are shown as `~/…`.
    pub home: Option<&'a Path>,
    /// The command models a Bash call is parsed with.
    pub models: &'a CommandModels,
}

impl Places<'_> {
    fn show(&self, path: &str) -> String {
        let p = Path::new(path);
        let p = if p.is_absolute() { p.to_path_buf() } else { self.root.join(p) };
        if let Ok(rel) = p.strip_prefix(self.root) {
            let r = rel.to_string_lossy();
            return if r.is_empty() { ".".to_owned() } else { r.into_owned() };
        }
        if let Some(rel) = self.home.and_then(|h| p.strip_prefix(h).ok()) {
            return format!("~/{}", rel.to_string_lossy());
        }
        p.to_string_lossy().into_owned()
    }
}

/// Claude Code's own messages, sent as prompts: never a request, never the start of a turn (05.22).
const CLAUDE_CODE_MESSAGES: &[&str] = &[
    "<local-command",
    "<command-name>",
    "<command-message>",
    "<task-notification>",
    "<agent-message",
    "<system-reminder>",
];

/// Whether a prompt is Claude Code's own message rather than the person's (05.22).
pub fn is_claude_code_message(text: &str) -> bool {
    let t = text.trim_start();
    CLAUDE_CODE_MESSAGES.iter().any(|m| t.starts_with(m))
}

/// Shell statements that set up the commands after them and are left out of a target (05.30).
const SHELL_SETUP: &[&str] = &[
    "cd", "pushd", "popd", "export", "declare", "typeset", "readonly", "local", "set", "unset", "source", ".", "true",
    ":",
];

/// The last turn, as the host reads it from the session's transcript: the agent's last message and the tool calls
/// since the person's last prompt, oldest first.
#[derive(Debug, Clone, Default)]
pub struct LastTurn {
    /// The agent's last message.
    pub answer: Option<String>,
    /// The tool calls.
    pub actions: Vec<RawAction>,
}

/// A tool call of the last turn, as the host read it.
#[derive(Debug, Clone)]
pub struct RawAction {
    /// The tool's name.
    pub tool: String,
    /// What it named.
    pub target: Option<RawTarget>,
}

/// What a tool call named, shown once it is kept.
#[derive(Debug, Clone)]
pub enum RawTarget {
    /// A file path, as written.
    Path(String),
    /// A command line.
    Command(String),
}

impl RawTarget {
    fn resolve(self, places: &Places<'_>, limits: &DigestLimits) -> Option<String> {
        match self {
            RawTarget::Path(p) => Some(places.show(&p)),
            RawTarget::Command(c) => command_target(&c, places, limits),
        }
    }
}

fn first(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// A word that reads as a subcommand: plain, lowercase letters, digits and dashes.
fn subcommand(w: &Word) -> Option<&str> {
    let t = w.text.as_str();
    let ok = !w.quoted
        && !w.dynamic
        && (1..=32).contains(&t.len())
        && t.starts_with(|c: char| c.is_ascii_lowercase())
        && t.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    ok.then_some(t)
}

/// Each command of a line as its program and subcommand, `; `-separated, shell setup left out (05.30).
fn command_target(command: &str, places: &Places<'_>, limits: &DigestLimits) -> Option<String> {
    let start = Start { cwd: places.root.to_path_buf(), home: places.home.map(Path::to_path_buf) };
    let line = Line::parse(command, places.models, &start);
    let mut out: Vec<String> = Vec::new();
    for c in line.commands.iter().filter(|c| c.depth == 0) {
        let Some(&at) = c.positions.last() else {
            continue;
        };
        let name = c.name_at(at);
        if name.is_empty() || SHELL_SETUP.contains(&name) {
            continue;
        }
        let mut one = name.to_owned();
        if let Some(sub) = c.words.get(at + 1).and_then(subcommand) {
            one.push(' ');
            one.push_str(sub);
        }
        if !out.contains(&one) {
            out.push(one);
        }
        if out.len() == limits.commands {
            break;
        }
    }
    (!out.is_empty()).then(|| out.join("; "))
}
