//! The runtime: the ports decision code asks, and the effects it returns, performed against the session store,
//! the state root and the services.

mod catalogues;
pub(crate) mod checks;
mod edits;
mod effects;
mod types;

pub(crate) use effects::perform;

use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use forge_apply::desired::norms::Written;
use forge_apply::place::{SHARED_RECORD, USER_RECORD};
use forge_capabilities::{
    Capabilities, DeliveryBudget, DigestLimits, HookCall, LogEntry, ModelSelector, OffReason, Places, SelectorConfig,
    SelectorHere, SelectorState, SelectorStore, TriggerOutcome, TriggerScope, Triggers, at_trigger,
};
use forge_check::{Before, OTHER_WORKTREES, TestBlocks, TreeState, TurnFiles, TurnStart};
use forge_core::fs::HeldDir;
use forge_core::is_forge;
use forge_core::output::{Note, NoteKind};
use forge_core::world::World;
use forge_core::world::env::Switch;
use forge_core::world::git::{GitError, PrivateTrees, WrittenTree};
use forge_core::world::home::placed;
use forge_core::world::proc::{ExitStatus, Invocation};
use forge_guard::line::Start;
use forge_guard::{CommandModels, Context, Guard, Judged, Line, Permissions, Surroundings, ToolCall, TurnChanges};
use forge_project::model::Places as _;
use forge_project::packs::ids::{FactName, RoleName};
use forge_project::{Exposed, ProjectError, Session, Snapshot, Stages};

use self::checks::Asked;
use crate::hook::budgets::Budgets;
use crate::hook::decide::{
    Activations, CatalogueAnswer, Fresh, Internal, Outside, OutsideArea, Ports, RepoSummary, TestEdits, TestText,
    TurnView, TypeAnswer,
};
use crate::hook::error::HookError;
use crate::hook::event::{EditChange, Envelope, ToolUseId};
use crate::hook::scope::{Level, Project, Scope};
use crate::hook::store::{BashSnap, SessionState};
use crate::hook::turn::RunSummary;

/// How often `post-tool-types` looks whether `post-tool` collected a call's files.
const COLLECT_POLL: Duration = Duration::from_millis(50);
/// How many ancestors of the hook are looked at for Claude Code's streamed input (09.68).
const ANCESTORS: usize = 12;
/// The process lister that reads an ancestor's parent and command line.
const PS: &str = "ps";
/// How long one `ps` may take.
const PS_TIMEOUT: Duration = Duration::from_secs(2);

/// Values made once per hook process, kept as text when they failed, so every asker gets the same failure.
#[derive(Default)]
pub(crate) struct Kept {
    snapshot: OnceCell<Result<Session, Failed>>,
    guard: OnceCell<Result<Guard, Failed>>,
    models: OnceCell<Result<CommandModels, Failed>>,
}

/// A failure kept for every asker: the Project's, typed (09.22), or another, as text.
#[derive(Debug, Clone)]
enum Failed {
    Project(ProjectError),
    Other(String),
}

impl From<Failed> for HookError {
    fn from(f: Failed) -> HookError {
        match f {
            Failed::Project(e) => HookError::Project(e),
            Failed::Other(text) => HookError::Plan(text),
        }
    }
}

fn kept<T>(cell: &OnceCell<Result<T, Failed>>, make: impl FnOnce() -> Result<T, HookError>) -> Result<&T, HookError> {
    let made = cell.get_or_init(|| {
        make().map_err(|e| match e {
            HookError::Project(p) => Failed::Project(p),
            e => Failed::Other(e.to_string()),
        })
    });
    made.as_ref().map_err(|f| f.clone().into())
}

