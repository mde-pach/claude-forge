//! The gate a capability passes before the selector is asked about it (05.15): **active** (the plan decides it).
//! Pure: the plan comes in.

use std::collections::BTreeSet;

use forge_core::ids::CapabilityId;
use forge_model::{Audience, Plan};
use forge_packs::model::items::{Capability, Deliver};

/// An active capability, with the name the agent calls it by.
#[derive(Debug, Clone)]
pub struct ActiveCapability<'c> {
    /// The capability.
    pub capability: &'c Capability,
    /// Its capability name (05 "Capability name").
    pub name: String,
}

impl ActiveCapability<'_> {
    /// Its id.
    pub fn id(&self) -> &CapabilityId {
        &self.capability.id
    }

    /// How it is delivered.
    pub fn deliver(&self) -> Deliver {
        self.capability.deliver
    }
}

/// The active capabilities of a plan, in pack-id order.
#[derive(Debug, Clone)]
pub struct Capabilities<'c> {
    active: Vec<ActiveCapability<'c>>,
}

impl<'c> Capabilities<'c> {
    /// The plan's active capabilities (05.15): active somewhere, and binding someone in this session (decided
    /// `off`, or `personal` and not taken, is not active).
    pub fn gather(plan: &Plan<'_, 'c>) -> Capabilities<'c> {
        let caps: Vec<&'c Capability> = plan
            .capabilities()
            .filter(|p| p.placement.at().is_some() && p.binding.audience() != Audience::Nobody)
            .map(|p| p.capability)
            .collect();
        let active = forge_core::ids::agent_named(caps, |c| c.id.as_str())
            .into_iter()
            .map(|(capability, name)| ActiveCapability { capability, name })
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
