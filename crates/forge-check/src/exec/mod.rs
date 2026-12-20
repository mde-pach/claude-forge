//! The executors: one per enforcement kind (patterns, runs and their actions, keys, files) and the fix. Each takes
//! a prepared [`Job`] and gives what became of it as a value ([`Done`]); none decides by the kind of run (the run
//! policy is read through its fields) and none touches the plan, so jobs run on any thread.

pub(crate) mod action;
pub(crate) mod astgrep;
pub(crate) mod files;
pub(crate) mod filter;
pub(crate) mod keys;
pub(crate) mod pattern;
pub(crate) mod records;
pub(crate) mod shell;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use forge_core::ids::RuleId;
use forge_core::output::{Finding, Location, Note, Severity};
use forge_core::world::World;
use forge_core::world::home::RepoId;
use forge_packs::Catalog;
use forge_packs::model::files::FilesCheck;
use forge_packs::model::grep::Grep;
use forge_packs::model::items::{Action, AstGrep, Fix, Rule, RunCheck};
use forge_packs::model::keys::Keys;
use forge_sdk::action::{ActionRequest, ActionResponse};
use serde_json::Value;

use crate::change::Coverage;
use crate::outcome::{Candidate, Origin, Part, RuleRun, Skip};
use crate::policy::{RunPolicy, Step, Trigger};
use crate::tools::Tools;

/// The engine functions (04.72), under the one contract of engine functions and pack extensions (08.56): the
/// composition root gives them.
pub trait EngineFunctions: Sync {
    /// Calls `function` (its name as written) with `request`.
    fn call(&self, function: &str, request: &ActionRequest, ports: &forge_sdk::Ports<'_>) -> ActionResponse;
}

/// What every job of a run shares: read-only, so jobs run concurrently.
#[derive(Clone)]
pub(crate) struct Exec<'a> {
    /// The tree the actions run in: the repository, or a copy of its base tree (08.44).
    pub(crate) root: &'a Path,
    /// The repository itself (paths of candidates are its).
    pub(crate) repo: &'a Path,
    /// The variables a shell action sets there (a base tree copy's environments, 08.44).
    pub(crate) env: &'a [(String, std::ffi::OsString)],
    pub(crate) coverage: &'a Coverage,
    pub(crate) policy: &'a RunPolicy,
    pub(crate) trigger: Trigger,
    pub(crate) tools: &'a dyn Tools,
    pub(crate) world: &'a World,
    pub(crate) functions: &'a dyn EngineFunctions,
    /// The manifests' declared dependencies, read from texts (04.72).
    pub(crate) manifests: crate::manifest::Manifests<'a>,
    pub(crate) catalog: &'a Catalog,
    /// The run scratch directory (08.63).
    pub(crate) scratch: &'a Path,
    /// The repository's id: its state holds the rules' state directories (04.131).
    pub(crate) repo_id: &'a RepoId,
    /// When the run's budget ends.
    pub(crate) deadline: Instant,
    /// The run's type services (a rule's `where`, 04.27).
    pub(crate) types: &'a crate::types::RunTypes,
    /// The outputs of shared readers' operations, run once per run (06.72).
    pub(crate) shared: &'a SharedRuns,
    /// At a base its server is asked at (06.156): the files read as their base texts. A served operation is then
    /// only answered by its server.
    pub(crate) overlay: Option<&'a [forge_sdk::types::Overlaid]>,
}

/// The operations whose reader is `shared`, each run once per run for the same invocation (06.72): every
/// enforcement that reads it gets the same output.
#[derive(Debug, Default)]
pub(crate) struct SharedRuns {
    outcomes: std::sync::Mutex<BTreeMap<String, std::sync::Arc<std::sync::OnceLock<forge_tools::OpOutcome>>>>,
    /// The tool runs several units share (08.67), each performed once.
    performed: std::sync::Mutex<BTreeMap<String, std::sync::Arc<std::sync::OnceLock<action::Performed>>>>,
}

impl SharedRuns {
    /// The outcome of the invocation `key`: run by `run` the first time it is asked for, then the same.
    pub(crate) fn outcome(&self, key: String, run: impl FnOnce() -> forge_tools::OpOutcome) -> forge_tools::OpOutcome {
        let cell = {
            let mut map = self.outcomes.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            std::sync::Arc::clone(map.entry(key).or_default())
        };
        cell.get_or_init(run).clone()
    }

    /// The shared tool run `key` (08.67): performed by `run` the first time it is asked for, then the same.
    pub(crate) fn performed(&self, key: String, run: impl FnOnce() -> action::Performed) -> action::Performed {
        let cell = {
            let mut map = self.performed.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            std::sync::Arc::clone(map.entry(key).or_default())
        };
        cell.get_or_init(run).clone()
    }
}

/// Whether a job is the first, in rule-id order, of a step's jobs that call the same tool operation in its unit:
/// that one reports its reader's `once` findings (06.72).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Reads {
    /// The first (or the only) one.
    #[default]
    First,
    /// A later one: its `once` findings were the first one's.
    Again,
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

