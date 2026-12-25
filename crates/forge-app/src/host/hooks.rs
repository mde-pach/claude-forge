//! The hook entries Forge registers (spec 09 Formats, "Hook entries") and the hook wrapper each runs (spec 10
//! Formats). Claude Code's tools join the matchers by kind; the tools of every server the packs know join theirs from
//! its `mcp` section, whoever set the server up (09.2, 09.3).

use std::time::Duration;

use forge_capabilities::triggers::TriggerEntry;
use forge_project::packs::hook::KnownServer;
use forge_project::packs::model::items::Level;
use forge_project::packs::model::permission::FileTool;
use serde_json::{Map, Value, json};
use strum::IntoEnumIterator as _;

use super::{AGENT, HANDBACK, MESSAGE, REVIEWER, SHELL, TOOL_FAILED};
use crate::hook::event::EventName;
use crate::self_update::fetch_installer;

/// A class of tool calls an entry's matcher names (spec 09 "Tool kind").
#[derive(Debug, Clone, Copy)]
enum ToolKind {
    Shell,
    Read,
    Edit,
    /// Any other tool of a tool's server.
    ServerOther,
    Agent,
    Handback,
    Message,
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
    hook: EventName,
    /// The Claude Code event, when it is not the hook event's own.
    other: Option<&'static str>,
    matcher: Matcher,
    levels: Levels,
    timeout: Duration,
    extra: Extra,
}

impl Row {
    fn event(&self) -> &'static str {
        self.other.unwrap_or_else(|| self.hook.claude_event())
    }
}

const fn row(hook: EventName, matcher: Matcher, levels: Levels, timeout: Duration) -> Row {
    Row { hook, other: None, matcher, levels, timeout, extra: Extra::None }
}

use EventName as E;
use ToolKind as K;

const fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

/// The `pre-tool` entries' timeout: a review is waited for within it.
pub(crate) const PRE_TOOL_TIMEOUT: Duration = secs(180);
/// The `post-tool` entries' timeout: `post-tool-types` waits for the call's `post-tool` as long.
pub(crate) const POST_TOOL_TIMEOUT: Duration = secs(60);

/// Spec 09's table, in its order.
const ROWS: &[Row] = &[
    row(E::SessionStart, Matcher::Fixed("startup|resume|clear|compact"), Levels::Project, secs(10)),
    row(E::Prompt, Matcher::None, Levels::Project, secs(10)),
    Row { extra: Extra::FailClosed, ..row(E::PreTool, Matcher::Kinds(&[K::Shell]), Levels::Both, PRE_TOOL_TIMEOUT) },
    row(
        E::PreTool,
        Matcher::Kinds(&[K::Read, K::Edit, K::ServerOther, K::Agent, K::Handback, K::Message]),
        Levels::Both,
        PRE_TOOL_TIMEOUT,
    ),
    row(
        E::PostTool,
        Matcher::Kinds(&[K::Edit, K::Shell, K::ServerOther, K::Agent]),
        Levels::Project,
        POST_TOOL_TIMEOUT,
    ),
    row(E::PostTool, Matcher::Kinds(&[K::Agent]), Levels::User, secs(30)),
    Row {
        other: Some(TOOL_FAILED),
        ..row(E::PostTool, Matcher::Kinds(&[K::Shell]), Levels::Project, POST_TOOL_TIMEOUT)
    },
    row(E::BatchEnd, Matcher::None, Levels::Project, secs(30)),
    Row { extra: Extra::AsyncRewake, ..row(E::PostToolTypes, Matcher::None, Levels::Project, secs(300)) },
    row(E::Stop, Matcher::None, Levels::Project, secs(600)),
    row(E::Permission, Matcher::None, Levels::Both, secs(180)),
    row(E::SubagentStart, Matcher::Fixed(REVIEWER), Levels::Both, secs(30)),
    row(E::SubagentStop, Matcher::Fixed(REVIEWER), Levels::Both, secs(30)),
    row(E::Notification, Matcher::Fixed("permission_prompt|idle_prompt"), Levels::User, secs(5)),
    row(E::SessionEnd, Matcher::None, Levels::Project, secs(10)),
];

/// A trigger entry's timeout.
const TRIGGER_TIMEOUT: Duration = secs(10);

