//! Comparisons with a base (08.15–08.18, 08.43, 08.44): the branch's change for `base: branch` enforcements, and a
//! `run` whose findings are only in unchanged files run again on a copy of the base tree.

use forge_core::output::{Note, NoteKind, NoteSubject};
use forge_packs::model::items::{Action, BaseRef, Enforcement, FilesVia, RunCheck};
use forge_packs::model::support::RoleMarker;

use super::{Check, Planned};
use crate::change::{Coverage, Ground};
use crate::error::CheckError;
use crate::exec::{self, ActionMode, Done, Exec, Job, Work};
use crate::outcome::{Candidate, Origin, Part, Ran, RuleRun, Skip};
use crate::policy::{BaseComparison, BranchBase, Elsewhere, RunPolicy, traits};

impl<'c> Check<'_, '_, 'c> {
    /// The change `base: branch` enforcements judge, where the run policy compares them with branch-start and the
    /// plan has one (08.15–08.18): the branch's change, or why the run's own change stands in.
    pub(super) fn branch_coverage(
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
    pub(super) fn compare_with_base(&self, exec: &Exec<'_>, tree: &BaseTreeCell, job: &Job<'c>, done: &mut Done) {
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
            let environments = self.tools.environments();
            let ground = crate::base_tree::Ground {
                git: self.git,
                catalog: self.catalog(),
                registry: self.registry,
                world: self.world,
                tools: &sdk,
                tool_cache: &tool_cache,
                environments: &environments,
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
        // 06.156: an operation a running server serves is asked again with the base's texts, not run on a copy;
        // when its server does not answer, the copy is run after all
        if served(exec, job, mode, check, change) {
            let overlay = overlay(change);
            let at_base = Exec { overlay: Some(&overlay), ..exec.clone() };
            let done = exec::action::run_check(&at_base, job, check, mode, voice);
            if !matches!(done.run, RuleRun::Skipped(Skip::Unserved(_))) {
                return Ok(done);
            }
        }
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
}

/// Whether the job's run is of an operation a server serves (06.155), as the router serves it, the job's unit's
/// service runs, and the base can be shown to it (06.156): each changed file of its language was edited in place.
/// One the change added or deleted cannot be shown: the server reads the disk for which modules exist.
fn served(exec: &Exec<'_>, job: &Job<'_>, mode: ActionMode, check: &RunCheck, change: &crate::change::Change) -> bool {
    let Action::Tool { tool, op, args } = mode.action(check) else {
        return false;
    };
    let Some(spec) = exec.tools.spec(tool) else {
        return false;
    };
    let (Some(types), Some(served)) =
        (spec.serve.as_ref().and_then(|s| s.types.as_ref()), spec.operations.get(op).and_then(|d| d.served.as_ref()))
    else {
        return false;
    };
    // a whole run asked file by file needs the tool to name its files; a run given files needs a file-by-file ask
    let asked = match mode {
        ActionMode::Whole => !served.ask.per_file() || served.files.is_some(),
        ActionMode::Files => served.ask.per_file(),
    };
    let copies = spec.readers.get(op).is_some_and(|r| r.copies.is_some());
    let watched = |p: &str| {
        std::path::Path::new(p).extension().and_then(|e| e.to_str()).is_some_and(|e| types.watch.iter().any(|w| w == e))
    };
    let moved =
        change.changed.iter().any(|p| watched(p) && !(change.in_base.contains(p) && change.existing.contains(p)));
    args.is_empty() && asked && !copies && !moved && exec.types.serving(&job.unit.dir)
}

/// The change's files as the base has them (06.156): each changed one's base text.
fn overlay(change: &crate::change::Change) -> Vec<forge_sdk::types::Overlaid> {
    change
        .changed
        .iter()
        .filter_map(|path| {
            let text = std::fs::read_to_string(change.base_copy(path)?).ok()?;
            Some(forge_sdk::types::Overlaid { path: path.clone(), text })
        })
        .collect()
}

/// Whether a job is of a `base: branch` enforcement.
fn branch_based(job: &Job<'_>) -> bool {
    match job.part {
        Part::Enforcement(i) => job.rule.enforce.get(i).and_then(Enforcement::base) == Some(BaseRef::Branch),
        Part::Fix => false,
    }
}

/// 08.17: a branch-start finding about a file the run itself did not change is dropped; one with no path stays.
pub(super) fn only_the_runs(run: &crate::change::Change, done: &mut Done) {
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
pub(super) fn mapped_are_the_changes(job: &Job<'_>, done: &mut Done) {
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

/// The note of a run that could not be compared with the change's base, and what counts instead.
fn not_compared(change: &crate::change::Change, job: &Job<'_>, why: &str, counts: &str) -> Note {
    Note::new(NoteKind::ForgeFailure, format!("could not be compared with {}: {why}; {counts}", change.base.label()))
        .about(NoteSubject::Rule(job.rule.id.clone()))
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

/// Whether the base tree's run is given the change's files the base does not hold: a function or extension
/// reads the unit and sees they are not there, and judges the same places (a deleted or added file's directory); a
/// tool operation or shell is given only files that exist.
fn keeps_absent(check: &RunCheck, mode: ActionMode) -> bool {
    matches!(mode.action(check), Action::Function { .. } | Action::Extension { .. })
}

/// A base tree, made once per run when a comparison first needs it.
pub(super) type BaseTreeCell = std::cell::OnceCell<Result<crate::base_tree::BaseTree, String>>;

/// 08.15–08.18: where the branch's change could not be had, each checked `base: branch` job says what it was compared
/// with instead.
pub(super) fn branch_stood_in(planned: &mut [Planned<'_>], text: &str) {
    for p in planned.iter_mut().filter(|p| branch_based(&p.job)) {
        if let Some(done) = p.done.as_mut().filter(|d| d.run.counts_as_checked()) {
            done.notes.push(
                Note::new(NoteKind::NotEnforced, text.to_owned()).about(NoteSubject::Rule(p.job.rule.id.clone())),
            );
        }
    }
}
