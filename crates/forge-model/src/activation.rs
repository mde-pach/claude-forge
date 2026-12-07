//! Activation (spec 02.9–02.19, 07.6–07.7): where each pack is active and why, computed once. A root pack is
//! active where its own condition holds; a child pack where its parent is and its own condition holds; `forge.yaml`
//! adds and removes packs whatever their conditions.

use std::collections::{BTreeMap, BTreeSet};

use forge_packs::ProjectConfig;
use forge_packs::ids::PackId;
use forge_packs::model::condition::{Atom, Condition, Plan};
use forge_packs::model::items::{Activation as PackActivation, Level, Pack};

use crate::eval::{Moment, PerUnit, PlanState};
use crate::facts::ProjectFacts;
use crate::units::{UnitId, Where};

/// Why a pack is active.
#[derive(Debug, Clone)]
pub enum Cause<'c> {
    /// A user-level pack, in a user-level plan (02.18).
    UserLevel,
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
    /// It is of the other level than the plan's (02.18).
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
    /// at user level: there is no `forge.yaml`, 07.5).
    pub fn compute(facts: &ProjectFacts<'c>, config: &ProjectConfig, level: Level) -> Activation<'c> {
        let catalog = facts.catalog();
        let added: BTreeSet<&PackId> = config.add.iter().collect();
        let mut run = Activator { facts, config, added, level, state: PlanState::default(), packs: BTreeMap::new() };
        for pack in order(catalog.packs().collect()) {
            let st = run.decide(pack);
            if let PackState::Active { at, .. } = &st {
                run.state.packs.insert(pack.id.clone(), at.clone());
            }
            run.packs.insert(pack.id.clone(), st);
        }
        let Activator { packs, state, .. } = run;
        Activation { packs, active: state.packs }
    }

    /// A pack's state; `None` for a pack the catalog does not hold.
    pub fn state(&self, pack: &PackId) -> Option<&PackState<'c>> {
        self.packs.get(pack)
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
    state: PlanState,
    packs: BTreeMap<PackId, PackState<'c>>,
}

impl<'c> Activator<'_, 'c> {
    fn decide(&self, pack: &'c Pack) -> PackState<'c> {
        let when = match (&pack.activation, self.level) {
            (PackActivation::User, Level::User) => {
                return PackState::Active { at: Where::Everywhere, cause: Cause::UserLevel };
            }
            (PackActivation::User, Level::Project) | (PackActivation::When(_), Level::User) => {
                return PackState::Inactive(Inactive::OtherLevel);
            }
            (PackActivation::When(when), Level::Project) => when,
        };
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
        let judge = self.facts.judge(Moment::Plan, &self.state);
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
        if let PackActivation::When(when) = &p.activation {
            for a in when.atoms() {
                if let Atom::Packs(ids) = a {
                    before.extend(ids.iter());
                }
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
