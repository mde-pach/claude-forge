//! The steps of a run in order (08.19–08.21): each step's jobs, fixes and rewriting actions alone, the rest
//! concurrently; a step that blocks stops the run where the policy says so.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use forge_core::ids::RuleId;
use forge_core::relpath::join;
use forge_packs::model::items::{Action, Enforcement, Phase};
use rayon::iter::{IntoParallelRefIterator as _, ParallelIterator as _};

use super::base::{BaseTreeCell, mapped_are_the_changes, only_the_runs};
use super::{Check, Planned, Seat, Steps};
use crate::change::{Change, Coverage};
use crate::error::CheckError;
use crate::exec::{self, ActionMode, Done, Exec, Job, Places, SharedRun, Work};
use crate::outcome::{Part, RuleRun};
use crate::policy::{AfterFailure, RunPolicy, RunStatus, Step, StepTime};
use crate::settle::{Dispositions, RunCandidates, Settlement};

impl<'c> Check<'_, '_, 'c> {
    /// Runs the steps in order: a step the policy does not run in order, after a step that stopped the run, or once
    /// the run is interrupted, is not due; what a step's jobs rewrote is the change's from then on (08.34). Where
    /// each step spent its time, and the steps with something due that the run ended before (08.20).
    pub(super) fn steps(
        &self,
        seat: &Seat<'_>,
        coverage: &mut Coverage,
        branch: Option<&Result<Coverage, String>>,
        mut planned: Vec<Planned<'c>>,
    ) -> Result<Steps<'c>, CheckError> {
        let (base_tree, branch_tree) = (BaseTreeCell::new(), BaseTreeCell::new());
        let (mut timings, mut unreached) = (Vec::new(), Vec::new());
        let mut stopped = false;
        for step in Step::ORDER {
            let indices: Vec<usize> =
                (0..planned.len()).filter(|i| planned[*i].job.step == step && planned[*i].done.is_none()).collect();
            if indices.is_empty() {
                continue;
            }
            if seat.policy.step(step) != StepTime::InOrder || stopped || forge_core::world::interrupt::requested() {
                for i in indices {
                    planned[i].done = Some(Done::of(RuleRun::NotDue));
                }
                if stopped {
                    unreached.push(step);
                }
                continue;
            }
            let started = Instant::now();
            self.run_step_groups(seat, (coverage, branch, (&base_tree, &branch_tree)), &mut planned, &indices);
            timings.push((step, Instant::now().saturating_duration_since(started)));
            if let Coverage::Change(change) = coverage {
                take_rewrites(change, seat.root, &planned, &indices)?;
            }
            stopped =
                seat.policy.after_failure == AfterFailure::Stop && self.step_blocks(seat.policy, &planned, &indices);
        }
        Ok(Steps { planned, timings, unreached })
    }
    /// Runs a step's jobs (08.15): those judging the run's change against it, those judging the branch's against
    /// the branch's (the run's own where the branch's could not be had); each result maps its findings to the
    /// changes and compares with the base; a branch job keeps only what the run's own change touches.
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
    ) {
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
            self.run_step(&exec, planned, group);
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

    /// Runs one step's jobs: fixes and rewriting actions alone, in rule-id order, then the rest concurrently, at
    /// most one per core (08.21, 08.35, 08.39).
    fn run_step(&self, exec: &Exec<'_>, planned: &mut [Planned<'c>], indices: &[usize]) {
        let alone = |j: &Job<'_>| {
            matches!(j.work, Work::Fix(_) | Work::Rewrite(..))
                || matches!(j.work, Work::Run { check, .. } if crate::policy::traits(check.phase).alone)
                || (exec.policy.rewrites == crate::policy::Rewrites::Restored
                    && matches!(j.work, Work::Run { mode: ActionMode::Files, .. }))
        };
        share_projects(planned, indices);
        self.share_runs(exec, planned, indices);
        let due = |i: &usize| planned[*i].done.is_none();
        let first: Vec<usize> = indices.iter().copied().filter(due).filter(|i| alone(&planned[*i].job)).collect();
        for i in first {
            planned[i].done = Some(exec::run(exec, &planned[i].job));
        }
        take_reports(exec, planned, indices);
        let rest: Vec<usize> = indices.iter().copied().filter(|i| planned[*i].done.is_none()).collect();
        let jobs: Vec<&Job<'c>> = rest.iter().map(|i| &planned[*i].job).collect();
        let results: Vec<Done> = jobs.par_iter().map(|job| exec::run(exec, job)).collect();
        for (i, done) in rest.into_iter().zip(results) {
            planned[i].done = Some(done);
        }
    }

    /// 08.67: a rule's whole tool or extension runs in a unit and the units under it are one run when they would
    /// run the same (the same resolved tools, environments and config locations); a tool run with units under it
    /// that run apart is given its units' own files where its files action only reads them.
    fn share_runs(&self, exec: &Exec<'_>, planned: &mut [Planned<'c>], indices: &[usize]) {
        let units: Vec<String> = self.facts().units().all().iter().map(|u| u.dir().to_owned()).collect();
        let under = |top: &str, d: &str| d != top && forge_core::relpath::under(top, d);
        let mut by_rule: BTreeMap<(RuleId, Part), Vec<usize>> = BTreeMap::new();
        for &i in indices {
            let job = &planned[i].job;
            if let Work::Run { check, mode: ActionMode::Whole, .. } = job.work
                && matches!(check.whole.action, Action::Tool { .. } | Action::Extension { .. })
                && matches!(job.places, Places::At(_))
            {
                by_rule.entry((job.rule.id.clone(), job.part)).or_default().push(i);
            }
        }
        for (_, mut jobs) in by_rule {
            jobs.sort_by_key(|i| planned[*i].job.unit.dir.len());
            let same: Vec<Option<String>> = jobs.iter().map(|i| runs_as(exec, &planned[*i].job)).collect();
            let mut taken = vec![false; jobs.len()];
            for a in 0..jobs.len() {
                let top = planned[jobs[a]].job.unit.dir.clone();
                if taken[a] || same[a].is_none() {
                    continue;
                }
                let group: Vec<usize> = (a..jobs.len())
                    .filter(|b| {
                        *b == a || (!taken[*b] && same[*b] == same[a] && under(&top, &planned[jobs[*b]].job.unit.dir))
                    })
                    .collect();
                let dirs: Vec<String> = group.iter().map(|b| planned[jobs[*b]].job.unit.dir.clone()).collect();
                let apart: Vec<String> =
                    units.iter().filter(|d| under(&top, d) && !dirs.contains(d)).cloned().collect();
                let Work::Run { check, .. } = planned[jobs[a]].job.work else { continue };
                let files_only = !apart.is_empty()
                    && matches!(check.whole.action, Action::Tool { .. })
                    && check.on_files.is_some()
                    && !crate::policy::traits(check.phase).alone;
                if group.len() == 1 && apart.is_empty() {
                    continue;
                }
                let mut leader = planned[jobs[a]].job.unit.clone();
                let (mut files, mut judged) = (Vec::new(), Vec::new());
                for &b in &group[1..] {
                    taken[b] = true;
                    let job = &planned[jobs[b]].job;
                    for (eco, deps) in &job.unit.dependencies {
                        let mine = leader.dependencies.entry(eco.clone()).or_default();
                        for (n, v) in deps {
                            mine.entry(n.clone()).or_insert_with(|| v.clone());
                        }
                    }
                    // an extension run as the leader sees each judged unit's files and roles as its own
                    let below = forge_core::relpath::within(&top, &job.unit.dir).unwrap_or_default();
                    let rebased = |fs: &[String]| fs.iter().filter_map(|f| join(below, f)).collect::<Vec<_>>();
                    for (role, fs) in &job.unit.roles {
                        leader.roles.entry(role.clone()).or_default().extend(rebased(fs));
                    }
                    leader.listing.extend(rebased(&job.unit.listing));
                }
                taken[group[0]] = true;
                for &b in &group {
                    let job = &planned[jobs[b]].job;
                    judged.extend(job.files.iter().cloned());
                    if files_only {
                        files.extend(job.files.iter().cloned());
                    }
                }
                leader.listing.sort();
                let shared = SharedRun { dir: top, units: dirs, apart, leader, files, judged };
                for &b in &group {
                    planned[jobs[b]].job.shared = Some(shared.clone());
                }
            }
        }
    }

    /// Settles candidates (08.50): the one place that says what blocks, for a step's stop (08.20) as for the result.
    pub(super) fn settle(&self, policy: &RunPolicy, runs: Vec<RunCandidates>) -> Settlement {
        let facts = self.facts();
        let in_scope = |rule: &RuleId, path: &str| {
            self.plan.rule(rule).is_none_or(|planned| planned.judging(facts, path).is_some())
        };
        let dispositions =
            Dispositions { policy, accepts: self.decisions.accepts(), ledger: self.ledger, in_scope: &in_scope };
        dispositions.settle(runs)
    }

    /// Whether a step holds a blocking finding (08.20), as the disposition settles its candidates (an accepted one
    /// does not block, 07.32).
    fn step_blocks(&self, policy: &RunPolicy, planned: &[Planned<'_>], indices: &[usize]) -> bool {
        let runs = indices.iter().filter_map(|i| {
            let p = &planned[*i];
            let found = p.done.as_ref().map(|d| d.run.candidates()).filter(|found| !found.is_empty())?;
            Some(RunCandidates::of(&p.job, found))
        });
        let runs = runs.collect();
        self.settle(policy, runs).status() == RunStatus::Fail
    }
}

