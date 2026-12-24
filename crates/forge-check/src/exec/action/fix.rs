//! A rule's fix (04.78–04.81, 08.39): applied where the run policy applies fixes, what it rewrote said as advice.

use forge_core::output::{Finding, Severity};
use forge_packs::model::items::{Action, Fix};

use super::{Ended, perform, snapshot};
use crate::exec::{Done, Exec, Job, Reported, Rewrite};
use crate::outcome::{Candidate, Ran, RuleRun};
use crate::policy::{Fixes, PhaseMode};

/// Applies a rule's fix where the run policy applies fixes (04.78–04.81, 08.39).
pub(crate) fn fix(exec: &Exec<'_>, job: &Job<'_>, fix: &Fix) -> Done {
    if exec.policy.fixes == Fixes::NotApplied {
        return Done::of(RuleRun::NotDue);
    }
    let before = snapshot(exec.root, &job.files);
    let p = perform(exec, job, &fix.apply, &job.files, exec.policy.default_timeout);
    // 04.81: after an edit, what the fix still reports is the rule's lint result, when it `reports`
    let reports = (fix.reports && exec.policy.phase_mode == PhaseMode::AfterEdit && matches!(p.ended, Ended::Read(_)))
        .then(|| Reported { performed: p.clone(), left: snapshot(exec.root, &job.files) });
    let mut notes = p.notes;
    let rewrote: Vec<Rewrite> = before
        .into_iter()
        .filter(|(path, bytes)| std::fs::read(exec.root.join(path)).ok() != *bytes)
        .map(|(path, before)| Rewrite { path, before })
        .collect();
    // What the fixer still reports is the rule's enforcements' to say: only what it fixed is read here.
    let output = match p.ended {
        Ended::Read(r) => r.output,
        Ended::TimedOut { output, .. } => output,
        Ended::NothingToRead => String::new(),
        Ended::Skipped(s) => return Done { notes, ..Done::skipped(s) },
        Ended::Failed(n) => {
            notes.push(n);
            String::new()
        }
    };
    let run = if rewrote.is_empty() {
        Ran::Clean
    } else {
        let changed: Vec<&str> = rewrote.iter().map(|r| r.path.as_str()).collect();
        let message = format!("Forge applied {} to {}.", fixed_codes(exec, &fix.apply, &output), changed.join(", "));
        let finding = Finding::new(job.rule.id.clone(), Severity::Advice, message);
        Ran::Found(vec![Candidate { finding, origin: exec.self_origin() }])
    };
    Done { run: RuleRun::Ran(run), notes, rewrote, formatted: Vec::new(), rerun: None, reports }
}

/// The codes a fix run fixed, as its tool's fix summary says (06.81); `safe fixes` when it says none.
fn fixed_codes(exec: &Exec<'_>, apply: &Action, output: &str) -> String {
    let Action::Tool { tool, .. } = apply else {
        return "safe fixes".to_owned();
    };
    let mut codes: Vec<String> = exec
        .tools
        .spec(tool)
        .map(|s| s.diagnostics.fixed(output))
        .unwrap_or_default()
        .into_iter()
        .flat_map(|(_, c)| c)
        .collect();
    codes.sort();
    codes.dedup();
    if codes.is_empty() { "safe fixes".to_owned() } else { codes.join(", ") }
}
