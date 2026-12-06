//! A run (chapter 08): the change and its base, the rule runs of each step in order, attribution, the disposition of
//! every candidate, and the run result. The one entry point for forge-hooks (after edit, turn end) and forge-app /
//! forge-cli (`forge check` and its variants, the pre-commit check).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

use forge_core::ids::RuleId;
use forge_core::output::{Note, NoteKind, NoteSubject, Output};
use forge_core::world::World;
use forge_core::world::git::GitRepo;
use forge_model::{
    Decisions, EnforcementHere, FactValue, Gate, Judge, Machine, Plan, ProjectFacts, RuleInUnit, ScopePath, UnitId,
};
use forge_packs::Catalog;
use forge_packs::ids::PackId;
use forge_packs::model::Owner;
use forge_packs::model::files::FilesCheck;
use forge_packs::model::grep::Grep;
use forge_packs::model::items::{
    Action, AstGrep, BaseRef, Enforcement, FilesVia, PatternMode, Phase, Rule, RunCheck, Scratch as ScopeScratch,
    Severity as RuleSeverity,
};
use forge_packs::model::keys::Keys;
use forge_packs::model::support::RoleMarker;
use forge_packs::model::values::{FilePattern, FilePatterns, Polarity};
use forge_sdk::Registry;
use rayon::iter::{IntoParallelRefIterator as _, ParallelIterator as _};
use serde_json::Value;

use crate::change::{Coverage, Ground, Request};
use crate::error::CheckError;
use crate::exec::{
    self, ActionMode, Codes, Done, EngineFunctions, Exec, Job, Reads, SharedRuns, UnitData, Voice, Work,
};
use crate::outcome::{Candidate, Origin, Part, Ran, RuleRun, RuleRunRecord, Skip};
use crate::policy::{
    AdviceRules, AfterFailure, BaseComparison, BranchBase, Elsewhere, Fixes, InEdit, PhaseMode, Relative, RuleSet,
    RunPolicy, RunStatus, Step, StepTime, Trigger, TriggerPolicy, traits,
};
use crate::scratch::Scratch;
use crate::settle::{AdviceLedger, Disposition, Dispositions, RunCandidates, Settlement};
use crate::tools::Tools;
use crate::writes::Unstaged;

/// Everything a run reads: the plan and decisions it judges with, and the ports it acts through.
pub struct Check<'a, 'f, 'c> {
    /// The plan (rules, their units, gates and enforcements in effect).
    pub plan: &'a Plan<'f, 'c>,
    /// `forge.yaml`'s and the person's decisions (accept entries).
    pub decisions: &'a Decisions<'c>,
    /// Pack settings from `forge.yaml` (07.35).
    pub settings: &'a BTreeMap<PackId, Value>,
    /// The tools the actions run.
    pub tools: &'a dyn Tools,
    /// The pack extensions compiled into this Forge.
    pub registry: &'a Registry,
    /// The engine functions.
    pub functions: &'a dyn EngineFunctions,
    /// The ecosystems' code, to read manifests at two moments (04.79).
    pub code: &'a (dyn forge_model::EcosystemCode + Sync),
    /// The world (processes, clock, git).
    pub world: &'a World,
    /// This machine, for deferred gates.
    pub machine: &'a dyn Machine,
    /// The repository.
    pub git: &'a GitRepo,
    /// `<state>/<repo-id>/`: the run's scratch directory and the rules' state directories go under it.
    pub repo_state: &'a Path,
    /// Only these rules (`forge check --rules`); `None`: every rule the policy runs.
    pub only: Option<&'a BTreeSet<RuleId>>,
    /// The advice already shown this turn (09).
    pub ledger: &'a AdviceLedger,
}

impl std::fmt::Debug for Check<'_, '_, '_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Check").field("root", &self.git.root()).finish_non_exhaustive()
    }
}

/// What a run gives (08 Definitions: the run result).
#[derive(Debug, Clone)]
pub struct RunResult {
    /// Its trigger.
    pub trigger: Trigger,
    /// Its status, after the policy's last row.
    pub status: RunStatus,
    /// The findings the agent or person reads, and the notes.
    pub output: Output,
    /// Every candidate, settled.
    pub settlement: Settlement,
    /// Every rule run.
    pub rule_runs: Vec<RuleRunRecord>,
    /// The rules counted as checked (08.32).
    pub checked: BTreeSet<RuleId>,
    /// The rules whose every enforcement was not applicable (08.28).
    pub not_applicable: BTreeSet<RuleId>,
    /// The files fixes changed (they are the agent's change from now on).
    pub rewrote: Vec<String>,
    /// Each rule with a shown finding that has a hint, and its hint, in the order the rules' findings are shown:
    /// the agent reads it once, after the rule's findings (04.18, 04.19).
    pub hints: Vec<(RuleId, String)>,
    /// Where each step spent its time.
    pub timings: Vec<(Step, Duration)>,
}

impl RunResult {
    /// The exit code of `forge check` (08.62).
    pub fn exit_code(&self) -> i32 {
        self.status.exit_code()
    }

    /// The result of a run that could not run: `not-run`, the reason as its note.
    pub fn not_run(trigger: Trigger, why: &CheckError) -> RunResult {
        let mut output = Output::default();
        output.note(Note::new(NoteKind::ForgeFailure, why.to_string()));
        RunResult {
            trigger,
            status: RunStatus::NotRun,
            output,
            settlement: Settlement::default(),
            rule_runs: Vec::new(),
            checked: BTreeSet::new(),
            not_applicable: BTreeSet::new(),
            rewrote: Vec::new(),
            hints: Vec::new(),
            timings: Vec::new(),
        }
    }
}

/// The note of a rule whose every enforcement was not applicable (08.28).
const NOT_APPLICABLE: &str =
    "not applicable to the whole project: it holds what a change does, against what was there before";

/// Whether `path` (repository-relative) matches a `when_changed` or `config_files` list in `unit`.
fn matches_patterns(facts: &ProjectFacts<'_>, patterns: &FilePatterns, unit_dir: &str, path: &str) -> bool {
    let rel = if unit_dir.is_empty() { path } else { path.strip_prefix(&format!("{unit_dir}/")).unwrap_or(path) };
    let mut hit = false;
    for e in patterns.entries() {
        let (polarity, m) = match e {
            FilePattern::Glob { polarity, glob, anchor } => {
                let p = match anchor {
                    forge_packs::model::values::Anchor::Repository => path,
                    forge_packs::model::values::Anchor::Unit => rel,
                };
                (*polarity, glob.is_match(p))
            }
            FilePattern::Role { polarity, role } => {
                (*polarity, facts.roles().get(role).is_some_and(|r| r.matches(facts.files(), facts.units(), path)))
            }
        };
        if m {
            hit = polarity == Polarity::Include;
        }
    }
    hit
}

/// The rule's pack, when an active pack owns it.
fn pack_of(rule: &Rule) -> Option<&PackId> {
    match &rule.provenance.owner {
        Owner::Pack(p) => Some(p),
        Owner::Project => None,
    }
}

/// The `{role:x}` placeholders of a shell script.
fn shell_roles(script: &str) -> impl Iterator<Item = &str> {
    script.split("{role:").skip(1).filter_map(|s| s.split_once('}').map(|(r, _)| r))
}

/// Whether the rule's actions, `keys` or `files` enforcements read the unit's roles, facts and listing.
fn needs_unit_data(rule: &Rule) -> bool {
    rule.actions().any(|a| !matches!(a, Action::Tool { .. })) || rule.enforce.iter().any(Enforcement::reads_unit_data)
}

