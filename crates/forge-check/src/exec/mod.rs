//! The executors: one per enforcement kind (patterns, runs and their actions, settings, files) and the fix. Each takes
//! a prepared [`Job`] and gives what became of it as a value ([`Done`]); none decides by the kind of run (the run
//! policy is read through its fields) and none touches the plan, so jobs run on any thread.

pub(crate) mod action;
pub(crate) mod astgrep;
pub(crate) mod files;
pub(crate) mod pattern;
pub(crate) mod records;
pub(crate) mod settings;
pub(crate) mod shell;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use forge_core::ids::{RuleId, ToolId};
use forge_core::output::{Finding, Location, Note, Severity};
use forge_core::relpath;
use forge_core::world::World;
use forge_core::world::home::RepoId;
use forge_packs::Catalog;
use forge_packs::ids::PackId;
use forge_packs::model::files::FilesCheck;
use forge_packs::model::grep::Grep;
use forge_packs::model::items::{AstGrep, Fix, Rule, RunCheck, Runs, ToolCheck};
use forge_packs::model::settings::Settings;
use serde_json::Value;

use crate::change::Coverage;
use crate::functions::Engine;
use crate::host::{Held, PackCode};
use crate::outcome::{Candidate, Origin, Part, Ran, RuleRun, Skip};
use crate::policy::{RunPolicy, Step, Trigger};
use crate::tools::ToolBench;

/// What every job of a run shares: read-only, so jobs run concurrently.
#[derive(Clone)]
pub(crate) struct Exec<'a> {
    /// The tree the actions run in: the repository, or a copy of its base tree (08.44).
    pub(crate) root: &'a Path,
    /// The repository itself (paths of candidates are its).
    pub(crate) repo: &'a Path,
    /// The variables a shell action and every tool run set there (a base tree copy's environments, 08.44).
    pub(crate) env: &'a [(String, std::ffi::OsString)],
    pub(crate) coverage: &'a Coverage,
    pub(crate) policy: &'a RunPolicy,
    /// `forge.yaml`'s accept entries.
    pub(crate) accepts: forge_model::Accepts<'a>,
    pub(crate) trigger: Trigger,
    pub(crate) tools: &'a ToolBench<'a>,
    pub(crate) world: &'a World,
    /// The pack host: what calls an action's code, the engine functions included.
    pub(crate) host: &'a dyn PackCode,
    /// The engine functions.
    pub(crate) engine: Engine<'a>,
    pub(crate) catalog: &'a Catalog,
    /// The plan: which files each rule is given in a unit.
    pub(crate) plan: &'a forge_model::Plan<'a, 'a>,
    /// Every pack's settings from `forge.yaml` (07.35).
    pub(crate) settings: &'a BTreeMap<PackId, Value>,
    /// The run scratch directory (08.63).
    pub(crate) scratch: &'a Path,
    /// The repository's id: its state holds the rules' state directories (04.131).
    pub(crate) repo_id: Option<&'a RepoId>,
    /// When the run's budget ends.
    pub(crate) deadline: Instant,
    /// The repository's running servers (the tools' served port): what a rule's `where` asks (04.27).
    pub(crate) servers: Option<&'a dyn forge_tools::served::Servers>,
    /// The runs several jobs share, each made once per run (06.72).
    pub(crate) shared: &'a SharedRuns,
    /// At a base its server is asked at (06.156): the files read as their base texts. A served operation is then
    /// only answered by its server.
    pub(crate) overlay: Option<&'a [forge_sdk::types::Overlaid]>,
    /// At a base an extension is asked at in the working tree (08.71): the empty file that stands for each one the
    /// base does not have.
    pub(crate) in_place: Option<&'a Path>,
    /// Only these rules run (`forge check --rules`); `None`: every rule the policy runs.
    pub(crate) only: Option<&'a BTreeSet<RuleId>>,
    /// In a scratch run, what the scratch rules ask of each tool: its runs are configured by it alone (08.26).
    pub(crate) scratch_checks: &'a ScratchChecks<'a>,
}

impl Exec<'_> {
    /// The directory holding the change's base copies (`{base}`, 04.73, 06.39); a run with no change has none, and what
    /// reads it does not run.
    pub(crate) fn base_copies(&self) -> Result<&Path, Skip> {
        let why = "it compares a change with its base, and this run has no change";
        self.coverage.change().map(|c| c.base_copies.as_path()).ok_or_else(|| Skip::ByAction(why.to_owned()))
    }
}

