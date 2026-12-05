//! The runtime: the ports decision code asks, and the effects it returns, performed against the session store,
//! the state root and the services.

pub(crate) mod checks;
pub(crate) mod planning;
mod types;

use std::cell::OnceCell;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use forge_capabilities::deliver::is_forge;
use forge_capabilities::{
    Capabilities, CapabilityLog, CapabilityMemory, DeliveryBudget, DigestLimits, HookCall,
    LogEntry, ModelSelector, OffReason, Places, SelectorConfig, SelectorHere, SelectorState,
    SelectorStore, TriggerOutcome, TriggerScope, Triggers, at_trigger,
};
use forge_check::TestBlocks;
use forge_core::ids::ToolId;
use forge_core::output::Note;
use forge_core::world::env::Switch;
use forge_core::world::proc::Invocation;
use forge_guard::line::Start;
use forge_guard::{
    BehaviourCounts, CallDecision, Context, Line, Moment, Surroundings, ToolCall, TurnChanges,
};
use forge_model::ScopePath;
use forge_packs::ids::{FactName, RoleName};
use forge_packs::model::support::RoleMarker;

use self::checks::{Asked, Here, Net, RunAsk, with_resolver};
use self::planning::Planning;
use crate::budgets::Budgets;
use crate::cache::SessionPlan;
use crate::cache::runs_test_edits;
use crate::decide::{
    Effect, Fresh, Internal, Outside, OutsideArea, Ports, ReviewChange, TestEdits, TestText,
    TurnView, TypeAnswer,
};
use crate::error::HookError;
use crate::event::{Envelope, ToolUseId};
use crate::scope::Project;
use crate::snapshot::{self, BashTrees, RepoSummary, Status};
use crate::store::{BashSnap, SessionState};
use crate::turn::{BaseState, RunSummary, TurnBase};

/// How often `post-tool-types` looks whether `post-tool` collected a call's files.
const COLLECT_POLL: Duration = Duration::from_millis(50);
/// How many ancestors of the hook are looked at for Claude Code's streamed input (09.68).
const ANCESTORS: usize = 12;
/// The process lister that reads an ancestor's parent and command line.
const PS: &str = "ps";
/// How long one `ps` may take.
const PS_TIMEOUT: Duration = Duration::from_secs(2);

/// The directory of `path`, physical, with its name: a file that does not exist yet still has a parent.
fn canonical_parent(path: &Path) -> PathBuf {
    match (path.parent(), path.file_name()) {
        (Some(dir), Some(name)) => dir
            .canonicalize()
            .map_or_else(|_| path.to_path_buf(), |d| d.join(name)),
        _ => path.to_path_buf(),
    }
}

/// The ports over the World, one hook process.
pub(crate) struct Live<'a> {
    pub(crate) planning: &'a Planning<'a>,
    pub(crate) env: &'a Envelope,
    pub(crate) state: &'a SessionState,
    pub(crate) budgets: &'a Budgets,
    pub(crate) home_dir: Option<PathBuf>,
    pub(crate) now: Duration,
    triggers: OnceCell<Option<Triggers>>,
}