/// Where a run's jobs execute: the same for every step.
struct Seat<'e> {
    root: &'e Path,
    scratch: &'e Path,
    policy: &'e RunPolicy,
    trigger: Trigger,
    deadline: std::time::Instant,
    types: &'e crate::types::RunTypes<'e>,
    shared: &'e SharedRuns,
}

/// What the steps gave.
struct Steps<'c> {
    planned: Vec<Planned<'c>>,
    timings: Vec<(Step, Duration)>,
}

/// A planned job and where it belongs.
struct Planned<'c> {
    job: Job<'c>,
    /// Its result, once known (prepared as not-due, skipped, not-applicable, or after it ran).
    done: Option<Done>,
    /// The unit, as the plan names it.
    unit: UnitId,
    /// Whether it judges the change since branch-start (`base: branch` in a run whose policy says so, 08.15).
    on_branch: bool,
}

impl<'f, 'c> Check<'_, 'f, 'c> {
    fn facts(&self) -> &'f ProjectFacts<'c> {
        self.plan.facts()
    }

    fn catalog(&self) -> &'c Catalog {
        self.facts().catalog()
    }

    /// Runs `request`. A run that cannot run is `Err` (its status `not-run`, 08.3, 08.9, 08.37).
    pub fn run(&self, request: &Request) -> Result<RunResult, CheckError> {
        let trigger = request.trigger();
        let policy = trigger.policy();
        let root = self.git.root().to_path_buf();
        let run_id = format!("{}-{}", std::process::id(), self.world.clock.since_epoch().as_nanos());
        let scratch = Scratch::create(self.repo_state, &run_id)?;
        let guard = matches!(request, Request::Commit).then(|| forge_core::world::interrupt::Guard::start(self.world));
        let unstaged = match request {
            Request::Commit => Some(Unstaged::set_aside(self.git)?),
            _ => None,
        };
        let result = self.judge(request, &policy, &root, scratch.path());
        let interrupted = guard.is_some() && forge_core::world::interrupt::requested();
        let restored = unstaged.map_or(Ok(()), |u| u.restore(self.git));
        drop(guard);
        if interrupted {
            restored?;
            return Err(CheckError::Interrupted);
        }
        let mut result = result?;
        if let Err(e) = restored {
            result.status = RunStatus::NotRun;
            result.output.note(Note::new(NoteKind::ForgeFailure, e.to_string()));
        }
        Ok(result)
    }

    /// The view every job of a step shares, over `coverage`.
    fn exec<'e>(&'e self, seat: &Seat<'e>, coverage: &'e Coverage) -> Exec<'e> {
        Exec {
            root: seat.root,
            repo: seat.root,
            env: &[],
            coverage,
            policy: seat.policy,
            trigger: seat.trigger,
            tools: self.tools,
            world: self.world,
            registry: self.registry,
            functions: self.functions,
            manifests: crate::manifest::Manifests { catalog: self.catalog(), code: self.code },
            catalog: self.catalog(),
            scratch: seat.scratch,
            rules_state: self.repo_state.join("rules"),
            deadline: seat.deadline,
            types: seat.types,
            shared: seat.shared,
        }
    }

    fn judge(
        &self,
        request: &Request,
        policy: &RunPolicy,
        root: &Path,
        scratch: &Path,
    ) -> Result<RunResult, CheckError> {
        let facts = self.facts();
        let excluded = |p: &str| facts.is_marked(RoleMarker::Excluded, p);
        let ground = Ground { root, git: self.git, scratch, excluded: &excluded };
        let mut coverage = ground.coverage(request)?;
        let branch = self.branch_coverage(policy, &ground, &coverage)?;
        let mut planned = self.prepare(policy, &coverage, branch.as_ref().and_then(|b| b.as_ref().ok()));
        let deadline = std::time::Instant::now() + policy.budget;
        let types = crate::types::RunTypes::new(self.world, root);
        let shared = SharedRuns::default();
        let seat = Seat { root, scratch, policy, trigger: request.trigger(), deadline, types: &types, shared: &shared };
        if let Coverage::Change(change) = &mut coverage {
            let whole = Coverage::Change(change.clone());
            let formatted = self.formatted_added(&self.exec(&seat, &whole), change);
            for (path, lines) in formatted {
                change.added.insert(path, lines);
            }
        }
        let base_tree = std::cell::OnceCell::new();
        let branch_tree = std::cell::OnceCell::new();
        let mut timings = Vec::new();
        let mut stopped = false;
        let mut needed = BTreeSet::new();
        for step in Step::ORDER {
            let indices: Vec<usize> =
                (0..planned.len()).filter(|i| planned[*i].job.step == step && planned[*i].done.is_none()).collect();
            if indices.is_empty() {
                continue;
            }
            if policy.step(step) != StepTime::InOrder || stopped || forge_core::world::interrupt::requested() {
                for i in indices {
                    planned[i].done = Some(Done::of(RuleRun::NotDue));
                }
                continue;
            }
            let started = std::time::Instant::now();
            let judged = (&coverage, branch.as_ref(), (&base_tree, &branch_tree));
            needed.extend(self.run_step_groups(&seat, judged, &mut planned, &indices));
            timings.push((step, std::time::Instant::now().saturating_duration_since(started)));
            if let Coverage::Change(change) = &mut coverage {
                for i in &indices {
                    for r in planned[*i].done.as_ref().map(|d| d.rewrote.as_slice()).unwrap_or_default() {
                        crate::change::take_in(change, root, &r.path, r.before.as_deref())?;
                    }
                }
            }
            if policy.after_failure == AfterFailure::Stop && self.step_blocks(policy, &planned, &indices) {
                stopped = true;
            }
        }
        fixes_needed(&mut planned, &needed);
        if let (Some(Err(why)), Some(run)) = (&branch, coverage.change()) {
            let text = format!("compared with {} instead of the branch's start: {why}", run.base.label());
            branch_stood_in(&mut planned, &text);
        }
        Ok(self.finish(policy, request.trigger(), &coverage, Steps { planned, timings }))
    }

    /// Runs a step's jobs (08.15): those judging the run's change against it, those judging the branch's against
    /// the branch's (the run's own where the branch's could not be had); each result maps its findings to the
    /// changes and compares with the base; a branch job keeps only what the run's own change touches. Returns the
    /// rules whose fix is needed (04.80).
    fn run_step_groups(
        &self,
        seat: &Seat<'_>,
        (coverage, branch, (base_tree, branch_tree)): (
            &Coverage,
            Option<&Result<Coverage, String>>,
            (&BaseTreeCell, &BaseTreeCell),
        ),
        planned: &mut [Planned<'c>],
        indices: &[usize],
    ) -> BTreeSet<(RuleId, UnitId)> {
        let mut needed = BTreeSet::new();
        let (on_run, on_branch): (Vec<usize>, Vec<usize>) = indices.iter().partition(|i| !planned[**i].on_branch);
        let judged = match branch {
            Some(Ok(b)) => b,
            _ => coverage,
        };
        for (group, cov, tree) in [(&on_run, coverage, base_tree), (&on_branch, judged, branch_tree)] {
            if group.is_empty() {
                continue;
            }
            let exec = self.exec(seat, cov);
            self.run_step(&exec, planned, group, &mut needed);
            for &i in group {
                if let Some(mut done) = planned[i].done.take() {
                    mapped_are_the_changes(&planned[i].job, &mut done);
                    self.compare_with_base(&exec, tree, &planned[i].job, &mut done);
                    planned[i].done = Some(done);
                }
            }
        }
        if let Some(run) = coverage.change() {
            for &i in &on_branch {
                if let Some(done) = planned[i].done.as_mut() {
                    only_the_runs(run, done);
                }
            }
        }
        needed
    }

    /// The change `base: branch` enforcements judge, where the run policy compares them with branch-start and the
    /// plan has one (08.15–08.18): the branch's change, or why the run's own change stands in.
    fn branch_coverage(
        &self,
        policy: &RunPolicy,
        ground: &Ground<'_>,
        coverage: &Coverage,
    ) -> Result<Option<Result<Coverage, String>>, CheckError> {
        let Some(run) = coverage.change() else {
            return Ok(None);
        };
        let wanted = policy.branch_base == BranchBase::BranchStart
            && self
                .plan
                .rules()
                .filter(|r| !r.units.is_empty())
                .any(|r| r.rule.enforce.iter().any(|e| e.base() == Some(BaseRef::Branch)));
        if !wanted {
            return Ok(None);
        }
        Ok(Some(ground.branch_change(run)?.map(Coverage::Change)))
    }

    /// 08.43, 08.44: a `run` whose diagnostics name only unchanged files, in a run whose policy compares them with
    /// the base, runs again on a copy of the base tree; only its new output counts (`caused-elsewhere`). Without a
    /// copy (it cannot be made or run there), the stated candidates count, with the note.
    fn compare_with_base(&self, exec: &Exec<'_>, tree: &BaseTreeCell, job: &Job<'c>, done: &mut Done) {
        let Work::Run { check, .. } = job.work else {
            return;
        };
        if done.rerun.is_some() {
            self.compare_keyed(exec, tree, job, done);
            return;
        }
        let comparison = traits(check.phase).elsewhere;
        let RuleRun::Ran(Ran::Found(cands)) = &mut done.run else {
            return;
        };
        if exec.policy.elsewhere != Elsewhere::ComparedWithBase
            || comparison == BaseComparison::None
            || cands.is_empty()
            || !cands.iter().all(|c| c.origin == Origin::InUnchangedFile)
        {
            return;
        }
        let Some(change) = exec.coverage.change() else {
            return;
        };
        let about = NoteSubject::Rule(job.rule.id.clone());
        let base = change.base.label();
        let rerun = self.rerun_at_base(exec, tree, change, job).and_then(|d| match d.run {
            RuleRun::Ran(Ran::Found(b)) => Ok(b),
            RuleRun::Skipped(skip) => {
                Err(skip.note(&job.rule.id).map_or_else(|| "it did not run there".to_owned(), |n| n.text))
            }
            RuleRun::Ran(_) | RuleRun::NotDue | RuleRun::NotApplicable => Ok(Vec::new()),
        });
        match rerun {
            Ok(before) => {
                let key = |c: &Candidate| Some(compared(comparison, &c.finding));
                exec::drop_seen(cands, before.iter().filter_map(key), key, |c, _| c.origin = Origin::CausedElsewhere);
                if cands.is_empty() {
                    done.notes.push(
                        Note::new(
                            NoteKind::NotApplicable,
                            format!("ok for this change: what it reports was already there at {base}"),
                        )
                        .about(about),
                    );
                    done.run = RuleRun::Ran(Ran::Clean);
                }
            }
            Err(why) => {
                let counts = if comparison == BaseComparison::Diagnostics {
                    "only those in the changed files count"
                } else {
                    "all of it counts"
                };
                done.notes.push(not_compared(change, job, &why, counts));
                if comparison == BaseComparison::Diagnostics {
                    done.run = RuleRun::Ran(Ran::Clean);
                } else {
                    for c in cands.iter_mut() {
                        c.origin = Origin::CausedElsewhere;
                    }
                }
            }
        }
    }

    /// The run's copy of the base tree (08.44), made the first time a comparison needs it.
    fn base_tree<'t>(
        &self,
        exec: &Exec<'_>,
        tree: &'t std::cell::OnceCell<Result<crate::base_tree::BaseTree, String>>,
        change: &crate::change::Change,
    ) -> &'t Result<crate::base_tree::BaseTree, String> {
        tree.get_or_init(|| {
            let facts = self.facts();
            let tool_cache = |p: &str| facts.is_marked(RoleMarker::ToolCache, p);
            let sdk = forge_tools::sdk::PackTools::new(self.tools.specs(), self.tools.runner(), std::iter::empty());
            let ground = crate::base_tree::Ground {
                git: self.git,
                catalog: self.catalog(),
                registry: self.registry,
                world: self.world,
                tools: &sdk,
                tool_cache: &tool_cache,
            };
            ground.build(change, &exec.scratch.join("base-tree"))
        })
    }

    /// 06.83: a run whose reader keys its findings (`attribute.rerun`) runs again on the base tree in a run whose
    /// policy compares with the base, and drops what the base also gave, by key; without that run (another policy, or
    /// no copy) every candidate stays, with the note when the copy failed.
    fn compare_keyed(&self, exec: &Exec<'_>, tree: &BaseTreeCell, job: &Job<'c>, done: &mut Done) {
        let Some(change) = exec.coverage.change() else {
            return;
        };
        let found = matches!(&done.run, RuleRun::Ran(Ran::Found(c)) if !c.is_empty());
        if !found || exec.policy.elsewhere != Elsewhere::ComparedWithBase {
            exec::action::attribute_by_key(done, None, change);
            return;
        }
        match self.rerun_at_base(exec, tree, change, job) {
            Ok(before) => exec::action::attribute_by_key(done, Some(&before), change),
            Err(why) => {
                done.notes.push(not_compared(change, job, &why, "all of it counts"));
                exec::action::attribute_by_key(done, None, change);
            }
        }
    }

    /// The job run again on the run's copy of the base tree (08.44), or why it could not be.
    fn rerun_at_base(
        &self,
        exec: &Exec<'_>,
        tree: &BaseTreeCell,
        change: &crate::change::Change,
        job: &Job<'c>,
    ) -> Result<Done, String> {
        let Work::Run { check, mode, voice } = job.work else {
            return Err("it is not a run".to_owned());
        };
        let tree = self.base_tree(exec, tree, change).as_ref().map_err(Clone::clone)?;
        if !tree.env.is_empty() && matches!(mode.action(check), Action::Tool { .. }) {
            return Err(format!(
                "its environment needs {} set, which a tool operation cannot be given",
                tree.env.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", ")
            ));
        }
        let at_base = Exec { root: &tree.dir, env: &tree.env, ..exec.clone() };
        let mut base_job = job.clone();
        base_job.files.retain(|f| keeps_absent(check, mode) || tree.dir.join(f).exists());
        Ok(exec::action::run_check(&at_base, &base_job, check, mode, voice))
    }

    /// 08.13: each changed file with a base copy, where a `run` in its scope has `format_stdin`, counts as added
    /// only the lines added against both its base copy and that copy formatted by the filter(s); a filter that is
    /// missing, fails or prints nothing leaves the plain comparison.
    fn formatted_added(
        &self,
        exec: &Exec<'_>,
        change: &crate::change::Change,
    ) -> Vec<(String, Vec<crate::change::Lines>)> {
        let facts = self.facts();
        let mut out = Vec::new();
        for path in change.existing.iter().filter(|p| change.in_base.contains(*p)) {
            let Some(copy) = change.base_copy(path) else {
                continue;
            };
            let Ok(mut text) = std::fs::read(&copy) else {
                continue;
            };
            let mut filters: Vec<(Job<'c>, &Action)> = Vec::new();
            for pr in self.plan.rules() {
                for ru in pr.units.iter().filter(|u| u.scope.contains(facts, ScopePath::Repository(path))) {
                    for e in &pr.rule.enforce {
                        let Some(r) = e.run() else { continue };
                        let Some(action) = &r.format_stdin else {
                            continue;
                        };
                        let job = Job {
                            rule: pr.rule,
                            unit: UnitData { dir: facts.units().get(ru.unit).dir().to_owned(), ..UnitData::default() },
                            part: Part::Fix,
                            step: Step::Phase(r.phase),
                            work: Work::Decided,
                            files: vec![path.clone()],
                            codes: Codes::Every,
                            reads: Reads::First,
                        };
                        filters.push((job, action));
                    }
                }
            }
            if filters.is_empty() {
                continue;
            }
            let mut ok = true;
            for (job, action) in &filters {
                match exec::filter::format_copy(exec, job, action, path, &text) {
                    Some(t) => text = t,
                    None => {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok {
                continue;
            }
            let Ok(now) = std::fs::read(exec.root.join(path)) else {
                continue;
            };
            let against_formatted = crate::change::added_lines(Some(&text), &now);
            let plain = change.added.get(path).cloned().unwrap_or_default();
            out.push((path.clone(), crate::change::intersect(&plain, &against_formatted)));
        }
        out
    }

    /// Runs one step's jobs: fixes and rewriting actions alone, in rule-id order, then the rest concurrently, at
    /// most one per core (08.21, 08.35, 08.39). Where fixes are not applied, a rule whose fix's `check` failed goes
    /// into `needed`, and its enforcements are not run (04.80).
    fn run_step(
        &self,
        exec: &Exec<'_>,
        planned: &mut [Planned<'c>],
        indices: &[usize],
        needed: &mut BTreeSet<(RuleId, UnitId)>,
    ) {
        let alone = |j: &Job<'_>| {
            matches!(j.work, Work::Fix(_))
                || matches!(j.work, Work::Run { check, .. } if check.phase == Phase::Format)
                || (exec.policy.rewrites == crate::policy::Rewrites::Restored
                    && matches!(j.work, Work::Run { mode: ActionMode::Files, .. }))
        };
        // 06.72: of the jobs calling one tool operation in one unit, the first in rule-id order reports `once` findings.
        let mut callers: BTreeSet<(String, String)> = BTreeSet::new();
        for &i in indices {
            let job = &mut planned[i].job;
            let Work::Run { check, mode, .. } = job.work else {
                continue;
            };
            if let Action::Tool { tool, op, args } = mode.action(check) {
                let call = format!("{tool} {op} {}", args.join(" "));
                job.reads = if callers.insert((job.unit.dir.clone(), call)) { Reads::First } else { Reads::Again };
            }
        }
        let first: Vec<usize> = indices.iter().copied().filter(|i| alone(&planned[*i].job)).collect();
        for i in first {
            let done = exec::run(exec, &planned[i].job);
            if exec.policy.fixes == Fixes::Needed
                && matches!(planned[i].job.work, Work::Fix(_))
                && matches!(done.run, RuleRun::Ran(Ran::Found(_)))
            {
                needed.insert((planned[i].job.rule.id.clone(), planned[i].unit));
            }
            planned[i].done = Some(done);
        }
        let mut rest: Vec<usize> = Vec::new();
        for &i in indices {
            if planned[i].done.is_some() {
                continue;
            }
            if needed.contains(&(planned[i].job.rule.id.clone(), planned[i].unit)) {
                planned[i].done = Some(Done::of(RuleRun::NotDue));
            } else {
                rest.push(i);
            }
        }
        let jobs: Vec<&Job<'c>> = rest.iter().map(|i| &planned[*i].job).collect();
        let results: Vec<Done> = jobs
            .par_iter()
            .map(|job| {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| exec::run(exec, job))).unwrap_or_else(|_| {
                    let mut d = Done::of(RuleRun::Ran(Ran::Clean));
                    d.notes.push(
                        Note::new(NoteKind::ForgeFailure, format!("{}: the check broke", job.rule.id))
                            .about(NoteSubject::Rule(job.rule.id.clone())),
                    );
                    d
                })
            })
            .collect();
        for (i, done) in rest.into_iter().zip(results) {
            planned[i].done = Some(done);
        }
    }

    /// Every job of the run, in rule-id order: what is not due, skipped or not applicable already decided (08.22,
    /// 08.27–08.29). Each policy decision is one step below: the rules the run takes (`only`, advice skipped,
    /// scratch rules), a unit's gate, then per enforcement whether it is in effect, lint-only, base-relative, and
    /// what its kind runs.
    fn prepare(&self, policy: &RunPolicy, coverage: &Coverage, branch: Option<&Coverage>) -> Vec<Planned<'c>> {
        let judge = self.plan.judge_at_run(self.machine);
        let scratch_codes = self.scratch_codes(policy);
        let mut listings: BTreeMap<UnitId, (Vec<String>, BTreeMap<String, String>)> = BTreeMap::new();
        let mut active: BTreeMap<UnitId, BTreeSet<RuleId>> = BTreeMap::new();
        let mut out = Vec::new();
        for pr in self.plan.rules() {
            if !self.selected(pr.rule) || pr.units.is_empty() || advice_skipped(policy, pr.rule) {
                continue;
            }
            let Some(codes) = scratch_run_codes(policy, pr.rule, &scratch_codes) else {
                continue;
            };
            for ru in &pr.units {
                let gate = gate(&judge, pr.rule, ru);
                if gate.is_none() {
                    active.entry(ru.unit).or_default().insert(pr.rule.id.clone());
                }
                let unit = UnitJobs {
                    rule: pr.rule,
                    ru,
                    files: self.files_in_scope(ru, coverage),
                    deleted: self.deleted_in_scope(ru, coverage),
                    data: self.unit_data(&mut listings, pr.rule, ru.unit),
                    codes: codes.clone(),
                    gate,
                };
                out.extend(self.fix_job(policy, coverage, &unit));
                for (i, here) in ru.enforcements.iter().enumerate() {
                    let at = EnforcementAt { policy, coverage, branch, judge: &judge, part: Part::Enforcement(i) };
                    out.extend(self.enforcement_job(&unit, here, &at));
                }
            }
        }
        for p in &mut out {
            p.job.unit.active_rules = active.get(&p.unit).map(|s| s.iter().cloned().collect()).unwrap_or_default();
        }
        out
    }

    /// Whether the run's rule selection (`--rule`) takes the rule.
    fn selected(&self, rule: &Rule) -> bool {
        self.only.is_none_or(|o| o.contains(&rule.id))
    }

    /// What the job of a unit is handed: its listing, facts and roles when the rule reads them, else its directory.
    fn unit_data(
        &self,
        listings: &mut BTreeMap<UnitId, (Vec<String>, BTreeMap<String, String>)>,
        rule: &Rule,
        unit: UnitId,
    ) -> UnitData {
        let dir = self.facts().units().get(unit).dir().to_owned();
        let mut data = if needs_unit_data(rule) {
            let (listing, facts) = listings.entry(unit).or_insert_with(|| self.unit_listing(unit));
            let (roles, unnamed) = self.roles_for(rule, unit);
            UnitData {
                unnamed,
                dir,
                listing: listing.clone(),
                project: self.project_units(unit),
                facts: facts.clone(),
                roles,
                settings: pack_of(rule).and_then(|p| self.settings.get(p)).cloned(),
                dependencies: BTreeMap::new(),
                active_rules: Vec::new(),
            }
        } else {
            UnitData { dir, ..UnitData::default() }
        };
        // A tool run drops the unresolved imports of declared dependencies (08.45); an extension reads them.
        if rule.actions().any(|a| matches!(a, Action::Tool { .. } | Action::Extension { .. })) {
            data.dependencies = self
                .facts()
                .deps(unit)
                .all()
                .map(|(eco, deps)| {
                    (eco.as_str().to_owned(), deps.iter().map(|(n, d)| (n.clone(), d.version.to_string())).collect())
                })
                .collect();
        }
        data
    }

    /// The rule's fix in a unit (04.80, 08.39): run in its rule's earliest step, before what it fixes is judged;
    /// none where fixes are not applied or the rule runs lint-only.
    fn fix_job(&self, policy: &RunPolicy, coverage: &Coverage, unit: &UnitJobs<'_, 'c>) -> Option<Planned<'c>> {
        let fix = unit.rule.fix.as_ref()?;
        if policy.fixes == Fixes::NotApplied || unit.lint_only() {
            return None;
        }
        let step = unit
            .rule
            .enforce
            .iter()
            .filter_map(Enforcement::step)
            .min_by_key(|st| Step::ORDER.iter().position(|o| o == st))
            .unwrap_or(Step::Phase(Phase::Lint));
        // 04.79: a fix with `when_changed` is due when the change touches one of its files in the unit, read as
        // every other file list is.
        let dir = &unit.data.dir;
        let in_unit = |p: &&String| dir.is_empty() || p.starts_with(&format!("{dir}/"));
        let watched = fix.when_changed.as_ref().is_none_or(|list| {
            coverage
                .change()
                .is_none_or(|c| c.changed.iter().filter(in_unit).any(|p| matches_patterns(self.facts(), list, dir, p)))
        });
        let due = (!unit.files.is_empty() || matches!(coverage, Coverage::Whole(_))) && watched;
        let not_due = (!due).then(|| Done::of(RuleRun::NotDue));
        let job = KindJob { work: Work::Fix(fix), files: unit.files.clone(), done: not_due, on_branch: false };
        Some(unit.planned(Part::Fix, step, job))
    }

    /// One enforcement's job in a unit; none when it runs nothing here (a `tool` enforcement, one not in effect, or
    /// one a lint-only run leaves out).
    fn enforcement_job(
        &self,
        unit: &UnitJobs<'_, 'c>,
        here: &EnforcementHere<'c>,
        at: &EnforcementAt<'_, '_, 'c>,
    ) -> Option<Planned<'c>> {
        let e = here.enforcement;
        let step = e.step()?;
        if !here.in_effect() || (unit.lint_only() && !e.runs_phase(Phase::Lint)) {
            return None;
        }
        // 08.28: what compares with a base does not apply where the run has none.
        if e.compares_with_base() && at.policy.relative == Relative::NotApplicable {
            let work = work_of(e, ActionMode::Whole, Voice::Reported);
            let job =
                KindJob { work, files: Vec::new(), done: Some(Done::of(RuleRun::NotApplicable)), on_branch: false };
            return Some(unit.planned(at.part, step, job));
        }
        let job = match e {
            Enforcement::Grep(g) => self.grep_job(unit, g),
            Enforcement::AstGrep(a) => self.ast_grep_job(unit, a),
            Enforcement::Run(r) => self.run_job(unit, r, at),
            Enforcement::Keys(k) => keys_job(unit, k, at.coverage),
            Enforcement::Files(f) => self.files_job(unit, f, at),
            Enforcement::Tool(_) => return None,
        };
        Some(unit.planned(at.part, step, job))
    }

    /// A `grep`: the files in scope (prose only when it reads prose), deleted ones too when it counts.
    fn grep_job(&self, unit: &UnitJobs<'_, 'c>, g: &'c Grep) -> KindJob<'c> {
        let mut files = self.without_prose(&unit.files, g.prose);
        if g.mode != PatternMode::Forbid {
            files.extend(unit.deleted.iter().cloned());
        }
        KindJob::due_with(Work::Grep(g), files)
    }

    /// An `ast-grep`: skipped where its language has no grammar; its type questions go to the language's service.
    fn ast_grep_job(&self, unit: &UnitJobs<'_, 'c>, a: &'c AstGrep) -> KindJob<'c> {
        let language = unit.ru.scope.language();
        let Some(grammar) = language.and_then(|l| l.grammar.as_deref()) else {
            return KindJob::skipped(Skip::DoesNotCompile("its language has no grammar".to_owned()));
        };
        let mut files = unit.files.clone();
        if a.mode != PatternMode::Forbid {
            files.extend(unit.deleted.iter().cloned());
        }
        let types = language
            .and_then(|l| l.types.as_ref())
            .and_then(|(tool, _)| self.catalog().tool(tool))
            .and_then(|t| Some(t.serve.as_ref()?.types.as_ref()?.language.as_str()));
        KindJob::due_with(Work::AstGrep(a, grammar, types), files)
    }

    /// A `run`: skipped where its own `when` (04.76, 11.27) or its reader's (06.71) does not hold; its action, voice
    /// and files by the run policy (08.22–08.24) and its `files` mapping (04.129).
    fn run_job(&self, unit: &UnitJobs<'_, 'c>, r: &'c RunCheck, at: &EnforcementAt<'_, '_, 'c>) -> KindJob<'c> {
        if !at.judge.eval(&r.when, unit.ru.unit).holds() {
            return KindJob::skipped(Skip::Unmet(None));
        }
        let (mode, voice, mut files, mut due) = self.run_mode(at.policy, at.coverage, r, (&unit.data.dir, &unit.files));
        if mode == ActionMode::Files {
            match &r.files_via {
                FilesVia::Changed => {}
                FilesVia::Data(_, rules) => {
                    files = exec::files::files_via(self.git.root(), rules, &unit.data, &files);
                    due = due && !files.is_empty();
                }
                FilesVia::Tool => files.clear(),
            }
        }
        if let Action::Tool { tool, op, .. } = mode.action(r)
            && let Some(reader) = self.catalog().tool(tool).and_then(|t| t.readers.get(op.as_str()))
            && !at.judge.eval(&reader.when, unit.ru.unit).holds()
        {
            return KindJob::skipped(Skip::Unmet(None));
        }
        KindJob {
            work: Work::Run { check: r, mode, voice },
            files,
            done: (!due).then(|| Done::of(RuleRun::NotDue)),
            on_branch: false,
        }
    }

    /// A `files` check: the files in scope and the deleted ones; with `base: branch` in a run comparing with
    /// branch-start, the branch's (08.15).
    fn files_job(&self, unit: &UnitJobs<'_, 'c>, f: &'c FilesCheck, at: &EnforcementAt<'_, '_, 'c>) -> KindJob<'c> {
        let mut files = unit.files.clone();
        files.extend(unit.deleted.iter().cloned());
        let not_due = (files.is_empty() && at.coverage.change().is_some()).then(|| Done::of(RuleRun::NotDue));
        let mut on_branch = false;
        if let (Some(bc), BaseRef::Branch) = (at.branch, f.base) {
            files = self.files_in_scope(unit.ru, bc);
            files.extend(self.deleted_in_scope(unit.ru, bc));
            on_branch = true;
        }
        KindJob { work: Work::Files(f), files, done: not_due, on_branch }
    }

    /// The files of a coverage's change deleted in the rule's scope in this unit.
    fn deleted_in_scope(&self, ru: &RuleInUnit<'c>, coverage: &Coverage) -> Vec<String> {
        let facts = self.facts();
        coverage
            .change()
            .map(|c| c.deleted().filter(|p| ru.scope.contains(facts, ScopePath::Repository(p))).cloned().collect())
            .unwrap_or_default()
    }

    /// The codes each tool's `tool` enforcements of scratch rules switch on (08.26); empty outside scratch runs.
    fn scratch_codes(&self, policy: &RunPolicy) -> BTreeMap<forge_core::ids::ToolId, BTreeSet<String>> {
        let mut out: BTreeMap<forge_core::ids::ToolId, BTreeSet<String>> = BTreeMap::new();
        if policy.rules != RuleSet::ScratchRules {
            return out;
        }
        for pr in self.plan.rules().filter(|r| !r.units.is_empty() && r.rule.scope.scratch == ScopeScratch::Included) {
            for e in &pr.rule.enforce {
                if let Some(t) = e.tool_check() {
                    out.entry(t.tool.clone()).or_default().extend(t.codes.iter().cloned());
                }
            }
        }
        out.retain(|_, codes| !codes.is_empty());
        out
    }

    /// The files of the coverage in the rule's scope in this unit: changed and still there, or every file.
    fn files_in_scope(&self, ru: &RuleInUnit<'c>, coverage: &Coverage) -> Vec<String> {
        let facts = self.facts();
        coverage
            .files()
            .into_iter()
            .filter(|p| {
                if Path::new(p).is_absolute() {
                    ru.unit == UnitId::ROOT && ru.scope.contains(facts, ScopePath::Outside(p))
                } else {
                    ru.scope.contains(facts, ScopePath::Repository(p))
                }
            })
            .map(str::to_owned)
            .collect()
    }

    /// Files of roles marked `prose` are left out unless the grep reads prose (04.32).
    fn without_prose(&self, files: &[String], prose: bool) -> Vec<String> {
        if prose {
            return files.to_vec();
        }
        files.iter().filter(|f| !self.facts().is_marked(RoleMarker::Prose, f)).cloned().collect()
    }

    /// Which action a due `run` enforcement runs, how its output is taken, its files, and whether it is due (08.22,
    /// 08.23, 08.24).
    fn run_mode(
        &self,
        policy: &RunPolicy,
        coverage: &Coverage,
        r: &RunCheck,
        (unit_dir, files): (&str, &[String]),
    ) -> (ActionMode, Voice, Vec<String>, bool) {
        let facts = self.facts();
        let Some(change) = coverage.change() else {
            return (ActionMode::Whole, Voice::Reported, files.to_vec(), true);
        };
        let in_unit = |p: &&String| facts.units().of_path(p) == facts.units().of_dir(unit_dir).unwrap_or(UnitId::ROOT);
        let configs: Vec<String> = change
            .existing
            .iter()
            .filter(in_unit)
            .filter(|p| !r.config_files.is_empty() && matches_patterns(facts, &r.config_files, unit_dir, p))
            .cloned()
            .collect();
        let triggered = !r.when_changed.is_empty()
            && change.changed.iter().any(|p| matches_patterns(facts, &r.when_changed, unit_dir, p));
        let due = !files.is_empty() || triggered || !configs.is_empty();
        let in_edit = policy.phase_mode == PhaseMode::AfterEdit;
        let voice =
            if in_edit && traits(r.phase).in_edit == InEdit::Silently { Voice::Silent } else { Voice::Reported };
        match &r.files {
            Some(_) if configs.is_empty() || in_edit => {
                let mut fs = files.to_vec();
                fs.extend(configs);
                fs.sort();
                fs.dedup();
                let due = due && !fs.is_empty();
                (ActionMode::Files, voice, fs, due)
            }
            _ => (ActionMode::Whole, voice, files.to_vec(), due),
        }
    }

    /// The directories of the units of `unit`'s project (spec 03 "Project root"): its project root and that root's
    /// workspace members, repository-relative.
    fn project_units(&self, unit: UnitId) -> Vec<String> {
        let units = self.facts().units();
        let root = units.get(unit).project_root();
        units.all().iter().filter(|u| u.project_root() == root).map(|u| u.dir().to_owned()).collect()
    }

    /// The unit's files (unit-relative, excluded ones left out) and its known facts.
    fn unit_listing(&self, unit: UnitId) -> (Vec<String>, BTreeMap<String, String>) {
        let facts = self.facts();
        let u = facts.units().get(unit);
        let listing =
            u.files().iter().filter(|f| !facts.is_marked(RoleMarker::Excluded, &u.path_of(f))).cloned().collect();
        let known = facts
            .facts_of(unit)
            .into_iter()
            .filter_map(|(name, v)| match v {
                FactValue::Known { value, .. } => Some((name.as_str().to_owned(), value)),
                _ => None,
            })
            .collect();
        (listing, known)
    }

    /// The roles a rule's actions name (`{role:x}` placeholders, extensions' declared roles), with their files in
    /// the unit, repository-relative; and those of them whose patterns name nothing (04.58).
    fn roles_for(&self, rule: &Rule, unit: UnitId) -> (BTreeMap<String, Vec<String>>, BTreeSet<String>) {
        let facts = self.facts();
        let mut names: BTreeSet<String> = BTreeSet::new();
        let mut add = |a: &Action| match a {
            Action::Shell { script, .. } => names.extend(shell_roles(script).map(str::to_owned)),
            Action::Extension { code, .. } => {
                if let Some(entry) = self.catalog().code_entry(forge_packs::CodeKind::Check, code.name()) {
                    names.extend(entry.roles.iter().map(|r| r.as_str().to_owned()));
                }
            }
            Action::Function { .. } => names.extend(facts.roles().all().map(|r| r.name().as_str().to_owned())),
            Action::Tool { .. } => {}
        };
        rule.actions().for_each(&mut add);
        let every_role = rule.enforce.iter().any(Enforcement::reads_roles);
        if every_role {
            names.extend(facts.roles().all().map(|r| r.name().as_str().to_owned()));
        }
        let u = facts.units().get(unit);
        let unnamed = names
            .iter()
            .filter(|n| facts.roles().all().any(|r| r.name().as_str() == n.as_str() && r.patterns().is_empty()))
            .cloned()
            .collect();
        let files = names
            .into_iter()
            .filter_map(|n| {
                let role = facts.roles().all().find(|r| r.name().as_str() == n)?;
                let files = u
                    .files()
                    .iter()
                    .map(|f| u.path_of(f))
                    .filter(|p| role.matches(facts.files(), facts.units(), p))
                    .collect();
                Some((n, files))
            })
            .collect();
        (files, unnamed)
    }

    /// Attribution of what only unchanged files hold (08.43, 08.44), the disposition, and the run result.
    fn finish(&self, policy: &RunPolicy, trigger: Trigger, coverage: &Coverage, steps: Steps<'c>) -> RunResult {
        let Steps { planned, timings } = steps;
        let mut output = Output::default();
        let mut records = Vec::new();
        let mut runs = Vec::new();
        let mut rewrote = Vec::new();
        for p in planned {
            let Planned { job, done, .. } = p;
            let Some(mut done) = done else { continue };
            rewrote.extend(done.rewrote.iter().map(|r| r.path.clone()));
            if let RuleRun::Ran(Ran::Found(cands)) = &mut done.run {
                // A file a fix rewrote is the change's from then on (08.34): what names it is re-attributed.
                if let Some(change) = coverage.change() {
                    for c in cands.iter_mut().filter(|c| c.origin == Origin::InUnchangedFile) {
                        if c.finding.paths().any(|p| change.changed.iter().any(|x| x == p)) {
                            c.origin = Origin::InChangedFile;
                        }
                    }
                }
                let phase = match job.work {
                    Work::Run { check, .. } => Some(check.phase),
                    _ => None,
                };
                elsewhere(policy, phase, cands, (&job, &mut done.notes));
                if cands.is_empty() {
                    done.run = RuleRun::Ran(Ran::Clean);
                }
            }
            if let RuleRun::Skipped(skip) = &done.run
                && let Some(n) = skip.note(&job.rule.id)
            {
                output.note(n);
            }
            // Every note a rule run gives is about its rule (06.30, 08.33), whatever its action named.
            for n in &mut done.notes {
                n.subject = Some(NoteSubject::Rule(job.rule.id.clone()));
                output.note(n.clone());
            }
            if let RuleRun::Ran(Ran::Found(cands)) = &done.run {
                runs.push(RunCandidates { severity: job.rule.severity, candidates: cands.clone() });
            }
            records.push(RuleRunRecord {
                rule: job.rule.id.clone(),
                unit: job.unit.dir.clone(),
                part: job.part,
                run: done.run,
                notes: done.notes,
            });
        }
        let checked: BTreeSet<RuleId> =
            records.iter().filter(|r| r.run.counts_as_checked()).map(|r| r.rule.clone()).collect();
        let mut by_rule: BTreeMap<&RuleId, Vec<&RuleRun>> = BTreeMap::new();
        for r in &records {
            if r.part != Part::Fix {
                by_rule.entry(&r.rule).or_default().push(&r.run);
            }
        }
        let not_applicable: BTreeSet<RuleId> = by_rule
            .into_iter()
            .filter(|(_, rs)| !rs.is_empty() && rs.iter().all(|r| matches!(r, RuleRun::NotApplicable)))
            .map(|(id, _)| id.clone())
            .collect();
        for id in &not_applicable {
            output.note(Note::new(NoteKind::NotApplicable, NOT_APPLICABLE).about(NoteSubject::Rule(id.clone())));
        }
        let settlement = self.settle(policy, runs);
        // The findings that block, then the advice the policy shows (11.25, R179), each in run order.
        for wanted in [Disposition::Blocks, Disposition::Advice] {
            for s in settlement.settled.iter().filter(|s| s.disposition == wanted) {
                output.finding(s.finding.clone());
            }
        }
        let mut hints: Vec<(RuleId, String)> = Vec::new();
        for f in &output.findings {
            let Some(text) = self.plan.rule(&f.rule).and_then(|pr| hint_text(&pr.rule.hint)) else {
                continue;
            };
            if !hints.iter().any(|(r, _)| *r == f.rule) {
                hints.push((f.rule.clone(), text.to_owned()));
            }
        }
        let status = policy.ends(settlement.status());
        rewrote.sort();
        rewrote.dedup();
        RunResult {
            trigger,
            status,
            output,
            settlement,
            rule_runs: records,
            checked,
            not_applicable,
            rewrote,
            hints,
            timings,
        }
    }
}