/// 08.72: each project a rule's operation runs in is one job's: that of the unit holding it when it is due, else the
/// first that has it. A job left with none is another's.
fn share_projects(planned: &mut [Planned<'_>], indices: &[usize]) {
    let mut owners: BTreeMap<(RuleId, Part, String), usize> = BTreeMap::new();
    for &i in indices {
        let job = &planned[i].job;
        let Places::Projects(projects) = &job.places else { continue };
        for p in projects {
            let owner = owners.entry((job.rule.id.clone(), job.part, p.dir())).or_insert(i);
            if p.unit.dir == job.unit.dir {
                *owner = i;
            }
        }
    }
    for &i in indices {
        let Planned { job, done, .. } = &mut planned[i];
        let (rule, part) = (&job.rule.id, job.part);
        let Places::Projects(projects) = &mut job.places else { continue };
        projects.retain(|p| owners.get(&(rule.clone(), part, p.dir())) == Some(&i));
        if projects.is_empty() {
            *done = Some(Done::of(RuleRun::NotDue));
        }
    }
}

/// 04.81: a rule's first `lint` run on files takes what the rule's fix reported there, when that is what it would say.
fn take_reports(exec: &Exec<'_>, planned: &mut [Planned<'_>], indices: &[usize]) {
    for &i in indices {
        let job = &planned[i].job;
        let Work::Run { check, mode: ActionMode::Files, .. } = job.work else { continue };
        let lint = |e: &Enforcement| e.run().is_some_and(|r| r.phase == Phase::Lint && r.on_files.is_some());
        let first = job.rule.enforce.iter().position(lint).map(Part::Enforcement);
        if check.phase != Phase::Lint || first != Some(job.part) {
            continue;
        }
        let fixed = planned.iter().filter(|p| p.job.part == Part::Fix && p.job.rule.id == job.rule.id);
        let there = fixed.filter(|p| p.unit == planned[i].unit).find_map(|p| p.done.as_ref()?.reports.as_ref());
        let reported = there.filter(|r| r.stands_for(exec.root, &job.files)).map(|r| r.performed.clone());
        planned[i].job.reported = reported;
    }
}

