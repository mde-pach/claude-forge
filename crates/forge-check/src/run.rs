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
    Decisions, Effect, FactValue, Gate, Machine, Plan, PlannedRule, ProjectFacts, RuleInUnit, ScopePath, UnitId,
};
use forge_packs::Catalog;
use forge_packs::ids::PackId;
use forge_packs::model::Owner;
use forge_packs::model::items::{
    Action, BaseRef, Enforcement, FilesVia, PatternMode, Phase, Rule, RunCheck, Scratch as ScopeScratch,
    Severity as RuleSeverity,
};
use forge_packs::model::support::RoleMarker;
use forge_packs::model::values::{FilePattern, FilePatterns, Polarity};
use forge_sdk::Registry;
use serde_json::Value;

use crate::change::{Coverage, EditPart, Ground, Request};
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
    /// The rules of steps the policy defers, due in this change (chapter 09 runs them).
    pub deferred: BTreeSet<RuleId>,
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
            deferred: BTreeSet::new(),
            rewrote: Vec::new(),
            hints: Vec::new(),
            timings: Vec::new(),
        }
    }
}

/// The note of a rule whose every enforcement was not applicable (08.28).
const NOT_APPLICABLE: &str =
    "not applicable to the whole project: it holds what a change does, against what was there before";

/// The step an enforcement's rule runs belong to (08.19).
fn step_of(e: &Enforcement) -> Option<Step> {
    match e {
        Enforcement::Grep(g) => Some(pattern_step(g.mode)),
        Enforcement::AstGrep(a) => Some(pattern_step(a.mode)),
        Enforcement::Run(r) => Some(Step::Phase(r.phase)),
        Enforcement::Files(f) => Some(Step::Phase(f.phase.unwrap_or(Phase::Lint))),
        Enforcement::Keys(_) => Some(Step::Ratchets),
        Enforcement::Tool(_) => None,
    }
}

fn pattern_step(mode: PatternMode) -> Step {
    match mode {
        PatternMode::Forbid => Step::Patterns,
        PatternMode::NoIncrease | PatternMode::NoDecrease => Step::Ratchets,
    }
}

