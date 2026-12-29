//! Where each item applies: its pack's units where its condition may hold, less those where another replaces it; and, of
//! a rule there, its gate, scope and enforcements in effect in each unit.

use std::collections::{BTreeMap, BTreeSet};

use forge_packs::ids::{Decidable, RoleName};
use forge_packs::model::condition::{Condition, Plan as PlanTime, Run, Time};
use forge_packs::model::items::{Action, Enforcement};
use forge_packs::model::tool_release::falls_under;
use forge_packs::model::{Owner, Provenance};

use super::scope::empty_roles;
use super::{
    Effect, EnforcementHere, Gate, Held, Inactivity, NotInEffect, Placement, PlannedRule, Replacement, RuleInUnit,
    SwitchedOff, UnitScope,
};
use crate::activation::Activation;
use crate::decisions::{Binding, Decisions};
use crate::eval::{Judge, Truth};
use crate::facts::ProjectFacts;
use crate::ports::ToolConfigs;
use crate::units::{UnitId, Where};

/// One decidable item, as planning places it: its id, owner, condition and the items it replaces.
pub(super) struct Item<'c> {
    id: Decidable,
    owner: &'c Owner,
    when: When<'c>,
    replaces: Vec<Decidable>,
}

/// An item's condition: rules, policies and setups are judged at run time, capabilities at plan time.
#[derive(Clone, Copy)]
pub(super) enum When<'c> {
    /// None: wherever its owner is active.
    Always,
    Plan(&'c Condition<PlanTime>),
    Run(&'c Condition<Run>),
}

impl<'c> Item<'c> {
    pub(super) fn new<I: Clone>(
        kind: fn(I) -> Decidable,
        id: &I,
        p: &'c Provenance,
        when: When<'c>,
        replaces: &[I],
    ) -> Item<'c> {
        Item { id: kind(id.clone()), owner: &p.owner, when, replaces: replaces.iter().cloned().map(kind).collect() }
    }
}

/// Places items with the activation decided.
pub(super) struct Placer<'a, 'c> {
    pub(super) facts: &'a ProjectFacts<'c>,
    pub(super) activation: &'a Activation<'c>,
    pub(super) tools: &'a dyn ToolConfigs,
}

