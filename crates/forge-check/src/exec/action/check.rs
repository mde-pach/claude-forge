//! A `run` enforcement (08.41–08.47): its action performed, what it gave judged into candidates.

use std::collections::BTreeSet;
use std::time::Duration;

use forge_core::glob::Glob;
use forge_core::output::{Finding, Note, NoteKind, Severity};
use forge_packs::model::items::{Action, RunCheck};
use forge_sdk::action::Attribution;

use super::{Ended, Reading, Readout, perform, restore, rewritten, snapshot};
use crate::exec::files::{Set, Tree};
use crate::exec::{ActionMode, Done, Exec, Job, Voice};
use crate::outcome::{Candidate, Origin, Ran, RuleRun, Skip};
use crate::policy::{ByFile, PhaseTraits, Rewrites, traits};

/// The excerpt of an output: its first non-empty lines, at most `lines` (08.47).
pub(crate) fn excerpt(output: &str, lines: usize) -> String {
    let kept: Vec<&str> = output.lines().filter(|l| !l.trim().is_empty()).take(lines).collect();
    if kept.is_empty() { "(it printed nothing)".to_owned() } else { kept.join("\n") }
}

/// Runs one action of a `run` enforcement and reads what it means (08.41–08.47).
pub(crate) fn run_check(exec: &Exec<'_>, job: &Job<'_>, check: &RunCheck, mode: ActionMode, voice: Voice) -> Done {
    // a shared run given its units' files (08.67) runs the files action on them
    let runs = match &job.shared {
        Some(s) if !s.files.is_empty() => check.files_action(),
        _ => mode.runs(check),
    };
    let action = &runs.action;
    // A whole tool operation or shell judges the unit itself, or takes the rule's files; a function or extension is given the run's files
    // either way (08 Formats, action request `files`).
    let files: &[String] = match (mode, action) {
        (ActionMode::Whole, Action::Tool { .. } | Action::Shell(_)) => &[],
        (ActionMode::Whole | ActionMode::Files, _) => &job.files,
    };
    let restores = exec.policy.rewrites == Rewrites::Restored && mode == ActionMode::Files;
    // A silent action keeps what it rewrites (08.24): which files it rewrote is said after a Bash edit (09.59).
    let keeps = !restores && voice == Voice::Silent && mode == ActionMode::Files;
    let before = if restores || keeps { snapshot(exec.root, files) } else { Vec::new() };
    let mut performed = match &job.reported {
        Some(fixed) => fixed.clone(),
        None => perform(exec, job, runs, files),
    };
    let judge = Judge { exec, job, check, mode, traits: traits(check.phase) };
    if let Ended::Read(r) = &mut performed.ended {
        judge.keep_the_entrys(r);
    }
    let restored = if restores { restore(exec.root, &before) } else { Vec::new() };
    let mut candidates: Vec<Candidate> = restored.iter().map(|p| judge.rewritten(p, &performed.command)).collect();
    let mut done = Done::of(RuleRun::Ran(Ran::Clean));
    if keeps {
        let by = match action {
            Action::Tool { tool, .. } => tool.to_string(),
            _ => job.rule.id.to_string(),
        };
        done.formatted = rewritten(exec.root, &before).into_iter().map(|p| (p, by.clone())).collect();
    }
    done.notes = performed.notes;
    let mut stopped = Vec::new();
    if let Ended::Read(r) = &mut performed.ended {
        done.notes.append(&mut r.notes);
        stopped = judge.beside(&mut done, std::mem::take(&mut r.beside));
    }
    let run = match performed.ended {
        Ended::NothingToRead if !candidates.is_empty() => RuleRun::Ran(Ran::Found(candidates)),
        Ended::NothingToRead if job.wanted => RuleRun::Skipped(Skip::NothingToRead(nothing_to_read(exec, action))),
        Ended::NothingToRead => RuleRun::NotDue,
        Ended::Skipped(skip) => RuleRun::Skipped(skip),
        Ended::Failed(note) => RuleRun::Ran(Ran::Failed(note)),
        Ended::TimedOut { after, output } => {
            candidates.push(judge.timed_out(after, &output));
            RuleRun::Ran(Ran::TimedOut(candidates))
        }
        Ended::Read(_) if voice == Voice::Silent => RuleRun::Ran(Ran::Clean),
        Ended::Read(r) => judge.read(&mut done, candidates, r),
    };
    done.run = with_stopped(run, stopped);
    done
}