/// Whether an enforcement is not applicable where there is no base (04 Definitions, 08.28): a ratchet, a `keys`
/// comparison, a `files` `pair` or `immutable`. A `no-increase` pattern is the exception: with no base its matches
/// are listed as advice (08.6 `ratchet_matches`, R184), so it runs.
fn base_relative(e: &Enforcement) -> bool {
    use forge_packs::model::items::{FilesForm, KeyCheck, KeyOp};
    let compares = |op: KeyOp| match op {
        KeyOp::NoNewEntries
        | KeyOp::NoRemovedEntries
        | KeyOp::CoverageByPrefix
        | KeyOp::StaysOn
        | KeyOp::StaysOff
        | KeyOp::Unchanged
        | KeyOp::NoLoosen => true,
        KeyOp::AtLeast
        | KeyOp::VersionAtLeast
        | KeyOp::ContainsAny
        | KeyOp::Satisfies
        | KeyOp::SameMajor
        | KeyOp::InSet => false,
    };
    match e {
        Enforcement::Grep(g) => g.mode == PatternMode::NoDecrease,
        Enforcement::AstGrep(a) => a.mode == PatternMode::NoDecrease,
        Enforcement::Keys(k) => k.asserts.iter().any(|a| matches!(a.check, KeyCheck::Op(op) if compares(op))),
        Enforcement::Files(f) => matches!(f.form, FilesForm::Pair | FilesForm::Immutable),
        Enforcement::Run(_) | Enforcement::Tool(_) => false,
    }
}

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
    let action_needs = |a: &Action| !matches!(a, Action::Tool { .. });
    rule.enforce.iter().any(|e| match e {
        Enforcement::Run(r) => {
            action_needs(&r.whole)
                || r.files.as_ref().is_some_and(action_needs)
                || matches!(r.files_via, FilesVia::Data(_))
        }
        Enforcement::Keys(_) | Enforcement::Files(_) => true,
        _ => false,
    }) || rule.fix.as_ref().is_some_and(|f| action_needs(&f.apply) || f.check.as_ref().is_some_and(action_needs))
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
    deferred: BTreeSet<RuleId>,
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
        let guard = matches!(request, Request::Commit).then(|| crate::interrupt::Guard::start(self.world));
        let unstaged = match request {
            Request::Commit => Some(Unstaged::set_aside(self.git)?),
            _ => None,
        };
        let result = self.judge(request, &policy, &root, scratch.path());
        let interrupted = guard.is_some() && crate::interrupt::requested();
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
        let part = match request {
            Request::AfterEdit { part, .. } => *part,
            _ => EditPart::Immediate,
        };
        let branch = self.branch_coverage(policy, &ground, &coverage)?;
        let mut planned = self.prepare(policy, &coverage, branch.as_ref().and_then(|b| b.as_ref().ok()));
        let deferred: BTreeSet<RuleId> = planned
            .iter()
            .filter(|p| p.done.is_none() && policy.step(p.job.step) == StepTime::Deferred)
            .map(|p| p.job.rule.id.clone())
            .collect();
        let deadline = self.world.clock.instant() + policy.budget;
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
        for step in Step::ORDER {
            let runs_now = match (policy.step(step), part) {
                (StepTime::InOrder, EditPart::Immediate) | (StepTime::Deferred, EditPart::Deferred) => true,
                (StepTime::InOrder | StepTime::Deferred | StepTime::NotRun, _) => false,
            };
            let indices: Vec<usize> =
                (0..planned.len()).filter(|i| planned[*i].job.step == step && planned[*i].done.is_none()).collect();
            if indices.is_empty() {
                continue;
            }
            if !runs_now || stopped || crate::interrupt::requested() {
                for i in indices {
                    planned[i].done = Some(Done::of(RuleRun::NotDue));
                }
                continue;
            }
            let started = self.world.clock.instant();
            {
                let (on_run, on_branch): (Vec<usize>, Vec<usize>) =
                    indices.iter().partition(|i| !planned[**i].on_branch);
                let judged = match &branch {
                    Some(Ok(b)) => b,
                    _ => &coverage,
                };
                for (group, cov, tree) in [(&on_run, &coverage, &base_tree), (&on_branch, judged, &branch_tree)] {
                    if group.is_empty() {
                        continue;
                    }
                    let exec = self.exec(&seat, cov);
                    self.run_step(&exec, &mut planned, group);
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
            }
            timings.push((step, self.world.clock.instant().saturating_duration_since(started)));
            if let Coverage::Change(change) = &mut coverage {
                for i in &indices {
                    for r in planned[*i].done.as_ref().map(|d| d.rewrote.as_slice()).unwrap_or_default() {
                        change.take_in(root, &r.path, r.before.as_deref())?;
                    }
                }
            }
            if policy.after_failure == AfterFailure::Stop && self.step_blocks(policy, &planned, &indices) {
                stopped = true;
            }
        }
        // 04.80: where fixes are not applied, a rule whose fix's `check` fails reports its `needed` finding in place
        // of its enforcements, whatever step they ran in.
        if policy.fixes == Fixes::Needed {
            let needed: BTreeSet<(RuleId, UnitId)> = planned
                .iter()
                .filter(|p| {
                    p.job.part == Part::Fix
                        && matches!(p.done.as_ref().map(|d| &d.run), Some(RuleRun::Ran(Ran::Found(_))))
                })
                .map(|p| (p.job.rule.id.clone(), p.unit))
                .collect();
            for p in planned
                .iter_mut()
                .filter(|p| p.job.part != Part::Fix && needed.contains(&(p.job.rule.id.clone(), p.unit)))
            {
                p.done = Some(Done::of(RuleRun::NotDue));
            }
        }
        if let (Some(Err(why)), Some(run)) = (&branch, coverage.change()) {
            let text = format!("compared with {} instead of the branch's start: {why}", run.base.label());
            for p in planned.iter_mut().filter(|p| branch_based(&p.job)) {
                if let Some(done) = p.done.as_mut().filter(|d| d.run.counts_as_checked()) {
                    done.notes.push(
                        Note::new(NoteKind::NotEnforced, text.clone()).about(NoteSubject::Rule(p.job.rule.id.clone())),
                    );
                }
            }
        }
        Ok(self.finish(policy, request.trigger(), &coverage, Steps { planned, deferred, timings }))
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
                .any(|r| r.rule.enforce.iter().any(|e| enforcement_base(e) == Some(BaseRef::Branch)));
        if !wanted {
            return Ok(None);
        }
        Ok(Some(ground.branch_change(run)?.map(Coverage::Change)))
    }

    /// 08.43, 08.44: a `run` whose diagnostics name only unchanged files, in a run whose policy compares them with
    /// the base, runs again on a copy of the base tree; only its new output counts (`caused-elsewhere`). Without a
    /// copy (it cannot be made or run there), the stated candidates count, with the note.
    fn compare_with_base(
        &self,
        exec: &Exec<'_>,
        tree: &std::cell::OnceCell<Result<crate::base_tree::BaseTree, String>>,
        job: &Job<'c>,
        done: &mut Done,
    ) {
        let Work::Run { check, mode, voice } = job.work else {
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
        let built = self.base_tree(exec, tree, change);
        let rerun = match built {
            Ok(tree) if !tree.env.is_empty() && uses_tool_op(check, mode) => Err(format!(
                "its environment needs {} set, which a tool operation cannot be given",
                tree.env.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", ")
            )),
            Ok(tree) => {
                let at_base = Exec { root: &tree.dir, env: &tree.env, ..exec.clone() };
                let mut base_job = job.clone();
                base_job.files.retain(|f| keeps_absent(check, mode) || tree.dir.join(f).exists());
                match exec::action::run_check(&at_base, &base_job, check, mode, voice).run {
                    RuleRun::Ran(Ran::Found(b)) => Ok(b),
                    RuleRun::Ran(_) => Ok(Vec::new()),
                    RuleRun::Skipped(skip) => {
                        Err(skip.note(&job.rule.id).map_or_else(|| "it did not run there".to_owned(), |n| n.text))
                    }
                    RuleRun::NotDue | RuleRun::NotApplicable => Ok(Vec::new()),
                }
            }
            Err(why) => Err(why.clone()),
        };
        match rerun {
            Ok(before) => {
                let key = |c: &Candidate| compared(comparison, &c.finding);
                let mut was: BTreeMap<String, usize> = BTreeMap::new();
                for c in &before {
                    *was.entry(key(c)).or_default() += 1;
                }
                cands.retain_mut(|c| {
                    if let Some(n) = was.get_mut(&key(c)).filter(|n| **n > 0) {
                        *n -= 1;
                        return false;
                    }
                    c.origin = Origin::CausedElsewhere;
                    true
                });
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
                done.notes.push(
                    Note::new(NoteKind::ForgeFailure, format!("could not be compared with {base}: {why}; {counts}"))
                        .about(about),
                );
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
    fn compare_keyed(
        &self,
        exec: &Exec<'_>,
        tree: &std::cell::OnceCell<Result<crate::base_tree::BaseTree, String>>,
        job: &Job<'c>,
        done: &mut Done,
    ) {
        let Work::Run { check, mode, voice } = job.work else {
            return;
        };
        let Some(change) = exec.coverage.change() else {
            return;
        };
        let found = matches!(&done.run, RuleRun::Ran(Ran::Found(c)) if !c.is_empty());
        if !found || exec.policy.elsewhere != Elsewhere::ComparedWithBase {
            exec::action::attribute_by_key(done, None, change);
            return;
        }
        match self.base_tree(exec, tree, change) {
            Ok(tree) => {
                let at_base = Exec { root: &tree.dir, env: &tree.env, ..exec.clone() };
                let mut base_job = job.clone();
                base_job.files.retain(|f| keeps_absent(check, mode) || tree.dir.join(f).exists());
                let before = exec::action::run_check(&at_base, &base_job, check, mode, voice);
                exec::action::attribute_by_key(done, Some(&before), change);
            }
            Err(why) => {
                done.notes.push(
                    Note::new(
                        NoteKind::ForgeFailure,
                        format!("could not be compared with {}: {why}; all of it counts", change.base.label()),
                    )
                    .about(NoteSubject::Rule(job.rule.id.clone())),
                );
                exec::action::attribute_by_key(done, None, change);
            }
        }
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
                        let Enforcement::Run(r) = e else { continue };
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
    /// most one per core (08.21, 08.35, 08.39).
    fn run_step(&self, exec: &Exec<'_>, planned: &mut [Planned<'c>], indices: &[usize]) {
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
            let action = match mode {
                ActionMode::Whole => Some(&check.whole),
                ActionMode::Files => check.files.as_ref(),
            };
            if let Some(Action::Tool { tool, op, args }) = action {
                let call = format!("{tool} {op} {}", args.join(" "));
                job.reads = if callers.insert((job.unit.dir.clone(), call)) { Reads::First } else { Reads::Again };
            }
        }
        let mut blocked: BTreeSet<(RuleId, UnitId)> = BTreeSet::new();
        let first: Vec<usize> = indices.iter().copied().filter(|i| alone(&planned[*i].job)).collect();
        for i in first {
            let done = exec::run(exec, &planned[i].job);
            if exec.policy.fixes == Fixes::Needed
                && matches!(planned[i].job.work, Work::Fix(_))
                && matches!(done.run, RuleRun::Ran(Ran::Found(_)))
            {
                blocked.insert((planned[i].job.rule.id.clone(), planned[i].unit));
            }
            planned[i].done = Some(done);
        }
        let mut rest: Vec<usize> = Vec::new();
        for &i in indices {
            if planned[i].done.is_some() {
                continue;
            }
            if blocked.contains(&(planned[i].job.rule.id.clone(), planned[i].unit)) {
                planned[i].done = Some(Done::of(RuleRun::NotDue));
            } else {
                rest.push(i);
            }
        }
        let cores = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get).max(1);
        let jobs: Vec<&Job<'c>> = rest.iter().map(|i| &planned[*i].job).collect();
        let results: Vec<Done> = std::thread::scope(|s| {
            let mut out = Vec::with_capacity(jobs.len());
            for chunk in jobs.chunks(cores) {
                let handles: Vec<_> = chunk.iter().map(|job| s.spawn(move || exec::run(exec, job))).collect();
                for (h, job) in handles.into_iter().zip(chunk) {
                    out.push(h.join().unwrap_or_else(|_| {
                        let mut d = Done::of(RuleRun::Ran(Ran::Clean));
                        d.notes.push(
                            Note::new(NoteKind::ForgeFailure, format!("{}: the check broke", job.rule.id))
                                .about(NoteSubject::Rule(job.rule.id.clone())),
                        );
                        d
                    }));
                }
            }
            out
        });
        for (i, done) in rest.into_iter().zip(results) {
            planned[i].done = Some(done);
        }
    }

    /// Every job of the run, in rule-id order: what is not due, skipped or not applicable already decided (08.22,
    /// 08.27–08.29).
    fn prepare(&self, policy: &RunPolicy, coverage: &Coverage, branch: Option<&Coverage>) -> Vec<Planned<'c>> {
        let facts = self.facts();
        let judge = self.plan.judge_at_run(self.machine);
        let mut unit_cache: BTreeMap<UnitId, (Vec<String>, BTreeMap<String, String>)> = BTreeMap::new();
        let mut out = Vec::new();
        let scratch_codes = self.scratch_codes(policy);
        let mut active: BTreeMap<UnitId, BTreeSet<RuleId>> = BTreeMap::new();
        for pr in self.plan.rules() {
            let rule = pr.rule;
            if self.only.is_some_and(|o| !o.contains(&rule.id)) || pr.units.is_empty() {
                continue;
            }
            if policy.advice_rules == AdviceRules::Skipped && rule.severity == RuleSeverity::Advice {
                continue;
            }
            // 08.26: in a scratch run, a rule that does not judge scratch files runs only its `lint` runs whose tool
            // scratch rules give codes, and only those codes' diagnostics are candidates.
            let codes = match policy.rules {
                RuleSet::ScratchRules if rule.scope.scratch != ScopeScratch::Included => {
                    let Some(codes) = scratch_lint_tool(rule).and_then(|t| scratch_codes.get(t)) else {
                        continue;
                    };
                    Codes::Only(codes.clone())
                }
                RuleSet::ScratchRules | RuleSet::AllActive => Codes::Every,
            };
            let lint_only = codes != Codes::Every;
            for ru in &pr.units {
                let unit_dir = facts.units().get(ru.unit).dir().to_owned();
                let files = self.files_in_scope(pr, ru, coverage);
                let deleted_in = |c: &Coverage| {
                    c.change()
                        .map(|c| {
                            c.deleted
                                .iter()
                                .filter(|p| ru.scope.contains(facts, ScopePath::Repository(p)))
                                .cloned()
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default()
                };
                let deleted = deleted_in(coverage);
                // 08.15: a `base: branch` enforcement is due by the run's own change, and judges the branch's.
                let on_branch = |b: BaseRef| match branch {
                    Some(bc) if b == BaseRef::Branch => Some((self.files_in_scope(pr, ru, bc), deleted_in(bc), bc)),
                    _ => None,
                };
                let gate = match &ru.gate {
                    Gate::Holds => None,
                    Gate::Deferred(_) if judge.eval(&rule.when, ru.unit).holds() => None,
                    Gate::Deferred(_) => Some(Skip::Unmet(rule.unmet.clone())),
                };
                if gate.is_none() {
                    active.entry(ru.unit).or_default().insert(rule.id.clone());
                }
                let data = if needs_unit_data(rule) {
                    let (listing, fact_map) = unit_cache.entry(ru.unit).or_insert_with(|| self.unit_listing(ru.unit));
                    let (roles, unnamed) = self.roles_for(rule, ru.unit);
                    UnitData {
                        unnamed,
                        dir: unit_dir.clone(),
                        listing: listing.clone(),
                        project: self.project_units(ru.unit),
                        facts: fact_map.clone(),
                        roles,
                        settings: pack_of(rule).and_then(|p| self.settings.get(p)).cloned(),
                        active_rules: Vec::new(),
                    }
                } else {
                    UnitData { dir: unit_dir.clone(), ..UnitData::default() }
                };
                // A fix runs in its rule's earliest step, before what it fixes is judged (04.80, 08.39).
                let fix_step = rule
                    .enforce
                    .iter()
                    .filter_map(step_of)
                    .min_by_key(|st| Step::ORDER.iter().position(|o| o == st))
                    .unwrap_or(Step::Phase(Phase::Lint));
                let on_branch_next = std::cell::Cell::new(false);
                let mut push = |part: Part, step: Step, work: Work<'c>, files: Vec<String>, done: Option<Done>| {
                    let done = done.or_else(|| gate.clone().map(Done::skipped));
                    out.push(Planned {
                        job: Job {
                            rule,
                            unit: data.clone(),
                            part,
                            step,
                            work,
                            files,
                            codes: codes.clone(),
                            reads: Reads::First,
                        },
                        done,
                        unit: ru.unit,
                        on_branch: on_branch_next.take(),
                    });
                };
                if let Some(fix) = &rule.fix
                    && policy.fixes != Fixes::NotApplied
                    && !lint_only
                {
                    let due = !files.is_empty() || matches!(coverage, Coverage::Whole(_));
                    let not_due = (!due).then(|| Done::of(RuleRun::NotDue));
                    let step = fix_step;
                    push(Part::Fix, step, Work::Fix(fix), files.clone(), not_due);
                }
                for (i, here) in ru.enforcements.iter().enumerate() {
                    let e = here.enforcement;
                    let Some(step) = step_of(e) else { continue };
                    if matches!(here.effect, Effect::NotInEffect(_))
                        || (lint_only && !matches!(e, Enforcement::Run(r) if r.phase == Phase::Lint))
                    {
                        continue;
                    }
                    let part = Part::Enforcement(i);
                    if base_relative(e) && policy.relative == Relative::NotApplicable {
                        push(
                            part,
                            step,
                            work_of(e, ActionMode::Whole, Voice::Reported),
                            Vec::new(),
                            Some(Done::of(RuleRun::NotApplicable)),
                        );
                        continue;
                    }
                    match e {
                        Enforcement::Grep(g) => {
                            let mut fs = self.without_prose(&files, g.options.get("prose") == Some(&Value::Bool(true)));
                            if g.mode != PatternMode::Forbid {
                                fs.extend(deleted.iter().cloned());
                            }
                            let not_due = fs.is_empty().then(|| Done::of(RuleRun::NotDue));
                            push(part, step, Work::Grep(g), fs, not_due);
                        }
                        Enforcement::AstGrep(a) => {
                            let grammar = ru.scope.language().and_then(|l| l.grammar.as_deref());
                            let Some(grammar) = grammar else {
                                push(
                                    part,
                                    step,
                                    Work::Decided,
                                    Vec::new(),
                                    Some(Done::skipped(Skip::DoesNotCompile("its language has no grammar".to_owned()))),
                                );
                                continue;
                            };
                            let mut fs = files.clone();
                            if a.mode != PatternMode::Forbid {
                                fs.extend(deleted.iter().cloned());
                            }
                            let not_due = fs.is_empty().then(|| Done::of(RuleRun::NotDue));
                            let types = ru
                                .scope
                                .language()
                                .and_then(|l| l.types.as_ref())
                                .and_then(|(tool, _)| self.catalog().tool(tool))
                                .and_then(|t| t.serve.as_ref()?.get("types")?.get("language")?.as_str());
                            push(part, step, Work::AstGrep(a, grammar, types), fs, not_due);
                        }
                        Enforcement::Run(r) => {
                            // Its own run-time `when` (04.76): where it does not hold, it does not run (11.27).
                            if !judge.eval(&r.when, ru.unit).holds() {
                                push(part, step, Work::Decided, Vec::new(), Some(Done::skipped(Skip::Unmet(None))));
                                continue;
                            }
                            let (mut mode, mut voice, mut fs, due) =
                                self.run_mode(policy, coverage, r, (&unit_dir, &files));
                            if let Some((bfiles, _, bc)) = on_branch(r.base) {
                                (mode, voice, fs, _) = self.run_mode(policy, bc, r, (&unit_dir, &bfiles));
                                on_branch_next.set(true);
                            }
                            // 04.129: which files its `files` action gets.
                            let mut due = due;
                            if mode == ActionMode::Files {
                                match &r.files_via {
                                    FilesVia::Changed => {}
                                    FilesVia::Data(name) => {
                                        fs = exec::files::files_via(
                                            self.git.root(),
                                            self.catalog(),
                                            name.as_str(),
                                            &data,
                                            &fs,
                                        );
                                        due = due && !fs.is_empty();
                                    }
                                    FilesVia::Tool => fs.clear(),
                                }
                            }
                            // 06.71: the reader of its tool operation does not run where its `when` does not hold.
                            let action = match mode {
                                ActionMode::Whole => Some(&r.whole),
                                ActionMode::Files => r.files.as_ref(),
                            };
                            if let Some(Action::Tool { tool, op, .. }) = action
                                && let Some(reader) = self.catalog().tool(tool).and_then(|t| t.readers.get(op.as_str()))
                                && !judge.eval(&reader.when, ru.unit).holds()
                            {
                                push(part, step, Work::Decided, Vec::new(), Some(Done::skipped(Skip::Unmet(None))));
                                continue;
                            }
                            let not_due = (!due).then(|| Done::of(RuleRun::NotDue));
                            push(part, step, Work::Run { check: r, mode, voice }, fs, not_due);
                        }
                        Enforcement::Keys(k) => {
                            let not_due =
                                (files.is_empty() && coverage.change().is_some()).then(|| Done::of(RuleRun::NotDue));
                            push(part, step, Work::Keys(k), files.clone(), not_due);
                        }
                        Enforcement::Files(f) => {
                            let mut fs = files.clone();
                            fs.extend(deleted.iter().cloned());
                            let not_due =
                                (fs.is_empty() && coverage.change().is_some()).then(|| Done::of(RuleRun::NotDue));
                            if let Some((mut bfiles, bdeleted, _)) = on_branch(f.base) {
                                bfiles.extend(bdeleted);
                                fs = bfiles;
                                on_branch_next.set(true);
                            }
                            push(part, step, Work::Files(f), fs, not_due);
                        }
                        Enforcement::Tool(_) => {}
                    }
                }
            }
        }
        for p in &mut out {
            p.job.unit.active_rules = active.get(&p.unit).map(|s| s.iter().cloned().collect()).unwrap_or_default();
        }
        out
    }

    /// The codes each tool's `tool` enforcements of scratch rules switch on (08.26); empty outside scratch runs.
    fn scratch_codes(&self, policy: &RunPolicy) -> BTreeMap<forge_core::ids::ToolId, BTreeSet<String>> {
        let mut out: BTreeMap<forge_core::ids::ToolId, BTreeSet<String>> = BTreeMap::new();
        if policy.rules != RuleSet::ScratchRules {
            return out;
        }
        for pr in self.plan.rules().filter(|r| !r.units.is_empty() && r.rule.scope.scratch == ScopeScratch::Included) {
            for e in &pr.rule.enforce {
                if let Enforcement::Tool(t) = e {
                    out.entry(t.tool.clone()).or_default().extend(t.codes.iter().cloned());
                }
            }
        }
        out.retain(|_, codes| !codes.is_empty());
        out
    }

    /// The files of the coverage in the rule's scope in this unit: changed and still there, or every file.
    fn files_in_scope(&self, pr: &PlannedRule<'c>, ru: &RuleInUnit<'c>, coverage: &Coverage) -> Vec<String> {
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
            .filter(|_| !pr.units.is_empty())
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
        let mut every_role = false;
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
        for e in &rule.enforce {
            match e {
                Enforcement::Run(r) => {
                    add(&r.whole);
                    if let Some(f) = &r.files {
                        add(f);
                    }
                }
                Enforcement::Keys(_) | Enforcement::Files(_) => every_role = true,
                _ => {}
            }
        }
        if let Some(f) = &rule.fix {
            add(&f.apply);
            if let Some(c) = &f.check {
                add(c);
            }
        }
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
        let Steps { planned, deferred, timings } = steps;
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
            deferred,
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

/// What an enforcement compares against, when it says (`run`, `files`).
fn enforcement_base(e: &Enforcement) -> Option<BaseRef> {
    match e {
        Enforcement::Run(r) => Some(r.base),
        Enforcement::Files(f) => Some(f.base),
        Enforcement::Grep(_) | Enforcement::AstGrep(_) | Enforcement::Keys(_) | Enforcement::Tool(_) => None,
    }
}

/// Whether a job is of a `base: branch` enforcement.
fn branch_based(job: &Job<'_>) -> bool {
    match job.part {
        Part::Enforcement(i) => job.rule.enforce.get(i).and_then(enforcement_base) == Some(BaseRef::Branch),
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
    if !matches!(check.files_via, FilesVia::Data(_)) {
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
        Hint::Text(t) | Hint::TextAndAccept(t) => Some(t),
        Hint::Accept => Some(ACCEPT_HINT),
    }
}

/// What a candidate is compared by with a base run's (08.43): its text with digits removed (`format`, `lint`), or
/// its diagnostic's text without location (`typecheck`).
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
    let action = match mode {
        ActionMode::Whole => &check.whole,
        ActionMode::Files => check.files.as_ref().unwrap_or(&check.whole),
    };
    matches!(action, Action::Function { .. } | Action::Extension { .. })
}

/// Whether the action a `run` job runs is a tool operation (it takes no environment variable, 08.44).
fn uses_tool_op(check: &RunCheck, mode: ActionMode) -> bool {
    let action = match mode {
        ActionMode::Whole => &check.whole,
        ActionMode::Files => check.files.as_ref().unwrap_or(&check.whole),
    };
    matches!(action, Action::Tool { .. })
}

/// The tool a rule's `lint` run enforcement runs, if it has one (08.26).
fn scratch_lint_tool(rule: &Rule) -> Option<&forge_core::ids::ToolId> {
    rule.enforce.iter().find_map(|e| match e {
        Enforcement::Run(r) if r.phase == Phase::Lint => match r.files.as_ref().unwrap_or(&r.whole) {
            Action::Tool { tool, .. } => Some(tool),
            Action::Shell { read: Some((tool, _)), .. } => Some(tool),
            Action::Shell { .. } | Action::Function { .. } | Action::Extension { .. } => None,
        },
        _ => None,
    })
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
