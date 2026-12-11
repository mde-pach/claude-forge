//! The jobs of a run (08.22, 08.27–08.29): the rules it takes, each rule's units and its gate there.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use forge_core::ids::RuleId;
use forge_model::{Gate, Judge, RuleInUnit, ScopePath, UnitId};
use forge_packs::model::items::{Action, Enforcement, Phase, Rule, Scratch as ScopeScratch, Severity as RuleSeverity};

use super::jobs::{EnforcementAt, UnitJobs};
use super::{Check, Planned};
use crate::change::Coverage;
use crate::exec::Codes;
use crate::outcome::{Part, Skip};
use crate::policy::{AdviceRules, RuleSet, RunPolicy};

impl<'c> Check<'_, '_, 'c> {
    /// Every job of the run, in rule-id order: what is not due, skipped or not applicable already decided (08.22,
    /// 08.27–08.29). Each policy decision is one step below: the rules the run takes (`only`, advice skipped,
    /// scratch rules), a unit's gate, then per enforcement whether it is in effect, lint-only, base-relative, and
    /// what its kind runs.
    pub(super) fn prepare(
        &self,
        policy: &RunPolicy,
        coverage: &Coverage,
        branch: Option<&Coverage>,
    ) -> Vec<Planned<'c>> {
        let judge = self.plan.judge_at_run(self.machine);
        let scratch_codes = self.scratch_codes(policy);
        let mut listings: BTreeMap<UnitId, (Vec<String>, BTreeMap<String, String>)> = BTreeMap::new();
        let mut active: BTreeMap<UnitId, BTreeSet<RuleId>> = BTreeMap::new();
        let mut out = Vec::new();
        for pr in self.plan.rules() {
            if !self.selected(pr.rule) || pr.units.is_empty() || advice_skipped(policy, pr.rule) {
                continue;
            }
            let Some(codes) = scratch_run_codes(policy, pr.rule, &scratch_codes) else {
                continue;
            };
            for ru in &pr.units {
                let gate = gate(&judge, pr.rule, ru);
                if gate.is_none() {
                    active.entry(ru.unit).or_default().insert(pr.rule.id.clone());
                }
                let unit = UnitJobs {
                    rule: pr.rule,
                    ru,
                    files: self.files_in_scope(ru, coverage),
                    deleted: self.deleted_in_scope(ru, coverage),
                    data: self.unit_data(&mut listings, pr.rule, ru.unit),
                    codes: codes.clone(),
                    gate,
                };
                out.extend(self.fix_job(policy, coverage, &unit));
                for (i, here) in ru.enforcements.iter().enumerate() {
                    let at = EnforcementAt { policy, coverage, branch, judge: &judge, part: Part::Enforcement(i) };
                    out.extend(self.enforcement_job(&unit, here, &at));
                }
            }
        }
        let packs = self.plan.activation().active();
        for p in &mut out {
            p.job.unit.active_rules = active.get(&p.unit).map(|s| s.iter().cloned().collect()).unwrap_or_default();
            p.job.unit.active_packs =
                packs.iter().filter(|(_, w)| w.contains(p.unit)).map(|(id, _)| id.to_string()).collect();
        }
        out
    }

    /// Whether the run's rule selection (`--rule`) takes the rule.
    pub(super) fn selected(&self, rule: &Rule) -> bool {
        self.only.is_none_or(|o| o.contains(&rule.id))
    }

    /// The codes each tool's `tool` enforcements of scratch rules switch on (08.26); empty outside scratch runs.
    fn scratch_codes(&self, policy: &RunPolicy) -> BTreeMap<forge_core::ids::ToolId, BTreeSet<String>> {
        let mut out: BTreeMap<forge_core::ids::ToolId, BTreeSet<String>> = BTreeMap::new();
        if policy.rules != RuleSet::ScratchRules {
            return out;
        }
        for pr in self.plan.rules().filter(|r| !r.units.is_empty() && r.rule.scope.scratch == ScopeScratch::Included) {
            for e in &pr.rule.enforce {
                if let Some(t) = e.tool_check() {
                    out.entry(t.tool.clone()).or_default().extend(t.codes.iter().cloned());
                }
            }
        }
        out.retain(|_, codes| !codes.is_empty());
        out
    }

    /// The files of the coverage in the rule's scope in this unit: changed and still there, or every file.
    pub(super) fn files_in_scope(&self, ru: &RuleInUnit<'c>, coverage: &Coverage) -> Vec<String> {
        let facts = self.facts();
        coverage
            .files()
            .into_iter()
            .filter(|p| {
                if Path::new(p).is_absolute() {
                    ru.unit == UnitId::ROOT && ru.scope.contains(facts, ScopePath::Outside(p))
                } else {
                    ru.scope.contains(facts, ScopePath::Repository(p))
                }
            })
            .map(str::to_owned)
            .collect()
    }

    /// The files of a coverage's change deleted in the rule's scope in this unit.
    pub(super) fn deleted_in_scope(&self, ru: &RuleInUnit<'c>, coverage: &Coverage) -> Vec<String> {
        let facts = self.facts();
        coverage
            .change()
            .map(|c| c.deleted().filter(|p| ru.scope.contains(facts, ScopePath::Repository(p))).cloned().collect())
            .unwrap_or_default()
    }
}

/// A run whose policy does not run `advice` rules (chapter 08's run-policy table) skips them.
fn advice_skipped(policy: &RunPolicy, rule: &Rule) -> bool {
    policy.advice_rules == AdviceRules::Skipped && rule.severity == RuleSeverity::Advice
}

/// The codes a rule's jobs take as candidates; `None` when the run does not run the rule. 08.26: in a scratch run, a
/// rule that does not judge scratch files runs only its `lint` runs whose tool scratch rules give codes, and only
/// those codes' diagnostics are candidates.
fn scratch_run_codes(
    policy: &RunPolicy,
    rule: &Rule,
    scratch_codes: &BTreeMap<forge_core::ids::ToolId, BTreeSet<String>>,
) -> Option<Codes> {
    match policy.rules {
        RuleSet::ScratchRules if rule.scope.scratch != ScopeScratch::Included => {
            scratch_lint_tool(rule).and_then(|t| scratch_codes.get(t)).map(|c| Codes::Only(c.clone()))
        }
        RuleSet::ScratchRules | RuleSet::AllActive => Some(Codes::Every),
    }
}

/// The tool a rule's `lint` run enforcement runs, if it has one (08.26).
fn scratch_lint_tool(rule: &Rule) -> Option<&forge_core::ids::ToolId> {
    rule.enforce.iter().filter_map(Enforcement::run).filter(|r| r.phase == Phase::Lint).find_map(|r| {
        match r.files_action() {
            Action::Tool { tool, .. } => Some(tool),
            Action::Shell { .. } | Action::Function { .. } | Action::Extension { .. } => None,
        }
    })
}

/// Why the rule's jobs in a unit are skipped: its `when`, left to the run, does not hold there.
fn gate<'c>(judge: &Judge<'_, 'c>, rule: &'c Rule, ru: &RuleInUnit<'c>) -> Option<Skip> {
    match &ru.gate {
        Gate::Holds => None,
        Gate::Deferred(_) if judge.eval(&rule.when, ru.unit).holds() => None,
        Gate::Deferred(_) => Some(Skip::Unmet(rule.unmet.clone())),
    }
}
