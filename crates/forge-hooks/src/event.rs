//! A hook call as Forge's types (spec 09 Definitions): the event, the tool call and its kind, who made it, and the
//! prompt. Built once by [`crate::wire`] from Claude Code's JSON; nothing downstream reads that JSON again.

use std::fmt;
use std::path::PathBuf;

use forge_core::ids::SessionId;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The name `forge hook` is called with (spec 09 "Hook event"). One hook process answers one call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EventName {
    /// `session-start`.
    SessionStart,
    /// `prompt`.
    Prompt,
    /// `pre-tool`.
    PreTool,
    /// `post-tool`.
    PostTool,
    /// `post-tool-types`.
    PostToolTypes,
    /// `batch-end`.
    BatchEnd,
    /// `stop`.
    Stop,
    /// `permission`.
    Permission,
    /// `subagent-start`.
    SubagentStart,
    /// `subagent-stop`.
    SubagentStop,
    /// `trigger`.
    Trigger,
    /// `notification`.
    Notification,
    /// `session-end`.
    SessionEnd,
}

/// Every event name with its word and the Claude Code event it answers when the input names none.
const NAMES: &[(EventName, &str, &str)] = &[
    (EventName::SessionStart, "session-start", "SessionStart"),
    (EventName::Prompt, "prompt", "UserPromptSubmit"),
    (EventName::PreTool, "pre-tool", "PreToolUse"),
    (EventName::PostTool, "post-tool", "PostToolUse"),
    (EventName::PostToolTypes, "post-tool-types", "PostToolUse"),
    (EventName::BatchEnd, "batch-end", "PostToolBatch"),
    (EventName::Stop, "stop", "Stop"),
    (EventName::Permission, "permission", "PermissionRequest"),
    (EventName::SubagentStart, "subagent-start", "SubagentStart"),
    (EventName::SubagentStop, "subagent-stop", "SubagentStop"),
    (EventName::Trigger, "trigger", ""),
    (EventName::Notification, "notification", "Notification"),
    (EventName::SessionEnd, "session-end", "SessionEnd"),
];

impl EventName {
    /// The event named `word`; `None` for a word `forge hook` does not know (answered with no opinion, 09.6).
    pub fn parse(word: &str) -> Option<EventName> {
        NAMES
            .iter()
            .find(|(_, w, _)| *w == word)
            .map(|(e, _, _)| *e)
    }

    /// Its word.
    pub fn as_str(self) -> &'static str {
        NAMES
            .iter()
            .find(|(e, _, _)| *e == self)
            .map_or("", |(_, w, _)| w)
    }

    /// The Claude Code event it answers when the input does not say.
    pub(crate) fn default_claude_event(self) -> &'static str {
        NAMES
            .iter()
            .find(|(e, _, _)| *e == self)
            .map_or("", |(_, _, c)| c)
    }

    /// Whether the session store stays locked while the event is decided (09.107): every event whose decision
    /// is quick. Events that run checks or wait on services read the store, decide unlocked, then apply their
    /// effects as updates under the lock.
    pub(crate) fn locks_while_deciding(self) -> bool {
        !matches!(
            self,
            EventName::PostTool
                | EventName::PostToolTypes
                | EventName::Stop
                | EventName::SessionStart
        )
    }
}

impl fmt::Display for EventName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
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
        /// The paths, as written.
        paths: Vec<String>,
    },
    /// A tool that edits: the file it writes, when the input names it, and what it writes there.
    Edit {
        /// The path, as written.
        path: Option<String>,
        /// What the edit does to the file's text.
        change: EditChange,
    },
    /// A tool of a tool's server (`mcp__<server>__<tool>`); its kind is the server facet's (09.3).
    Server {
        /// The server.
        server: String,
        /// The tool.
        tool: String,
        /// The paths its input names (`file_path`, `relative_path`, `path`), for read and edit tools.
        paths: Vec<String>,
    },
    /// The Agent tool.
    Agent {
        /// The agent type asked for.
        subagent_type: Option<String>,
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

/// What an edit tool does to its file's text, as far as the test-edit ask reads it (09.50).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EditChange {
    /// The whole text is replaced (Write).
    Whole(String),
    /// Replacements, applied in order (Edit, MultiEdit).
    Replace(Vec<Replacement>),
    /// Anything else (a notebook cell): the text after the edit is not known before it runs.
    Unknown,
}

impl EditChange {
    /// The file's text after the edit, from its text before (`None`: it does not exist); `None` when it cannot be
    /// told before the edit runs (a replacement whose text is not there fails the call).
    pub(crate) fn apply(&self, before: Option<&str>) -> Option<String> {
        match self {
            EditChange::Whole(text) => Some(text.clone()),
            EditChange::Replace(steps) => {
                let mut text = before?.to_owned();
                for r in steps {
                    if r.old.is_empty() || !text.contains(&r.old) {
                        return None;
                    }
                    text = match r.every {
                        Every::All => text.replace(&r.old, &r.new),
                        Every::First => text.replacen(&r.old, &r.new, 1),
                    };
                }
                Some(text)
            }
            EditChange::Unknown => None,
        }
    }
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
    /// The asynchronous type check after a call.
    PostToolTypes(Call),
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
