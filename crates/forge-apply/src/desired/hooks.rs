//! The hook entries Forge registers (spec 09 Formats, "Hook entries") and the hook wrapper each runs (spec 10
//! Formats). The tool-kind table is Claude Code's tool names by kind; a server's tools join their kinds from its
//! `serve` facet (09.2, 09.3).

use serde_json::{Map, Value, json};

use forge_packs::model::items::Level;

/// The class the hook edge gives a tool call (spec 09 "Tool kind").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolKind {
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

/// Claude Code's own tools by kind (spec 09 "Tool kind").
pub const CLAUDE_TOOLS: &[(&str, ToolKind)] = &[
    ("Bash", ToolKind::Shell),
    ("Read", ToolKind::Read),
    ("NotebookRead", ToolKind::Read),
    ("Grep", ToolKind::Read),
    ("Glob", ToolKind::Read),
    ("Edit", ToolKind::Edit),
    ("Write", ToolKind::Edit),
    ("MultiEdit", ToolKind::Edit),
    ("NotebookEdit", ToolKind::Edit),
    ("Agent", ToolKind::Agent),
    ("Task", ToolKind::Agent),
    ("SubagentHandback", ToolKind::Handback),
    ("SendMessage", ToolKind::Message),
];

/// Forge's reviewer agent type (spec 09 "Reviewer").
pub const REVIEWER: &str = "quality-reviewer";

/// A server's tools by kind, from its tool's `serve.mcp.tools` (09.3).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ServerTools {
    /// The server name (`mcp__<server>__<tool>`).
    pub server: String,
    /// Its read tools.
    pub read: Vec<String>,
    /// Its edit tools.
    pub edit: Vec<String>,
}

/// A capability trigger's hook event and tools (spec 05 `triggers.yaml`): it gets a `trigger` entry unless a
/// fixed entry already answers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerEvent {
    /// The Claude Code event.
    pub event: String,
    /// The tools whose calls it reads; empty: every call.
    pub tools: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
