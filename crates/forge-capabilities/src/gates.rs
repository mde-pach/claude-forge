//! The gate a capability passes before the selector is asked about it (05.15): **active** (the plan decides it).
//! Pure: the plan comes in.

use std::collections::BTreeSet;

use forge_core::ids::CapabilityId;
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
}

impl<'c> Capabilities<'c> {
    /// The plan's active capabilities (05.15, `Plan::capabilities_in_effect`).
    pub fn gather(plan: &Plan<'_, 'c>) -> Capabilities<'c> {
        Capabilities::of(plan.capabilities_in_effect().map(|c| &c.offer))
    }

    /// The active capabilities offering these, each with its capability name.
    pub fn of(offers: impl IntoIterator<Item = &'c Offer>) -> Capabilities<'c> {
        let active = forge_core::ids::agent_named(offers.into_iter().collect(), |o: &&Offer| o.id.as_str())
            .into_iter()
            .map(|(offer, name)| ActiveCapability { offer, name })
            .collect();
        Capabilities { active }
    }

    /// Every active capability, in pack-id order.
    pub fn active(&self) -> &[ActiveCapability<'c>] {
        &self.active
    }

    /// An active capability by id.
    pub fn get(&self, id: &CapabilityId) -> Option<&ActiveCapability<'c>> {
        self.active.iter().find(|a| a.id() == id)
    }

    /// The active capability a name the agent uses names: its whole id, or its capability name. `None` when the
    /// name is unknown or ambiguous (05.59).
    pub fn named(&self, name: &str) -> Option<&ActiveCapability<'c>> {
        self.active.iter().find(|a| a.id().as_str() == name || a.name == name)
    }

    /// The candidate capabilities (05 "Candidate capability"): active, not given in this session.
    pub fn candidates(&self, given: &BTreeSet<CapabilityId>) -> Vec<&ActiveCapability<'c>> {
        self.active.iter().filter(|a| !given.contains(a.id())).collect()
    }
}