/// The ports over the World, one hook process.
pub(crate) struct Live<'a> {
    pub(crate) ctx: crate::Context<'a>,
    pub(crate) world: &'a World,
    pub(crate) scope: &'a Scope,
    /// The stages of this level's Project.
    pub(crate) stages: Stages<'a, 'a>,
    pub(crate) env: &'a Envelope,
    pub(crate) state: &'a SessionState,
    pub(crate) budgets: &'a Budgets,
    pub(crate) home_dir: Option<PathBuf>,
    pub(crate) now: Duration,
    kept: &'a Kept,
    triggers: OnceCell<Option<Triggers>>,
    capabilities: OnceCell<Result<Capabilities<'a>, Failed>>,
}

impl<'a> Live<'a> {
    pub(crate) fn new(
        ctx: crate::Context<'a>,
        scope: &'a Scope,
        stages: Stages<'a, 'a>,
        kept: &'a Kept,
        (env, state, budgets): (&'a Envelope, &'a SessionState, &'a Budgets),
    ) -> Live<'a> {
        let world = ctx.world;
        Live {
            ctx,
            world,
            scope,
            stages,
            env,
            state,
            budgets,
            home_dir: world.env.home_dir(),
            now: world.clock.since_epoch(),
            kept,
            triggers: OnceCell::new(),
            capabilities: OnceCell::new(),
        }
    }

    /// The snapshot of this level's Project: the saved one while its inputs are unchanged, else built from the
    /// stages and saved (09.20).
    pub(crate) fn snapshot(&self) -> Result<&'a Snapshot, HookError> {
        kept(&self.kept.snapshot, || {
            let home = &self.world.home;
            let records = match (self.scope.level, &self.scope.project) {
                (Level::Project, Some(p)) => vec![p.root.join(SHARED_RECORD), home.machine_record(&p.repo)],
                (Level::Project, None) => return Err(HookError::NoPlan),
                (Level::User, _) => {
                    vec![self.world.env.claude_config_dir().ok_or(HookError::NoPlan)?.join(USER_RECORD)]
                }
            };
            Ok(self.stages.snapshot(&records)?)
        })
        .map(|s| &s.snapshot)
    }

    /// The notes of the snapshot this process read, if it read one: the `config` notes (07.13), and that it could not
    /// be saved (12.44).
    pub(crate) fn snapshot_notes(&self) -> Vec<Note> {
        let Some(Ok(session)) = self.kept.snapshot.get() else {
            return Vec::new();
        };
        let config = session.snapshot.notes.iter().map(|t| Note::new(NoteKind::Config, t.clone()));
        let unsaved = |e| Note::new(NoteKind::ForgeFailure, format!("The session plan could not be saved: {e}"));
        config.chain(session.unsaved.as_ref().map(unsaved)).collect()
    }

    /// The capabilities in effect, as the snapshot names them, once per process.
    fn capabilities(&self) -> Result<&Capabilities<'a>, HookError> {
        kept(&self.capabilities, || {
            let catalog = self.stages.catalog()?;
            let ids = &self.snapshot()?.capabilities;
            Ok(Capabilities::of(ids.iter().filter_map(|id| catalog.capability(id)).collect()))
        })
    }

    /// The command models.
    pub(crate) fn models(&self) -> Result<&'a CommandModels, HookError> {
        kept(&self.kept.models, || Ok(CommandModels::from_catalog(self.stages.catalog()?)?))
    }

    /// The guard over this level's active policies placed where the call is made (09.41).
    pub(crate) fn guard(&self) -> Result<&'a Guard, HookError> {
        kept(&self.kept.guard, || {
            let catalog = self.stages.catalog()?;
            // the root is physical: so is the directory the call is made from (a symbolic link resolved)
            let cwd = self.scope.cwd.canonicalize().unwrap_or_else(|_| self.scope.cwd.clone());
            let here = forge_core::relpath::relative_to(self.scope.root(), &cwd).unwrap_or_default();
            let policies = self.snapshot()?.policies_at(&here).filter_map(|id| catalog.policy(id));
            Ok(Guard::new(self.models()?.clone(), policies, Permissions::Hooked)?)
        })
    }

    pub(super) fn project(&self) -> Result<&'a Project, HookError> {
        self.scope.project.as_ref().ok_or(HookError::NoPlan)
    }

    fn bash_trees(&self) -> Result<PrivateTrees<'a>, HookError> {
        Ok(PrivateTrees::new(&self.project()?.git, self.scope.store.bash_dir()))
    }

    fn triggers(&self) -> Option<&Triggers> {
        self.triggers.get_or_init(|| Triggers::embedded().ok()).as_ref()
    }

    /// What a repository file was at the turn's base (HEAD without a turn).
    pub(super) fn before(&self, path: &str, base: Option<&TurnStart>) -> Result<Before, HookError> {
        let git = &self.project()?.git;
        let paths = [path.to_owned()];
        let mut before = TurnStart::or_head(base, git)?.before(git, &paths)?;
        Ok(before.remove(path).unwrap_or(Before::Absent))
    }

    /// The full capability path: the capabilities in effect, the selector.
    fn capabilities_at(&self, triggers: &Triggers, call: &HookCall<'_>) -> Result<TriggerOutcome, HookError> {
        let world = self.world;
        let capabilities = self.capabilities()?;
        let root = self.scope.root();
        let config = SelectorConfig::load(world.home.selector_configuration().as_deref()).ok();
        let state = config.as_ref().map(|c| SelectorStore::new(&world.home).state(&c.disclosure()));
        let model;
        let selector = match (&config, state) {
            (Some(c), Some(Ok(SelectorState::On(key)))) => {
                model = ModelSelector::new(c, key, &world.http);
                SelectorHere::On(&model)
            }
            (_, Some(Ok(SelectorState::Off(why)))) => SelectorHere::Off(why),
            _ => SelectorHere::Off(OffReason::NoConsent),
        };
        let models = self.models()?;
        let transcript = || {
            let text = std::fs::read_to_string(self.env.transcript.as_ref()?).ok()?;
            Some(crate::host::transcript::last_turn(&text))
        };
        let scope = TriggerScope {
            triggers,
            capabilities,
            selector,
            places: Places { root, home: self.home_dir.as_deref(), models },
            limits: DigestLimits::STANDARD,
            budget: DeliveryBudget { chars: self.budgets.capability_chars },
            session: &self.env.session,
            now: self.now,
        };
        at_trigger(&scope, call, &self.scope.store, &transcript)
    }
}