enum Matcher {
    None,
    Fixed(&'static str),
    Kinds(&'static [ToolKind]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Levels {
    Project,
    User,
    Both,
}

#[derive(Debug, Clone, Copy)]
enum Extra {
    None,
    FailClosed,
    AsyncRewake,
}

#[derive(Debug, Clone, Copy)]
struct Row {
    event: &'static str,
    matcher: Matcher,
    hook: &'static str,
    levels: Levels,
    timeout: u32,
    extra: Extra,
}

const fn row(
    event: &'static str,
    matcher: Matcher,
    hook: &'static str,
    levels: Levels,
    timeout: u32,
) -> Row {
    Row {
        event,
        matcher,
        hook,
        levels,
        timeout,
        extra: Extra::None,
    }
}

use ToolKind as K;

/// Spec 09's table, in its order.
const ROWS: &[Row] = &[
    row(
        "SessionStart",
        Matcher::Fixed("startup|resume|clear|compact"),
        "session-start",
        Levels::Project,
        10,
    ),
    row(
        "UserPromptSubmit",
        Matcher::None,
        "prompt",
        Levels::Project,
        10,
    ),
    Row {
        extra: Extra::FailClosed,
        ..row(
            "PreToolUse",
            Matcher::Kinds(&[K::Shell]),
            "pre-tool",
            Levels::Both,
            180,
        )
    },
    row(
        "PreToolUse",
        Matcher::Kinds(&[
            K::Read,
            K::Edit,
            K::ServerOther,
            K::Agent,
            K::Handback,
            K::Message,
        ]),
        "pre-tool",
        Levels::Both,
        180,
    ),
    row(
        "PostToolUse",
        Matcher::Kinds(&[K::Edit, K::Shell, K::ServerOther, K::Agent]),
        "post-tool",
        Levels::Project,
        60,
    ),
    row(
        "PostToolUse",
        Matcher::Kinds(&[K::Agent]),
        "post-tool",
        Levels::User,
        30,
    ),
    Row {
        extra: Extra::AsyncRewake,
        ..row(
            "PostToolUse",
            Matcher::Kinds(&[K::Edit, K::Shell, K::ServerOther]),
            "post-tool-types",
            Levels::Project,
            300,
        )
    },
    row(
        "PostToolUseFailure",
        Matcher::Kinds(&[K::Shell]),
        "post-tool",
        Levels::Project,
        60,
    ),
    Row {
        extra: Extra::AsyncRewake,
        ..row(
            "PostToolUseFailure",
            Matcher::Kinds(&[K::Shell]),
            "post-tool-types",
            Levels::Project,
            300,
        )
    },
    row(
        "PostToolBatch",
        Matcher::None,
        "batch-end",
        Levels::Project,
        30,
    ),
    row("Stop", Matcher::None, "stop", Levels::Project, 600),
    row(
        "PermissionRequest",
        Matcher::None,
        "permission",
        Levels::Both,
        180,
    ),
    row(
        "SubagentStart",
        Matcher::Fixed(REVIEWER),
        "subagent-start",
        Levels::Both,
        30,
    ),
    row(
        "SubagentStop",
        Matcher::Fixed(REVIEWER),
        "subagent-stop",
        Levels::Both,
        30,
    ),
    row(
        "Notification",
        Matcher::Fixed("permission_prompt|idle_prompt"),
        "notification",
        Levels::User,
        5,
    ),
    row(
        "SessionEnd",
        Matcher::None,
        "session-end",
        Levels::Project,
        10,
    ),
];

/// The hook event of a trigger entry.
const TRIGGER_HOOK: &str = "trigger";
/// A trigger entry's timeout.
const TRIGGER_TIMEOUT: u32 = 10;

fn names(kind: ToolKind, servers: &[ServerTools]) -> Vec<String> {
    let mut out: Vec<String> = CLAUDE_TOOLS
        .iter()
        .filter(|(_, k)| *k == kind)
        .map(|(n, _)| (*n).to_owned())
        .collect();
    for s in servers {
        let tools: Vec<String> = match kind {
            ToolKind::Read => s.read.clone(),
            ToolKind::Edit => s.edit.clone(),
            ToolKind::ServerOther => vec![".*".to_owned()],
            _ => Vec::new(),
        };
        out.extend(tools.into_iter().map(|t| format!("mcp__{}__{t}", s.server)));
    }
    out
}

fn expand(m: Matcher, servers: &[ServerTools]) -> Option<String> {
    match m {
        Matcher::None => None,
        Matcher::Fixed(s) => Some(s.to_owned()),
        Matcher::Kinds(kinds) => {
            let mut all: Vec<String> = Vec::new();
            for k in kinds {
                for n in names(*k, servers) {
                    if !all.contains(&n) {
                        all.push(n);
                    }
                }
            }
            Some(all.join("|"))
        }
    }
}

/// The installer line the not-installed message gives.
const INSTALL: &str =
    "curl -LsSf https://github.com/mde-pach/claude-forge/releases/latest/download/install.sh | sh";

/// The hook wrapper's command for a hook event (spec 10 Formats "Hook wrapper").
pub fn wrapper(level: Level, hook: &str) -> String {
    let call = match level {
        Level::Project => format!("hook {hook}"),
        Level::User => format!("hook --user {hook}"),
    };
    let missing = if hook == "session-start" {
        let message = format!(
            "Forge is not installed, so this project's checks are off. Install it with: {INSTALL}"
        );
        let json = json!({ "systemMessage": message }).to_string();
        let escaped = json.replace('"', "\\\"").replace('\'', "\\047");
        format!("{{ printf \"{escaped}\\n\"; exit 0; }}")
    } else {
        "exit 0".to_owned()
    };
    format!(
        "sh -c 'command -v claude-forge >/dev/null 2>&1 || {missing}; exec claude-forge {call}'"
    )
}

fn group(
    level: Level,
    event_matcher: Option<String>,
    hook: &str,
    timeout: u32,
    extra: Extra,
) -> Value {
    let mut h = Map::new();
    h.insert("type".into(), json!("command"));
    h.insert("command".into(), json!(wrapper(level, hook)));
    h.insert("timeout".into(), json!(timeout));
    match extra {
        Extra::None => {}
        Extra::FailClosed => {
            h.insert("onFailure".into(), json!("block"));
        }
        Extra::AsyncRewake => {
            h.insert("asyncRewake".into(), json!(true));
        }
    }
    let mut g = Map::new();
    if let Some(m) = event_matcher {
        g.insert("matcher".into(), json!(m));
    }
    g.insert("hooks".into(), Value::Array(vec![Value::Object(h)]));
    Value::Object(g)
}

/// A level's matcher groups, each `(Claude Code event, group)`: spec 09's rows for the level, then (project level)
/// one `trigger` entry per trigger event and tools no row answers.
pub fn groups(
    level: Level,
    servers: &[ServerTools],
    triggers: &[TriggerEvent],
) -> Vec<(String, Value)> {
    let mine = |r: &&Row| match (r.levels, level) {
        (Levels::Both, _) | (Levels::Project, Level::Project) | (Levels::User, Level::User) => true,
        (Levels::Project, Level::User) | (Levels::User, Level::Project) => false,
    };
    let rows: Vec<&Row> = ROWS.iter().filter(mine).collect();
    let mut out: Vec<(String, Value)> = rows
        .iter()
        .map(|r| {
            (
                r.event.to_owned(),
                group(
                    level,
                    expand(r.matcher, servers),
                    r.hook,
                    r.timeout,
                    r.extra,
                ),
            )
        })
        .collect();
    if level == Level::User {
        return out;
    }
    let mut seen: Vec<&TriggerEvent> = Vec::new();
    for t in triggers {
        let answered = rows.iter().any(|r| {
            r.event == t.event
                && match expand(r.matcher, servers) {
                    None => true,
                    Some(m) => {
                        let names: Vec<&str> = m.split('|').collect();
                        !t.tools.is_empty() && t.tools.iter().all(|x| names.contains(&x.as_str()))
                    }
                }
        });
        if answered || seen.contains(&t) {
            continue;
        }
        seen.push(t);
        let matcher = (!t.tools.is_empty()).then(|| t.tools.join("|"));
        out.push((
            t.event.clone(),
            group(level, matcher, TRIGGER_HOOK, TRIGGER_TIMEOUT, Extra::None),
        ));
    }
    out
}