/// What the scratch rules ask of each tool (08.26); empty outside a scratch run.
pub(crate) type ScratchChecks<'c> = BTreeMap<ToolId, Vec<ScratchCheck<'c>>>;

/// A `tool` enforcement of a scratch rule, and its codes switched on where the rule is active.
#[derive(Debug, Clone)]
pub(crate) struct ScratchCheck<'c> {
    pub(crate) check: &'c ToolCheck,
    pub(crate) codes: BTreeSet<String>,
}

/// What the jobs of a run share, each made once.
#[derive(Debug, Default)]
pub(crate) struct SharedRuns {
    /// The operations run for rules that each take their own codes of them, by invocation (06.72); `Err`: the files of
    /// the run could not be written.
    pub(crate) outcomes: Once<Result<forge_tools::OpOutcome, String>>,
    /// The tool runs several units share (08.67).
    pub(crate) performed: Once<action::Performed>,
    /// The packages a unit's changed manifests gained (08 Formats, `new_dependencies`).
    pub(crate) new_dependencies: Once<Vec<forge_sdk::action::NewDependency>>,
}

/// Values made once each, by key.
#[derive(Debug)]
pub(crate) struct Once<T>(Mutex<BTreeMap<String, Arc<OnceLock<T>>>>);

impl<T> Default for Once<T> {
    fn default() -> Once<T> {
        Once(Mutex::default())
    }
}

impl<T: Clone> Once<T> {
    /// The value of `key`: made by `make` the first time it is asked for, then the same.
    pub(crate) fn get(&self, key: String, make: impl FnOnce() -> T) -> T {
        let cell = {
            let mut map = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            Arc::clone(map.entry(key).or_default())
        };
        cell.get_or_init(make).clone()
    }
}

impl Exec<'_> {
    /// The time left in the budget; `None` when it ran out (08.54).
    pub(crate) fn remaining(&self) -> Option<Duration> {
        self.deadline.checked_duration_since(std::time::Instant::now()).filter(|d| !d.is_zero())
    }

    /// The timeout of one action: its own, cut to the budget left.
    pub(crate) fn timeout(&self, own: Duration) -> Result<Duration, Skip> {
        self.remaining().map(|left| left.min(own)).ok_or(Skip::BudgetSpent(self.policy.budget))
    }

    /// A unit's directory in the tree the actions run in.
    pub(crate) fn unit_dir(&self, unit: &str) -> PathBuf {
        if unit.is_empty() { self.root.to_path_buf() } else { self.root.join(unit) }
    }

    /// What tells its runs from the same ones at the other moment, in the same run: the tree, and whether the base's
    /// texts stand in for the working tree's there.
    pub(crate) fn moment(&self) -> String {
        let shown = self.overlay.is_some() || self.in_place.is_some();
        format!("{}\0{}", self.root.display(), if shown { "base" } else { "" })
    }

    /// A directory of the run's scratch for `what` (a call, a rule's tools) in the unit at `unit`: no other unit's, nor
    /// the one of the same run at the other moment.
    pub(crate) fn scratch_dir(&self, what: &str, unit: &str) -> PathBuf {
        // one name each: `a/b` and `a-b` are two units
        let name = |path: &str| path.replace('_', "_u").replace('/', "_s");
        let at_base = self.root != self.repo || self.overlay.is_some() || self.in_place.is_some();
        let moment = if at_base { "base" } else { "now" };
        self.scratch.join("calls").join(moment).join(name(what)).join(name(&format!("/{unit}")))
    }

    /// The same directory, made empty.
    pub(crate) fn emptied_dir(&self, what: &str, unit: &str) -> std::io::Result<PathBuf> {
        let dir = self.scratch_dir(what, unit);
        match std::fs::remove_dir_all(&dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    /// Whether the run judges the whole project.
    pub(crate) fn whole(&self) -> bool {
        matches!(self.coverage, Coverage::Whole(_))
    }

    /// The origin of a candidate at `path` (repository-relative), attributed by the file it names (08.41, 08.42).
    pub(crate) fn origin_by_file(&self, path: Option<&str>) -> Origin {
        match (self.coverage, path) {
            (Coverage::Whole(_), _) => Origin::WholeProject,
            (Coverage::Change(_), None) => Origin::Unlocated,
            (Coverage::Change(c), Some(p)) if c.is_changed(p) => Origin::InChangedFile,
            (Coverage::Change(_), Some(_)) => Origin::InUnchangedFile,
        }
    }

    /// A candidate whose origin is decided by its producer, not by its file (08.48): self-attributed in a change,
    /// whole-project in the full report.
    pub(crate) fn self_origin(&self) -> Origin {
        if self.whole() { Origin::WholeProject } else { Origin::SelfAttributed }
    }
}

/// What a `run` job runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActionMode {
    /// The whole action.
    Whole,
    /// The files action, on the job's files.
    Files,
}