/// `run`, timed out where some of its action's runs were `stopped`: what the others found, then these.
fn with_stopped(run: RuleRun, stopped: Vec<Candidate>) -> RuleRun {
    if stopped.is_empty() {
        return run;
    }
    let found = if let RuleRun::Ran(Ran::Found(found)) = run { found } else { Vec::new() };
    RuleRun::Ran(Ran::TimedOut(found.into_iter().chain(stopped).collect()))
}

/// Which files `action`, an operation, reads, none of them in the change (06.71).
fn nothing_to_read(exec: &Exec<'_>, action: &Action) -> String {
    let Action::Tool { tool, op, .. } = action else { return "the change holds no file it reads".to_owned() };
    let decl = exec.tools.catalog().tool(tool).and_then(|t| t.operations.get(op));
    let reads: Vec<&str> = decl.iter().flat_map(|op| &op.reads).map(Glob::as_str).collect();
    let what = if reads.is_empty() { "the rule's files".to_owned() } else { reads.join(", ") };
    format!("{tool}/{op} reads {what}, and the change holds none")
}

/// What a `run` enforcement's action gave, judged.
struct Judge<'a> {
    exec: &'a Exec<'a>,
    job: &'a Job<'a>,
    check: &'a RunCheck,
    mode: ActionMode,
    traits: PhaseTraits,
}

impl Judge<'_> {
    /// Of what the action says of files, keeps what is about the entry's.
    fn keep_the_entrys(&self, r: &mut Readout) {
        if self.check.of.is_every_file() {
            return;
        }
        let tree = Tree::new(self.exec, self.job.rule, &self.job.unit);
        let of = Set::of_the_scope(&tree, &self.check.of, &[]);
        let named: BTreeSet<&str> =
            r.findings.iter().filter_map(|f| Some(f.location.as_ref()?.path.as_str())).collect();
        let ours = of.take(named.into_iter().map(|path| tree.path_of(path)).collect());
        let ours: BTreeSet<String> = ours.iter().map(|path| tree.repo(path)).collect();
        r.retain(|f| f.location.as_ref().is_none_or(|l| ours.contains(&l.path)));
    }

    /// Says in `done` what some of the action's runs did not check, while others did (06.74): the candidates of those
    /// that were stopped.
    fn beside(&self, done: &mut Done, runs: Vec<Ended>) -> Vec<Candidate> {
        let mut stopped = Vec::new();
        for run in runs {
            match run {
                Ended::TimedOut { after, output } => stopped.push(self.timed_out(after, &output)),
                Ended::Skipped(skip @ Skip::Unavailable(_)) => done.notes.push(skip.note(&self.job.rule.id)),
                Ended::Skipped(skip) => done.unfinished(skip.note(&self.job.rule.id)),
                Ended::Failed(note) => done.unfinished(note),
                Ended::Read(_) | Ended::NothingToRead => {}
            }
        }
        stopped
    }

    /// A candidate about the run as a whole.
    fn about_run(&self, origin: Origin, message: String) -> Candidate {
        Candidate { finding: Finding::new(self.job.rule.id.clone(), Severity::Error, message), origin }
    }

    /// A file the action rewrote and the run put back (08.35).
    fn rewritten(&self, path: &str, command: &str) -> Candidate {
        let message = format!(
            "This file is not as its formatter or fixer writes it: run `{command}`, then add it and commit again."
        );
        Candidate {
            finding: crate::exec::finding_at(&self.job.rule.id, Severity::Error, path, None, message),
            origin: self.exec.origin_by_file(Some(path)),
        }
    }

    /// An action stopped at its own timeout (08.31).
    fn timed_out(&self, after: Duration, output: &str) -> Candidate {
        let message = format!(
            "timed out after {}s and was stopped (a hung test, or a service that never answers?); its output until then:\n{}",
            after.as_secs(),
            excerpt(output, self.traits.excerpt_lines)
        );
        self.about_run(Origin::Failure, message)
    }

    /// Where a finding of the run stands (08.43): by its file when the phase judges by file.
    fn origin(&self, attribution: Attribution, f: &Finding) -> Origin {
        let exec = self.exec;
        let by_file = match self.traits.by_file {
            ByFile::Yes => true,
            ByFile::WhenWholeRan => self.mode == ActionMode::Whole || !exec.whole(),
            ByFile::No => false,
        };
        match attribution {
            // one with a key to compare is placed after (`read`)
            Attribution::SelfAttributed | Attribution::ByKey(_) => exec.self_origin(),
            Attribution::ByFile | Attribution::OnlyNew if exec.whole() => Origin::WholeProject,
            Attribution::ByFile | Attribution::OnlyNew if by_file => {
                exec.origin_by_file(f.location.as_ref().map(|l| l.path.as_str()))
            }
            Attribution::ByFile | Attribution::OnlyNew => Origin::Unlocated,
        }
    }

    /// What a run that read its output means, after `candidates` (the files it rewrote).
    fn read(&self, done: &mut Done, mut candidates: Vec<Candidate>, r: Readout) -> RuleRun {
        let failed = r.status != 0;
        // 08.47: the unread failure of a phase not judged by file is one candidate, its header and excerpt, unless
        // its output starts with a location.
        let unlocated = self.traits.by_file == ByFile::No && r.findings.first().is_some_and(|f| f.location.is_none());
        let unread_failure = r.read == Reading::Plain && failed && (r.findings.is_empty() || unlocated);
        if let Some(mut keyed) = r.keyed.filter(|_| !unread_failure && !self.exec.whole()) {
            keyed.keys.splice(0..0, vec![None; candidates.len()]);
            done.rerun = Some(keyed);
        }
        if !unread_failure {
            candidates.extend(crate::exec::candidates(r.findings, |f| self.origin(r.attribution, f)));
        }
        if let Some(rerun) = done.rerun.as_ref().filter(|_| matches!(r.attribution, Attribution::ByKey(_))) {
            // not the change's until the base run says so (08.71)
            for (c, _) in candidates.iter_mut().zip(&rerun.keys).filter(|(_, k)| k.is_some()) {
                c.origin = Origin::InUnchangedFile;
            }
        }
        match (r.read, failed, candidates.is_empty()) {
            (_, _, true) if unread_failure => {
                let header = self.traits.header;
                // a shell command's or pack code's exit and output are what the rule says; a tool's say it failed,
                // unless a line of it is one of the tool's diagnostics (06.80)
                let origin = match self.mode.runs(self.check).action {
                    Action::Tool { .. } if !unlocated => Origin::Failure,
                    _ if self.exec.whole() => Origin::WholeProject,
                    _ => Origin::Unlocated,
                };
                let excerpt = excerpt(&r.output, self.traits.excerpt_lines);
                candidates.push(self.about_run(origin, format!("{header}\n{excerpt}")));
                RuleRun::Ran(Ran::Found(candidates))
            }
            (_, _, true) => RuleRun::Ran(Ran::Clean),
            (Reading::Plain, false, false) => {
                let note = Note::new(NoteKind::NotApplicable, "ok: only warnings");
                done.notes.push(note.about(&self.job.rule.id));
                RuleRun::Ran(Ran::OnlyWarnings)
            }
            (_, _, false) if candidates.iter().all(|c| forge_file(&c.finding)) => RuleRun::Ran(Ran::OnlyForgeFiles),
            (_, _, false) => RuleRun::Ran(Ran::Found(candidates)),
        }
    }
}

