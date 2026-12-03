//! How a run reads for a person (`forge check`) and for scripts (`--json`).

use forge_core::Severity;
use serde_json::json;

use crate::checker::Outcome;

/// Findings with their rule ids (errors first, then advice), then the notes.
pub fn person_text(o: &Outcome) -> String {
    let mut out = String::new();
    let errors = o
        .report
        .findings
        .iter()
        .filter(|f| f.severity == Severity::Error);
    let advice = o
        .report
        .findings
        .iter()
        .filter(|f| f.severity == Severity::Advice);
    for f in errors.chain(advice) {
        out.push_str(&f.person_text());
        out.push('\n');
    }
    if !o.report.notes.is_empty() {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str("Notes:\n");
        for n in &o.report.notes {
            out.push_str(&format!("  {n}\n"));
        }
    }
    out
}

/// The whole project's audit (`forge check --all`) for a person: what was not covered first
/// (rules skipped or not enforced, rules that only judge a change), then a count per rule, then
/// every finding grouped by rule, errors before advice, then the other notes.
pub fn audit_text(o: &Outcome) -> String {
    use forge_core::NoteKind;
    use std::collections::{BTreeMap, BTreeSet};
    let mut out = String::new();
    let findings = &o.report.findings;
    let errors = findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .count();
    let advice = findings.len() - errors;
    // per rule: errors, advice, files; errors' rules first, each in the order met
    let mut order: Vec<&str> = Vec::new();
    let mut by_rule: BTreeMap<&str, (usize, usize, BTreeSet<&str>)> = BTreeMap::new();
    for sev in [Severity::Error, Severity::Advice] {
        for f in findings.iter().filter(|f| f.severity == sev) {
            let e = by_rule.entry(f.rule.as_str()).or_insert_with(|| {
                order.push(f.rule.as_str());
                (0, 0, BTreeSet::new())
            });
            if sev == Severity::Error {
                e.0 += 1;
            } else {
                e.1 += 1;
            }
            if let Some(p) = &f.path {
                e.2.insert(p.as_str());
            }
        }
    }
    let files: BTreeSet<&str> = findings.iter().filter_map(|f| f.path.as_deref()).collect();
    out.push_str(&format!(
        "Audit: {errors} {}, {advice} advice, from {} {}, in {} {}.\n",
        plural(errors, "error", "errors"),
        order.len(),
        plural(order.len(), "rule", "rules"),
        files.len(),
        plural(files.len(), "file", "files"),
    ));
    // what ran, so a pass says what it covered
    let failing: BTreeSet<&str> = findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .map(|f| f.rule.as_str())
        .collect();
    // a rule that only judges a change is named below, not counted as a pass
    let inapplicable: BTreeSet<&str> = o
        .report
        .notes
        .iter()
        .filter(|n| n.kind == NoteKind::NotApplicable)
        .filter_map(|n| n.rule.as_deref())
        .collect();
    let ran: Vec<&str> = o
        .checked
        .iter()
        .map(String::as_str)
        .filter(|r| !inapplicable.contains(r))
        .collect();
    let passed: Vec<&str> = ran
        .iter()
        .copied()
        .filter(|r| !failing.contains(r))
        .collect();
    out.push_str(&format!(
        "Checked: {} {} ran, {} passed{}{}\n",
        ran.len(),
        plural(ran.len(), "rule", "rules"),
        passed.len(),
        if passed.is_empty() { "" } else { ": " },
        passed.join(", ")
    ));
    let uncovered = |k: NoteKind| {
        matches!(
            k,
            NoteKind::MissingTool | NoteKind::NotEnforced | NoteKind::ForgeFailure
        )
    };
    let section = |out: &mut String, title: &str, notes: &[&forge_core::Note]| {
        if notes.is_empty() {
            return;
        }
        out.push_str(&format!("\n{title}\n"));
        for n in notes {
            out.push_str(&format!("  {n}\n"));
        }
    };
    let notes = &o.report.notes;
    let not_covered: Vec<&forge_core::Note> = notes.iter().filter(|n| uncovered(n.kind)).collect();
    section(
        &mut out,
        "Not covered (install what is missing, then run it again):",
        &not_covered,
    );
    let na: Vec<&str> = notes
        .iter()
        .filter(|n| n.kind == NoteKind::NotApplicable)
        .filter_map(|n| n.rule.as_deref())
        .collect();
    if !na.is_empty() {
        out.push_str(&format!(
            "\nNot applicable without a change (they hold what a change does): {}\n",
            na.join(", ")
        ));
    }
    if !order.is_empty() {
        out.push_str("\nBy rule:\n");
        let width = order.iter().map(|r| r.len()).max().unwrap_or(0);
        for r in &order {
            let (e, a, fs) = &by_rule[r];
            let mut what = Vec::new();
            if *e > 0 {
                what.push(format!("{e} {}", plural(*e, "error", "errors")));
            }
            if *a > 0 {
                what.push(format!("{a} advice"));
            }
            let n = fs.len();
            let inf = if n > 0 {
                format!(" in {n} {}", plural(n, "file", "files"))
            } else {
                String::new()
            };
            out.push_str(&format!("  {r:<width$}  {}{inf}\n", what.join(", ")));
        }
        for r in &order {
            let (e, a, _) = &by_rule[r];
            out.push_str(&format!("\n{r} ({})\n", e + a));
            for sev in [Severity::Error, Severity::Advice] {
                // a message several findings share is said once, then where each is
                let mut groups: Vec<(&str, Vec<&forge_core::Finding>)> = Vec::new();
                for f in findings
                    .iter()
                    .filter(|f| f.rule == *r && f.severity == sev)
                {
                    match groups.iter_mut().find(|(m, _)| *m == f.message) {
                        Some((_, fs)) => fs.push(f),
                        None => groups.push((f.message.as_str(), vec![f])),
                    }
                }
                for (message, fs) in groups {
                    if let [f] = fs.as_slice() {
                        for (i, l) in f.agent_text().lines().enumerate() {
                            out.push_str(if i == 0 { "  " } else { "    " });
                            out.push_str(l);
                            out.push('\n');
                        }
                        continue;
                    }
                    let advice = if sev == Severity::Advice {
                        "Advice: "
                    } else {
                        ""
                    };
                    for (i, l) in message.lines().enumerate() {
                        out.push_str(if i == 0 { "  " } else { "    " });
                        if i == 0 {
                            out.push_str(advice);
                        }
                        out.push_str(l);
                        out.push('\n');
                    }
                    for f in fs {
                        let at = match (&f.path, f.line) {
                            (Some(p), Some(l)) => format!("{p}:{l}"),
                            (Some(p), None) => p.clone(),
                            _ => continue,
                        };
                        out.push_str(&format!("    - {at}\n"));
                    }
                }
            }
        }
    }
    let rest: Vec<&forge_core::Note> = notes
        .iter()
        .filter(|n| !uncovered(n.kind) && n.kind != NoteKind::NotApplicable)
        .collect();
    section(&mut out, "Notes:", &rest);
    out
}

