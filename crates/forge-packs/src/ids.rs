//! The ids packs give, all of them forge-core's, so a consumer names every id through this crate; and what a decision
//! of `forge.yaml` names ([`Decidable`]).

use std::fmt;

pub(crate) use forge_core::ids::is_segment;
pub use forge_core::ids::{
    ActionId, CapabilityId, CatalogueId, CodeName, CommandId, DataName, EcosystemId, FactName, IdError, LanguageId,
    OpName, PackId, RoleName, RuleId, SetupId, SourceName, ToolId,
};

/// [`IdError`], as the ecosystem loader still calls it.
pub(crate) type NameError = IdError;

/// Any item a decision applies to, or a pack whose entry decides its items (spec 07): one namespace in
/// `forge.yaml`'s `decisions`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Decidable {
    /// A pack: its entry decides its items and those of the packs nested under it (07.11).
    Pack(PackId),
    /// A rule or a policy.
    Rule(RuleId),
    /// A capability.
    Capability(CapabilityId),
    /// A catalogue.
    Catalogue(CatalogueId),
    /// A setup.
    Setup(SetupId),
}

impl Decidable {
    /// The id as written in `forge.yaml`.
    pub fn as_str(&self) -> &str {
        match self {
            Decidable::Pack(id) => id.as_str(),
            Decidable::Rule(id) => id.as_str(),
            Decidable::Capability(id) => id.as_str(),
            Decidable::Catalogue(id) => id.as_str(),
            Decidable::Setup(id) => id.as_str(),
        }
    }
}

impl fmt::Display for Decidable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
