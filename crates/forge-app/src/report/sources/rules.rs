//! The rules and policies sections, their audits, and what is not applicable here.

use forge_model::{
    Audience, Binding, Effect, EnforcementHere, Gate, Inactivity, NotInEffect, PersonSays, Placement, PlannedPolicy,
    PlannedRule, ProjectSays, Reason,
};
use forge_packs::Origin;
use forge_packs::model::Provenance;
use forge_packs::model::condition::Atom;
use forge_packs::model::items::{Enforcement, ToolCheck};
use forge_tools::audit::AuditStatus;

use super::{Sources, atom_text, because, seen_atoms};
use crate::report::{AuditLine, Counts, EnforcementLine, RuleLine, WhyLine};
use crate::wiring::machine;

impl Counts {
    /// Counts an active rule, enforced here or not.
    fn add(&mut self, enforced: bool) {
        self.active += 1;
        *(if enforced { &mut self.enforced } else { &mut self.not_enforced }) += 1;
    }
}

fn decision(b: &Binding) -> String {
    match (&b.project, &b.person) {
        (ProjectSays::Undecided, _) => "undecided".to_owned(),
        (ProjectSays::Project(_), _) => "project".to_owned(),
        (ProjectSays::Personal(_), PersonSays::Takes(_)) => "personal, taken".to_owned(),
        (ProjectSays::Personal(_), PersonSays::Silent) => "personal".to_owned(),
        (ProjectSays::Off { reason, .. }, _) => format!("off: {reason}"),
    }
}

fn kind_of(e: &Enforcement) -> String {
    match e.tool_check() {
        Some(t) => format!("tool {}", t.tool),
        None => e.kind().to_owned(),
    }
}

fn not_in_effect(n: &NotInEffect<'_>) -> String {
    match n {
        NotInEffect::EmptyRoles(roles) => {
            let r: Vec<&str> = roles.iter().map(|r| r.as_str()).collect();
            format!("the roles {} hold no file here", r.join(", "))
        }
        NotInEffect::CodesOff(off) => {
            let r: Vec<String> = off.iter().map(|o| format!("{} off by {} ({})", o.code, o.pack, o.reason)).collect();
            format!("every code is switched off: {}", r.join(", "))
        }
        NotInEffect::ExtensionInactive(p) => format!("the pack {p} is not active here"),
        NotInEffect::NotConfigured(t) => format!("{t} is not configured here"),
        NotInEffect::StandIn(t) => format!("a stand-in for {t}, which is in effect here"),
    }
}

fn replaced_by(p: &Placement<'_>) -> Vec<String> {
    match p {
        Placement::Active { replaced, .. } | Placement::Inactive(Inactivity::Replaced(replaced)) => {
            replaced.iter().map(|r| r.by.to_string()).collect()
        }
        Placement::Inactive(_) => Vec::new(),
    }
}

fn overridden(p: &Provenance) -> Option<String> {
    p.overrides.as_ref().map(|_| p.file.shown().to_owned())
}

impl<'c> Sources<'_, '_, 'c> {
    /// Why enforcement `e` is not enforced in the unit at `dir`: not in effect there, or a tool it needs is
    /// unavailable there; `None` when it is enforced there.
    fn why_not_in(&self, e: &Enforcement, here: &EnforcementHere<'_>, dir: &str) -> Option<String> {
        match &here.effect {
            Effect::NotInEffect(n) => Some(not_in_effect(n)),
            Effect::InEffect | Effect::SomeCodes { .. } => {
                e.tools().into_iter().find_map(|t| match self.table.get(t, dir) {
                    Some(Err(u)) => Some(u.to_string()),
                    _ => None,
                })
            }
        }
    }