impl ActionMode {
    /// What a `run` job of this mode runs.
    pub(crate) fn runs(self, check: &RunCheck) -> &Runs {
        match self {
            ActionMode::Whole => &check.whole,
            ActionMode::Files => check.files_action(),
        }
    }
}

/// How a run job's output is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Voice {
    /// Its findings are reported.
    Reported,
    /// It runs silently: its rewrites are the change, its findings say nothing (format after an edit).
    Silent,
}

/// What a job does.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Work<'c> {
    /// A `grep` enforcement.
    Grep(&'c Grep),
    /// An `ast-grep` enforcement, with the tool whose server answers for its types (`None`: no tool serves them).
    AstGrep(&'c AstGrep, Option<&'c ToolId>),
    /// What such an enforcement writes in place of its matches (`fix`), with the same.
    Rewrite(&'c AstGrep, Option<&'c ToolId>),
    /// A `run` enforcement's action.
    Run {
        /// The enforcement.
        check: &'c RunCheck,
        /// Which action.
        mode: ActionMode,
        /// How its output is taken.
        voice: Voice,
    },
    /// A `settings` enforcement.
    Settings(&'c Settings),
    /// A `files` enforcement.
    Files(&'c FilesCheck),
    /// The rule's fix.
    Fix(&'c Fix),
    /// Nothing: the job was decided before it could run (not applicable, skipped).
    Decided,
}

/// One unit of work: an enforcement or the fix of one rule in one unit, with the files it judges.
#[derive(Debug, Clone)]
pub(crate) struct Job<'c> {
    pub(crate) rule: &'c Rule,
    pub(crate) unit: Held,
    pub(crate) part: Part,
    pub(crate) step: Step,
    pub(crate) work: Work<'c>,
    /// The judged files, repository-relative (absolute outside the repository): changed and in scope, or every file
    /// in scope in the full report.
    pub(crate) files: Vec<String>,
    /// Which diagnostics of its tool are candidates.
    pub(crate) codes: Codes,
    /// Whether the change holds a file it is due for: with none its operation reads, it says so (08.29).
    pub(crate) wanted: bool,
    /// What its rule's fix reported, when that stands for its own action (04.81): it runs nothing.
    pub(crate) reported: Option<action::Performed>,
    /// The run it shares with the same rule's jobs in other units (08.67): one run from their common directory.
    pub(crate) shared: Option<SharedRun>,
    /// Where it runs: the directory of its unit; of an operation run in each project, each of these (08.72).
    pub(crate) places: Places,
}

/// Where a job's operation runs.
#[derive(Debug, Clone)]
pub(crate) enum Places {
    /// In this directory of its unit, unit-relative (`""`: the unit's own).
    At(String),
    /// In each of these projects (08.72).
    Projects(Vec<ProjectPlace>),
}

impl Places {
    /// The unit's own directory.
    pub(crate) fn unit() -> Places {
        Places::At(String::new())
    }
}

/// A project an operation runs in (08.72): the unit holding it, and its directory in it (`""`: the unit's).
#[derive(Debug, Clone)]
pub(crate) struct ProjectPlace {
    pub(crate) unit: Held,
    pub(crate) sub: String,
}

impl ProjectPlace {
    /// Its directory, repository-relative.
    pub(crate) fn dir(&self) -> String {
        self.unit.repo_path(&self.sub)
    }
}

impl Job<'_> {
    /// The message of a finding that comes without one: what the entry says, else the rule.
    pub(crate) fn says(&self) -> &str {
        let entry = if let Work::Run { check, .. } = self.work { check.says.as_deref() } else { None };
        entry.unwrap_or(&self.rule.description)
    }
}

/// One tool run that the jobs of several units share (08.67): they would run the same there, so one run from `dir`
/// judges them all; each job keeps the findings in its own unit's files, and those of the units apart are no one's.
#[derive(Debug, Clone)]
pub(crate) struct SharedRun {
    /// Where it runs, repository-relative (`""`: the root).
    pub(crate) dir: String,
    /// The units it judges, repository-relative.
    pub(crate) units: Vec<String>,
    /// The units under `dir` it does not judge: they run on their own.
    pub(crate) apart: Vec<String>,
    /// The unit it runs as: the one at `dir`, with every judged unit's dependencies (08.45).
    pub(crate) leader: Held,
    /// The files a tool run is given when units under `dir` run apart: the judged units' own (08.67); empty: none.
    pub(crate) files: Vec<String>,
    /// The files of every judged unit: the run's own (an operation reading the rule's files reads them), which an
    /// extension's run is also given.
    pub(crate) judged: Vec<String>,
}

impl SharedRun {
    /// The unit a repository path is in: the deepest of the run's units holding it.
    pub(crate) fn owner(&self, path: &str) -> Option<&str> {
        let deepest = relpath::deepest(self.units.iter().chain(&self.apart), path)?;
        self.units.contains(deepest).then_some(deepest.as_str())
    }
}

/// Which diagnostics of a `run` job's tool are candidates (08.26).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Codes {
    /// Every one its operation reports.
    Every,
    /// Only these codes' (a scratch run: the codes scratch rules switch on).
    Only(std::collections::BTreeSet<String>),
}

