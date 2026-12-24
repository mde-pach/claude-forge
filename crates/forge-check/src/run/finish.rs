//! The end of a run: attribution of what only unchanged files hold (08.43, 08.44), the disposition of every
//! candidate (08.50) and the run result.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::ids::RuleId;
use forge_core::output::{Note, NoteKind, Output};
use forge_packs::model::items::Phase;

use super::{Check, Planned, RunResult, Steps};
use crate::change::Coverage;
use crate::exec::{Done, Job, Work};
use crate::outcome::{Candidate, Origin, Part, Ran, RuleRun, RuleRunRecord, Skip};
use crate::policy::{BaseComparison, Elsewhere, RunPolicy, Trigger, traits};
use crate::settle::{Disposition, RunCandidates};

impl<'c> Check<'_, '_, 'c> {
    /// Attribution of what only unchanged files hold (08.43, 08.44), the disposition, and the run result.
    pub(super) fn finish(
        &self,
        policy: &RunPolicy,
        trigger: Trigger,
        coverage: &Coverage,
        steps: Steps<'c>,
    ) -> RunResult {
        let Steps { planned, timings } = steps;
        let mut output = Output::default();
        let mut records = Vec::new();
        let mut runs = Vec::new();
        let mut rewrote = Vec::new();
        let mut formatted = Vec::new();
        // 08.29: the type service's absence, said once per reason with the rules it skips
        let mut untyped: BTreeMap<String, BTreeSet<RuleId>> = BTreeMap::new();
        for Planned { job, done, .. } in planned {
            let Some(mut done) = done else { continue };
            rewrote.extend(done.rewrote.iter().map(|r| r.path.clone()));
            formatted.append(&mut done.formatted);
            attribute(policy, coverage, &job, &mut done);
            if let RuleRun::Skipped(Skip::NeedsTypeService(why)) = &done.run {
                untyped.entry(why.clone()).or_default().insert(job.rule.id.clone());
            } else if let RuleRun::Skipped(skip) = &done.run
                && !skip.is_silent()
            {
                output.note(skip.note(&job.rule.id));
            }
            if let RuleRun::Ran(Ran::Failed(note)) = &done.run {
                done.notes.push(note.clone());
            }
            // A note a rule run gives about no item is about its rule (06.30, 08.33); pack code may name another.
            for n in &mut done.notes {
                n.about.get_or_insert_with(|| (&job.rule.id).into());
                output.note(n.clone());
            }
            if !done.run.candidates().is_empty() {
                runs.push(RunCandidates::of(&job, done.run.candidates()));
            }
            records.push(RuleRunRecord {
                rule: job.rule.id.clone(),
                unit: job.unit.dir.clone(),
                part: job.part,
                run: done.run,
                notes: done.notes,
            });
        }
        if let Some(change) = coverage.change() {
            for path in &change.unknown {
                let text = match (change.is_changed(path), change.existing.contains(path)) {
                    (true, true) => unknown_before(path),
                    // deleted: nothing is judged that its content then would tell
                    (true, false) => continue,
                    (false, _) => format!("{path}: it cannot be read, so it is not judged"),
                };
                output.note(Note::new(NoteKind::NotEnforced, text));
            }
        }
        for (why, rules) in untyped {
            output.note(crate::outcome::untyped(&why, &rules));
        }
        let checked: BTreeSet<RuleId> =
            records.iter().filter(|r| r.run.counts_as_checked()).map(|r| r.rule.clone()).collect();
        let not_applicable = not_applicable(&records);
        for id in &not_applicable {
            output.note(Note::new(NoteKind::NotApplicable, NOT_APPLICABLE).about(id));
        }
        let settlement = self.settle(policy, runs);
        // The findings that block, then the advice the policy shows (11.25), each in run order.
        for wanted in [Disposition::Blocks, Disposition::Advice] {
            for s in settlement.settled.iter().filter(|s| s.disposition == wanted) {
                output.finding(s.finding.clone());
            }
        }
        let hints = self.hints(&output);
        let status = policy.ends(settlement.status());
        rewrote.sort();
        rewrote.dedup();
        formatted.sort();
        formatted.dedup();
        RunResult {
            trigger,
            status,
            output,
            settlement,
            rule_runs: records,
            checked,
            not_applicable,
            rewrote,
            formatted,
            hints,
            timings,
        }
    }