impl Check<'_, '_, '_> {
    /// Settles candidates (08.50): the one place that says what blocks, for a step's stop (08.20) as for the result.
    fn settle(&self, policy: &RunPolicy, runs: Vec<RunCandidates>) -> Settlement {
        let facts = self.facts();
        let plan = self.plan;
        let in_scope = |rule: &RuleId, path: &str| {
            let Some(pr) = plan.rule(rule) else {
                return true;
            };
            if Path::new(path).is_absolute() {
                return pr.units.iter().any(|u| u.scope.contains(facts, ScopePath::Outside(path)));
            }
            pr.at_path(facts, path).is_none_or(|u| u.scope.contains(facts, ScopePath::Repository(path)))
        };
        let dispositions =
            Dispositions { policy, accepts: self.decisions.accepts(), ledger: self.ledger, in_scope: &in_scope };
        dispositions.settle(runs)
    }

    /// Whether a step holds a blocking finding (08.20), as the disposition settles its candidates (an accepted one
    /// does not block, 07.32).
    fn step_blocks(&self, policy: &RunPolicy, planned: &[Planned<'_>], indices: &[usize]) -> bool {
        let runs = indices
            .iter()
            .filter_map(|i| match planned[*i].done.as_ref().map(|d| &d.run) {
                Some(RuleRun::Ran(Ran::Found(cs))) => {
                    Some(RunCandidates { severity: planned[*i].job.rule.severity, candidates: cs.clone() })
                }
                _ => None,
            })
            .collect();
        self.settle(policy, runs).status() == RunStatus::Fail
    }
}