/// 06.83: the candidates of a keyed run lose those whose key the same run on the base also gave (each base finding
/// removes one, never by line); a candidate about a file the base did not have becomes advice when the rule says
/// `new_file: advice`. `before` is the base run's result, `None` when it gave nothing.
pub(crate) fn attribute_by_key(done: &mut Done, before: Option<&Done>, change: &crate::change::Change) {
    let Some(rerun) = done.rerun.take() else {
        return;
    };
    let RuleRun::Ran(Ran::Found(cands) | Ran::TimedOut(cands)) = &mut done.run else {
        return;
    };
    let was = before.and_then(|b| b.rerun.as_ref()).into_iter().flat_map(|r| r.keys.iter().flatten().cloned());
    let mut keys = rerun.keys.into_iter();
    crate::exec::drop_seen(
        cands,
        was,
        |_| keys.next().flatten(),
        |c, key| {
            let no_base = c.finding.location.as_ref().is_some_and(|l| !change.in_base.contains(&l.path));
            if key.is_some() && no_base && rerun.new_file_advice {
                c.finding.severity = Severity::Advice;
            }
            // the base run did not give it: the change caused it, in whatever file it is (06.83, 08.43)
            if before.is_some_and(|b| matches!(b.run, RuleRun::Ran(_))) && c.origin == Origin::InUnchangedFile {
                c.origin = Origin::CausedElsewhere;
            }
        },
    );
    if cands.is_empty() {
        done.run = RuleRun::Ran(Ran::Clean);
    }
}

/// Whether a finding is about a file Forge owns (08.30).
fn forge_file(f: &Finding) -> bool {
    f.location.as_ref().is_some_and(|l| forge_model::is_forges_own(&l.path))
}
