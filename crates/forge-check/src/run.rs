//! A run (chapter 08): the change and its base, the rule runs of each step in order, attribution, the disposition of
//! every candidate, and the run result. The one entry point for forge-hooks (after edit, turn end) and forge-app /
//! forge-cli (`forge check` and its variants, the pre-commit check).

mod added;
mod base;
mod finish;
mod jobs;
mod plan;
mod steps;
mod unit_data;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

use forge_core::ids::RuleId;
use forge_core::output::{Note, NoteKind, Output};
use forge_core::world::World;
use forge_core::world::git::GitRepo;
use forge_core::world::home::RepoId;
use forge_model::{Decisions, Machine, Plan, ProjectFacts, UnitId};
use forge_packs::Catalog;
use forge_packs::ids::PackId;
use serde_json::Value;

use self::base::branch_stood_in;
use crate::change::{Coverage, Ground, Request};
use crate::error::CheckError;
use crate::exec::{Done, Exec, Job, ScratchChecks, SharedRuns};
use crate::functions::{ApprovedTests, Engine};
use crate::host::PackCode;
use crate::outcome::RuleRunRecord;
use crate::policy::{RunPolicy, RunStatus, Step, Trigger, TriggerPolicy};
use crate::scratch::Scratch;
use crate::settle::{AdviceLedger, Settlement};
use crate::tools::Tools;
use crate::writes::Unstaged;
use forge_tools::served::Servers;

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
    /// The repository's running servers (the tools' served port, 06.155): what a rule's `where` asks (04.27).
    pub servers: Option<&'a dyn Servers>,
    /// The pack host: what calls the packs' code.
    pub host: &'a dyn PackCode,
    /// The test edits the session approved this turn (09.51).
    pub approved: &'a ApprovedTests,
    /// The world (processes, clock, git).
    pub world: &'a World,
    /// This machine, for deferred gates.
    pub machine: &'a dyn Machine,
    /// The repository.
    pub git: &'a GitRepo,
    /// The repository's id: its state holds the run's scratch directory and the rules' state directories.
    pub repo: Option<&'a RepoId>,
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
    /// The files a silent action rewrote in place (an after-edit run's formatter, 08.24), and what rewrote them.
    pub formatted: Vec<(String, String)>,
    /// Each rule with a shown finding that has a hint, and its hint, in the order the rules' findings are shown:
    /// the agent reads it once, after the rule's findings (04.18).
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
            formatted: Vec::new(),
            hints: Vec::new(),
            timings: Vec::new(),
        }
    }
}

/// Where a run's jobs execute: the same for every step.
struct Seat<'e> {
    root: &'e Path,
    scratch: &'e Path,
    policy: &'e RunPolicy,
    trigger: Trigger,
    deadline: std::time::Instant,
    shared: &'e SharedRuns,
    scratch_checks: &'e ScratchChecks<'e>,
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
        let scratch = Scratch::create(self.world, self.repo)?;
        let staged = policy.judged == crate::policy::Judged::StagedIndex;
        let guard = forge_core::world::interrupt::Guard::start(self.world);
        let unstaged = if staged { Some(Unstaged::set_aside(self.git)?) } else { None };
        let result = self.judge(request, &policy, &root, scratch.path());
        let interrupted = forge_core::world::interrupt::requested();
        let restored = unstaged.map_or(Ok(()), |u| u.restore(self.git));
        drop(guard);
        if interrupted {
            restored?;
            return Err(CheckError::Interrupted { put_back: staged });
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
            host: self.host,
            engine: Engine {
                catalog: self.catalog(),
                code: self.host,
                units: self.facts().units(),
                places: self.facts(),
                approved: self.approved,
            },
            catalog: self.catalog(),
            settings: self.settings,
            scratch: seat.scratch,
            repo_id: self.repo,
            deadline: seat.deadline,
            servers: self.servers,
            shared: seat.shared,
            overlay: None,
            in_place: None,
            scratch_checks: seat.scratch_checks,
        }
    }

    fn judge(
        &self,
        request: &Request,
        policy: &RunPolicy,
        root: &Path,
        scratch: &Path,
    ) -> Result<RunResult, CheckError> {
        let ground = Ground { root, git: self.git, scratch, places: self.facts() };
        let mut coverage = ground.coverage(request)?;
        let branch = self.branch_coverage(policy, &ground, &coverage)?;
        let scratch_checks = self.scratch_checks(policy);
        let mut planned =
            self.prepare(policy, &scratch_checks, &coverage, branch.as_ref().and_then(|b| b.as_ref().ok()));
        let deadline = std::time::Instant::now() + policy.budget;
        let shared = SharedRuns::default();
        let seat = Seat {
            root,
            scratch,
            policy,
            trigger: request.trigger(),
            deadline,
            shared: &shared,
            scratch_checks: &scratch_checks,
        };
        if let Coverage::Change(change) = &mut coverage {
            let whole = Coverage::Change(change.clone());
            let formatted = self.formatted_added(&self.exec(&seat, &whole), change);
            change.added.extend(formatted);
        }
        let timings = self.steps(&seat, &mut coverage, branch.as_ref(), &mut planned)?;
        if let (Some(Err(why)), Some(run)) = (&branch, coverage.change()) {
            let text = format!("compared with {} instead of the branch's start: {why}", run.base.label());
            branch_stood_in(&mut planned, &text);
        }
        Ok(self.finish(policy, request.trigger(), &coverage, Steps { planned, timings }))
    }
}
