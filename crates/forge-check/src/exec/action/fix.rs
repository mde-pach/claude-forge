//! A rule's fix (04.78–04.81, 08.39): applied where the run policy applies fixes, what it rewrote said as advice.

use forge_core::output::{Finding, Severity};
use forge_packs::model::items::{Action, Fix};

use super::{Ended, perform, snapshot};
use crate::exec::{Done, Exec, Job, Reported, Rewrite};
use crate::outcome::{Candidate, Ran, RuleRun};
use crate::policy::PhaseMode;

/// Applies a rule's fix (04.78–04.81, 08.39): its job is made only where the run policy applies fixes.
pub(crate) fn fix(exec: &Exec<'_>, job: &Job<'_>, fix: &Fix) -> Done {
    let before = snapshot(exec.root, &job.files);
    let p = perform(exec, job, &fix.apply, &job.files);
    // 04.81: after an edit, what the fix still reports is the rule's lint result, when it `reports`
    let reports = (fix.reports && exec.policy.phase_mode == PhaseMode::AfterEdit && matches!(p.ended, Ended::Read(_)))
        .then(|| Reported { performed: p.clone(), left: snapshot(exec.root, &job.files) });
    let mut notes = p.notes;
    // What the fixer still reports is the rule's enforcements' to say: only what it fixed is read here.
    let output = match p.ended {
        Ended::Read(r) => {
            notes.extend(r.notes);
            notes.extend(r.beside.into_iter().filter_map(|beside| match beside {
                Ended::Skipped(skip) => Some(skip.note(&job.rule.id)),
                Ended::Failed(note) => Some(note),
                Ended::Read(_) | Ended::NothingToRead | Ended::TimedOut { .. } => None,
            }));
            r.output
        }
        Ended::TimedOut { output, .. } => output,
        Ended::NothingToRead => return Done { notes, ..Done::of(RuleRun::NotDue) },
        Ended::Skipped(s) => return Done { notes, ..Done::skipped(s) },
        Ended::Failed(n) => {
            notes.push(n);
            String::new()
        }
    };
    Done { notes, reports, ..applied(exec, job, before, &fixed_codes(exec, &fix.apply.action, &output)) }
}

/// What a fix that applied `what` did: the files that no longer hold what they did `before`, said as advice (04.80).
pub(crate) fn applied(exec: &Exec<'_>, job: &Job<'_>, before: Vec<(String, Option<Vec<u8>>)>, what: &str) -> Done {
    let rewrote: Vec<Rewrite> = before
        .into_iter()
        .filter(|(path, bytes)| std::fs::read(exec.root.join(path)).ok() != *bytes)
        .map(|(path, before)| Rewrite { path, before })
        .collect();
    if rewrote.is_empty() {
        return Done::of(RuleRun::Ran(Ran::Clean));
    }
    let changed: Vec<&str> = rewrote.iter().map(|r| r.path.as_str()).collect();
    let message = format!("Forge applied {what} to {}.", changed.join(", "));
    let finding = Finding::new(job.rule.id.clone(), Severity::Advice, message);
    let found = Ran::Found(vec![Candidate { finding, origin: exec.self_origin() }]);
    Done { rewrote, ..Done::of(RuleRun::Ran(found)) }
}

/// The codes a fix run fixed, as its operation's `fixed` reads them (06.81); `safe fixes` when it says none.
fn fixed_codes(exec: &Exec<'_>, apply: &Action, output: &str) -> String {
    let op = match apply {
        Action::Tool { tool, op, .. } => exec.tools.catalog().tool(tool).and_then(|s| s.operations.get(op)),
        _ => None,
    };
    let codes: Vec<String> = op.map(|op| op.fixed(output)).unwrap_or_default().into_iter().collect();
    if codes.is_empty() { "safe fixes".to_owned() } else { codes.join(", ") }
}