/// Whether a job is of a `base: branch` enforcement.
fn branch_based(job: &Job<'_>) -> bool {
    match job.part {
        Part::Enforcement(i) => job.rule.enforce.get(i).and_then(Enforcement::base) == Some(BaseRef::Branch),
        Part::Fix => false,
    }
}

/// 08.17: a branch-start finding about a file the run itself did not change is dropped; one with no path stays.
fn only_the_runs(run: &crate::change::Change, done: &mut Done) {
    let RuleRun::Ran(Ran::Found(cands)) = &mut done.run else {
        return;
    };
    cands.retain(|c| {
        c.finding.paths().next().is_none() || c.finding.paths().any(|p| run.changed.iter().any(|x| x == p))
    });
    if cands.is_empty() {
        done.run = RuleRun::Ran(Ran::Clean);
    }
}

/// 04.129: the files a `files` action was given through `files_via: {data}` stand for the changed files they were
/// mapped from, so what names them is the change's.
fn mapped_are_the_changes(job: &Job<'_>, done: &mut Done) {
    let Work::Run { check, mode: ActionMode::Files, .. } = job.work else {
        return;
    };
    if !matches!(check.files_via, FilesVia::Data(..)) {
        return;
    }
    let RuleRun::Ran(Ran::Found(cands)) = &mut done.run else {
        return;
    };
    for c in cands.iter_mut().filter(|c| c.origin == Origin::InUnchangedFile) {
        if c.finding.paths().any(|p| job.files.iter().any(|f| f == p)) {
            c.origin = Origin::InChangedFile;
        }
    }
}