/// What a whole tool run would run in its job's unit: the resolved tool (its environment with it) and the config
/// location it reads there (06.56); `None` when it cannot be resolved there.
fn runs_as(exec: &Exec<'_>, job: &Job<'_>) -> Option<String> {
    let Work::Run { check, .. } = job.work else { return None };
    let tool_there = |tool: &forge_core::ids::ToolId| {
        // what the resolution says beside the tool (06.20) changes nothing it runs
        let resolved = forge_tools::ResolvedTool { notes: Vec::new(), ..exec.tools.resolve(&job.unit.dir, tool).ok()? };
        let config =
            exec.tools.catalog().tool(tool).and_then(|s| forge_tools::config::location(s, exec.repo, &job.unit.dir));
        Some(format!("{}\0{config:?}", serde_json::to_string(&resolved).ok()?))
    };
    match &check.whole.action {
        Action::Tool { tool, op, args, takes } => Some(format!("{op} {args:?} {takes:?}\0{}", tool_there(tool)?)),
        // an extension: each tool its code entry declares, as it would run here
        Action::Extension { code, with, tools, .. } if !tools.is_empty() => {
            let there: Option<Vec<String>> = tools.iter().map(tool_there).collect();
            Some(format!("{} {with:?}\0{:?}", code.name(), there?))
        }
        _ => None,
    }
}

/// What a step's jobs rewrote is the change's from then on (08.34).
fn take_rewrites(
    change: &mut Change,
    root: &Path,
    planned: &[Planned<'_>],
    indices: &[usize],
) -> Result<(), CheckError> {
    let rewrites = indices.iter().filter_map(|i| planned[*i].done.as_ref()).flat_map(|d| &d.rewrote);
    for r in rewrites {
        crate::change::take_in(change, root, &r.path, r.before.as_deref())?;
    }
    Ok(())
}