impl Codes {
    /// Whether a diagnostic with `code` is a candidate.
    pub(crate) fn keeps(&self, code: Option<&str>) -> bool {
        match self {
            Codes::Every => true,
            Codes::Only(codes) => code.is_some_and(|c| codes.contains(c)),
        }
    }
}

/// What a job gave.
#[derive(Debug, Clone)]
pub(crate) struct Done {
    pub(crate) run: RuleRun,
    pub(crate) notes: Vec<Note>,
    /// Why it did not check everything it was to: what it found is not all there is.
    pub(crate) partial: Option<String>,
    /// The files a fix changed (they are part of the change from now on, 08.34).
    pub(crate) rewrote: Vec<Rewrite>,
    /// The files its silent action rewrote in place (an after-edit run's formatter, 08.24), and what rewrote them:
    /// its tool, else its rule.
    pub(crate) formatted: Vec<(String, String)>,
    /// Its candidates' attribution keys, when they are compared with a run on the base (06.83, 08.71).
    pub(crate) rerun: Option<Keyed>,
    /// What a fix that `reports` left to report, for its rule's `lint` run (04.81).
    pub(crate) reports: Option<Reported>,
}

/// What a fix reported, and its files as it left them.
#[derive(Debug, Clone)]
pub(crate) struct Reported {
    pub(crate) performed: action::Performed,
    pub(crate) left: Vec<(String, Option<Vec<u8>>)>,
}

impl Reported {
    /// Whether it says what a run on `files` would (04.81): the fix was given each of them, and none was rewritten
    /// since.
    pub(crate) fn stands_for(&self, root: &Path, files: &[String]) -> bool {
        let as_left = |f: &String| {
            self.left.iter().any(|(path, bytes)| path == f && std::fs::read(root.join(path)).ok() == *bytes)
        };
        files.iter().all(as_left)
    }
}

/// The attribution keys of a run's findings (`only_new`, 06.83) or of a response's (08.71), in their order; `None`: it
/// is not compared, it stays.
#[derive(Debug, Clone)]
pub(crate) struct Keyed {
    pub(crate) keys: Vec<Option<String>>,
    /// Whether one about a file the base did not have is advice.
    pub(crate) new_file_advice: bool,
    /// Where the run on the base is made.
    pub(crate) base: forge_sdk::action::BaseRun,
}