impl<'a> Live<'a> {
    pub(crate) fn new(
        planning: &'a Planning<'a>,
        env: &'a Envelope,
        state: &'a SessionState,
        budgets: &'a Budgets,
    ) -> Live<'a> {
        let world = planning.world;
        Live {
            planning,
            env,
            state,
            budgets,
            home_dir: world.env.home_dir(),
            now: world.clock.since_epoch(),
            triggers: OnceCell::new(),
        }
    }

    fn project(&self) -> Result<&'a Project, HookError> {
        self.planning
            .scope
            .project
            .as_ref()
            .ok_or(HookError::NoPlan)
    }

    fn bash(&self) -> Result<BashTrees<'a>, HookError> {
        let world = self.planning.world;
        Ok(BashTrees {
            git: &self.project()?.git,
            proc: &world.proc,
            exe: world.git.executable()?.to_path_buf(),
            dir: self.planning.scope.store.bash_dir(),
        })
    }

    fn triggers(&self) -> Option<&Triggers> {
        self.triggers
            .get_or_init(|| Triggers::embedded().ok())
            .as_ref()
    }

    fn run(&self, asked: Asked<'_>, turn: TurnView<'_>) -> Result<RunSummary, HookError> {
        let store = &self.planning.scope.store;
        let written = match asked {
            Asked::AfterEdit(files) => self.setup_edits(Some(files), turn.base)?,
            Asked::TurnEnd => self.setup_edits(None, turn.base)?,
            Asked::Outside(_) => Vec::new(),
        };
        let mut summary = checks::run(
            self.planning,
            &RunAsk {
                asked,
                turn,
                bases: &store.bases_dir(),
                mirror: &store.mirror_dir(),
            },
        )?;
        for w in written.iter().rev() {
            let advice = w.advice();
            summary
                .by_file
                .entry(w.file.clone())
                .or_default()
                .insert(0, advice.clone());
            summary.text = if summary.text.is_empty() {
                advice
            } else {
                format!("{advice}\n{}", summary.text)
            };
        }
        Ok(summary)
    }

    /// The setup edits of 04.54, made before a run asserts: each file of a setup action a `keys` enforcement in
    /// effect names (`setup`) that the change created (absent at the turn's base, present now; with `only`, one of
    /// those files) gets that action's edit, written by forge-apply's one writer.
    fn setup_edits(
        &self,
        only: Option<&[String]>,
        base: Option<&TurnBase>,
    ) -> Result<Vec<forge_apply::setup::ActionWritten>, HookError> {
        let project = self.project()?;
        let plan = self.planning.plan()?;
        let facts = self.planning.facts()?;
        let catalog = self.planning.catalog()?;
        let mut wanted: Vec<(&forge_packs::model::items::Setup, &forge_packs::ids::ActionId, String)> =
            Vec::new();
        for rule in plan.rules() {
            for here in &rule.units {
                let dir = facts.units().get(here.unit).dir().to_owned();
                for e in &here.enforcements {
                    let forge_packs::model::items::Enforcement::Keys(keys) = e.enforcement else {
                        continue;
                    };
                    if matches!(e.effect, forge_model::Effect::NotInEffect(_)) {
                        continue;
                    }
                    let Some((setup, action)) = &keys.setup else {
                        continue;
                    };
                    let Some(setup) = catalog.setup(setup) else {
                        continue;
                    };
                    if !wanted
                        .iter()
                        .any(|(s, a, d)| s.id == setup.id && *a == action && *d == dir)
                    {
                        wanted.push((setup, action, dir.clone()));
                    }
                }
            }
        }
        if wanted.is_empty() {
            return Ok(Vec::new());
        }
        let world = self.planning.world;
        let claude = world
            .env
            .claude_config_dir()
            .unwrap_or_else(|| project.root.join(".claude"));
        let bases = forge_apply::Bases::project(
            project.root.clone(),
            claude,
            world.home.machine_record(&project.repo),
        );
        let mut out = Vec::new();
        for (setup, action, dir) in wanted {
            let Some(file) = forge_apply::setup::action_file(setup, action, &dir) else {
                continue;
            };
            if only.is_some_and(|files| !files.contains(&file))
                || !project.root.join(&file).is_file()
                || self.base_text(&file, base)?.is_some()
            {
                continue;
            }
            match forge_apply::setup::write_action(setup, action, &dir, &bases) {
                Ok(Some(w)) => out.push(w),
                Ok(None) => {}
                Err(e) => return Err(HookError::Plan(format!("{file}: {e}"))),
            }
        }
        Ok(out)
    }

    /// A repository file's text at the turn's base (HEAD without a turn); `None` when the base did not have it.
    fn base_text(&self, path: &str, base: Option<&TurnBase>) -> Result<Option<Vec<u8>>, HookError> {
        let git = &self.project()?.git;
        let head = match base {
            Some(b) => {
                if let Some(entry) = b.uncommitted.get(path) {
                    return Ok(match entry.state {
                        BaseState::Copied => {
                            std::fs::read(b.copy_of(&self.planning.scope.store.bases_dir(), path))
                                .ok()
                        }
                        BaseState::Deleted | BaseState::TooLarge => None,
                    });
                }
                b.head.clone()
            }
            None => git.head()?,
        };
        match head {
            Some(rev) => Ok(git.show(&rev, path)?),
            None => Ok(None),
        }
    }

    /// The full capability path: the plan's capabilities, their tools, the selector.
    fn capabilities_at(
        &self,
        triggers: &Triggers,
        call: &HookCall<'_>,
        memory: &CapabilityMemory,
    ) -> Result<TriggerOutcome, HookError> {
        let world = self.planning.world;
        let plan = self.planning.plan()?;
        let facts = self.planning.facts()?;
        let repo = match &self.planning.scope.project {
            Some(p) => p.repo.clone(),
            None => forge_core::world::home::RepoId::of_physical_path(&self.planning.scope.cwd),
        };
        let root = self.planning.scope.root();
        let config = SelectorConfig::load(world.home.selector_configuration().as_deref()).ok();
        let state = config
            .as_ref()
            .map(|c| SelectorStore::new(&world.home).state(&c.disclosure()));
        let model;
        let selector = match (&config, state) {
            (Some(c), Some(Ok(SelectorState::On(key)))) => {
                model = ModelSelector::new(c, key, &world.http);
                SelectorHere::On(&model)
            }
            (_, Some(Ok(SelectorState::Off(why)))) => SelectorHere::Off(why),
            _ => SelectorHere::Off(OffReason::NoConsent),
        };
        let models = self.planning.models()?;
        let transcript = || {
            self.env
                .transcript
                .as_ref()
                .and_then(|p| std::fs::read_to_string(p).ok())
        };
        with_resolver(self.planning, &repo, Net::HotPath, |resolver, specs| {
            let views = self.planning.engine.units.views(facts, root);
            let here = Here {
                resolver,
                specs,
                root_unit: views.unit(""),
                catalog: self.planning.catalog()?,
                plan,
            };
            let capabilities = Capabilities::gather(plan, &here);
            let scope = TriggerScope {
                triggers,
                capabilities: &capabilities,
                selector,
                places: Places {
                    root,
                    home: self.home_dir.as_deref(),
                    models,
                },
                limits: DigestLimits::STANDARD,
                budget: DeliveryBudget {
                    chars: self.budgets.capability_chars,
                },
                session: &self.env.session,
                now: self.now,
            };
            Ok(at_trigger(&scope, call, memory, &transcript))
        })
    }
}

