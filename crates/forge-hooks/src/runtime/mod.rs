//! The runtime: the ports decision code asks, and the effects it returns, performed against the session store,
//! the state root and the services.

pub(crate) mod checks;
pub(crate) mod planning;

use std::cell::OnceCell;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use forge_capabilities::deliver::PROGRAM;
use forge_capabilities::{
    Capabilities, CapabilityLog, CapabilityMemory, DeliveryBudget, DigestLimits, HookCall,
    LogEntry, ModelSelector, OffReason, Places, SelectorConfig, SelectorHere, SelectorState,
    SelectorStore, TriggerOutcome, TriggerScope, Triggers, at_trigger,
};
use forge_core::ids::ToolId;
use forge_core::output::Note;
use forge_core::world::env::Switch;
use forge_core::world::proc::Invocation;
use forge_guard::line::Start;
use forge_guard::{
    BehaviourCounts, CallDecision, Context, Line, Moment, Surroundings, ToolCall, TurnChanges,
};
use forge_packs::ids::{FactName, RoleName};
use forge_packs::model::support::RoleMarker;
use forge_services::policy::{WAITS, Waits};
use forge_services::server::{Place, ServerName};
use forge_services::types::client::TypesClient;

use self::checks::{Asked, Here, Net, RunAsk, with_resolver};
use self::planning::Planning;
use crate::budgets::Budgets;
use crate::cache::SessionPlan;
use crate::decide::{Effect, Fresh, Internal, Ports, ReviewChange, TypesEffect};
use crate::error::HookError;
use crate::event::{Envelope, ToolUseId};
use crate::scope::Project;
use crate::snapshot::{self, BashTrees, RepoSummary, Status};
use crate::store::SessionState;
use crate::turn::{RunSummary, TurnBase};

/// A type service is asked only briefly from a hook: one that does not answer at once is started, not waited for.
const HOOK_WAITS: Waits = Waits {
    ping: Duration::from_millis(300),
    question: Duration::from_secs(2),
    ..WAITS
};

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

    fn run(
        &self,
        asked: Asked<'_>,
        base: Option<&TurnBase>,
        advice: &forge_check::AdviceLedger,
    ) -> Result<RunSummary, HookError> {
        let bases = self.planning.scope.store.bases_dir();
        checks::run(
            self.planning,
            &RunAsk {
                asked,
                base,
                bases: &bases,
                advice,
            },
        )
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

    fn after_edit(
        &self,
        files: &[String],
        base: Option<&TurnBase>,
        advice: &forge_check::AdviceLedger,
    ) -> Result<RunSummary, HookError> {
        self.run(Asked::AfterEdit(files), base, advice)
    }

    fn turn_end(
        &self,
        base: Option<&TurnBase>,
        advice: &forge_check::AdviceLedger,
    ) -> Result<RunSummary, HookError> {
        self.run(Asked::TurnEnd, base, advice)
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
            .any(|c| c.positions.iter().any(|&at| c.name_at(at) == PROGRAM));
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
        Effect::Export(lines) => {
            if let Some(file) = world.env.claude_env_file() {
                append(&file, &lines)?;
            }
        }
        Effect::Types(t) => types(live, &t, notes),
        Effect::Sweep => sweep(live),
        Effect::ClearBash => {
            let _ = std::fs::remove_dir_all(store.bash_dir());
        }
    }
    Ok(())
}

/// Tells each unit's type service (09.29, 09.39, 09.102); a service that does not answer is started detached at
/// SessionStart and otherwise left alone.
fn types(live: &Live<'_>, effect: &TypesEffect, notes: &mut Vec<Note>) {
    let world = live.planning.world;
    let Some(project) = &live.planning.scope.project else {
        return;
    };
    let units = match effect {
        TypesEffect::Start(units) => units.clone(),
        TypesEffect::Changed(_) | TypesEffect::Unregister => live
            .planning
            .session()
            .map(|s| s.type_units.clone())
            .unwrap_or_default(),
    };
    let session = live.env.session.as_str();
    for unit in units {
        let name = ServerName::Types { unit };
        let Ok(place) = Place::of(&world.home, &project.root, &name, &world.env.tmpdir()) else {
            continue;
        };
        let Some(socket) = place.socket.as_ref() else {
            continue;
        };
        let client = TypesClient::new(socket, HOOK_WAITS);
        match effect {
            TypesEffect::Start(_) => {
                if client.register(session).is_ok() || world.env.servers() == Switch::Off {
                    continue;
                }
                let inv = Invocation::new(live.planning.engine.forge)
                    .args(name.serve_args())
                    .cwd(&project.root);
                if let Err(e) = world.proc.spawn_detached(&inv) {
                    notes.push(Note::new(
                        forge_core::output::NoteKind::Machine,
                        format!("The type service of {name} could not be started: {e}"),
                    ));
                }
            }
            TypesEffect::Changed(paths) => {
                let _ = client.changed(paths);
            }
            TypesEffect::Unregister => {
                let _ = client.unregister(session);
            }
        }
    }
}

fn older_than(path: &Path, age: Duration, now: Duration) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .is_some_and(|t| now.saturating_sub(t) > age)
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
                && older_than(&p.join("lock"), live.budgets.session_sweep, live.now)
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
