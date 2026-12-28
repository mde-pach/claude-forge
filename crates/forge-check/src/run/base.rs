//! Comparisons with a base (08.15–08.18, 08.43, 08.44): the branch's change for `base: branch` enforcements, and a
//! `run` whose findings are only in unchanged files run again on a copy of the base tree.

use std::path::Path;

use forge_core::output::{Note, NoteKind};
use forge_model::Places as _;
use forge_packs::model::items::{Action, BaseRef, Enforcement, RunCheck};
use forge_packs::model::support::RoleMarker;
use forge_sdk::action::BaseRun;

use super::{Check, Planned};
use crate::change::{Coverage, Ground};
use crate::error::CheckError;
use crate::exec::{self, ActionMode, Done, Exec, Job, Places, Work};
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
        let about = &job.rule.id;
        let base = change.base.label();
        match self.rerun_at_base(exec, tree, change, job) {
            Ok(before) => {
                let key = |c: &Candidate| Some(compared(comparison, &c.finding));
                exec::drop_seen(cands, before.run.candidates().iter().filter_map(key), key, |c, _| {
                    c.origin = Origin::CausedElsewhere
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
            let environments = self.tools.environments();
            let ground = crate::base_tree::Ground {
                git: self.git,
                catalog: self.catalog(),
                host: self.host,
                tool_cache: &tool_cache,
                environments: &environments,
            };
            ground.build(change, &exec.scratch.join("base-tree"))
        })
    }

    /// 06.83, 08.71: a run whose findings are keyed (a rule's `only_new`, a response's `by-key`) runs again on the
    /// base in a run whose policy compares with the base, and drops what the base also gave, by key; without that
    /// run (another policy, or no copy) each candidate stays as its producer placed it, with the note when it failed.
    fn compare_keyed(&self, exec: &Exec<'_>, tree: &BaseTreeCell, job: &Job<'c>, done: &mut Done) {
        let Some(change) = exec.coverage.change() else {
            return;
        };
        let keyed = done.rerun.as_ref().filter(|r| r.keys.iter().any(Option::is_some));
        let Some(in_place) = keyed.map(|r| r.base == BaseRun::InPlace) else {
            exec::action::attribute_by_key(done, None, change);
            return;
        };
        if exec.policy.elsewhere != Elsewhere::ComparedWithBase {
            exec::action::attribute_by_key(done, None, change);
            return;
        }
        let before = if in_place { rerun_in_place(exec, change, job) } else { None };
        let rerun = before.unwrap_or_else(|| self.rerun_at_base(exec, tree, change, job));
        match rerun {
            Ok(before) => exec::action::attribute_by_key(done, Some(&before), change),
            Err(why) => uncompared(change, job, done, &why),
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
        let Work::Run { check, mode, .. } = job.work else {
            return Err("it is not a run".to_owned());
        };
        // with none of its files there, the base says so, as distinct from a run stopped first
        let job = &Job { wanted: true, ..job.clone() };
        // 06.156: an operation a running server serves is asked again with the base's texts, not run on a copy;
        // when its server does not answer, the copy is run after all
        if shown(exec, mode, check, change) {
            let overlay = overlay(change);
            let at_base = Exec { overlay: Some(&overlay), ..exec.clone() };
            let done = exec::run(&at_base, job);
            if !matches!(done.run, RuleRun::Skipped(Skip::Unserved(_))) {
                return comparable(done, job);
            }
        }
        let tree = self.base_tree(exec, tree, change).as_ref().map_err(Clone::clone)?;
        let at_base = Exec { root: &tree.dir, env: &tree.env, ..exec.clone() };
        let mut base_job = job.clone();
        base_job.files.retain(|f| keeps_absent(check, mode) || tree.dir.join(f).exists());
        if let Places::Projects(projects) = &mut base_job.places {
            projects.retain(|p| tree.dir.join(p.dir()).is_dir());
        }
        comparable(exec::run(&at_base, &base_job), job)
    }
}

/// 08.71: the job run again in the working tree, its tool reading each file the change touched as the base had it.
/// `None`: one of them, now or then, is not a file with a text (a symbolic link), so the run is made on the copy of the
/// base tree.
fn rerun_in_place(exec: &Exec<'_>, change: &crate::change::Change, job: &Job<'_>) -> Option<Result<Done, String>> {
    let text = |p: &Path| p.symlink_metadata().map_or(true, |m| m.is_file());
    if !change.changed.iter().all(|f| text(&exec.root.join(f)) && change.base_copy(f).is_none_or(|copy| text(&copy))) {
        return None;
    }
    let empty = exec.scratch.join("empty");
    if let Err(e) = std::fs::write(&empty, "") {
        return Some(Err(format!("{}: {e}", empty.display())));
    }
    let at_base = Exec { in_place: Some(&empty), ..exec.clone() };
    let job = &Job { wanted: true, ..job.clone() };
    Some(comparable(exec::run(&at_base, job), job))
}

/// What a job's run at the base gave, or why it gave nothing to compare with: it did not judge, or not all of it, Forge
/// failed, or it was stopped at its timeout.
fn comparable(before: Done, job: &Job<'_>) -> Result<Done, String> {
    match &before.run {
        RuleRun::NotDue => Err("the run was stopped first".to_owned()),
        // the base has none of the files it reads: it had no finding
        RuleRun::Skipped(Skip::NothingToRead(_)) => Ok(Done::of(RuleRun::Ran(Ran::Clean))),
        RuleRun::Skipped(skip) => Err(skip.note(&job.rule.id).text),
        RuleRun::Ran(Ran::Failed(note)) => Err(note.text.clone()),
        // one that stopped at its timeout read nothing to compare
        RuleRun::Ran(Ran::TimedOut(_)) => Err("the run there did not finish in time".to_owned()),
        // what it did not check there cannot be told from what is new
        _ => before.partial.clone().map_or(Ok(before), Err),
    }
}

/// Whether the base can be shown to the server of the job's operation (06.156): it has one, and each changed file
/// of its language was edited in place. One the change added or deleted cannot be shown: the server reads the disk
/// for which modules exist.
fn shown(exec: &Exec<'_>, mode: ActionMode, check: &RunCheck, change: &crate::change::Change) -> bool {
    let Action::Tool { tool, op, .. } = &mode.runs(check).action else {
        return false;
    };
    let Some(spec) = exec.tools.catalog().tool(tool) else {
        return false;
    };
    let serves = spec.language_server.as_ref().filter(|_| spec.is_served(op.as_str()));
    let edited = |p: &String| change.in_base.contains(p) && change.existing.contains(p);
    serves.is_some_and(|s| change.changed.iter().all(|p| edited(p) || s.reads.language_id(p).is_none()))
}

/// The change's files as the base has them (06.156): each changed one's base text.
fn overlay(change: &crate::change::Change) -> Vec<forge_sdk::types::Overlaid> {
    change
        .changed
        .iter()
        .filter_map(|path| {
            let text = forge_core::fs::Content::read(&change.base_copy(path)?).text()?;
            Some(forge_sdk::types::Overlaid { path: path.clone(), text })
        })
        .collect()
}

/// A keyed run that could not be compared, for `why`: each candidate stays as its producer placed it, with the note.
fn uncompared(change: &crate::change::Change, job: &Job<'_>, done: &mut Done, why: &str) {
    let Work::Run { check, mode, .. } = job.work else {
        return;
    };
    let counts = match &mode.runs(check).action {
        Action::Function { .. } | Action::Extension { .. } => "only what is about the changed files counts",
        Action::Tool { .. } | Action::Shell(_) => "all of it counts",
    };
    done.notes.push(not_compared(change, job, why, counts));
    exec::action::attribute_by_key(done, None, change);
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
    cands.retain(|c| c.finding.paths().next().is_none() || c.finding.paths().any(|p| run.is_changed(p)));
    if cands.is_empty() {
        done.run = RuleRun::Ran(Ran::Clean);
    }
}

/// 04.129: the files a files action was given through `files_via: {data}` stand for the changed files they were
/// mapped from, so what names them is the change's.
pub(super) fn mapped_are_the_changes(job: &Job<'_>, done: &mut Done) {
    let Work::Run { check, mode: ActionMode::Files, .. } = job.work else {
        return;
    };
    if check.files_via.is_none() {
        return;
    }
    let RuleRun::Ran(Ran::Found(cands) | Ran::TimedOut(cands)) = &mut done.run else {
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
        .about(&job.rule.id)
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
    matches!(mode.runs(check).action, Action::Function { .. } | Action::Extension { .. })
}

/// A base tree, made once per run when a comparison first needs it.
pub(super) type BaseTreeCell = std::cell::OnceCell<Result<crate::base_tree::BaseTree, String>>;

/// 08.15–08.18: where the branch's change could not be had, each checked `base: branch` job says what it was compared
/// with instead.
pub(super) fn branch_stood_in(planned: &mut [Planned<'_>], text: &str) {
    for p in planned.iter_mut().filter(|p| branch_based(&p.job)) {
        if let Some(done) = p.done.as_mut().filter(|d| d.run.counts_as_checked()) {
            done.notes.push(Note::new(NoteKind::NotEnforced, text.to_owned()).about(&p.job.rule.id));
        }
    }
}
