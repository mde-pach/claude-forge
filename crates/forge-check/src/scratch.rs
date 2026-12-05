//! The agent's scratch files (§8.6): what it writes in the session's temporary directories is
//! judged only by the rules with `scope.scratch`. A tool's diagnostics come from the one check
//! that runs it (`forge_do ruff lint`), whatever rule stands for each: that check still runs on
//! scratch files, and reports there only the diagnostics a scratch rule's tool target expects of
//! its tools. Nothing rewrites a scratch file: no formatter runs, and a runner's safe fixes
//! (`fix_run`) are left out, so it only reports.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use forge_core::Finding;
use forge_packs::model::{Stage, Target};

use crate::checker::ActiveRule;

/// What the checks of scratch files report, beyond their rules.
#[derive(Debug, Default)]
pub struct Scratch {
    /// The checks that run a tool a scratch rule expects a diagnostic of (by rule id), and the
    /// diagnostics they may report.
    runners: BTreeMap<String, BTreeSet<String>>,
}

/// The rules that judge scratch files: those with `scope.scratch`, and the checks that run the
/// tools their tool targets expect diagnostics of.
pub fn select(root: &Path, rules: Vec<ActiveRule>) -> (Vec<ActiveRule>, Scratch) {
    let mut expects: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for a in rules.iter().filter(|a| a.rule.scope.scratch) {
        for t in &a.rule.enforce {
            if let Target::Tool(t) = t {
                expects
                    .entry(t.tool.clone())
                    .or_default()
                    .insert(t.expects.clone());
            }
        }
    }
    let mut scratch = Scratch::default();
    let kept = rules
        .into_iter()
        .filter_map(|mut a| {
            if a.rule.scope.scratch {
                return Some(a);
            }
            let codes: BTreeSet<String> = a
                .rule
                .enforce
                .iter()
                // a check that reports diagnostics; a formatter's would rewrite the agent's files
                .filter_map(|t| match t {
                    Target::Check(c) if matches!(c.stage, Stage::Lint | Stage::Typecheck) => {
                        Some(c)
                    }
                    _ => None,
                })
                .flat_map(|c| {
                    let cmds: Vec<&str> = c.commands().collect();
                    crate::tools::check_tools(root, &cmds)
                })
                .filter_map(|tool| expects.get(&tool))
                .flatten()
                .cloned()
                .collect();
            if codes.is_empty() {
                return None;
            }
            scratch.runners.insert(a.rule.id.clone(), codes);
            // it reports, and fixes nothing: the agent's file stays as it wrote it
            for t in &mut a.rule.enforce {
                if let Target::Check(c) = t {
                    c.fix_run = None;
                    c.fix_lints = None;
                }
            }
            Some(a)
        })
        .collect();
    (kept, scratch)
}

impl Scratch {
    /// Whether a finding of a scratch file is reported: one of a tool's run is when a scratch
    /// rule expects its diagnostic, named in its first line (`B012 return inside finally…`,
    /// `error[unused-awaitable] …`).
    pub fn keeps(&self, f: &Finding) -> bool {
        match self.runners.get(&f.rule) {
            None => true,
            Some(codes) => f
                .message
                .lines()
                .next()
                .unwrap_or("")
                .split(|c: char| c.is_whitespace() || matches!(c, '[' | ']' | ','))
                .map(|w| w.trim_end_matches(':'))
                .any(|w| codes.contains(w)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_runner_reports_only_the_diagnostics_scratch_rules_expect() {
        let mut s = Scratch::default();
        s.runners
            .insert("python/lint".into(), ["B006".to_string()].into());
        assert!(s.keeps(&Finding::error(
            "python/lint",
            "B006 Do not use mutable defaults"
        )));
        assert!(!s.keeps(&Finding::error("python/lint", "E702 Multiple statements")));
        s.runners.insert(
            "python/typecheck".into(),
            ["unused-awaitable".to_string()].into(),
        );
        assert!(s.keeps(&Finding::error(
            "python/typecheck",
            "error[unused-awaitable]: Object of type `CoroutineType` is not awaited"
        )));
        assert!(!s.keeps(&Finding::error(
            "python/typecheck",
            "error[invalid-argument-type]: x"
        )));
        assert!(s.keeps(&Finding::error(
            "python/no-new-suppressions",
            "No new suppression"
        )));
    }
}
