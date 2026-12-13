//! The runtime: the ports decision code asks, and the effects it returns, performed against the session store,
//! the state root and the services.

mod catalogues;
pub(crate) mod checks;
mod edits;
mod effects;
pub(crate) mod planning;
mod types;

pub(crate) use effects::perform;

use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use forge_apply::desired::norms::Written;
use forge_capabilities::{
    Capabilities, CapabilityMemory, DeliveryBudget, DigestLimits, HookCall, LogEntry, ModelSelector, OffReason, Places,
    SelectorConfig, SelectorHere, SelectorState, SelectorStore, TriggerOutcome, TriggerScope, Triggers, at_trigger,
};
use forge_check::TestBlocks;
use forge_core::ids::ToolId;
use forge_core::is_forge;
use forge_core::output::Note;
use forge_core::world::env::Switch;
use forge_core::world::proc::Invocation;
use forge_guard::line::Start;
use forge_guard::{BehaviourCounts, CallDecision, Context, Line, Moment, Surroundings, ToolCall, TurnChanges};
use forge_model::ScopePath;
use forge_packs::ids::{FactName, RoleName};
use forge_packs::model::support::RoleMarker;

use self::checks::Asked;
use self::planning::Planning;
use crate::hook::budgets::Budgets;
use crate::hook::cache::runs_test_edits;
use crate::hook::cache::{Exposed, SessionPlan};
use crate::hook::decide::{
    Activated, Activations, CatalogueAnswer, Fresh, Internal, Outside, OutsideArea, Ports, TestEdits, TestText,
    TurnView, TypeAnswer,
};
use crate::hook::error::HookError;
use crate::hook::event::{EditChange, Envelope, ToolUseId};
use crate::hook::scope::Project;
use crate::hook::snapshot::{self, BashTrees, RepoSummary, Status};
use crate::hook::store::{BashSnap, SessionState};
use crate::hook::turn::{BaseState, RunSummary, TurnBase};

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
        (Some(dir), Some(name)) => dir.canonicalize().map_or_else(|_| path.to_path_buf(), |d| d.join(name)),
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

    pub(super) fn project(&self) -> Result<&'a Project, HookError> {
        self.planning.scope.project.as_ref().ok_or(HookError::NoPlan)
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
        self.triggers.get_or_init(|| Triggers::embedded().ok()).as_ref()
    }

    /// A repository file's text at the turn's base (HEAD without a turn); `None` when the base did not have it.
    pub(super) fn base_text(&self, path: &str, base: Option<&TurnBase>) -> Result<Option<Vec<u8>>, HookError> {
        let git = &self.project()?.git;
        let head = match base {
            Some(b) => {
                if let Some(entry) = b.uncommitted.get(path) {
                    return Ok(match entry.state {
                        BaseState::Copied => {
                            std::fs::read(b.copy_of(&self.planning.scope.store.bases_dir(), path)).ok()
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

    /// The full capability path: the plan's capabilities, the selector.
    fn capabilities_at(
        &self,
        triggers: &Triggers,
        call: &HookCall<'_>,
        memory: &CapabilityMemory,
    ) -> Result<TriggerOutcome, HookError> {
        let world = self.planning.world;
        let plan = self.planning.plan()?;
        let root = self.planning.scope.root();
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
        let models = self.planning.models()?;
        let transcript = || {
            let text = std::fs::read_to_string(self.env.transcript.as_ref()?).ok()?;
            Some(crate::host::transcript::last_turn(&text))
        };
        let capabilities = Capabilities::gather(plan);
        let scope = TriggerScope {
            triggers,
            capabilities: &capabilities,
            selector,
            places: Places { root, home: self.home_dir.as_deref(), models },
            limits: DigestLimits::STANDARD,
            budget: DeliveryBudget { chars: self.budgets.capability_chars },
            session: &self.env.session,
            now: self.now,
        };
        Ok(at_trigger(&scope, call, memory, &transcript))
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

    fn turn_changes(&self) -> TurnChanges {
        self.state.turn.base().map_or(TurnChanges::Unknown, TurnBase::changes)
    }

    fn has_role(&self, path: &str, role: &RoleName) -> bool {
        self.planning.facts().is_ok_and(|f| f.has_role(path, role))
    }

    fn role_is_empty(&self, role: &RoleName) -> bool {
        self.planning.facts().ok().is_none_or(|f| f.role_is_empty(role))
    }
}

impl Ports for Live<'_> {
    fn plan(&self) -> Result<&SessionPlan, HookError> {
        self.planning.session()
    }

    fn waiting_notes(&self) -> Vec<forge_core::output::Note> {
        self.planning.scope.notes.read()
    }

    fn personal_layers(&self) -> Vec<crate::hook::decide::PersonalLayer> {
        use crate::hook::decide::PersonalLayer;
        let (Some(p), Ok(catalog)) = (&self.planning.scope.project, self.planning.catalog()) else {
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
        self.planning.scope.project.as_ref().map(|p| Written::read(&p.root)).unwrap_or_default()
    }

    fn only_reads(&self, command: &forge_guard::SimpleCommand) -> bool {
        let Some(&at) = command.positions.last() else {
            return false;
        };
        let Ok(models) = self.planning.models() else {
            return false;
        };
        let args: Vec<&str> = command.words.iter().skip(at + 1).map(|w| w.text.as_str()).collect();
        models.get(command.name_at(at)).and_then(|m| m.does_with(&args)) == Some(forge_guard::Does::Read)
    }

    fn line(&self, command: &str) -> Result<Line, HookError> {
        let start = Start { cwd: self.planning.scope.cwd.clone(), home: self.home_dir.clone() };
        Ok(Line::parse(command, self.planning.models()?, &start))
    }

    fn guard(&self, call: &ToolCall<'_>, counts: &dyn BehaviourCounts, now: Moment) -> Result<CallDecision, HookError> {
        let guard = self.planning.guard()?;
        let around = Around { planning: self.planning, state: self.state, session: self.planning.session()? };
        let scope = self.planning.scope;
        let ctx = Context { root: scope.root(), cwd: &scope.cwd, home: self.home_dir.as_deref(), world: &around };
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
        snapshot::write_base(git, &st, &self.planning.scope.store.bases_dir(), self.budgets)
    }

    fn bash_tree(&self, id: &ToolUseId, fresh: Fresh) -> Result<String, HookError> {
        self.bash()?.tree(id.as_str(), fresh == Fresh::Before, self.budgets.bash_snapshot)
    }

    fn changed(&self, before: &str, after: &str) -> Result<Vec<String>, HookError> {
        self.bash()?.changed(before, after)
    }

    fn after_edit(&self, files: &[String], turn: TurnView<'_>) -> Result<RunSummary, HookError> {
        self.run(Asked::AfterEdit(files), turn)
    }

    fn outside_edit(&self, file: &Outside<'_>, turn: TurnView<'_>) -> Result<RunSummary, HookError> {
        self.run(Asked::Outside(file), turn)
    }

    fn turn_end(&self, turn: TurnView<'_>) -> Result<RunSummary, HookError> {
        self.run(Asked::TurnEnd, turn)
    }

    fn manifest_adds(&self, path: &str, change: &EditChange) -> Result<Vec<String>, HookError> {
        let before = std::fs::read_to_string(self.planning.scope.root().join(path)).ok();
        let Some(after) = change.apply(before.as_deref()) else {
            return Ok(Vec::new());
        };
        let facts = self.planning.facts()?;
        let unit = facts.units().get(facts.units().of_path(path));
        let within = path.strip_prefix(unit.dir()).map_or(path, |p| p.trim_start_matches('/'));
        let had = before.map(|b| facts.declared_in(within, &b)).unwrap_or_default();
        Ok(facts.declared_in(within, &after).into_iter().filter(|d| !had.contains(d)).map(|(_, name)| name).collect())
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
                            !matches!(e.effect, forge_model::Effect::NotInEffect(_)) && runs_test_edits(e.enforcement)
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
        let now = std::fs::read(&file).ok().map(|b| String::from_utf8_lossy(&b).into_owned());
        let after = match text {
            TestText::OnDisk => now,
            TestText::Proposed(change) => match change.apply(now.as_deref()) {
                Some(t) => Some(t),
                None => return Ok(None),
            },
        };
        let tests = blocks.edits(path, &before, after.as_deref()).into_iter().filter(|e| !e.support).collect();
        Ok(Some(TestEdits { rule: rule.rule.id.clone(), review: rule.rule.review.clone(), tests }))
    }

    fn bash(&self, id: &ToolUseId) -> Result<Option<BashSnap>, HookError> {
        self.planning.scope.store.bash(id)
    }

    fn collected(&self, id: &ToolUseId) -> Result<Option<Vec<String>>, HookError> {
        let store = &self.planning.scope.store;
        let until = std::time::Instant::now() + self.budgets.post_tool_wait;
        loop {
            match store.bash(id)? {
                Some(BashSnap::Changed { files }) => return Ok(Some(files)),
                Some(BashSnap::Skipped) | None => return Ok(None),
                Some(BashSnap::Before { .. }) if std::time::Instant::now() >= until => return Ok(None),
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
        let env = &self.planning.world.env;
        let under = |dir: &PathBuf| {
            path.starts_with(dir)
                || dir.canonicalize().is_ok_and(|d| path.starts_with(&d) || canonical_parent(path).starts_with(&d))
        };
        if env.temp_dirs().iter().any(under) { OutsideArea::Scratch } else { OutsideArea::Elsewhere }
    }

    fn trigger(&self, call: &HookCall<'_>, memory: &CapabilityMemory) -> TriggerOutcome {
        if self.planning.world.env.capabilities() == Switch::Off {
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
        let named = line.commands.iter().any(|c| c.positions.iter().any(|&at| is_forge(c.name_at(at))));
        if !named {
            return Vec::new();
        }
        self.planning
            .plan()
            .map(|plan| forge_capabilities::loads(line, &Capabilities::gather(plan), &self.env.session, self.now))
            .unwrap_or_default()
    }

    fn catalogues(&self, files: &[String], base: Option<&TurnBase>, given: &BTreeSet<String>) -> CatalogueAnswer {
        self.catalogues_after(files, base, given).unwrap_or_else(|e| CatalogueAnswer {
            notes: vec![Note::new(
                forge_core::output::NoteKind::Machine,
                format!("The catalogues could not be read after an edit: {e}"),
            )],
            ..CatalogueAnswer::default()
        })
    }

    fn excluded(&self, path: &str) -> bool {
        self.planning.facts().is_ok_and(|f| f.is_marked(RoleMarker::Excluded, path))
    }

    fn internal(&self, path: &Path) -> Internal {
        let world = self.planning.world;
        let home = &world.home;
        if path.starts_with(home.path_root()) || path.starts_with(home.launch_root()) {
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

    fn activations(&self) -> Activations {
        let (Some(project), Ok(plan)) = (self.planning.scope.project.as_ref(), self.planning.plan()) else {
            return Activations::default();
        };
        let world = self.planning.world;
        let root = project.root.as_path();
        let catalog = plan.facts().catalog();
        let tools = crate::wiring::ToolBase::new(world, catalog, project.repo.clone());
        let machine = crate::wiring::machine(world, root);
        let units = crate::wiring::FactsUnits::of(plan, root, &machine, &self.planning.ctx, tools.kept());
        let ecosystem =
            |id: &str| catalog.ecosystems().ecosystems.iter().find(|(e, _)| e.as_str() == id).map(|(_, e)| e);
        let activate = |id: &str| ecosystem(id)?.environment.as_ref()?.activate.clone();
        let (found, missing) = units.at_root();
        let mut out = Activations::default();
        for r in found {
            let (Some(a), Some(env), Some(bin)) = (activate(&r.ecosystem), &r.root, &r.bin) else { continue };
            if !env.join(&a.holds).is_file() {
                continue;
            }
            out.active.push(Activated {
                ecosystem: r.ecosystem.clone(),
                place: env.strip_prefix(root).unwrap_or(env).display().to_string(),
                exports: vec![
                    format!("export PATH={}:$PATH", bin.display()),
                    format!("export {}='{}'", a.var, env.display()),
                ],
                var: a.var,
            });
        }
        out.missing = missing
            .into_iter()
            .filter(|id| activate(id).is_some())
            .map(|id| (id.to_owned(), ecosystem(id).map_or_else(|| id.to_owned(), |e| e.label.clone())))
            .collect();
        out
    }

    fn launch_dirs(&self, tools: &[Exposed]) -> Vec<PathBuf> {
        let home = &self.planning.world.home;
        let forge = self.planning.ctx.exe;
        tools
            .iter()
            .filter_map(|t| Some((ToolId::parse(&t.tool).ok()?, t)))
            .filter_map(|(id, t)| crate::exec::write_launchers(&home.launch_dir(&id), forge, &t.tool, &t.names).ok())
            .collect()
    }
}
