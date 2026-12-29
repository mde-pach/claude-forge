//! The steps of a run in order (08.19–08.21): each step's jobs, fixes and rewriting actions alone, the rest
//! concurrently; a step that blocks stops the run where the policy says so.

use std::path::Path;
use std::time::Instant;

use forge_core::ids::RuleId;
use rayon::iter::{IntoParallelRefIterator as _, ParallelIterator as _};

use super::base::{BaseTreeCell, mapped_are_the_changes, only_the_runs};
use super::shared::{share_projects, share_runs, take_reports};
use super::{Check, Planned, Seat, Steps};
use crate::change::Coverage;
use crate::error::CheckError;
use crate::exec::{self, ActionMode, Done, Exec, Job, Work};
use crate::outcome::RuleRun;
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
                unreached.extend(stopped.then_some(step));
                continue;
            }
            let started = Instant::now();
            self.run_step_groups(seat, (coverage, branch, (&base_tree, &branch_tree)), &mut planned, &indices);
            timings.push((step, Instant::now().saturating_duration_since(started)));
            take_rewrites(coverage, seat.root, &planned, &indices)?;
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
        let units: Vec<String> = self.facts().units().all().iter().map(|u| u.dir().to_owned()).collect();
        share_runs(&units, exec, planned, indices);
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

/// What a step's jobs rewrote is the change's from then on (08.34).
fn take_rewrites(
    coverage: &mut Coverage,
    root: &Path,
    planned: &[Planned<'_>],
    indices: &[usize],
) -> Result<(), CheckError> {
    let Coverage::Change(change) = coverage else { return Ok(()) };
    let rewrites = indices.iter().filter_map(|i| planned[*i].done.as_ref()).flat_map(|d| &d.rewrote);
    for r in rewrites {
        crate::change::take_in(change, root, &r.path, r.before.as_deref())?;
    }
    Ok(())
}
