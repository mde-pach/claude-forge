//! Activation (spec 02.9–02.17, 07.6–07.7): where each pack is active and why, computed once. A root pack is
//! active where its own condition holds; a child pack where its parent is and its own condition holds; `forge.yaml`
//! adds and removes packs whatever their conditions.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::ids::ToolId;
use forge_packs::ids::PackId;
use forge_packs::model::condition::{Atom, Condition, Plan};
use forge_packs::model::items::{Level, Pack, ToolOff};
use forge_packs::model::tool_release::falls_under;
use forge_packs::{Catalog, ProjectConfig};

use crate::eval::{Moment, PerUnit, PlanState};
use crate::facts::ProjectFacts;
use crate::units::{UnitId, Where};

/// Why a pack is active.
#[derive(Debug, Clone)]
pub enum Cause<'c> {
    /// `packs.add` names it (07.6).
    Added,
    /// It is an ancestor of a pack `packs.add` names (07.6).
    AncestorOfAdded(PackId),
    /// It has no `when`: active wherever its parent is (02.11).
    Unconditional,
    /// Its own condition held, in each unit judged (02.9, 02.10).
    Condition(PerUnit<'c>),
}

/// Why a pack is not active.
#[derive(Debug, Clone)]
pub enum Inactive<'c> {
    /// The plan is the user level's, where no pack is active (02.17).
    OtherLevel,
    /// `packs.remove` names it (07.7).
    Removed,
    /// `packs.remove` names a pack it is nested under (07.7).
    UnderRemoved(PackId),
    /// Its parent is not active (02.10).
    ParentInactive(PackId),
    /// Its own condition holds in none of its parent's units (or none at all, for a root pack).
    Condition(PerUnit<'c>),
}

/// A pack's state in a plan.
#[derive(Debug, Clone)]
pub enum PackState<'c> {
    /// Active in these units.
    Active {
        /// Where.
        at: Where,
        /// Why.
        cause: Cause<'c>,
    },
    /// Not active.
    Inactive(Inactive<'c>),
}

/// Every pack's state, decided once (ARCHITECTURE invariant 2: `Activation` is where a pack applies).
#[derive(Debug, Clone)]
pub struct Activation<'c> {
    packs: BTreeMap<PackId, PackState<'c>>,
    active: BTreeMap<PackId, Where>,
}

impl<'c> Activation<'c> {
    /// Activates the catalog's packs over `facts` for a plan of `level`, with `forge.yaml`'s pack selection (ignored
    /// at user level: there is no `forge.yaml`, 07.5). Their conditions are judged in `state`, which gets each active
    /// pack.
    pub(crate) fn compute(
        facts: &ProjectFacts<'c>,
        config: &ProjectConfig,
        state: &mut PlanState,
        level: Level,
    ) -> Activation<'c> {
        let catalog = facts.catalog();
        let added: BTreeSet<&PackId> = config.add.iter().collect();
        let mut run = Activator { facts, config, added, level, state, packs: BTreeMap::new() };
        for pack in order(catalog.packs().collect()) {
            let st = run.decide(pack);
            if let PackState::Active { at, .. } = &st {
                run.state.packs.insert(pack.id.clone(), at.clone());
            }
            run.packs.insert(pack.id.clone(), st);
        }
        let Activator { packs, state, .. } = run;
        Activation { packs, active: state.packs.clone() }
    }

    /// Every pack's state, by id.
    pub fn states(&self) -> impl Iterator<Item = (&PackId, &PackState<'c>)> {
        self.packs.iter()
    }

    /// Where a pack is active; `None` when it is not.
    pub fn at(&self, pack: &PackId) -> Option<&Where> {
        self.active.get(pack)
    }

    /// Whether a pack is active in a unit.
    pub fn is_active(&self, pack: &PackId, unit: UnitId) -> bool {
        self.active.get(pack).is_some_and(|w| w.contains(unit))
    }

    /// The codes of `tool` that packs of `catalog` active in `unit` switch off, each with its pack (04.47).
    pub fn codes_off<'a>(
        &'a self,
        catalog: &'c Catalog,
        (tool, unit): (&'a ToolId, UnitId),
    ) -> impl Iterator<Item = (&'c PackId, &'c ToolOff)> + 'a {
        let there = catalog.packs().filter(move |p| self.is_active(&p.id, unit));
        there.flat_map(|p| p.tool_off.iter().map(move |off| (&p.id, off))).filter(move |(_, off)| off.tool == *tool)
    }

    /// Whether a pack of `catalog` active in `unit` switches `code` of `tool` off, by its name or a group's (04.47).
    pub fn is_off(&self, catalog: &Catalog, (tool, unit): (&ToolId, UnitId), code: &str) -> bool {
        self.codes_off(catalog, (tool, unit)).any(|(_, off)| falls_under(code, &off.code))
    }

    /// The active packs, by id, with their units.
    pub fn active(&self) -> &BTreeMap<PackId, Where> {
        &self.active
    }
}