/// The tools of `kind`: Claude Code's own, then those of the known servers.
fn names(kind: ToolKind, servers: &[KnownServer]) -> Vec<String> {
    let files = |edits: bool| FileTool::iter().filter(move |t| t.edits() == edits).map(|t| t.to_string());
    let served = |tools: fn(&KnownServer) -> Vec<&String>| {
        servers.iter().flat_map(move |s| tools(s).into_iter().map(|t| format!("mcp__{}__{t}", s.tool)))
    };
    match kind {
        ToolKind::Shell => vec![SHELL.to_owned()],
        ToolKind::Agent => vec![AGENT.to_owned()],
        ToolKind::Handback => vec![HANDBACK.to_owned()],
        ToolKind::Message => vec![MESSAGE.to_owned()],
        ToolKind::Read => files(false).chain(served(|s| s.tools.read.iter().collect())).collect(),
        ToolKind::Edit => files(true).chain(served(|s| s.tools.edit.keys().collect())).collect(),
        ToolKind::ServerOther => servers.iter().map(|s| format!("mcp__{}__.*", s.tool)).collect(),
    }
}

fn expand(m: Matcher, servers: &[KnownServer]) -> Option<String> {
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

/// The hook wrapper's command for a hook event (spec 10 Formats "Hook wrapper").
fn wrapper(level: Level, hook: EventName) -> String {
    let call = match level {
        Level::Project => format!("hook {hook}"),
        Level::User => format!("hook --user {hook}"),
    };
    let missing = if hook == EventName::SessionStart {
        let message = format!(
            "Forge is not installed, so this project's checks are off. Install it with: {} | sh",
            fetch_installer()
        );
        let json = json!({ "systemMessage": message }).to_string();
        let escaped = json.replace('"', "\\\"").replace('\'', "\\047");
        format!("{{ printf \"{escaped}\\n\"; exit 0; }}")
    } else {
        "exit 0".to_owned()
    };
    format!("sh -c '{}'", forge_core::launch(&call, &missing).join("; "))
}

/// The spinner text Claude Code shows while a hook event runs (10.27); `None`: Claude Code's own.
fn spinner(hook: EventName) -> Option<&'static str> {
    match hook {
        E::SessionStart => Some("forge: preparing the session"),
        E::PreTool => Some("forge: checking the call"),
        E::PostTool => Some("forge: checking the change"),
        E::Stop => Some("forge: checking the turn's change"),
        E::Prompt
        | E::PostToolTypes
        | E::BatchEnd
        | E::Permission
        | E::SubagentStart
        | E::SubagentStop
        | E::Trigger
        | E::Notification
        | E::SessionEnd => None,
    }
}

fn group(level: Level, event_matcher: Option<String>, hook: EventName, timeout: Duration, extra: Extra) -> Value {
    let mut h = Map::new();
    h.insert("type".into(), json!("command"));
    h.insert("command".into(), json!(wrapper(level, hook)));
    h.insert("timeout".into(), json!(timeout.as_secs()));
    if let Some(text) = spinner(hook) {
        h.insert("statusMessage".into(), json!(text));
    }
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
pub(crate) fn groups(level: Level, servers: &[KnownServer], triggers: &[TriggerEntry]) -> Vec<(String, Value)> {
    let mine = |r: &&Row| match (r.levels, level) {
        (Levels::Both, _) | (Levels::Project, Level::Project) | (Levels::User, Level::User) => true,
        (Levels::Project, Level::User) | (Levels::User, Level::Project) => false,
    };
    let rows: Vec<&Row> = ROWS.iter().filter(mine).collect();
    let mut out: Vec<(String, Value)> = rows
        .iter()
        .map(|r| (r.event().to_owned(), group(level, expand(r.matcher, servers), r.hook, r.timeout, r.extra)))
        .collect();
    if level == Level::User {
        return out;
    }
    let mut seen: Vec<&TriggerEntry> = Vec::new();
    for t in triggers {
        let answered = rows.iter().any(|r| {
            r.event() == t.event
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
        out.push((t.event.clone(), group(level, matcher, EventName::Trigger, TRIGGER_TIMEOUT, Extra::None)));
    }
    out
}