    /// Each rule with a shown finding that has a hint, and its hint, in the order the rules' findings are shown
    /// (04.18).
    fn hints(&self, output: &Output) -> Vec<(RuleId, String)> {
        let mut hints: Vec<(RuleId, String)> = Vec::new();
        for f in &output.findings {
            let Some(text) = self.plan.rule(&f.rule).and_then(|pr| pr.rule.hint.as_deref()) else {
                continue;
            };
            if !hints.iter().any(|(r, _)| *r == f.rule) {
                hints.push((f.rule.clone(), text.to_owned()));
            }
        }
        hints
    }
}

/// What a run says of a changed path whose content at the turn's start nothing kept (08.11).
fn unknown_before(path: &str) -> String {
    format!(
        "{path}: uncommitted at the start of the turn and not copied then (too large, or it could not be \
         read), so what this change added to it is unknown: nothing in it counts as added"
    )
}

/// A job's findings after the steps: those in a file a fix rewrote are the change's (08.34), what only unchanged files
/// hold as the policy says (08.43, 08.44).
fn attribute(policy: &RunPolicy, coverage: &Coverage, job: &Job<'_>, done: &mut Done) {
    let RuleRun::Ran(Ran::Found(cands) | Ran::TimedOut(cands)) = &mut done.run else {
        return;
    };
    // A file a fix rewrote is the change's from then on (08.34): a finding is placed again by the file it is in, never
    // by another it names (08.42).
    if let Some(change) = coverage.change() {
        let changed = |c: &&mut Candidate| c.finding.location.as_ref().is_some_and(|l| change.is_changed(&l.path));
        let rewritten = cands.iter_mut().filter(|c| c.origin == Origin::InUnchangedFile).filter(changed);
        rewritten.for_each(|c| c.origin = Origin::InChangedFile);
    }
    let phase = match job.work {
        Work::Run { check, .. } => Some(check.phase),
        _ => None,
    };
    elsewhere(policy, phase, cands, (job, &mut done.notes));
    if cands.is_empty() {
        done.run = RuleRun::Ran(Ran::Clean);
    }
}

/// The rules whose every enforcement was not applicable (08.28).
fn not_applicable(records: &[RuleRunRecord]) -> BTreeSet<RuleId> {
    let mut by_rule: BTreeMap<&RuleId, Vec<&RuleRun>> = BTreeMap::new();
    for r in records.iter().filter(|r| r.part != Part::Fix) {
        by_rule.entry(&r.rule).or_default().push(&r.run);
    }
    by_rule
        .into_iter()
        .filter(|(_, rs)| !rs.is_empty() && rs.iter().all(|r| matches!(r, RuleRun::NotApplicable)))
        .map(|(id, _)| id.clone())
        .collect()
}

/// The note of a rule whose every enforcement was not applicable (08.28).
const NOT_APPLICABLE: &str =
    "not applicable to the whole project: it holds what a change does, against what was there before";

/// What becomes of the candidates a run's diagnostics give only in unchanged files (08.43, 08.44): the policy says
/// whether they are dropped (with a note or not), compared with the base, or all count.
fn elsewhere(policy: &RunPolicy, phase: Option<Phase>, cands: &mut Vec<Candidate>, done: (&Job<'_>, &mut Vec<Note>)) {
    let Some(phase) = phase else { return };
    let (job, notes) = done;
    let only_elsewhere = !cands.is_empty() && cands.iter().all(|c| c.origin == Origin::InUnchangedFile);
    if !only_elsewhere {
        return;
    }
    let about = &job.rule.id;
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