/// What an action needs of its rule's unit, prepared on the planning thread.
#[derive(Debug, Clone, Default)]
pub(crate) struct UnitData {
    /// The unit, repository-relative (`""`: the root).
    pub(crate) dir: String,
    /// The unit's known facts.
    pub(crate) facts: BTreeMap<String, String>,
    /// Roles the rule's actions name: their files in the unit, repository-relative.
    pub(crate) roles: BTreeMap<String, Vec<String>>,
    /// Those of them whose patterns name nothing (no config here): they hold nothing (04.58).
    pub(crate) unnamed: BTreeSet<String>,
    /// The unit's files, unit-relative, excluded ones left out (for functions and extensions).
    pub(crate) listing: Vec<String>,
    /// The directories of the units of its project: its project root and the root's workspace members,
    /// repository-relative (an `in-set` set read from the workspace's packages).
    pub(crate) project: Vec<String>,
    /// The rule's pack's settings (07.35).
    pub(crate) settings: Option<Value>,
    /// The unit's declared dependencies (a tool run's, 08.45; an extension's request): normalised name → version, by ecosystem.
    pub(crate) dependencies: BTreeMap<String, BTreeMap<String, String>>,
    /// The ids of the rules active in the run for the unit (08 Formats, "Action request"), sorted.
    pub(crate) active_rules: Vec<RuleId>,
    /// The packs active in the unit, sorted.
    pub(crate) active_packs: Vec<String>,
}

impl UnitData {
    /// A repository path as the unit's actions see it (08.25).
    pub(crate) fn relative(&self, path: &str) -> String {
        if self.dir.is_empty() || Path::new(path).is_absolute() {
            return path.to_owned();
        }
        path.strip_prefix(&format!("{}/", self.dir)).map_or_else(|| path.to_owned(), str::to_owned)
    }

    /// A unit-relative path as the repository's.
    pub(crate) fn repo_path(&self, path: &str) -> String {
        if self.dir.is_empty() || Path::new(path).is_absolute() {
            path.to_owned()
        } else {
            format!("{}/{path}", self.dir)
        }
    }
}

/// What a `run` job runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActionMode {
    /// The `whole` action.
    Whole,
    /// The `files` action, on the job's files.
    Files,
}

impl ActionMode {
    /// The action a `run` job of this mode runs.
    pub(crate) fn action(self, check: &RunCheck) -> &Action {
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
    /// An `ast-grep` enforcement, with its language's grammar and the language its type service answers for
    /// (`serve.types.language`; `None`: no tool serves its types).
    AstGrep(&'c AstGrep, &'c str, Option<&'c str>),
    /// A `run` enforcement's action.
    Run {
        /// The enforcement.
        check: &'c RunCheck,
        /// Which action.
        mode: ActionMode,
        /// How its output is taken.
        voice: Voice,
    },
    /// A `keys` enforcement.
    Keys(&'c Keys),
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
    pub(crate) unit: UnitData,
    pub(crate) part: Part,
    pub(crate) step: Step,
    pub(crate) work: Work<'c>,
    /// The judged files, repository-relative (absolute outside the repository): changed and in scope, or every file
    /// in scope in the full report.
    pub(crate) files: Vec<String>,
    /// Which diagnostics of its tool are candidates.
    pub(crate) codes: Codes,
    /// Whether it reports its reader's `once` findings.
    pub(crate) reads: Reads,
    /// The run it shares with the same rule's jobs in other units (08.67): one run from their common directory.
    pub(crate) shared: Option<SharedRun>,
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
    pub(crate) leader: UnitData,
    /// The files a tool run is given when units under `dir` run apart: the judged units' own (08.67); empty: none.
    pub(crate) files: Vec<String>,
    /// The files of every judged unit: the run's own (a reader taking the rule's files reads them), which an
    /// extension's run is also given.
    pub(crate) judged: Vec<String>,
}

impl SharedRun {
    /// The unit a repository path is in: the deepest of the run's units holding it.
    pub(crate) fn owner(&self, path: &str) -> Option<&str> {
        let under = |u: &&String| u.is_empty() || path == u.as_str() || path.starts_with(&format!("{u}/"));
        let deepest = self.units.iter().chain(&self.apart).filter(under).max_by_key(|u| u.len())?;
        self.units.contains(deepest).then_some(deepest.as_str())
    }
}

/// Which diagnostics of a `run` job's tool are candidates (08.26).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Codes {
    /// Every one its reader reads.
    Every,
    /// Only these codes' (a scratch run: the codes scratch rules switch on); Forge's configuration of the tool
    /// is built from them.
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
    /// The files a fix changed (they are part of the change from now on, 08.34).
    pub(crate) rewrote: Vec<Rewrite>,
    /// The files its silent action rewrote in place (an after-edit run's formatter, 08.24), and what rewrote them:
    /// its tool, else its rule.
    pub(crate) formatted: Vec<(String, String)>,
    /// Its candidates' attribution keys, when its reader compares with a run on the base (06.83).
    pub(crate) rerun: Option<Rerun>,
}

/// The attribution keys of a run's candidates, in their order (`None`: not keyed, it stays), and what a candidate
/// about a file the base did not have becomes (06.83).
#[derive(Debug, Clone)]
pub(crate) struct Rerun {
    pub(crate) keys: Vec<Option<String>>,
    pub(crate) no_base: forge_tools::read::NoBase,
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
        Done { run, notes: Vec::new(), rewrote: Vec::new(), formatted: Vec::new(), rerun: None }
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

/// Runs one job.
pub(crate) fn run(exec: &Exec<'_>, job: &Job<'_>) -> Done {
    if forge_core::world::interrupt::requested() {
        return Done::of(RuleRun::NotDue);
    }
    match job.work {
        Work::Grep(g) => pattern::grep(exec, job, g),
        Work::AstGrep(a, grammar, types) => astgrep::run(exec, job, a, grammar, types),
        Work::Run { check, mode, voice } => action::run_check(exec, job, check, mode, voice),
        Work::Keys(k) => keys::run(exec, job, k),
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
/// one with its key: the base comparison of both a phase's run (08.43) and a keyed reader (06.83).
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
