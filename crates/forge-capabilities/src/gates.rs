//! The gate a capability passes before the selector is asked about it (05.15): **active** (the plan decides it).
//! Pure: the plan comes in.

use std::collections::BTreeSet;

use forge_core::ids::{AgentNames, CapabilityId, in_pack_order};
use forge_model::Plan;
use forge_packs::model::items::{Deliver, Offer};

/// An active capability, with the name the agent calls it by.
#[derive(Debug, Clone)]
pub struct ActiveCapability<'c> {
    /// What it offers.
    pub offer: &'c Offer,
    /// Its capability name (05 "Capability name").
    pub name: String,
}

impl ActiveCapability<'_> {
    /// Its id.
    pub fn id(&self) -> &CapabilityId {
        &self.offer.id
    }

    /// How it is delivered.
    pub fn deliver(&self) -> Deliver {
        self.offer.deliver
    }
}

/// The active capabilities of a plan, in pack-id order.
#[derive(Debug, Clone)]
pub struct Capabilities<'c> {
    active: Vec<ActiveCapability<'c>>,
    names: AgentNames,
}

impl<'c> Capabilities<'c> {
    /// The plan's active capabilities (05.15, `Plan::capabilities_in_effect`).
    pub fn gather(plan: &Plan<'_, 'c>) -> Capabilities<'c> {
        Capabilities::of(plan.capabilities_in_effect().map(|c| &c.offer), &plan.agent_names())
    }

    /// The active capabilities offering these, each with its capability name among `names`.
    pub fn of(offers: impl IntoIterator<Item = &'c Offer>, names: &AgentNames) -> Capabilities<'c> {
        let mut offers: Vec<&Offer> = offers.into_iter().collect();
        in_pack_order(&mut offers, |o| o.id.as_str());
        let named = |offer: &'c Offer| ActiveCapability { offer, name: names.name(offer.id.as_str()).to_owned() };
        Capabilities { active: offers.into_iter().map(named).collect(), names: names.clone() }
    }

    /// Every active capability, in pack-id order.
    pub fn active(&self) -> &[ActiveCapability<'c>] {
        &self.active
    }

    /// An active capability by id.
    pub fn get(&self, id: &CapabilityId) -> Option<&ActiveCapability<'c>> {
        self.active.iter().find(|a| a.id() == id)
    }

    /// The active capability a name the agent uses names. `None` when it names none, or several items (05.59).
    pub fn named(&self, name: &str) -> Option<&ActiveCapability<'c>> {
        let id = self.names.id(name)?;
        self.active.iter().find(|a| a.id().as_str() == id)
    }

    /// The candidate capabilities (05 "Candidate capability"): active, not given in this session.
    pub fn candidates(&self, given: &BTreeSet<CapabilityId>) -> Vec<&ActiveCapability<'c>> {
        self.active.iter().filter(|a| !given.contains(a.id())).collect()
    }
}