/// The lookups the guard makes, over the session plan and, lazily, the project facts.
struct Around<'a> {
    planning: &'a Planning<'a>,
    state: &'a SessionState,
    session: &'a SessionPlan,
}

impl Surroundings for Around<'_> {
    fn fact(&self, name: &FactName) -> Option<String> {
        self.session.facts.get(name.as_str()).cloned()
    }

    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn is_executable(&self, path: &Path) -> bool {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }

    fn turn_changes(&self) -> TurnChanges {
        self.state
            .turn
            .base()
            .map_or(TurnChanges::Unknown, TurnBase::changes)
    }

    fn has_role(&self, path: &str, role: &RoleName) -> bool {
        self.planning
            .facts()
            .ok()
            .and_then(|f| {
                f.roles()
                    .get(role)
                    .map(|r| r.matches(f.files(), f.units(), path))
            })
            .unwrap_or(false)
    }

    fn role_is_empty(&self, role: &RoleName) -> bool {
        let Ok(f) = self.planning.facts() else {
            return true;
        };
        f.roles().get(role).is_none_or(|r| {
            !f.files()
                .paths()
                .iter()
                .any(|p| r.matches(f.files(), f.units(), p))
        })
    }
}

impl Ports for Live<'_> {
    fn plan(&self) -> Result<&SessionPlan, HookError> {
        self.planning.session()
    }

    fn personal_layers(&self) -> Vec<crate::decide::PersonalLayer> {
        use crate::decide::PersonalLayer;
        let (Some(p), Ok(catalog)) = (&self.planning.scope.project, self.planning.catalog()) else {
            return Vec::new();
        };
        let root = p.root.as_path();
        catalog
            .tools()
            .filter_map(|t| forge_tools::ToolSpec::from_tool(t).ok())
            .filter_map(|spec| {
                let personal = spec.config.as_ref()?.personal.clone();
                let rel = forge_tools::config::personal_layer_path(&spec, root, "")?;
                let path = root.join(&rel);
                if !path.is_file() {
                    return None;
                }
                match (personal.env, personal.arg) {
                    (Some(var), _) => Some(PersonalLayer::Variable(var, path)),
                    (None, Some(arg)) => Some(PersonalLayer::Option(spec.id().to_string(), arg, rel)),
                    (None, None) => None,
                }
            })
            .collect()
    }

    fn norms_files(&self) -> Vec<(String, String)> {
        let Some(p) = &self.planning.scope.project else {
            return Vec::new();
        };
        let dir = p.root.join(forge_apply::desired::norms::RULES_DIR);
        let mut out: Vec<(String, String)> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                (name.starts_with(crate::decide::NORMS_PREFIX) && name.ends_with(".md"))
                    .then(|| std::fs::read_to_string(e.path()).ok().map(|t| (name, t)))
                    .flatten()
            })
            .collect();
        out.sort();
        out
    }

    fn only_reads(&self, command: &forge_guard::SimpleCommand) -> bool {
        let Some(&at) = command.positions.last() else {
            return false;
        };
        let Ok(models) = self.planning.models() else {
            return false;
        };
        let args: Vec<&str> = command.words.iter().skip(at + 1).map(|w| w.text.as_str()).collect();
        models
            .get(command.name_at(at))
            .and_then(|m| m.does_with(&args))
            == Some(forge_guard::Does::Read)
    }

    fn line(&self, command: &str) -> Result<Line, HookError> {
        let start = Start {
            cwd: self.planning.scope.cwd.clone(),
            home: self.home_dir.clone(),
        };
        Ok(Line::parse(command, self.planning.models()?, &start))
    }

    fn guard(
        &self,
        call: &ToolCall<'_>,
        counts: &dyn BehaviourCounts,
        now: Moment,
    ) -> Result<CallDecision, HookError> {
        let guard = self.planning.guard()?;
        let around = Around {
            planning: self.planning,
            state: self.state,
            session: self.planning.session()?,
        };
        let scope = self.planning.scope;
        let ctx = Context {
            root: scope.root(),
            cwd: &scope.cwd,
            home: self.home_dir.as_deref(),
            world: &around,
        };
        Ok(guard.decide(call, &ctx, counts, now))
    }

    fn summary(&self) -> Result<RepoSummary, HookError> {
        snapshot::summary(&self.project()?.git, self.budgets)
    }

    fn status(&self) -> Result<Status, HookError> {
        snapshot::status(&self.project()?.git)
    }

    fn snapshot(&self) -> Result<TurnBase, HookError> {
        let git = &self.project()?.git;
        let st = snapshot::status(git)?;
        snapshot::write_base(
            git,
            &st,
            &self.planning.scope.store.bases_dir(),
            self.budgets,
        )
    }

    fn bash_tree(&self, id: &ToolUseId, fresh: Fresh) -> Result<String, HookError> {
        self.bash()?.tree(
            id.as_str(),
            fresh == Fresh::Before,
            self.budgets.bash_snapshot,
        )
    }

    fn changed(&self, before: &str, after: &str) -> Result<Vec<String>, HookError> {
        self.bash()?.changed(before, after)
    }

    fn after_edit(&self, files: &[String], turn: TurnView<'_>) -> Result<RunSummary, HookError> {
        self.run(Asked::AfterEdit(files), turn)
    }

    fn outside_edit(
        &self,
        file: &Outside<'_>,
        turn: TurnView<'_>,
    ) -> Result<RunSummary, HookError> {
        self.run(Asked::Outside(file), turn)
    }

    fn turn_end(&self, turn: TurnView<'_>) -> Result<RunSummary, HookError> {
        self.run(Asked::TurnEnd, turn)
    }

    fn test_edits(
        &self,
        path: &str,
        text: TestText<'_>,
        base: Option<&TurnBase>,
    ) -> Result<Option<TestEdits>, HookError> {
        let plan = self.planning.plan()?;
        let facts = self.planning.facts()?;
        if !facts.is_marked(RoleMarker::Tests, path) {
            return Ok(None);
        }
        let Some(rule) = plan.rules().find(|r| {
            r.binding.audience() != forge_model::Audience::Nobody
                && r.at_path(facts, path).is_some_and(|u| {
                    u.scope.contains(facts, ScopePath::Repository(path))
                        && u.enforcements.iter().any(|e| {
                            !matches!(e.effect, forge_model::Effect::NotInEffect(_))
                                && runs_test_edits(e.enforcement)
                        })
                })
        }) else {
            return Ok(None);
        };
        let blocks = TestBlocks::of_catalog(self.planning.catalog()?).map_err(HookError::Packs)?;
        if !blocks.knows(path) {
            return Ok(None);
        }
        let Some(before) = self.base_text(path, base)? else {
            return Ok(None);
        };
        let before = String::from_utf8_lossy(&before);
        let file = self.project()?.root.join(path);
        let now = std::fs::read(&file)
            .ok()
            .map(|b| String::from_utf8_lossy(&b).into_owned());
        let after = match text {
            TestText::OnDisk => now,
            TestText::Proposed(change) => match change.apply(now.as_deref()) {
                Some(t) => Some(t),
                None => return Ok(None),
            },
        };
        let tests = blocks
            .edits(path, &before, after.as_deref())
            .into_iter()
            .filter(|e| !e.support)
            .collect();
        Ok(Some(TestEdits {
            rule: rule.rule.id.clone(),
            review: rule.rule.review.clone(),
            tests,
        }))
    }

    fn collected(&self, id: &ToolUseId) -> Result<Option<Vec<String>>, HookError> {
        let store = &self.planning.scope.store;
        let clock = &self.planning.world.clock;
        let until = clock.instant() + self.budgets.post_tool_wait;
        loop {
            match store.bash(id)? {
                Some(BashSnap::Changed { files }) => return Ok(Some(files)),
                Some(BashSnap::Skipped) | None => return Ok(None),
                Some(BashSnap::Before { .. }) if clock.instant() >= until => return Ok(None),
                Some(BashSnap::Before { .. }) => std::thread::sleep(COLLECT_POLL),
            }
        }
    }

    fn type_errors(&self, files: &[String], base: Option<&TurnBase>) -> TypeAnswer {
        types::errors(self, files, base).unwrap_or_else(|e| TypeAnswer {
            lines: Vec::new(),
            notes: vec![Note::new(
                forge_core::output::NoteKind::ForgeFailure,
                format!("The type check after an edit could not run: {e}"),
            )],
        })
    }

    fn streaming_input(&self) -> bool {
        let proc = &self.planning.world.proc;
        let mut pid = std::os::unix::process::parent_id();
        for _ in 0..ANCESTORS {
            if pid <= 1 {
                return false;
            }
            let inv = Invocation::new(PS)
                .args(["-o", "ppid=,args=", "-p", &pid.to_string()])
                .timeout(PS_TIMEOUT);
            let Ok(out) = proc.run(&inv) else {
                return false;
            };
            let text = out.stdout_text();
            let line = text.trim();
            let (ppid, args) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            if crate::wire::streams_input(args) {
                return true;
            }
            pid = ppid.trim().parse().unwrap_or(0);
        }
        false
    }

    fn outside_area(&self, path: &Path) -> OutsideArea {
        let env = &self.planning.world.env;
        let under = |dir: &PathBuf| {
            path.starts_with(dir)
                || dir
                    .canonicalize()
                    .is_ok_and(|d| path.starts_with(&d) || canonical_parent(path).starts_with(&d))
        };
        if env.temp_dirs().iter().any(under) {
            OutsideArea::Scratch
        } else {
            OutsideArea::Elsewhere
        }
    }

    fn trigger(&self, call: &HookCall<'_>, memory: &CapabilityMemory) -> TriggerOutcome {
        if self.planning.world.env.capabilities() == Switch::Off {
            return TriggerOutcome::default();
        }
        let Some(triggers) = self.triggers() else {
            return TriggerOutcome::default();
        };
        let reads = |t: &forge_capabilities::triggers::Trigger| {
            t.event == call.event
                && (t.tools.is_empty() || call.tool.is_some_and(|x| t.tools.iter().any(|y| y == x)))
        };
        if !triggers.iter().any(reads) {
            return TriggerOutcome::default();
        }
        match self.capabilities_at(triggers, call, memory) {
            Ok(o) => o,
            Err(e) => TriggerOutcome {
                context: None,
                effects: vec![forge_capabilities::CapabilityEffect::Note(Note::new(
                    forge_core::output::NoteKind::ForgeFailure,
                    format!("The capabilities could not be read: {e}"),
                ))],
            },
        }
    }

    fn loads(&self, line: &Line) -> Vec<LogEntry> {
        let named = line
            .commands
            .iter()
            .any(|c| c.positions.iter().any(|&at| is_forge(c.name_at(at))));
        if !named {
            return Vec::new();
        }
        let gathered = self.planning.plan().and_then(|plan| {
            let repo = &self.project()?.repo;
            let facts = self.planning.facts()?;
            let root = self.planning.scope.root();
            with_resolver(self.planning, repo, Net::HotPath, |resolver, specs| {
                let views = self.planning.engine.units.views(facts, root);
                let here = Here {
                    resolver,
                    specs,
                    root_unit: views.unit(""),
                    catalog: self.planning.catalog()?,
                    plan,
                };
                Ok(forge_capabilities::loads(
                    line,
                    &Capabilities::gather(plan, &here),
                    &self.env.session,
                    self.now,
                ))
            })
        });
        gathered.unwrap_or_default()
    }

    fn excluded(&self, path: &str) -> bool {
        self.planning
            .facts()
            .is_ok_and(|f| f.is_marked(RoleMarker::Excluded, path))
    }

    fn internal(&self, path: &Path) -> Internal {
        let world = self.planning.world;
        let home = &world.home;
        if path.starts_with(home.path_root()) {
            return Internal::PathDir;
        }
        let mut records = Vec::new();
        if let Some(p) = &self.planning.scope.project {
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

    fn path_dirs(&self, tools: &[String]) -> Vec<PathBuf> {
        let home = &self.planning.world.home;
        tools
            .iter()
            .filter_map(|t| ToolId::parse(t).ok())
            .map(|id| home.path_dir(&id))
            .filter(|d| d.is_dir())
            .collect()
    }
}

/// Performs effects; the notes they make are returned for recording.
pub(crate) fn perform(live: &Live<'_>, effects: Vec<Effect>) -> Vec<Note> {
    let mut notes = Vec::new();
    for effect in effects {
        if let Err(e) = perform_one(live, effect, &mut notes) {
            notes.push(Note::new(
                forge_core::output::NoteKind::ForgeFailure,
                format!("The session store: {e}"),
            ));
        }
    }
    notes
}

fn append(path: &Path, lines: &[String]) -> Result<(), HookError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| HookError::state(dir, e))?;
    }
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| HookError::state(path, e))?;
    for l in lines {
        writeln!(f, "{l}").map_err(|e| HookError::state(path, e))?;
    }
    Ok(())
}