/// The lookups the guard makes, over the snapshot and the session's state.
struct Around<'a> {
    state: &'a SessionState,
    snapshot: &'a Snapshot,
}

impl Surroundings for Around<'_> {
    fn fact(&self, name: &FactName) -> Option<String> {
        self.snapshot.fact(name.as_str()).map(str::to_owned)
    }

    fn turn_changes(&self) -> TurnChanges {
        self.state.turn.changes()
    }

    fn has_role(&self, path: &str, role: &RoleName) -> bool {
        self.snapshot.paths.has_role(path, role)
    }

    fn role_is_empty(&self, role: &RoleName) -> bool {
        self.snapshot.role_is_empty(role)
    }
}

impl Ports for Live<'_> {
    fn session_plan(&self) -> Result<&Snapshot, HookError> {
        self.snapshot()
    }

    fn waiting_notes(&self) -> Vec<forge_core::output::Note> {
        self.scope.notes.read()
    }

    fn personal_layers(&self) -> Vec<crate::hook::decide::PersonalLayer> {
        use crate::hook::decide::PersonalLayer;
        let (Some(p), Ok(catalog)) = (&self.scope.project, self.stages.catalog()) else {
            return Vec::new();
        };
        let root = p.root.as_path();
        catalog
            .tools()
            .filter_map(|spec| {
                let personal = spec.config.as_ref()?.personal.clone();
                let rel = forge_tools::config::personal_layer_path(spec, root, "")?;
                let path = root.join(&rel);
                if !path.is_file() {
                    return None;
                }
                match (personal.env, personal.arg) {
                    (Some(var), _) => Some(PersonalLayer::Variable(var, path)),
                    (None, Some(arg)) => Some(PersonalLayer::Option(spec.id.to_string(), arg, rel)),
                    (None, None) => None,
                }
            })
            .collect()
    }

    fn norms_files(&self) -> Written {
        self.scope.project.as_ref().map(|p| Written::read(&p.root)).unwrap_or_default()
    }

    fn only_reads(&self, command: &forge_guard::SimpleCommand) -> bool {
        let Some(&at) = command.positions.last() else {
            return false;
        };
        let Ok(models) = self.models() else {
            return false;
        };
        let args: Vec<&str> = command.words.iter().skip(at + 1).map(|w| w.text.as_str()).collect();
        models.get(command.name_at(at)).and_then(|m| m.does_with(&args)) == Some(forge_guard::Does::Read)
    }

    fn line(&self, command: &str) -> Result<Line, HookError> {
        let start = Start { cwd: self.scope.cwd.clone(), home: self.home_dir.clone() };
        Ok(Line::parse(command, self.models()?, &start))
    }

    fn judge(&self, call: &ToolCall<'_>) -> Result<Judged<'_>, HookError> {
        let guard = self.guard()?;
        let around = Around { state: self.state, snapshot: self.snapshot()? };
        let scope = self.scope;
        let ctx = Context { root: scope.root(), cwd: &scope.cwd, home: self.home_dir.as_deref(), world: &around };
        Ok(guard.judge(call, &ctx))
    }

    fn summary(&self) -> Result<RepoSummary, HookError> {
        let git = &self.project()?.git;
        let status = git.status()?;
        // An unborn branch has a name but no commit: it is `(no commits yet)` whatever the branch (09.24).
        let branch = match (&status.head, status.branch) {
            (None, _) => "(no commits yet)".to_owned(),
            (Some(_), Some(b)) => b,
            (Some(h), None) => format!("(detached at {})", h.chars().take(7).collect::<String>()),
        };
        let commits = match &status.head {
            None => Vec::new(),
            Some(_) => {
                let log = git.run(&["log", &format!("-{}", self.budgets.start_commits), "--format=%h %s"])?;
                String::from_utf8_lossy(&log)
                    .lines()
                    .filter(|l| !l.is_empty())
                    .map(|l| l.chars().take(self.budgets.commit_chars).collect())
                    .collect()
            }
        };
        Ok(RepoSummary { branch, changed: status.paths.into_keys().collect(), commits })
    }

    fn status(&self) -> Result<TreeState, HookError> {
        Ok(TreeState::read(&self.project()?.git)?)
    }

    fn snapshot(&self) -> Result<(TurnStart, HeldDir), HookError> {
        Ok(TurnStart::take(&self.project()?.git, &self.scope.store.bases_dir(), self.budgets.copy_bytes)?)
    }

    fn turn_files(&self, base: Option<&TurnStart>) -> Result<TurnFiles, HookError> {
        let git = &self.project()?.git;
        Ok(TurnStart::or_head(base, git)?.files(git, &self.snapshot()?.paths)?)
    }

    fn bash_tree(&self, id: &ToolUseId, fresh: Fresh) -> Result<WrittenTree, HookError> {
        let limit = self.budgets.bash_snapshot;
        self.bash_trees()?.write(id.as_str(), fresh == Fresh::Before, OTHER_WORKTREES, limit).map_err(|e| match e {
            GitError::Failed { status: ExitStatus::TimedOut, .. } => HookError::SnapshotBudget(limit),
            e => e.into(),
        })
    }

    fn changed(&self, before: &str, after: &str) -> Result<Vec<String>, HookError> {
        Ok(self.bash_trees()?.changed(before, after)?)
    }

    fn after_edit(&self, files: &[String], turn: TurnView<'_>) -> Result<RunSummary, HookError> {
        self.run(Asked::AfterEdit(files), turn)
    }

    fn outside_edit(&self, file: &Outside<'_>, turn: TurnView<'_>) -> Result<RunSummary, HookError> {
        self.run(Asked::Outside(file), turn)
    }

    fn turn_end(&self, turn: TurnView<'_>) -> Result<RunSummary, HookError> {
        types::before_stop(self);
        self.run(Asked::TurnEnd, turn)
    }

    fn manifest_adds(&self, path: &str, change: &EditChange) -> Result<Vec<String>, HookError> {
        let before = std::fs::read_to_string(self.scope.root().join(path)).ok();
        let Some(after) = change.apply(before.as_deref()) else {
            return Ok(Vec::new());
        };
        let project = self.stages.project();
        let within = forge_core::relpath::within(self.snapshot()?.unit_of(path), path).unwrap_or(path);
        let had = match before {
            Some(b) => project.declared_in(within, &b)?,
            None => Default::default(),
        };
        let after = project.declared_in(within, &after)?;
        Ok(after.into_iter().filter(|d| !had.contains(d)).map(|(_, name)| name).collect())
    }

    fn test_edits(
        &self,
        path: &str,
        text: TestText<'_>,
        base: Option<&TurnStart>,
    ) -> Result<Option<TestEdits>, HookError> {
        let Some(rule) = self.snapshot()?.test_edit_rule(path) else {
            return Ok(None);
        };
        let blocks = TestBlocks::of_catalog(self.stages.catalog()?).map_err(HookError::Plan)?;
        if !blocks.knows(path) {
            return Ok(None);
        }
        // a test edit is one of a test that is known to have existed (09.50)
        let Before::Content(before) = self.before(path, base)? else {
            return Ok(None);
        };
        let before = String::from_utf8_lossy(before.bytes());
        let file = self.project()?.root.join(path);
        let now = forge_core::fs::read_lossy(&file);
        let after = match text {
            TestText::OnDisk => now,
            TestText::Proposed(change) => match change.apply(now.as_deref()) {
                Some(t) => Some(t),
                None => return Ok(None),
            },
        };
        let tests = blocks.edits(path, &before, after.as_deref()).into_iter().filter(|e| !e.support).collect();
        Ok(Some(TestEdits { rule: rule.id.clone(), review: rule.review.clone(), tests }))
    }

    fn bash(&self, id: &ToolUseId) -> Option<BashSnap> {
        self.scope.store.bash(id)
    }

    fn collected(&self, id: &ToolUseId) -> Option<Vec<String>> {
        let store = &self.scope.store;
        let until = std::time::Instant::now() + self.budgets.post_tool_wait;
        loop {
            match store.bash(id) {
                Some(BashSnap::Changed { files }) => return Some(files),
                Some(BashSnap::Skipped) | None => return None,
                Some(BashSnap::Before { .. }) if std::time::Instant::now() >= until => return None,
                Some(BashSnap::Before { .. }) => std::thread::sleep(COLLECT_POLL),
            }
        }
    }

    fn type_errors(&self, files: &[String], base: Option<&TurnStart>) -> TypeAnswer {
        types::errors(self, files, base).unwrap_or_else(|e| TypeAnswer {
            lines: Vec::new(),
            notes: vec![Note::new(NoteKind::ForgeFailure, format!("The type check after an edit could not run: {e}"))],
        })
    }

    fn streaming_input(&self) -> bool {
        let proc = &self.world.proc;
        let mut pid = std::os::unix::process::parent_id();
        for _ in 0..ANCESTORS {
            if pid <= 1 {
                return false;
            }
            let inv = Invocation::new(PS).args(["-o", "ppid=,args=", "-p", &pid.to_string()]).timeout(PS_TIMEOUT);
            let Ok(out) = proc.run(&inv) else {
                return false;
            };
            let text = out.stdout_text();
            let line = text.trim();
            let (ppid, args) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            if crate::host::wire::streams_input(args) {
                return true;
            }
            pid = ppid.trim().parse().unwrap_or(0);
        }
        false
    }

    fn outside_area(&self, path: &Path) -> OutsideArea {
        let env = &self.world.env;
        let under =
            |dir: &PathBuf| path.starts_with(dir) || dir.canonicalize().is_ok_and(|d| placed(path).starts_with(&d));
        if env.temp_dirs().iter().any(under) { OutsideArea::Scratch } else { OutsideArea::Elsewhere }
    }

    fn trigger(&self, call: &HookCall<'_>) -> TriggerOutcome {
        if self.world.env.capabilities() == Switch::Off {
            return TriggerOutcome::default();
        }
        let Some(triggers) = self.triggers() else {
            return TriggerOutcome::default();
        };
        let reads = |t: &forge_capabilities::triggers::Trigger| {
            t.event == call.event && (t.tools.is_empty() || call.tool.is_some_and(|x| t.tools.iter().any(|y| y == x)))
        };
        if !triggers.iter().any(reads) {
            return TriggerOutcome::default();
        }
        match self.capabilities_at(triggers, call) {
            Ok(o) => o,
            Err(e) => TriggerOutcome {
                context: None,
                effects: vec![forge_capabilities::CapabilityEffect::Note(Note::new(
                    NoteKind::ForgeFailure,
                    format!("The capabilities could not be read: {e}"),
                ))],
            },
        }
    }

    fn loads(&self, line: &Line) -> Vec<LogEntry> {
        let named = line.commands.iter().any(|c| c.positions.iter().any(|&at| is_forge(c.name_at(at))));
        if !named {
            return Vec::new();
        }
        self.capabilities()
            .map(|caps| forge_capabilities::loads(line, caps, &self.env.session, self.now))
            .unwrap_or_default()
    }

    fn catalogues(&self, files: &[String], base: Option<&TurnStart>, given: &BTreeSet<String>) -> CatalogueAnswer {
        self.catalogues_after(files, base, given).unwrap_or_else(|e| CatalogueAnswer {
            notes: vec![Note::new(NoteKind::Machine, format!("The catalogues could not be read after an edit: {e}"))],
            ..CatalogueAnswer::default()
        })
    }

    fn judged(&self, mut files: Vec<String>) -> Result<Vec<String>, HookError> {
        let paths = &self.snapshot()?.paths;
        files.retain(|f| paths.is_judged(f));
        Ok(files)
    }

    fn internal(&self, path: &Path) -> Internal {
        let world = self.world;
        let home = &world.home;
        if home.in_path_dirs(path) {
            return Internal::PathDir;
        }
        let mut records = Vec::new();
        if let Some(p) = &self.scope.project {
            records.push(p.root.join(forge_apply::place::SHARED_RECORD));
            records.push(home.machine_record(&p.repo));
        }
        if let Some(c) = world.env.claude_config_dir() {
            records.push(c.join(forge_apply::place::USER_RECORD));
        }
        if records.iter().any(|r| r == path) {
            Internal::Record
        } else if home.contains(path) {
            Internal::Root
        } else {
            Internal::No
        }
    }

    fn home_dir(&self) -> Option<&Path> {
        self.home_dir.as_deref()
    }

    fn activations(&self) -> Activations {
        // what is kept of the environments is kept under the snapshot's key: the snapshot is read first
        if self.scope.project.is_none() || self.snapshot().is_err() {
            return Activations::default();
        }
        let found = crate::activate::found(&self.ctx, &self.stages);
        let each_command = (!found.active.is_empty() || !found.missing.is_empty())
            .then(|| crate::activate::each_command(self.ctx.exe));
        Activations { active: found.active, missing: found.missing, each_command }
    }

    fn launch_dirs(&self, tools: &[Exposed]) -> Vec<PathBuf> {
        let home = &self.world.home;
        let forge = self.ctx.exe;
        tools
            .iter()
            .filter_map(|t| {
                crate::exec::write_launchers(&home.launch_dir(&t.tool), forge, t.tool.as_str(), &t.names).ok()
            })
            .collect()
    }
}
