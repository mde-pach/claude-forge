//! A hook call as Forge's types (spec 09 Definitions): the event, the tool call and its kind, who made it, and the
//! prompt. Built once by [`crate::host::wire`] from Claude Code's JSON; nothing downstream reads that JSON again.

use std::borrow::Cow;
use std::path::PathBuf;

use forge_core::ids::{SessionId, ToolId};
use forge_core::world::home::{physically, placed};
use forge_guard::line::Start;
use forge_guard::{Act, File, Line};
use forge_project::packs::hook::{KnownServer, ServerTool};
use forge_project::packs::model::permission::FileTool;
use forge_project::packs::model::tool_serve::McpEdit;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use strum::EnumProperty as _;

/// The name `forge hook` is called with (spec 09 "Hook event"). One hook process answers one call.
/// Its word is its kebab-case name; `claude` is the Claude Code event it is registered at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::Display, strum::EnumString, strum::EnumProperty)]
#[strum(serialize_all = "kebab-case")]
pub enum EventName {
    /// `session-start`.
    #[strum(props(claude = "SessionStart"))]
    SessionStart,
    /// `prompt`.
    #[strum(props(claude = "UserPromptSubmit"))]
    Prompt,
    /// `pre-tool`.
    #[strum(props(claude = "PreToolUse"))]
    PreTool,
    /// `post-tool`.
    #[strum(props(claude = "PostToolUse"))]
    PostTool,
    /// `post-tool-types`.
    #[strum(props(claude = "PostToolBatch"))]
    PostToolTypes,
    /// `batch-end`.
    #[strum(props(claude = "PostToolBatch"))]
    BatchEnd,
    /// `stop`.
    #[strum(props(claude = "Stop"))]
    Stop,
    /// `permission`.
    #[strum(props(claude = "PermissionRequest"))]
    Permission,
    /// `subagent-start`.
    #[strum(props(claude = "SubagentStart"))]
    SubagentStart,
    /// `subagent-stop`.
    #[strum(props(claude = "SubagentStop"))]
    SubagentStop,
    /// `trigger`.
    Trigger,
    /// `notification`.
    #[strum(props(claude = "Notification"))]
    Notification,
    /// `session-end`.
    #[strum(props(claude = "SessionEnd"))]
    SessionEnd,
}

impl EventName {
    /// The Claude Code event it is registered at, and answers when the input names none; empty for `trigger`, registered
    /// at each trigger's event.
    pub(crate) fn claude_event(self) -> &'static str {
        self.get_str("claude").unwrap_or_default()
    }

    /// The trigger the hook runs under (08.69): the Stop hook's turn-end check, every other hook on the agent's hot
    /// path (after-edit).
    pub(crate) fn trigger(self) -> forge_check::Trigger {
        match self {
            EventName::Stop => forge_check::Trigger::TurnEnd,
            _ => crate::project::HOT_PATH,
        }
    }
}

/// A tool call's id (`tool_use_id`), safe as a file name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct ToolUseId(pub(crate) String);

impl ToolUseId {
    /// The id as written.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// The kind of a tool call (spec 09 "Tool kind"), given once at the edge from the tool name and input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Tool {
    /// Bash: the command line.
    Shell {
        /// The command.
        command: String,
    },
    /// A tool that reads: the paths it names (Grep and Glob: the path searched, else the working directory).
    Read {
        /// Which.
        tool: FileTool,
        /// The paths, as written.
        paths: Vec<String>,
    },
    /// A tool that edits: the file it writes, when the input names it, and what it writes there.
    Edit {
        /// Which.
        tool: FileTool,
        /// The path, as written.
        path: Option<String>,
        /// What the edit does to the file's text.
        change: EditChange,
    },
    /// A tool of a tool's server (`mcp__<server>__<tool>`); its kind is what its tool file says (09.3).
    Server {
        /// The server.
        server: String,
        /// The tool.
        tool: String,
    },
    /// The Agent tool.
    Agent {
        /// The agent type asked for.
        kind: AgentKind,
    },
    /// A subagent hands its result back.
    Handback {
        /// What it hands back.
        message: String,
    },
    /// A message to another agent.
    Message {
        /// The agent it is for.
        to: Option<String>,
    },
    /// Any other tool.
    Other,
}

/// What an edit does to its file's text, as far as its call tells it (04.113, 09.50).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EditChange {
    /// The whole text is replaced (Write).
    Whole(String),
    /// A text is replaced (Edit).
    Replace(Replacement),
    /// Anything else (a notebook cell, a symbol's body): the text after the edit is not known before it runs.
    Unknown,
}