/// The hint `accept_hint` gives (04.19).
const ACCEPT_HINT: &str = "Restore it, or ask the user to accept this change.";

/// The line the agent reads after a rule's findings (04.18, 04.19), if the rule has one.
fn hint_text(hint: &forge_packs::model::items::Hint) -> Option<&str> {
    use forge_packs::model::items::Hint;
    match hint {
        Hint::None => None,
        Hint::Text(t) => Some(t),
        Hint::Accept => Some(ACCEPT_HINT),
    }
}

/// What a candidate is compared by with a base run's (08.43): its text with digits removed (`format`, `lint`), or
/// its diagnostic's text without location (`typecheck`).
/// The note of a run that could not be compared with the change's base, and what counts instead.
fn not_compared(change: &crate::change::Change, job: &Job<'_>, why: &str, counts: &str) -> Note {
    Note::new(NoteKind::ForgeFailure, format!("could not be compared with {}: {why}; {counts}", change.base.label()))
        .about(NoteSubject::Rule(job.rule.id.clone()))
}

fn compared(comparison: BaseComparison, f: &forge_core::output::Finding) -> String {
    match comparison {
        BaseComparison::Lines => f.agent_text().chars().filter(|c| !c.is_ascii_digit()).collect(),
        BaseComparison::Diagnostics | BaseComparison::None => {
            format!("{}\u{0}{}", f.code.as_deref().unwrap_or_default(), f.message)
        }
    }
}

