//! `decide`: one hook event → a [`Response`] and the [`Effect`]s the runtime performs (ARCHITECTURE invariant 7,
//! design rule 12, ARCHITECTURE.md). Decision code reads the session state and asks the narrow [`Ports`]. What it decides from a state
//! its own event changes is the answer of one transition of the session store, made on the item as it is then (09.107);
//! every other write is an effect.

mod agents;
mod ask;
mod events;
mod norms;
mod post;
mod pre;
mod stop;

use std::collections::BTreeSet;
use std::path::Path;

use forge_capabilities::{HookCall, LogEntry, TriggerOutcome};
use forge_check::{AdviceLedger, ApprovedTests, TestEdit, TreeState, TurnFiles, TurnStart};
use forge_core::fs::HeldDir;
use forge_core::ids::RuleId;
use forge_core::output::Note;
use forge_core::world::env::Forced;
use forge_core::world::git::WrittenTree;
use forge_guard::{Judged, Line, ToolCall};

use crate::hook::budgets::Budgets;
use crate::hook::error::HookError;
use crate::hook::event::{Call, EditChange, Envelope, HookEvent, Tool, ToolUseId};
use crate::hook::response::Response;
use crate::hook::review::{Attendance, ReviewerEvent};
use crate::hook::scope::Scope;
use crate::hook::store::{BashSnap, Held, Mirrored, SessionState};
use crate::hook::turn::{RunSummary, Turn};
use forge_apply::desired::norms::Written;
use forge_project::packs::hook::{KnownServer, ServerTool};
use forge_project::{Exposed, PersonalLayer, Snapshot};