/// The activation being computed: the packs decided so far.
struct Activator<'a, 'c> {
    facts: &'a ProjectFacts<'c>,
    config: &'a ProjectConfig,
    added: BTreeSet<&'a PackId>,
    level: Level,
    state: &'a mut PlanState,
    packs: BTreeMap<PackId, PackState<'c>>,
}

impl<'c> Activator<'_, 'c> {
    fn decide(&self, pack: &'c Pack) -> PackState<'c> {
        // Every pack is a project's: the user level has none (10.69).
        if self.level == Level::User {
            return PackState::Inactive(Inactive::OtherLevel);
        }
        let when = &pack.when;
        if let Some(state) = self.configured(pack) {
            return state;
        }
        let parent_at = match &pack.parent {
            None => Where::Everywhere,
            Some(parent) => match self.packs.get(parent) {
                Some(PackState::Active { at, .. }) => at.clone(),
                _ => return PackState::Inactive(Inactive::ParentInactive(parent.clone())),
            },
        };
        self.by_condition(when, parent_at)
    }

    /// What the project's `remove` and `add` decide for a pack, before its condition.
    fn configured(&self, pack: &Pack) -> Option<PackState<'c>> {
        let remove = &self.config.remove;
        if remove.contains(&pack.id) {
            return Some(PackState::Inactive(Inactive::Removed));
        }
        if let Some(removed) = pack.id.ancestors().find(|a| remove.contains(a)) {
            return Some(PackState::Inactive(Inactive::UnderRemoved(removed)));
        }
        if self.added.contains(&pack.id) {
            return Some(PackState::Active { at: Where::Everywhere, cause: Cause::Added });
        }
        let child = self.added.iter().find(|a| a.is_within(&pack.id) && **a != &pack.id)?;
        Some(PackState::Active { at: Where::Everywhere, cause: Cause::AncestorOfAdded((*child).clone()) })
    }

    /// A pack whose parent is active where `parent_at` says, by its `when`.
    fn by_condition(&self, when: &'c Condition<Plan>, parent_at: Where) -> PackState<'c> {
        if when.is_always() {
            return PackState::Active { at: parent_at, cause: Cause::Unconditional };
        }
        // Judged in the parent's units and at the root, whose holding counts for every unit (02.10).
        let mut judged: BTreeSet<UnitId> = parent_at.units(self.facts.units()).collect();
        judged.insert(UnitId::ROOT);
        let judge = self.facts.judge(Moment::Plan, self.state);
        let per_unit = judge.eval_units(when, &Where::Units(judged));
        match per_unit.holding().and_then(|h| h.intersect(&parent_at)) {
            Some(at) => PackState::Active { at, cause: Cause::Condition(per_unit) },
            None => PackState::Inactive(Inactive::Condition(per_unit)),
        }
    }
}

/// The packs in evaluation order: each after its parent and after the packs its `when` names (02.14; the loader
/// refused cycles), otherwise by id.
fn order(packs: Vec<&Pack>) -> Vec<&Pack> {
    let by_id: BTreeMap<&PackId, &Pack> = packs.iter().map(|p| (&p.id, *p)).collect();
    let mut done: BTreeSet<&PackId> = BTreeSet::new();
    let mut out = Vec::new();
    fn visit<'p>(
        p: &'p Pack,
        by_id: &BTreeMap<&PackId, &'p Pack>,
        done: &mut BTreeSet<&'p PackId>,
        out: &mut Vec<&'p Pack>,
    ) {
        if !done.insert(&p.id) {
            return;
        }
        let mut before: Vec<&PackId> = p.parent.iter().collect();
        for a in p.when.atoms() {
            if let Atom::Packs(ids) = a {
                before.extend(ids.iter());
            }
        }
        for id in before {
            if let Some(q) = by_id.get(id) {
                visit(q, by_id, done, out);
            }
        }
        out.push(p);
    }
    for p in &packs {
        visit(p, &by_id, &mut done, &mut out);
    }
    out
}