/// Whether the base tree's run is given the change's files the base does not hold (R213): a function or extension
/// reads the unit and sees they are not there, and judges the same places (a deleted or added file's directory); a
/// tool operation or shell is given only files that exist.
fn keeps_absent(check: &RunCheck, mode: ActionMode) -> bool {
    matches!(mode.action(check), Action::Function { .. } | Action::Extension { .. })
}

/// The tool a rule's `lint` run enforcement runs, if it has one (08.26).
fn scratch_lint_tool(rule: &Rule) -> Option<&forge_core::ids::ToolId> {
    rule.enforce.iter().filter_map(Enforcement::run).filter(|r| r.phase == Phase::Lint).find_map(|r| {
        match r.files_action() {
            Action::Tool { tool, .. } => Some(tool),
            Action::Shell { .. } | Action::Function { .. } | Action::Extension { .. } => None,
        }
    })
}

/// A base tree, made once per run when a comparison first needs it.
type BaseTreeCell = std::cell::OnceCell<Result<crate::base_tree::BaseTree, String>>;

/// 04.80: where fixes are not applied, a rule whose fix's `check` fails reports its `needed` finding in place of its
/// enforcements, whatever step they ran in.
fn fixes_needed(planned: &mut [Planned<'_>], needed: &BTreeSet<(RuleId, UnitId)>) {
    for p in planned.iter_mut().filter(|p| p.job.part != Part::Fix && needed.contains(&(p.job.rule.id.clone(), p.unit)))
    {
        p.done = Some(Done::of(RuleRun::NotDue));
    }
}

/// 08.15–08.18: where the branch's change could not be had, each checked `base: branch` job says what it was compared
/// with instead.
fn branch_stood_in(planned: &mut [Planned<'_>], text: &str) {
    for p in planned.iter_mut().filter(|p| branch_based(&p.job)) {
        if let Some(done) = p.done.as_mut().filter(|d| d.run.counts_as_checked()) {
            done.notes.push(
                Note::new(NoteKind::NotEnforced, text.to_owned()).about(NoteSubject::Rule(p.job.rule.id.clone())),
            );
        }
    }
}

/// A run whose policy does not run `advice` rules (chapter 08's run-policy table) skips them.
fn advice_skipped(policy: &RunPolicy, rule: &Rule) -> bool {
    policy.advice_rules == AdviceRules::Skipped && rule.severity == RuleSeverity::Advice
}

/// The codes a rule's jobs take as candidates; `None` when the run does not run the rule. 08.26: in a scratch run, a
/// rule that does not judge scratch files runs only its `lint` runs whose tool scratch rules give codes, and only
/// those codes' diagnostics are candidates.
fn scratch_run_codes(
    policy: &RunPolicy,
    rule: &Rule,
    scratch_codes: &BTreeMap<forge_core::ids::ToolId, BTreeSet<String>>,
) -> Option<Codes> {
    match policy.rules {
        RuleSet::ScratchRules if rule.scope.scratch != ScopeScratch::Included => {
            scratch_lint_tool(rule).and_then(|t| scratch_codes.get(t)).map(|c| Codes::Only(c.clone()))
        }
        RuleSet::ScratchRules | RuleSet::AllActive => Some(Codes::Every),
    }
}

/// Why the rule's jobs in a unit are skipped: its `when`, left to the run, does not hold there.
fn gate<'c>(judge: &Judge<'_, 'c>, rule: &'c Rule, ru: &RuleInUnit<'c>) -> Option<Skip> {
    match &ru.gate {
        Gate::Holds => None,
        Gate::Deferred(_) if judge.eval(&rule.when, ru.unit).holds() => None,
        Gate::Deferred(_) => Some(Skip::Unmet(rule.unmet.clone())),
    }
}

/// A `keys` check: the files in scope; not due when a change touches none.
fn keys_job<'c>(unit: &UnitJobs<'_, 'c>, k: &'c Keys, coverage: &Coverage) -> KindJob<'c> {
    let not_due = (unit.files.is_empty() && coverage.change().is_some()).then(|| Done::of(RuleRun::NotDue));
    KindJob { work: Work::Keys(k), files: unit.files.clone(), done: not_due, on_branch: false }
}