    /// The rule's enforcement `i`: enforced where it is in effect in some unit and its tools resolve there.
    fn enforcement(&self, r: &PlannedRule<'c>, i: usize, e: &Enforcement) -> EnforcementLine {
        let units = self.plan.facts().units();
        let mut why = None;
        let mut enforced = false;
        for ru in &r.units {
            let Some(here) = ru.enforcements.get(i) else {
                continue;
            };
            match self.why_not_in(e, here, units.get(ru.unit).dir()) {
                Some(w) => why = Some(w),
                None => enforced = true,
            }
        }
        // 06.113: an unsatisfied audit leaves the rule not enforced by its tool, under the tool's reason.
        let unsatisfied = |t: &&ToolCheck| {
            matches!(self.audits.get(&(r.rule.id.clone(), t.tool.clone())), Some(AuditStatus::Unsatisfied(_)))
        };
        if let Some(t) = e.tool_check().filter(unsatisfied).filter(|_| enforced) {
            enforced = false;
            why = self.specs.get(&t.tool).and_then(|s| s.audit.as_ref()).map(|a| a.unsatisfied.clone());
        }
        let why = (!enforced).then(|| why.unwrap_or_else(|| "not active here".to_owned()));
        let audit = e.tool_check().map(|t| self.audit(&r.rule.id, &t.tool).0.to_owned());
        EnforcementLine { kind: kind_of(e), enforced: why.is_none(), why, audit }
    }

    /// Each active rule and policy, and each one replaced, with the active rules counted.
    pub(super) fn rules(&self) -> (Vec<RuleLine>, Counts) {
        let units = self.plan.facts().units();
        let mut lines = Vec::new();
        let mut counts = Counts::default();
        for r in self.plan.rules() {
            let active = r.is_active() && r.binding.audience() != Audience::Nobody;
            let replaced = replaced_by(&r.placement);
            if !active && replaced.is_empty() {
                continue;
            }
            let enforcements: Vec<EnforcementLine> =
                r.rule.enforce.iter().enumerate().map(|(i, e)| self.enforcement(r, i, e)).collect();
            if active {
                counts.add(enforcements.iter().any(|e| e.enforced));
            }
            lines.push(RuleLine {
                deferred: self.deferred(r),
                id: r.rule.id.to_string(),
                kind: "rule",
                origin: r.rule.provenance.file.origin().into(),
                decision: decision(&r.binding),
                units: r.units.iter().map(|u| units.get(u.unit).dir().to_owned()).collect(),
                enforcements,
                replaces: r.rule.replaces.iter().map(ToString::to_string).collect(),
                replaced_by: replaced,
                overridden_by: overridden(&r.rule.provenance),
            });
        }
        lines.extend(self.plan.policies().filter_map(|p| self.policy_line(p)));
        (lines, counts)
    }

    /// An active or replaced policy's line.
    fn policy_line(&self, p: &PlannedPolicy<'_>) -> Option<RuleLine> {
        let replaced = replaced_by(&p.placement);
        (p.placement.at().is_some() || !replaced.is_empty()).then(|| RuleLine {
            id: p.policy.id.to_string(),
            kind: "policy",
            origin: p.policy.provenance.file.origin().into(),
            decision: decision(&p.binding),
            units: Vec::new(),
            enforcements: Vec::new(),
            replaces: p.policy.replaces.iter().map(ToString::to_string).collect(),
            replaced_by: replaced,
            overridden_by: overridden(&p.policy.provenance),
            deferred: None,
        })
    }

    /// A rule's condition left to the run (03.13): its deferred atoms. A run atom reads nothing at plan time (03.5),
    /// so the line is the same on every machine; a machine fact's value is the facts section's (03.34).
    fn deferred(&self, r: &PlannedRule<'c>) -> Option<String> {
        let ru = r.units.iter().find(|u| matches!(u.gate, Gate::Deferred(_)))?;
        let Gate::Deferred(v) = &ru.gate else {
            return None;
        };
        // A machine fact is judged on this machine, as `not_applicable` does, and shows what it saw there.
        let at_run = self.loaded.root.as_ref().map(|root| {
            let machine = machine(self.ctx.world, root);
            let mut seen: Vec<(*const Atom, String)> = Vec::new();
            seen_atoms(&self.plan.judge_at_run(&machine).eval(&r.rule.when, ru.unit), &mut seen);
            seen
        });
        let atoms: Vec<String> = v
            .deciding()
            .iter()
            .filter_map(|d| match &d.reason {
                Reason::Atom { atom, .. } => {
                    let seen = matches!(atom, Atom::Fact { .. })
                        .then(|| at_run.iter().flatten().find(|(a, _)| std::ptr::eq(*a, *atom)).map(|(_, s)| s))
                        .flatten();
                    Some(match seen {
                        Some(s) => format!("{}: {s}", atom_text(atom)),
                        None => atom_text(atom),
                    })
                }
                _ => None,
            })
            .collect();
        Some(format!("judged when it runs: {}", atoms.join("; ")))
    }