/// A file a fix rewrote, with what it held before (its base copy when the change did not hold it yet).
#[derive(Debug, Clone)]
pub(crate) struct Rewrite {
    /// Repository-relative.
    pub(crate) path: String,
    /// Its bytes before the fix; `None`: it did not exist.
    pub(crate) before: Option<Vec<u8>>,
}

impl Done {
    pub(crate) fn of(run: RuleRun) -> Done {
        Done {
            run,
            notes: Vec::new(),
            partial: None,
            rewrote: Vec::new(),
            formatted: Vec::new(),
            rerun: None,
            reports: None,
        }
    }

    /// A part of it was not checked, as `note` says.
    pub(crate) fn unfinished(&mut self, note: Note) {
        self.partial.get_or_insert_with(|| note.text.clone());
        self.notes.push(note);
    }

    pub(crate) fn skipped(skip: Skip) -> Done {
        Done::of(RuleRun::Skipped(skip))
    }
}

/// A finding of `rule` about `path` (repository-relative) at `line`, `None` for the whole file.
pub(crate) fn finding_at(rule: &RuleId, severity: Severity, path: &str, line: Option<u32>, message: String) -> Finding {
    let location = match line {
        Some(l) => Location::line(path, l),
        None => Location::file(path),
    };
    Finding::new(rule.clone(), severity, message).at(location)
}

/// The severity a match of an enforcement of `rule` has before the run's policy: its rule's (04.15).
pub(crate) fn rule_severity(rule: &Rule) -> Severity {
    match rule.severity {
        forge_packs::model::items::Severity::Advice => Severity::Advice,
        forge_packs::model::items::Severity::Error | forge_packs::model::items::Severity::AdviceInTurn => {
            Severity::Error
        }
    }
}

/// Whether `bytes` read as binary (04.31: they hold a NUL byte).
pub(crate) fn is_binary(bytes: &[u8]) -> bool {
    bytes.contains(&0)
}

/// Runs one job. One that breaks is Forge's failure, which its rule says and the others go on without (08.33).
pub(crate) fn run(exec: &Exec<'_>, job: &Job<'_>) -> Done {
    if forge_core::world::interrupt::requested() {
        return Done::of(RuleRun::NotDue);
    }
    let work = std::panic::AssertUnwindSafe(|| perform(exec, job));
    std::panic::catch_unwind(work).unwrap_or_else(|_| {
        Done::of(RuleRun::Ran(Ran::Failed(action::failure(job, "Forge broke while it ran this check".to_owned()))))
    })
}

fn perform(exec: &Exec<'_>, job: &Job<'_>) -> Done {
    match job.work {
        Work::Grep(g) => pattern::grep(exec, job, g),
        Work::AstGrep(a, types) => astgrep::run(exec, job, a, types),
        Work::Rewrite(a, types) => astgrep::rewrite(exec, job, a, types),
        Work::Run { check, mode, voice } => action::run_check(exec, job, check, mode, voice),
        Work::Settings(s) => settings::run(exec, job, s),
        Work::Files(f) => files::run(exec, job, f),
        Work::Fix(f) => action::fix(exec, job, f),
        Work::Decided => Done::of(RuleRun::NotDue),
    }
}

/// The candidates of a job, each with `origin`.
pub(crate) fn candidates(findings: Vec<Finding>, origin: impl Fn(&Finding) -> Origin) -> Vec<Candidate> {
    findings
        .into_iter()
        .map(|f| {
            let o = origin(&f);
            Candidate { finding: f, origin: o }
        })
        .collect()
}

/// Drops each candidate whose key one of `before` matches, one for one (never by line), and gives `kept` each other
/// one with its key: the base comparison of both a phase's run (08.43) and keyed findings (06.83, 08.71).
pub(crate) fn drop_seen<C>(
    cands: &mut Vec<C>,
    before: impl IntoIterator<Item = String>,
    mut key: impl FnMut(&C) -> Option<String>,
    mut kept: impl FnMut(&mut C, Option<&String>),
) {
    let mut was: BTreeMap<String, usize> = BTreeMap::new();
    for k in before {
        *was.entry(k).or_default() += 1;
    }
    cands.retain_mut(|c| {
        let k = key(c);
        if let Some(n) = k.as_ref().and_then(|k| was.get_mut(k)).filter(|n| **n > 0) {
            *n -= 1;
            return false;
        }
        kept(c, k.as_ref());
        true
    });
}