/// A rule in one unit, as its jobs are prepared.
struct UnitJobs<'a, 'c> {
    rule: &'c Rule,
    ru: &'a RuleInUnit<'c>,
    /// The files of the coverage in its scope.
    files: Vec<String>,
    /// The change's deleted files in its scope.
    deleted: Vec<String>,
    data: UnitData,
    codes: Codes,
    /// Why every job here is skipped, if it is.
    gate: Option<Skip>,
}

impl<'c> UnitJobs<'_, 'c> {
    /// Whether the rule runs only its `lint` runs (a scratch run, 08.26).
    fn lint_only(&self) -> bool {
        self.codes != Codes::Every
    }

    /// A job of the rule here; skipped by the gate unless already decided.
    fn planned(&self, part: Part, step: Step, job: KindJob<'c>) -> Planned<'c> {
        let done = job.done.or_else(|| self.gate.clone().map(Done::skipped));
        let work = job.work;
        Planned {
            job: Job {
                rule: self.rule,
                unit: self.data.clone(),
                part,
                step,
                work,
                files: job.files,
                codes: self.codes.clone(),
                reads: Reads::First,
            },
            done,
            unit: self.ru.unit,
            on_branch: job.on_branch,
        }
    }
}

/// What an enforcement's job is prepared with.
struct EnforcementAt<'a, 'j, 'c> {
    policy: &'a RunPolicy,
    coverage: &'a Coverage,
    /// The branch's change, when `base: branch` enforcements judge it (08.15).
    branch: Option<&'a Coverage>,
    judge: &'a Judge<'j, 'c>,
    part: Part,
}