/// What decision code asks of the world: each a narrow question, answered by the runtime.
pub(crate) trait Ports {
    /// The snapshot of this level's session plan (09.18).
    fn session_plan(&self) -> Result<&Snapshot, HookError>;
    /// A command line, parsed with the command models.
    fn line(&self, command: &str) -> Result<Line, HookError>;
    /// A call as every active policy judges it (09.41), before any count is read.
    fn judge(&self, call: &ToolCall<'_>) -> Result<Judged<'_>, HookError>;
    /// The repository facts SessionStart gives.
    fn summary(&self) -> Result<RepoSummary, HookError>;
    /// The uncommitted state now.
    fn status(&self) -> Result<TreeState, HookError>;
    /// Takes a turn snapshot, its copies under the store's `bases/` held until it is recorded (09.36).
    fn snapshot(&self) -> Result<(TurnStart, HeldDir), HookError>;
    /// The files the turn that opened on `base` changed (08.7); without a turn, those changed since HEAD.
    fn turn_files(&self, base: Option<&TurnStart>) -> Result<TurnFiles, HookError>;
    /// The working tree as a git tree, for a call's snapshot (`fresh`: before the call).
    fn bash_tree(&self, id: &ToolUseId, fresh: Fresh) -> Result<WrittenTree, HookError>;
    /// A call's snapshot as the store keeps it.
    fn bash(&self, id: &ToolUseId) -> Option<BashSnap>;
    /// The files added or modified between two trees.
    fn changed(&self, before: &str, after: &str) -> Result<Vec<String>, HookError>;
    /// An after-edit run of `files` (repository-relative) against the turn's base.
    fn after_edit(&self, files: &[String], turn: TurnView<'_>) -> Result<RunSummary, HookError>;
    /// An after-edit run of a file the session wrote outside the repository (09.60), against its previous copy.
    fn outside_edit(&self, file: &Outside<'_>, turn: TurnView<'_>) -> Result<RunSummary, HookError>;
    /// A turn-end run against the turn's base (every uncommitted change without one).
    fn turn_end(&self, turn: TurnView<'_>) -> Result<RunSummary, HookError>;
    /// The tests of a repository file that existed at the turn's base (HEAD without one) and that the file's text
    /// changes or removes, `text` being the text after a proposed edit or the file as it is now; `None` when no rule
    /// running `test-edits` in effect in its unit judges the file (09.50, 09.51).
    fn test_edits(
        &self,
        path: &str,
        text: TestText<'_>,
        base: Option<&TurnStart>,
    ) -> Result<Option<TestEdits>, HookError>;
    /// The packages a proposed edit adds to a dependency manifest (04.111): the names the file declares after
    /// `change` that it does not now; `path` is repository-relative. None when the text after cannot be told.
    fn manifest_adds(&self, path: &str, change: &EditChange) -> Result<Vec<String>, HookError>;
    /// The files a shell or server edit call changed, once its `post-tool` collected them (waiting for it within
    /// the budget); `None` when they will not be collected (skipped, or no snapshot).
    fn collected(&self, id: &ToolUseId) -> Option<Vec<String>>;
    /// The type errors edits of `files` added against the turn's base, asked of the running type services
    /// (09.66, 09.67).
    fn type_errors(&self, files: &[String], base: Option<&TurnStart>) -> TypeAnswer;
    /// Whether Claude Code reads this session's input as a stream (09.68).
    fn streaming_input(&self) -> bool;
    /// Where a file outside the repository is: in the session's temporary directories, or elsewhere (09.60).
    fn outside_area(&self, path: &Path) -> OutsideArea;
    /// What a call gives at its capability triggers, the session's memory of them changed.
    fn trigger(&self, call: &HookCall<'_>) -> TriggerOutcome;
    /// The capability loads a Bash line makes (05.60).
    fn loads(&self, line: &Line) -> Vec<LogEntry>;
    /// Those of `files` a check judges (03.52): what an edit of the others changes is never collected (09.57).
    fn judged(&self, files: Vec<String>) -> Result<Vec<String>, HookError>;
    /// The catalogues an edit of `files` gives (05.101–05.104), those in `given` left out.
    fn catalogues(&self, files: &[String], base: Option<&TurnStart>, given: &BTreeSet<String>) -> CatalogueAnswer;
    /// The project's norms files as written (`.claude/rules/forge-*.md`): file name and content.
    fn norms_files(&self) -> Written;
    /// What a path is to Forge's internals (09.42–09.45).
    fn internal(&self, path: &Path) -> Internal;
    /// Whether the command a simple command runs (its last command position) only reads, by its command model.
    fn only_reads(&self, command: &forge_guard::SimpleCommand) -> bool;
    /// The person's home directory (`~`, `$HOME`).
    fn home_dir(&self) -> Option<&Path>;
    /// The PATH directories of the exposed tools' launchers, written when missing (06.101, 09.26).
    fn launch_dirs(&self, tools: &[Exposed]) -> Vec<std::path::PathBuf>;
    /// The root personal layers that exist (06.66, 06.69), in tool id order.
    fn personal_layers(&self) -> Vec<&PersonalLayer>;
    /// The notes waiting in the notes file, oldest first, left there (09.113).
    fn waiting_notes(&self) -> Vec<forge_core::output::Note>;
    /// The root unit's environments activated in the agent's shell, and the ecosystems it uses without one found
    /// (09.114).
    fn activations(&self) -> Activations;
}

/// What the agent's shell activates (09.114).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Activations {
    /// Each environment activated.
    pub active: Vec<crate::activate::Activated>,
    /// The ecosystems the root unit uses, with an activatable environment, and none found: id and label.
    pub missing: Vec<(String, String)>,
    /// The line that activates them again before each command (09.115); none without an activatable ecosystem.
    pub each_command: Option<String>,
}

impl Activations {
    /// The export lines and the context lines; `given`: a `CLAUDE_ENV_FILE` runs the line of 09.115 before each
    /// command.
    pub(crate) fn lines(&self, given: bool) -> (Vec<String>, Vec<String>) {
        let exports = match (&self.each_command, given) {
            (Some(line), true) => vec![line.clone()],
            _ => self.active.iter().flat_map(crate::activate::Activated::exports).collect(),
        };
        let mut told = Vec::new();
        for a in &self.active {
            told.push(format!(
                "The project's environment `{}` is activated in the shell (PATH and {}).",
                a.place, a.var
            ));
        }
        let later =
            if given { " Once one holds the project, the shell activates it before the next command." } else { "" };
        for (_, label) in &self.missing {
            told.push(format!(
                "No environment with this project's {label} packages installed was found: ask the user before \
                 creating one or installing into one.{later}"
            ));
        }
        (exports, told)
    }
}

/// What a run reads of the turn: its base, its advice ledger, its approved test edits.
#[derive(Debug, Clone)]
pub(crate) struct TurnView<'a> {
    /// The base, when a turn has one.
    pub base: Option<&'a TurnStart>,
    /// The advice shown.
    pub advice: AdviceLedger,
    /// The test edits approved (09.51).
    pub approved: ApprovedTests,
}

impl<'a> TurnView<'a> {
    /// What a run reads of `turn`.
    pub(crate) fn of(turn: &'a Turn) -> TurnView<'a> {
        TurnView { base: turn.base(), advice: turn.advice(), approved: turn.approved() }
    }
}

/// A file the session wrote outside the repository, as an after-edit run judges it (09.60).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Outside<'a> {
    /// Its absolute path.
    pub path: &'a Path,
    /// Where it is.
    pub area: OutsideArea,
    /// Its previous copy in the mirror; `None`: not mirrored this turn.
    pub previous: Option<&'a Mirrored>,
}

/// Where a file outside the repository is (chapter 08 "Area").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutsideArea {
    /// In the session's temporary directories: a scratch file.
    Scratch,
    /// Anywhere else.
    Elsewhere,
}

/// The text a test-edit question compares with the turn's base.
#[derive(Debug, Clone, Copy)]
pub(crate) enum TestText<'a> {
    /// The text after this proposed edit of the file as it is now (PreToolUse).
    Proposed(&'a EditChange),
    /// The file as it is now (after the call ran).
    OnDisk,
}

/// The test edits of one file, and the rule that judges them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TestEdits {
    /// The rule running `test-edits` there.
    pub rule: RuleId,
    /// Its review question.
    pub review: Option<String>,
    /// The tests (not support code) changed or removed.
    pub tests: Vec<TestEdit>,
}