impl EditChange {
    /// The file's text after the edit, from its text before (`None`: it does not exist), its line ends as `\n`; `None`
    /// when it cannot be told before the edit runs (a replacement whose text is not there fails the call).
    pub(crate) fn apply(&self, before: Option<&str>) -> Option<String> {
        match self {
            EditChange::Whole(text) => Some(unix_lines(text).into_owned()),
            EditChange::Replace(r) => {
                let (old, new) = (unix_lines(&r.old), unix_lines(&r.new));
                let text = unix_lines(before?);
                let found = !old.is_empty() && text.contains(&*old);
                found.then(|| match r.every {
                    Every::All => text.replace(&*old, &new),
                    Every::First => text.replacen(&*old, &new, 1),
                })
            }
            EditChange::Unknown => None,
        }
    }
}

/// `text` with each line ended by `\n` alone, as an editing tool reads a file it finds a text in.
pub(crate) fn unix_lines(text: &str) -> Cow<'_, str> {
    if text.contains("\r\n") { Cow::Owned(text.replace("\r\n", "\n")) } else { Cow::Borrowed(text) }
}

/// One replacement of an edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Replacement {
    /// The text replaced.
    pub old: String,
    /// What replaces it.
    pub new: String,
    /// Which occurrences.
    pub every: Every,
}

/// Which occurrences a replacement replaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Every {
    /// The first.
    First,
    /// All of them (`replace_all`).
    All,
}

/// One tool call.
#[derive(Debug, Clone)]
pub(crate) struct Call {
    /// `tool_use_id`, when Claude Code gave one.
    pub id: Option<ToolUseId>,
    /// The tool's name as Claude Code gives it.
    pub name: String,
    /// What it is.
    pub tool: Tool,
    /// The tool input as given (the reviewer's prompt and ask keys read it; a rewrite replaces it).
    pub input: Value,
}

/// What a call does, told once per hook event and read by every decision on it: the internals refusal, the policies, the
/// reviewer's gate, the test-edit ask, the snapshot of the tree and what follows an edit (spec 09 "What a call does").
#[derive(Debug)]
pub(crate) struct Reading<'a> {
    /// What it does to the files it names.
    pub act: Act<'a>,
    /// What it does to the text of the one file it edits, the act's first: Claude Code's edit tool or a server's.
    change: Option<Cow<'a, EditChange>>,
    /// The tool file refusing it, and what it says (09.49).
    pub refused: Option<(&'a ToolId, &'a str)>,
    /// Whether only a snapshot of the tree tells what it changed (09.52): a shell call, or a server's that may change
    /// files and does not name the one it edits.
    pub snapshotted: bool,
}

impl Reading<'_> {
    /// The file it edits, and what it does to its text.
    pub(crate) fn edit(&self) -> Option<(&File, &EditChange)> {
        self.act.files.first().zip(self.change.as_deref())
    }
}

impl Call {
    /// What the call does, made from `start`: `line` is a shell call's command line, parsed; `server`, what the packs
    /// say of the server whose tool it calls, which runs at the root (04.97).
    pub(crate) fn reading<'a>(
        &'a self,
        line: Option<&'a Line>,
        server: Option<&'a KnownServer>,
        start: &Start,
    ) -> Reading<'a> {
        let (mut change, mut refused) = (None, None);
        let act = match &self.tool {
            Tool::Shell { .. } => line.map_or_else(|| Act::other(None), Act::command),
            Tool::Read { tool, paths } => Act::tool(*tool, paths, start),
            Tool::Edit { tool, path, change: edit } => {
                change = path.as_ref().map(|_| Cow::Borrowed(edit));
                Act::tool(*tool, path.as_slice(), start)
            }
            Tool::Server { tool, .. } => {
                let does = server.and_then(|server| server.tools.edit.get(tool));
                let stands_for = match server.map(|server| server.kind(tool)) {
                    Some(ServerTool::Read) => Some(FileTool::Read),
                    Some(ServerTool::Edit) => {
                        change = Some(Cow::Owned(does.map_or(EditChange::Unknown, |does| self.server_change(does))));
                        let writes = does.is_some_and(|does| does.content.is_some());
                        Some(if writes { FileTool::Write } else { FileTool::Edit })
                    }
                    Some(ServerTool::Refused(says)) => {
                        refused = server.map(|server| (&server.tool, says));
                        None
                    }
                    Some(ServerTool::Undeclared) | None => None,
                };
                let paths = server.map(|server| self.server_paths(server)).unwrap_or_default();
                Act::served(stands_for, &paths, &Start { cwd: start.root.clone(), ..start.clone() })
            }
            Tool::Agent { .. } | Tool::Handback { .. } | Tool::Message { .. } | Tool::Other => Act::other(None),
        };
        let by_server = server.is_some() && act.may_change() && (change.is_none() || act.files.is_empty());
        let snapshotted = matches!(self.tool, Tool::Shell { .. }) || by_server;
        Reading { act: act.followed(|path| [placed(path), physically(path)]), change, refused, snapshotted }
    }

    /// The paths a server's call names, in its inputs that name files (`path_inputs`), the empty ones left out.
    fn server_paths(&self, server: &KnownServer) -> Vec<&str> {
        let given = server.tools.path_inputs.iter().filter_map(|key| self.input.get(key));
        let each = given.flat_map(|v| v.as_array().map_or(std::slice::from_ref(v), Vec::as_slice));
        each.filter_map(Value::as_str).filter(|p| !p.is_empty()).collect()
    }

    /// What a server's edit does to its file's text, as `does` reads the call's input.
    fn server_change(&self, does: &McpEdit) -> EditChange {
        let text = |key: &str| self.input.get(key).and_then(Value::as_str).map(str::to_owned);
        let replaced = || {
            let texts = text(does.old.as_ref()?).zip(text(does.new.as_ref()?));
            let (old, new) = texts.filter(|_| does.if_input.iter().all(|(key, v)| self.input.get(key) == Some(v)))?;
            let all = does.all.as_ref().and_then(|key| self.input.get(key)) == Some(&Value::Bool(true));
            Some(EditChange::Replace(Replacement { old, new, every: if all { Every::All } else { Every::First } }))
        };
        let change = match &does.content {
            Some(content) => text(content).map(EditChange::Whole),
            None => replaced(),
        };
        change.unwrap_or(EditChange::Unknown)
    }
}