impl<'c> Placer<'_, 'c> {
    /// Where an owner's items may be: its pack's units, or every unit for the project layer (02.27).
    fn owner_at(&self, owner: &Owner) -> Result<Where, Inactivity<'c>> {
        match owner {
            Owner::Project => Ok(Where::Everywhere),
            Owner::Pack(p) => self.activation.at(p).cloned().ok_or_else(|| Inactivity::PackInactive(p.clone())),
        }
    }

    /// An item's placement: its owner's units where its condition is not false (03.9; holding at the root counts
    /// for every unit, 03.3).
    pub(super) fn place<T: Time>(&self, owner: &Owner, when: &'c Condition<T>, judge: &Judge<'_, 'c>) -> Placement<'c> {
        let pack_at = match self.owner_at(owner) {
            Ok(at) => at,
            Err(why) => return Placement::Inactive(why),
        };
        if when.is_always() {
            return Placement::Active { at: pack_at, held: Held::Unconditional, replaced: Vec::new() };
        }
        let mut judged: BTreeSet<UnitId> = pack_at.units(self.facts.units()).collect();
        judged.insert(UnitId::ROOT);
        let per_unit = judge.eval_units(when, &Where::Units(judged));
        match per_unit.not_false().and_then(|w| w.intersect(&pack_at)) {
            Some(at) => Placement::Active { at, held: Held::Condition(per_unit), replaced: Vec::new() },
            None => Placement::Inactive(Inactivity::Condition(per_unit)),
        }
    }

    /// Each item's binding and placement, in order, the replacements among them applied (02.20): an item is
    /// replaced where the replacing item's owner is active (every unit for a project item).
    pub(super) fn placements(
        &self,
        decisions: &Decisions<'_>,
        judge: &Judge<'_, 'c>,
        items: &[Item<'c>],
    ) -> Vec<(Binding, Placement<'c>)> {
        let mut hits: BTreeMap<&Decidable, Vec<Replacement>> = BTreeMap::new();
        for item in items {
            let Ok(at) = self.owner_at(item.owner) else {
                continue;
            };
            for target in &item.replaces {
                hits.entry(target).or_default().push(Replacement { by: item.id.clone(), at: at.clone() });
            }
        }
        items
            .iter()
            .map(|item| {
                let mut placement = match item.when {
                    When::Always => match self.owner_at(item.owner) {
                        Ok(at) => Placement::Active { at, held: Held::Unconditional, replaced: Vec::new() },
                        Err(why) => Placement::Inactive(why),
                    },
                    When::Plan(c) => self.place(item.owner, c, judge),
                    When::Run(c) => self.place(item.owner, c, judge),
                };
                self.replace(&mut placement, hits.get(&item.id));
                (decisions.binding(&item.id, item.owner), placement)
            })
            .collect()
    }

    fn replace(&self, placement: &mut Placement<'c>, hits: Option<&Vec<Replacement>>) {
        let Some(hits) = hits else { return };
        let Placement::Active { at, replaced, .. } = placement else {
            return;
        };
        let mut left = Some(at.clone());
        for r in hits {
            left = left.and_then(|w| w.minus(&r.at, self.facts.units()));
        }
        match left {
            Some(w) => {
                *at = w;
                replaced.extend(hits.iter().cloned());
            }
            None => *placement = Placement::Inactive(Inactivity::Replaced(hits.clone())),
        }
    }

    /// An active rule's units: gate, compiled scope and enforcements in effect, per unit.
    pub(super) fn rule_units(&self, planned: &PlannedRule<'c>) -> Vec<RuleInUnit<'c>> {
        let Some(at) = planned.placement.at() else {
            return Vec::new();
        };
        let rule = planned.rule;
        let root_holds = planned.placement.verdict(UnitId::ROOT).is_some_and(|v| v.truth == Truth::True);
        let mut out = Vec::new();
        for unit in at.units(self.facts.units()) {
            let gate = match planned.placement.verdict(unit) {
                Some(v) if v.truth == Truth::Unknown && !root_holds => Gate::Deferred(v.clone()),
                _ => Gate::Holds,
            };
            let dir = self.facts.units().get(unit).dir().to_owned();
            let scope = UnitScope::compile(&rule.scope, unit, &dir, self.facts.catalog());
            let empty = empty_roles(&rule.scope, unit, self.facts);
            let mut enforcements: Vec<EnforcementHere<'c>> = rule
                .enforce
                .iter()
                .map(|e| EnforcementHere { enforcement: e, effect: self.effect(e, &dir, unit, empty.as_ref()) })
                .collect();
            // 04.42: a stand-in applies only where none of the rule's `tool` enforcements is in effect.
            let tool_in_effect =
                enforcements.iter().filter(|h| h.in_effect()).find_map(|h| h.enforcement.tool_check()).map(|t| &t.tool);
            if let Some(tool) = tool_in_effect {
                for h in enforcements.iter_mut().filter(|h| h.enforcement.stand_in() && h.in_effect()) {
                    h.effect = Effect::NotInEffect(NotInEffect::StandIn(tool));
                }
            }
            out.push(RuleInUnit { unit, gate, scope, enforcements });
        }
        out
    }

    /// An enforcement's state in a unit (04.86, the plan's part).
    fn effect(&self, e: &'c Enforcement, dir: &str, unit: UnitId, empty: Option<&Vec<&'c RoleName>>) -> Effect<'c> {
        if let Some(roles) = empty {
            return Effect::NotInEffect(NotInEffect::EmptyRoles(roles.clone()));
        }
        if let Some(t) = e.tool_check() {
            let catalog = self.facts.catalog();
            let off = self.activation.codes_off(catalog, (&t.tool, unit));
            let off = off.filter(|(_, o)| t.codes.iter().any(|code| falls_under(code, &o.code)));
            let off: Vec<SwitchedOff<'c>> =
                off.map(|(pack, o)| SwitchedOff { code: &o.code, pack, reason: &o.reason }).collect();
            let on: Vec<&'c str> =
                t.codes.iter().map(String::as_str).filter(|c| !off.iter().any(|o| falls_under(c, o.code))).collect();
            return match (on.is_empty(), off.is_empty()) {
                (true, false) => Effect::NotInEffect(NotInEffect::CodesOff(off)),
                // codes on a command line need no configuration (06.173)
                _ if !self.tools.configured(&t.tool, dir) && !catalog.tool(&t.tool).is_some_and(|t| t.selects()) => {
                    Effect::NotInEffect(NotInEffect::NotConfigured { tool: &t.tool, on })
                }
                (_, true) => Effect::InEffect,
                (false, false) => Effect::SomeCodes { on, off },
            };
        }
        match e.actions().filter_map(Action::extension_pack).find(|p| !self.activation.is_active(p, unit)) {
            Some(pack) => Effect::NotInEffect(NotInEffect::ExtensionInactive(pack)),
            None => Effect::InEffect,
        }
    }
}