/// What the type services said about edited files (09.66, 09.67).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct TypeAnswer {
    /// The new errors, one line each.
    pub lines: Vec<String>,
    /// Notes for the person (a service that failed; a service not running or loading is silent).
    pub notes: Vec<Note>,
}

/// Whether a Bash snapshot starts from the repository's index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fresh {
    /// Before the call.
    Before,
    /// After it: the call's own index.
    After,
}

/// What a path is to Forge's internals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Internal {
    /// Not Forge's.
    No,
    /// Inside the cache or state root.
    Root,
    /// A record file (`forge.lock`, the user lock): readable, never changed.
    Record,
    /// A directory Forge puts on the agent's PATH: readable, never changed.
    PathDir,
}

/// The settings a session reads from the environment, once (spec 11 "Environment", chapter 09's rows).
#[derive(Debug, Clone)]
pub struct Settings {
    /// `FORGE_ASK_REVIEW`.
    pub ask_review: Forced,
    /// `FORGE_EDIT_TYPECHECK` (09.68).
    pub edit_typecheck: Forced,
    /// `CLAUDE_CODE_ENTRYPOINT`.
    pub attendance: Attendance,
    /// `TERM_PROGRAM`.
    pub terminal: Terminal,
    /// Whether Claude Code may run the asynchronous type check in the foreground (`CLAUDE_CODE_ENTRYPOINT`, 09.68).
    pub rewake: Rewake,
    /// `CLAUDE_ENV_FILE`.
    pub env_file: EnvFile,
    /// The version launcher's note when it ran another Forge than the record pins, its text exactly (09.30).
    pub launcher_note: Option<String>,
}

/// The terminal's notification sequence (09.101).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Terminal {
    /// OSC 9.
    Osc9,
    /// OSC 777.
    Osc777,
}

/// How Claude Code runs an asynchronous (`asyncRewake`) hook (09.68).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rewake {
    /// In the background.
    Background,
    /// `claude -p` (`sdk-cli`): in the foreground, every edit waiting for it, unless the input is streamed.
    ForegroundUnlessStreaming,
}

/// Whether SessionStart was given an environment file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvFile {
    /// Given.
    Given,
    /// Not given: the variables go into the context (09.28).
    Absent,
}