/// What an enforcement's kind runs: its work, its files, whether it is already decided, and whether it judges
/// the branch's change.
struct KindJob<'c> {
    work: Work<'c>,
    files: Vec<String>,
    done: Option<Done>,
    on_branch: bool,
}

impl<'c> KindJob<'c> {
    /// Work on `files`, not due when there are none.
    fn due_with(work: Work<'c>, files: Vec<String>) -> KindJob<'c> {
        let done = files.is_empty().then(|| Done::of(RuleRun::NotDue));
        KindJob { work, files, done, on_branch: false }
    }

    /// Skipped, for this reason.
    fn skipped(skip: Skip) -> KindJob<'c> {
        KindJob { work: Work::Decided, files: Vec::new(), done: Some(Done::skipped(skip)), on_branch: false }
    }
}

/// The work of an enforcement.
fn work_of(e: &Enforcement, mode: ActionMode, voice: Voice) -> Work<'_> {
    match e {
        Enforcement::Grep(g) => Work::Grep(g),
        Enforcement::AstGrep(_) | Enforcement::Tool(_) => Work::Decided,
        Enforcement::Run(r) => Work::Run { check: r, mode, voice },
        Enforcement::Keys(k) => Work::Keys(k),
        Enforcement::Files(f) => Work::Files(f),
    }
}

/// What becomes of the candidates a run's diagnostics give only in unchanged files (08.43, 08.44): the policy says
/// whether they are dropped (with a note or not), compared with the base, or all count.
fn elsewhere(policy: &RunPolicy, phase: Option<Phase>, cands: &mut Vec<Candidate>, done: (&Job<'_>, &mut Vec<Note>)) {
    let Some(phase) = phase else { return };
    let (job, notes) = done;
    let only_elsewhere = !cands.is_empty() && cands.iter().all(|c| c.origin == Origin::InUnchangedFile);
    if !only_elsewhere {
        return;
    }
    let about = NoteSubject::Rule(job.rule.id.clone());
    match (policy.elsewhere, traits(phase).elsewhere) {
        (Elsewhere::AllCount, _) | (_, BaseComparison::None) => {}
        (Elsewhere::Dropped, _) => cands.clear(),
        (Elsewhere::DroppedWithNote, _) => {
            notes.push(
                Note::new(NoteKind::NotApplicable, "ok for this change: what it reports is in files it did not change")
                    .about(about),
            );
            cands.clear();
        }
        // Compared with a run on the base tree as the step ended (`Check::compare_with_base`).
        (Elsewhere::ComparedWithBase, _) => {}
    }
}
