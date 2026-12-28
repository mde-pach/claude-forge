//! The jobs of a run (08.22, 08.27–08.29): the rules it takes, each rule's units and its gate there.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use forge_model::{EnforcementHere, Judge, Places as _, RuleInUnit, UnitId};
use forge_packs::model::items::{Action, Enforcement, Phase, Rule, Scratch as ScopeScratch, Severity as RuleSeverity};

use super::jobs::{EnforcementAt, UnitJobs};
use super::{Check, Planned};
use crate::change::Coverage;
use crate::exec::{Codes, Exec, ScratchCheck, ScratchChecks};
use crate::host::Held;
use crate::outcome::{Part, Skip};
use crate::policy::{AdviceRules, RuleSet, RunPolicy};

impl<'c> Check<'_, '_, 'c> {
    /// Every job of the run, in rule-id order: what is not due, skipped or not applicable already decided (08.22,
    /// 08.27–08.29). Each policy decision is one step below: the rules the run takes (`only`, advice skipped,
    /// scratch rules), a unit's gate, then per enforcement whether it is in effect, lint-only, base-relative, and
    /// what its kind runs.
    pub(super) fn prepare(
        &self,
        exec: &Exec<'_>,
        scratch: &ScratchChecks<'c>,
        branch: Option<&Coverage>,
    ) -> Vec<Planned<'c>> {
        let (policy, coverage) = (exec.policy, exec.coverage);
        let judge = self.plan.judge_at_run(self.machine);
        let mut held: BTreeMap<UnitId, Held> = BTreeMap::new();
        let mut out = Vec::new();
        for pr in self.plan.rules() {
            if !self.selected(pr.rule) || pr.units.is_empty() || advice_skipped(policy, pr.rule) {
                continue;
            }
            let Some(codes) = scratch_run_codes(policy, pr.rule, scratch) else {
                continue;
            };
            for ru in &pr.units {
                let gate = gate(&judge, pr.rule, ru);
                let unit = UnitJobs {
                    rule: pr.rule,
                    ru,
                    files: self.files_in_scope(ru, coverage),
                    deleted: self.deleted_in_scope(ru, exec.root, coverage),
                    data: self.unit_data((&mut held, &judge), pr.rule, ru.unit),
                    codes: codes.clone(),
                    gate,
                };
                out.extend(self.fix_job(policy, &unit));
                for (i, here) in ru.enforcements.iter().enumerate() {
                    let at = EnforcementAt { exec, branch, part: Part::Enforcement(i) };
                    out.extend(self.rewrite_job(&unit, exec, here));
                    out.extend(self.enforcement_job(&unit, here, &at));
                }
            }
        }
        out
    }

    /// Whether the run's rule selection (`--rule`) takes the rule.
    pub(super) fn selected(&self, rule: &Rule) -> bool {
        self.only.is_none_or(|o| o.contains(&rule.id))
    }

    /// What the `tool` enforcements of the scratch rules in effect somewhere switch on, by tool (08.26): the codes no
    /// active pack switches off (04.47); none outside scratch runs.
    pub(super) fn scratch_checks(&self, policy: &RunPolicy) -> ScratchChecks<'c> {
        let mut out = ScratchChecks::new();
        if policy.rules != RuleSet::ScratchRules {
            return out;
        }
        for r in self.plan.rules().filter(|r| r.rule.scope.scratch == ScopeScratch::Included) {
            for (i, check) in r.rule.enforce.iter().enumerate().filter_map(|(i, e)| Some((i, e.tool_check()?))) {
                // its own run is told them (06.173)
                if self.catalog().tool(&check.tool).is_some_and(|tool| tool.selects()) {
                    continue;
                }
                let here = r.units.iter().filter_map(|ru| ru.enforcements.get(i));
                let codes: BTreeSet<String> = here.filter_map(EnforcementHere::codes_on).flatten().collect();
                if !codes.is_empty() {
                    out.entry(check.tool.clone()).or_default().push(ScratchCheck { check, codes });
                }
            }
        }
        out
    }

    /// The files of the coverage in the rule's scope in this unit: changed and still there, or every file.
    pub(super) fn files_in_scope(&self, ru: &RuleInUnit<'c>, coverage: &Coverage) -> Vec<String> {
        let facts = self.facts();
        coverage.files().into_iter().filter(|p| ru.judges(facts, p)).map(str::to_owned).collect()
    }

    /// Every file the rule judges in this unit, changed or not.
    pub(super) fn every_file(&self, ru: &RuleInUnit<'c>) -> Vec<String> {
        let facts = self.facts();
        let unit = facts.units().get(ru.unit);
        let judged = |p: &String| facts.is_judged(p) && ru.judges(facts, p);
        unit.files().iter().filter_map(|f| unit.path_of(f)).filter(judged).collect()
    }

    /// The files of a coverage's change deleted in the rule's scope in this unit, by the text they had.
    pub(super) fn deleted_in_scope(&self, ru: &RuleInUnit<'c>, root: &Path, coverage: &Coverage) -> Vec<String> {
        let (facts, Some(change)) = (self.facts(), coverage.change()) else { return Vec::new() };
        change.deleted().filter(|p| coverage.judged_by(ru, facts, root, p)).cloned().collect()
    }
}

/// A run whose policy does not run `advice` rules (chapter 08's run-policy table) skips them.
fn advice_skipped(policy: &RunPolicy, rule: &Rule) -> bool {
    policy.advice_rules == AdviceRules::Skipped && rule.severity == RuleSeverity::Advice
}

/// The codes a rule's jobs take as candidates; `None` when the run does not run the rule. 08.26: in a scratch run, a
/// rule that does not judge scratch files runs only its `lint` runs whose tool scratch rules give codes, and only
/// those codes' diagnostics are candidates.
fn scratch_run_codes(policy: &RunPolicy, rule: &Rule, scratch: &ScratchChecks<'_>) -> Option<Codes> {
    match policy.rules {
        RuleSet::ScratchRules if rule.scope.scratch != ScopeScratch::Included => {
            let checks = scratch.get(scratch_lint_tool(rule)?)?;
            Some(Codes::Only(checks.iter().flat_map(|c| &c.codes).cloned().collect()))
        }
        RuleSet::ScratchRules | RuleSet::AllActive => Some(Codes::Every),
    }
}

/// The tool a rule's `lint` run enforcement runs, if it has one (08.26).
fn scratch_lint_tool(rule: &Rule) -> Option<&forge_core::ids::ToolId> {
    rule.enforce.iter().filter_map(Enforcement::run).filter(|r| r.phase == Phase::Lint).find_map(|r| {
        match &r.files_action().action {
            Action::Tool { tool, .. } => Some(tool),
            Action::Shell(_) | Action::Function { .. } | Action::Extension { .. } => None,
        }
    })
}

/// Why the rule's jobs in a unit are skipped: its `when`, left to the run, does not hold there.
fn gate<'c>(judge: &Judge<'_, 'c>, rule: &'c Rule, ru: &RuleInUnit<'c>) -> Option<Skip> {
    ru.at_run(rule, judge).filter(|v| !v.holds()).map(|v| Skip::Unmet(v.because()))
}