fn plural<'a>(n: usize, one: &'a str, many: &'a str) -> &'a str {
    if n == 1 { one } else { many }
}

/// The run as JSON: status, exit code, findings (with their agent text), notes.
pub fn json(o: &Outcome) -> serde_json::Value {
    json!({
        "status": o.status,
        "exit": o.exit,
        "findings": o.report.findings.iter().map(|f| json!({
            "rule": f.rule, "severity": f.severity, "path": f.path, "line": f.line,
            "message": f.message, "agent_text": f.agent_text(),
        })).collect::<Vec<_>>(),
        "notes": o.report.notes,
        "checked": o.checked,
        "timings_ms": {"forge": o.timings.forge.as_millis() as u64, "tools": o.timings.tools.as_millis() as u64},
    })
}

/// For a person whose commit the commit-time check (`--changed`) refused: the forge.yaml
/// `accept:` entry that would accept each failing finding instead of fixing it (§10.5), by rule
/// and file, or by its text when it names no file. Empty when nothing failed or nothing can be
/// named precisely (a multi-line failure with no file). Never part of the agent's text.
/// `config`: the repository's forge.yaml as it is (None: it has none), so the snippet pastes into
/// it as it stands: a whole file with its `forge: "<version>"` where there is none, the entries
/// for its `accept:` list where it has one, the list where it has not.
pub fn accept_hint(o: &Outcome, config: Option<&str>, version: &str) -> String {
    let q = |s: &str| serde_json::to_string(s).unwrap_or_default();
    let mut entries: Vec<String> = Vec::new();
    for f in o
        .report
        .findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
    {
        let entry = match &f.path {
            Some(p) => format!(
                "  - {{rule: {}, file: {}, reason: \"<why>\"}}",
                f.rule,
                q(p)
            ),
            None if !f.message.contains('\n') => format!(
                "  - {{rule: {}, change: {}, reason: \"<why>\"}}",
                f.rule,
                q(f.message.trim())
            ),
            None => continue,
        };
        if !entries.contains(&entry) {
            entries.push(entry);
        }
    }
    if entries.is_empty() {
        return String::new();
    }
    let why = "with your reason (it then holds for that rule in that file)";
    let has_accept = config.is_some_and(|t| {
        t.lines()
            .any(|l| l.trim_end() == "accept:" || l.starts_with("accept:"))
    });
    match config {
        None => format!(
            "\nTo accept one of these instead of fixing it, create forge.yaml with its entry, {why}:\nforge: \"{version}\"\naccept:\n{}\n",
            entries.join("\n")
        ),
        Some(_) if has_accept => format!(
            "\nTo accept one of these instead of fixing it, add its entry to the accept: list of forge.yaml, {why}:\n{}\n",
            entries.join("\n")
        ),
        Some(_) => format!(
            "\nTo accept one of these instead of fixing it, add this to forge.yaml, {why}:\naccept:\n{}\n",
            entries.join("\n")
        ),
    }
}