fn perform_one(live: &Live<'_>, effect: Effect, notes: &mut Vec<Note>) -> Result<(), HookError> {
    let scope = live.planning.scope;
    let world = live.planning.world;
    let store = &scope.store;
    let secs = live.now.as_secs();
    match effect {
        Effect::SetTurn(turn) => store.set_turn(&turn)?,
        Effect::Advice(ledger) => store.update_turn(|t| t.with_advice(&ledger))?,
        Effect::DropBase(id) => {
            let _ = std::fs::remove_dir_all(store.bases_dir().join(id));
        }
        Effect::Told(memory) => store.set_told(&memory)?,
        Effect::NormsTold(told) => store.add_norms_told(&told)?,
        Effect::CapabilityLog(entries) => {
            if let Some(p) = &scope.project {
                CapabilityLog::new(&world.home, &p.repo)
                    .append(&entries)
                    .map_err(|e| {
                        HookError::state(
                            world.home.capability_log(&p.repo),
                            std::io::Error::other(e.to_string()),
                        )
                    })?;
            }
        }
        Effect::Note(n) => notes.push(n),
        Effect::Behaviour {
            agent,
            policy,
            state,
        } => store.set_behaviour(&agent, &policy, &state)?,
        Effect::Review(change) => store.update_reviews(|reviews| match change {
            ReviewChange::Add(r) => {
                if !reviews.iter().any(|x| x.key == r.key) {
                    reviews.push(r);
                }
            }
            ReviewChange::Set(r) => match reviews.iter_mut().find(|x| x.key == r.key) {
                Some(x) => *x = r,
                None => reviews.push(r),
            },
            ReviewChange::Remove(k) => reviews.retain(|x| x.key != k),
        })?,
        Effect::Verdict(key, verdict) => store.add_verdict(&key, &verdict)?,
        Effect::LogVerdict(line) => {
            let log = match &scope.project {
                Some(p) => world.home.verdicts_log(&p.repo),
                None => world.home.user_state_dir().join("verdicts.log"),
            };
            append(&log, &[line])?;
        }
        Effect::Reviewer(id) => store.add_reviewer(&id)?,
        Effect::Hold(id, held) => store.hold(
            &id,
            &held,
            secs.saturating_sub(live.budgets.held_sweep.as_secs()),
        )?,
        Effect::Release(ids) => store.release(&ids)?,
        Effect::Bash(id, snap) => store.set_bash(&id, &snap)?,
        Effect::DropBash(id) => store.drop_bash(&id),
        Effect::BashChanged(id, files) => store.bash_changed(&id, &files)?,
        Effect::Approve { path, tests } => store.update_turn(|t| t.with_approved(&path, &tests))?,
        Effect::Mirror(path) => store.mirror(&path, live.budgets.copy_bytes)?,
        Effect::ClearMirror => store.clear_mirror()?,
        Effect::Export(lines) => {
            if let Some(file) = world.env.claude_env_file() {
                append(&file, &lines)?;
            }
        }
        Effect::Types(t) => types::tell(live, &t, notes),
        Effect::Sweep => sweep(live),
        Effect::ClearBash => {
            let _ = std::fs::remove_dir_all(store.bash_dir());
        }
    }
    Ok(())
}

fn modified(path: &Path) -> Option<Duration> {
    std::fs::symlink_metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
}

fn older_than(path: &Path, age: Duration, now: Duration) -> bool {
    modified(path).is_some_and(|t| now.saturating_sub(t) > age)
}

/// When a session store was last touched: the newest of its directory and its entries, the lock file or not.
fn last_touched(store: &Path) -> Option<Duration> {
    let entries = std::fs::read_dir(store)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| modified(&e.path()));
    modified(store).into_iter().chain(entries).max()
}

/// The SessionStart sweep (09.31): other sessions' stores and old Bash snapshots.
fn sweep(live: &Live<'_>) {
    let store = &live.planning.scope.store;
    if let Some(parent) = store.dir().parent()
        && let Ok(rd) = std::fs::read_dir(parent)
    {
        for e in rd.flatten() {
            let p = e.path();
            if p != store.dir()
                && p.is_dir()
                && last_touched(&p)
                    .is_some_and(|t| live.now.saturating_sub(t) > live.budgets.session_sweep)
            {
                let _ = std::fs::remove_dir_all(&p);
            }
        }
    }
    if let Ok(rd) = std::fs::read_dir(store.bash_dir()) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && older_than(&p, live.budgets.bash_sweep, live.now) {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
}
