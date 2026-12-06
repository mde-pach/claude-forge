//! The gates a capability passes before the selector is asked about it (05.15–05.18): **active** (the plan
//! decides it) and **available** (the tool table decides it). Pure: the plan and the tools' answers come in.

use std::collections::BTreeSet;
use std::fmt;

use forge_core::ids::{CapabilityId, ToolId};
use forge_model::{Audience, Plan};
use forge_packs::model::items::{Capability, Deliver};

/// What a capability's needed tool is on this machine (05.17, 05.18).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolHere {
    /// It resolves without provisioning.
    Resolves,
    /// It is a tool of an active pack and does not resolve here.
    NotInstalled,
    /// No active pack has it.
    NotOfActivePack,
}

/// The tool table's answer for the available gate: whether a tool resolves on this machine without provisioning
/// (deciding it downloads nothing, 05.17). forge-tools' table answers it; the caller adapts it.
pub trait ToolsHere {
    /// What `tool` is here.
    fn tool(&self, tool: &ToolId) -> ToolHere;
}

/// One needed tool that is not here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    /// The tool.
    pub tool: ToolId,
    /// Why (never [`ToolHere::Resolves`]).
    pub why: ToolHere,
}

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.why {
            ToolHere::NotOfActivePack => write!(f, "{} is not a tool of an active pack", self.tool),
            ToolHere::NotInstalled | ToolHere::Resolves => {
                write!(f, "{} is not installed on this machine", self.tool)
            }
        }
    }
}

/// Whether an active capability can be given here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Availability {
    /// Every needed tool resolves.
    Available,
    /// These do not.
    Unavailable(Vec<Missing>),
}

/// An active capability, with the name the agent calls it by and whether it is available here.
#[derive(Debug, Clone)]
pub struct ActiveCapability<'c> {
    /// The capability.
    pub capability: &'c Capability,
    /// Its capability name (05 "Capability name").
    pub name: String,
    /// The available gate.
    pub availability: Availability,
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

    /// Whether it passes the available gate.
    pub fn is_available(&self) -> bool {
        self.availability == Availability::Available
    }
}

/// The active capabilities of a plan, in pack-id order, with their availability on this machine.
#[derive(Debug, Clone)]
pub struct Capabilities<'c> {
    active: Vec<ActiveCapability<'c>>,
}

impl<'c> Capabilities<'c> {
    /// The plan's active capabilities (05.15): active somewhere, and binding someone in this session (decided
    /// `off`, or `personal` and not taken, is not active), each judged available through `tools`.
    pub fn gather(plan: &Plan<'_, 'c>, tools: &dyn ToolsHere) -> Capabilities<'c> {
        let mut caps: Vec<&'c Capability> = plan
            .capabilities()
            .filter(|p| p.placement.at().is_some() && p.binding.audience() != Audience::Nobody)
            .map(|p| p.capability)
            .collect();
        // Pack-id order (05.50): the owning pack, then the id; project-layer items first.
        caps.sort_by(|a, b| (a.id.pack(), &a.id).cmp(&(b.id.pack(), &b.id)));
        let active = caps
            .iter()
            .map(|c| {
                let unique = caps.iter().filter(|o| o.id.last() == c.id.last()).count() == 1;
                let name = if unique { c.id.last().to_owned() } else { c.id.as_str().to_owned() };
                let missing: Vec<Missing> = c
                    .needs_tools
                    .iter()
                    .filter_map(|t| match tools.tool(t) {
                        ToolHere::Resolves => None,
                        why => Some(Missing { tool: t.clone(), why }),
                    })
                    .collect();
                let availability =
                    if missing.is_empty() { Availability::Available } else { Availability::Unavailable(missing) };
                ActiveCapability { capability: c, name, availability }
            })
            .collect();
        Capabilities { active }
    }

    /// Every active capability, available or not, in pack-id order.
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

    /// The candidate capabilities (05 "Candidate capability"): active, available, not given in this session.
    pub fn candidates(&self, given: &BTreeSet<CapabilityId>) -> Vec<&ActiveCapability<'c>> {
        self.active.iter().filter(|a| a.is_available() && !given.contains(a.id())).collect()
    }
}