/// The repository facts SessionStart gives (09.23–09.24).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RepoSummary {
    /// The branch line's name: the branch, `(detached at <7 hex>)` or `(no commits yet)`.
    pub branch: String,
    /// The changed paths.
    pub changed: Vec<String>,
    /// The last commits: short hash and subject.
    pub commits: Vec<String>,
}

/// What the type service is told (09.29, 09.39, 09.102).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TypesEffect {
    /// Launch the one starter detached: it starts the service when none answers, registers the session and loads
    /// every type unit of the plan (09.29).
    Start,
    /// Tell the running services these files changed.
    Changed(Vec<String>),
    /// Unregister the session.
    Unregister,
}

/// What the catalogues give after an edit (05.101–05.104).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CatalogueAnswer {
    /// Each catalogue's id and text, in catalogue-id order.
    pub(crate) texts: Vec<(String, String)>,
    /// What could not be read.
    pub(crate) notes: Vec<Note>,
}

/// What the runtime performs after a decision: writes no answer of the same event depends on.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Effect {
    /// Remove the copies of turns that are over, those a run still reads aside (09.36).
    SweepBases,
    /// Append to the capability log.
    CapabilityLog(Vec<LogEntry>),
    /// Record a note.
    Note(Note),
    /// This happens to a reviewer.
    Reviewer(String, ReviewerEvent),
    /// Log a verdict line (09.97).
    LogVerdict(String),
    /// Hold a call's findings for its batch.
    Hold(ToolUseId, Held),
    /// Record a call's snapshot.
    Bash(ToolUseId, BashSnap),
    /// Forget a call's snapshot.
    DropBash(ToolUseId),
    /// Keep the files a call changed for its `post-tool-types`.
    BashChanged(ToolUseId, Vec<String>),
    /// Approve the edits of these tests of a repository file for the rest of the turn (09.51).
    Approve {
        /// The file.
        path: String,
        /// The tests' keys.
        tests: Vec<String>,
    },
    /// Mirror a file outside the repository before the session first writes it this turn (09.60).
    Mirror(std::path::PathBuf),
    /// Empty the outside mirror (09.37).
    ClearMirror,
    /// Append lines to `CLAUDE_ENV_FILE`.
    Export(Vec<String>),
    /// Tell the type service.
    Types(TypesEffect),
    /// Sweep old snapshots and other sessions' stores (09.31).
    Sweep,
    /// Remove the session's Bash snapshots (09.102).
    ClearBash,
}

/// The inputs of one decision.
#[derive(Clone, Copy)]
pub(crate) struct Ctx<'a> {
    /// The call.
    pub env: &'a Envelope,
    /// Where it runs.
    pub scope: &'a Scope,
    /// The session's state.
    pub state: &'a SessionState,
    /// The ports.
    pub ports: &'a dyn Ports,
    /// The settings and budgets.
    pub fixed: &'a Fixed<'a>,
    /// Whether the caller is one of the session's reviewers (09.9), resolved once from the actor and the state.
    pub reviewer: bool,
}

impl<'a> Ctx<'a> {
    /// The server a call's tool is of, when the packs know it, whoever set it up (09.41); none when the plan cannot
    /// be read.
    pub(crate) fn server(&self, call: &Call) -> Option<&'a KnownServer> {
        let ports: &'a dyn Ports = self.ports;
        match &call.tool {
            Tool::Server { server, .. } => ports.session_plan().ok()?.server(server),
            _ => None,
        }
    }

    /// How a server's tool counts; `Other` for every other call, and for a server the packs do not know.
    pub(crate) fn server_tool(&self, call: &Call) -> ServerTool<'a> {
        match (&call.tool, self.server(call)) {
            (Tool::Server { tool, .. }, Some(server)) => server.kind(tool),
            _ => ServerTool::Other,
        }
    }

    /// The paths a server's tool call names: its input fields under the server's `paths` keys, the empty ones left
    /// out (04.97); none for every other call.
    pub(crate) fn server_paths<'c>(&self, call: &'c Call) -> Vec<&'c str> {
        let (Tool::Server { fields, .. }, Some(server)) = (&call.tool, self.server(call)) else {
            return Vec::new();
        };
        let given = server.paths.iter().filter_map(|key| fields.iter().find(|(field, _)| field == key));
        given.map(|(_, path)| path.as_str()).filter(|path| !path.is_empty()).collect()
    }

    /// Whether the call changes the tree in ways only a snapshot sees (09.52, 09.55): Bash, or a server's edit tool.
    pub(crate) fn snapshotted(&self, call: &Call) -> bool {
        matches!(call.tool, Tool::Shell { .. }) || self.server_tool(call) == ServerTool::Edit
    }
}