    /// A rule's tool enforcement's audit status (06.111), as the audits ran.
    fn audit(&self, rule: &forge_core::ids::RuleId, tool: &forge_core::ids::ToolId) -> (&'static str, Option<String>) {
        match self.audits.get(&(rule.clone(), tool.clone())) {
            Some(AuditStatus::Satisfied) => ("satisfied", None),
            Some(s @ (AuditStatus::Unsatisfied(why) | AuditStatus::Skipped(why) | AuditStatus::Unavailable(why))) => {
                (s.into(), Some(why.clone()))
            }
            None => ("skipped", Some("audits run at project level only".to_owned())),
        }
    }

    pub(super) fn audits(&self) -> Vec<AuditLine> {
        let mut out = Vec::new();
        for r in self.plan.rules().filter(|r| r.is_active()) {
            for e in &r.rule.enforce {
                if let Some(t) = e.tool_check()
                    && self.audits.contains_key(&(r.rule.id.clone(), t.tool.clone()))
                {
                    let (status, why) = self.audit(&r.rule.id, &t.tool);
                    out.push(AuditLine { rule: r.rule.id.to_string(), tool: t.tool.to_string(), status, why });
                }
            }
        }
        out
    }

    /// The project's rules and policies not active, the packs' rules set aside by a tool's span (06.158), and the
    /// active rules whose condition left to the run does not hold on this machine, each with why.
    pub(super) fn not_applicable(&self) -> Vec<WhyLine> {
        let Some(root) = &self.loaded.root else {
            return Vec::new();
        };
        let machine = machine(self.ctx.world, root);
        let judge = self.plan.judge_at_run(&machine);
        // 02.27: a project item of an inactive pack is not active because its pack is not.
        let project_rules = self
            .plan
            .rules()
            .filter(|r| r.rule.provenance.file.origin() == Origin::Project)
            .map(|r| (r.rule.id.to_string(), &r.placement));
        let project_policies = self
            .plan
            .policies()
            .filter(|p| p.policy.provenance.file.origin() == Origin::Project)
            .map(|p| (p.policy.id.to_string(), &p.placement));
        let inactive = project_rules.chain(project_policies).filter_map(|(id, placement)| {
            let why = match placement {
                Placement::Inactive(Inactivity::PackInactive(pack)) => format!("pack {pack} is not active"),
                // 03.11: its condition's failing branch, in one line.
                Placement::Inactive(Inactivity::Condition(per_unit)) => {
                    per_unit.first().map_or_else(|| "its condition does not hold".to_owned(), because)
                }
                Placement::Inactive(Inactivity::OutsideSpan(m)) => m.to_string(),
                Placement::Inactive(Inactivity::Replaced(_)) | Placement::Active { .. } => return None,
            };
            Some(WhyLine { id, why })
        });
        let mut out: Vec<WhyLine> = inactive.collect();
        // a pack's rule set aside because the project's version of a tool is outside Forge's span (06.158)
        for r in self.plan.rules().filter(|r| r.rule.provenance.file.origin() != Origin::Project) {
            if let Placement::Inactive(Inactivity::OutsideSpan(m)) = &r.placement {
                out.push(WhyLine { id: r.rule.id.to_string(), why: m.to_string() });
            }
        }
        for r in self.plan.rules().filter(|r| r.is_active()) {
            let deferred = r.units.iter().filter(|ru| matches!(ru.gate, Gate::Deferred(_)));
            if let Some(v) = deferred.map(|ru| judge.eval(&r.rule.when, ru.unit)).find(|v| !v.holds()) {
                out.push(WhyLine { id: r.rule.id.to_string(), why: because(&v) });
            }
        }
        out
    }
}