/// How a tool call ended (PostToolUse or PostToolUseFailure).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ended {
    /// It ran.
    Ran,
    /// It failed.
    Failed,
    /// It was interrupted.
    Interrupted,
}

/// Who made a call (spec 09 "Actor").
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Actor {
    /// The main agent.
    Main,
    /// A subagent.
    Subagent {
        /// Its id.
        id: String,
        /// Whether its agent type is the reviewer's (linked or not: the session's reviewers say).
        kind: AgentKind,
    },
}

impl Actor {
    /// The key its behaviour counts are kept under.
    pub(crate) fn key(&self) -> String {
        match self {
            Actor::Main => "main".to_owned(),
            Actor::Subagent { id, .. } => format!("agent-{id}"),
        }
    }
}

/// A subagent's agent type, as far as the session cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AgentKind {
    /// The reviewer agent type.
    Reviewer,
    /// Any other.
    Other,
}

/// A UserPromptSubmit's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Prompt {
    /// The person wrote it.
    Person(String),
    /// Claude Code delivered it on its own (a subagent's report, a background task's end).
    Delivered,
}

/// How a session started (SessionStart's matcher values).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StartSource {
    /// A new session.
    Startup,
    /// A resumed one.
    Resume,
    /// After `/clear`.
    Clear,
    /// After a compaction.
    Compact,
}

/// Whether a Stop continues one Forge blocked (`stop_hook_active`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Continuing {
    /// A fresh stop.
    Fresh,
    /// The agent kept working because a Stop hook blocked, and stops again.
    AfterBlock,
}

/// The session's permission mode, as far as routing an ask cares (09.80).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PermissionMode {
    /// `dontAsk`: nothing is ever asked, so nothing is routed to a reviewer.
    DontAsk,
    /// Any other mode.
    Other,
}

/// The event and what it carries.
#[derive(Debug, Clone)]
pub(crate) enum HookEvent {
    /// SessionStart.
    SessionStart(StartSource),
    /// UserPromptSubmit.
    Prompt(Prompt),
    /// PreToolUse.
    PreTool(Call),
    /// PostToolUse / PostToolUseFailure.
    PostTool(Call, Ended),
    /// The asynchronous type check after a batch of calls (PostToolBatch): the batch's calls, in order.
    PostToolTypes(Vec<Call>),
    /// PostToolBatch: the ids of the batch's calls, in order.
    BatchEnd(Vec<ToolUseId>),
    /// Stop.
    Stop(Continuing),
    /// PermissionRequest.
    Permission(Call),
    /// SubagentStart.
    SubagentStart,
    /// SubagentStop: the subagent's last message.
    SubagentStop(String),
    /// A capability trigger's event no other entry answers; the call when the event has one.
    Trigger(Option<Call>),
    /// Notification: its message.
    Notification(String),
    /// SessionEnd.
    SessionEnd,
    /// The input lacks what the event needs (09.5): no opinion.
    Incomplete,
}

/// One hook call, parsed.
#[derive(Debug, Clone)]
pub(crate) struct Envelope {
    /// The event name `forge hook` was called with.
    pub name: EventName,
    /// The Claude Code event (`hook_event_name`), for the response and the capability triggers.
    pub claude_event: String,
    /// The session, safe as a directory name (09.105).
    pub session: SessionId,
    /// The input's `cwd`, when absolute.
    pub cwd: Option<PathBuf>,
    /// Who made the call.
    pub actor: Actor,
    /// The permission mode.
    pub permission_mode: PermissionMode,
    /// The session's transcript, when given.
    pub transcript: Option<PathBuf>,
    /// The whole input, as given: only the capability triggers read it, by the dot paths of their data.
    pub raw: Value,
    /// The event.
    pub event: HookEvent,
}