/// What does not change during a process: settings, budgets, the moment.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Fixed<'a> {
    /// The settings.
    pub settings: &'a Settings,
    /// The budgets.
    pub budgets: &'a Budgets,
    /// Now, in seconds since the epoch.
    pub now: u64,
}

/// A response and its effects.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Decision {
    /// The response.
    pub response: Response,
    /// The effects.
    pub effects: Vec<Effect>,
}

impl Decision {
    pub(crate) fn of(response: Response) -> Decision {
        Decision { response, effects: Vec::new() }
    }

    pub(crate) fn none() -> Decision {
        Decision::of(Response::NoOpinion)
    }

    pub(crate) fn with(mut self, effects: impl IntoIterator<Item = Effect>) -> Decision {
        self.effects.extend(effects);
        self
    }
}

/// A failure becomes a `forge-failure` note and no opinion (09.108); a refused `forge.yaml` or personal file, its
/// `config` note (07.3, 09.22).
pub(crate) fn failed(e: &HookError, what: &str) -> Effect {
    use forge_core::output::NoteKind;
    Effect::Note(match e {
        HookError::Project(forge_project::ProjectError::Refused(_)) => Note::new(NoteKind::Config, e.to_string()),
        _ => Note::new(NoteKind::ForgeFailure, format!("{what}: {e}")),
    })
}

/// A transition's answer; the store it could not be made in is a `forge-failure` note, and `None` (09.108).
pub(crate) fn answered<T>(transition: Result<T, HookError>, effects: &mut Vec<Effect>) -> Option<T> {
    transition.map_err(|e| effects.push(failed(&e, STORE))).ok()
}

/// What a note says could not be read or changed when the session store fails.
pub(crate) const STORE: &str = "The session store";

/// Capability effects as session effects.
pub(crate) fn capability_effects(outcome: TriggerOutcome) -> (Option<String>, Vec<Effect>) {
    let effects = outcome
        .effects
        .into_iter()
        .map(|e| match e {
            forge_capabilities::CapabilityEffect::Log(l) => Effect::CapabilityLog(l),
            forge_capabilities::CapabilityEffect::Note(n) => Effect::Note(n),
        })
        .collect();
    (outcome.context, effects)
}

/// Decides one hook call.
pub(crate) fn decide(ctx: &Ctx<'_>) -> Decision {
    match &ctx.env.event {
        HookEvent::Incomplete => Decision::none(),
        // A reviewer's own calls are answered only by its lifecycle (09.9).
        HookEvent::PostTool(..) | HookEvent::PostToolTypes(_) | HookEvent::Trigger(_) if ctx.reviewer => {
            Decision::none()
        }
        HookEvent::SessionStart(source) => events::session_start(ctx, *source),
        HookEvent::Prompt(p) => events::prompt(ctx, p),
        HookEvent::PreTool(call) => pre::pre_tool(ctx, call),
        HookEvent::PostTool(call, ended) => post::post_tool(ctx, call, *ended),
        HookEvent::PostToolTypes(calls) => post::post_tool_types(ctx, calls),
        HookEvent::BatchEnd(ids) => events::batch_end(ctx, ids),
        HookEvent::Stop(continuing) => stop::stop(ctx, *continuing),
        HookEvent::Permission(call) => agents::permission(ctx, call),
        HookEvent::SubagentStart => agents::subagent_start(ctx),
        HookEvent::SubagentStop(answer) => agents::subagent_stop(ctx, answer),
        HookEvent::Trigger(call) => events::trigger(ctx, call.as_ref()),
        HookEvent::Notification(message) => events::notification(ctx, message),
        HookEvent::SessionEnd => Decision::none().with([Effect::Types(TypesEffect::Unregister), Effect::ClearBash]),
    }
}
