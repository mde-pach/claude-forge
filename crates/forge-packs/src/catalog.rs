//! The [`Catalog`]: every loaded pack and item, validated and resolved, by id. A value: no global cache; the
//! caller keeps it for as long as a command runs.

use std::collections::BTreeMap;

use crate::ids::{CapabilityId, CodeName, CommandId, DataName, Decidable, PackId, RoleName, RuleId, SetupId, ToolId};
use crate::issues::Issues;
use crate::model::code::{CodeEntry, CodeKind, Inventory};
use crate::model::ecosystem::EcosystemIndex;
use crate::model::items::{Capability, Pack, Policy, Rule, Setup};
use crate::model::support::{CommandModel, Data, Role, Tool};
use crate::source::Inputs;

/// Everything the loaded packs and the project layer define, checked (spec 02).
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    pub(crate) packs: BTreeMap<PackId, Pack>,
    pub(crate) rules: BTreeMap<RuleId, Rule>,
    pub(crate) policies: BTreeMap<RuleId, Policy>,
    pub(crate) capabilities: BTreeMap<CapabilityId, Capability>,
    pub(crate) setups: BTreeMap<SetupId, Setup>,
    pub(crate) roles: BTreeMap<RoleName, Role>,
    pub(crate) tools: BTreeMap<ToolId, Tool>,
    pub(crate) commands: BTreeMap<CommandId, CommandModel>,
    pub(crate) ecosystems: EcosystemIndex,
    pub(crate) data: BTreeMap<DataName, Data>,
    pub(crate) engine: crate::model::data::EngineData,
    pub(crate) code: BTreeMap<(CodeKind, CodeName), CodeEntry>,
    pub(crate) warnings: Issues,
}

/// One lookup and one iteration per kind of item, by id.
macro_rules! by_id {
    ($($(#[$one:meta])* $get:ident, $(#[$every:meta])* $all:ident: $id:ty => $item:ty;)+) => {
        impl Catalog {
            $(
                $(#[$one])*
                pub fn $get(&self, id: &$id) -> Option<&$item> {
                    self.$all.get(id)
                }

                $(#[$every])*
                pub fn $all(&self) -> impl Iterator<Item = &$item> {
                    self.$all.values()
                }
            )+
        }
    };
}

by_id! {
    /// A pack.
    pack,
    /// Every pack, by id (a parent before its children).
    packs: PackId => Pack;
    /// A rule.
    rule,
    /// Every rule, by id.
    rules: RuleId => Rule;
    /// A policy.
    policy,
    /// Every policy, by id.
    policies: RuleId => Policy;
    /// A capability.
    capability,
    /// Every capability, by id.
    capabilities: CapabilityId => Capability;
    /// A setup.
    setup,
    /// Every setup, by id.
    setups: SetupId => Setup;
    /// A role.
    role,
    /// Every role, by name.
    roles: RoleName => Role;
    /// A tool.
    tool,
    /// Every tool, by id.
    tools: ToolId => Tool;
    /// A command model.
    command,
    /// Every command model, by id.
    commands: CommandId => CommandModel;
}

impl Catalog {
    /// Loads the bundled packs and the project tree, collecting every load issue of every file (02.51). On
    /// success the warnings (content lints, missing tests) are in [`Catalog::warnings`]; on failure the
    /// [`Issues`] hold the errors and the warnings, sorted by file then pointer.
    pub fn load(inputs: &Inputs, inventory: &dyn Inventory) -> Result<Catalog, Issues> {
        crate::load::load(inputs, inventory)
    }

    /// The warnings of the load (02.60): they never stop a command.
    pub fn warnings(&self) -> &Issues {
        &self.warnings
    }

    /// The merged ecosystem declarations.
    pub fn ecosystems(&self) -> &EcosystemIndex {
        &self.ecosystems
    }

    /// One data name's merged entries (`name` as written; none when it is not a data name).
    pub fn data(&self, name: &str) -> Option<&Data> {
        DataName::parse(name).ok().and_then(|n| self.data.get(&n))
    }

    /// The engine data, each name in its type (03.56).
    pub fn engine(&self) -> &crate::model::data::EngineData {
        &self.engine
    }

    /// Every data name, by name.
    pub fn all_data(&self) -> impl Iterator<Item = &Data> {
        self.data.values()
    }

    /// A code entry by kind and name.
    pub fn code_entry(&self, kind: CodeKind, name: &CodeName) -> Option<&CodeEntry> {
        self.code.get(&(kind, name.clone()))
    }

    /// Every code entry.
    pub fn code_entries(&self) -> impl Iterator<Item = &CodeEntry> {
        self.code.values()
    }

    /// The pack or item `text` names in `forge.yaml` (`decisions`, spec 07): `Ok(None)` when it is a valid id
    /// that names nothing loaded (07.13), `Err` when it is no valid id (07.3).
    pub fn decidable(&self, text: &str) -> Result<Option<Decidable>, String> {
        let pack = PackId::parse(text).map_err(|e| e.to_string())?;
        if self.packs.contains_key(&pack) {
            return Ok(Some(Decidable::Pack(pack)));
        }
        if let Ok(id) = RuleId::parse(text)
            && (self.rules.contains_key(&id) || self.policies.contains_key(&id))
        {
            return Ok(Some(Decidable::Rule(id)));
        }
        if let Ok(id) = CapabilityId::parse(text)
            && self.capabilities.contains_key(&id)
        {
            return Ok(Some(Decidable::Capability(id)));
        }
        if let Ok(id) = SetupId::parse(text)
            && (self.setups.contains_key(&id) || self.tools.keys().any(|t| self.include_setup(t).as_ref() == Some(&id)))
        {
            return Ok(Some(Decidable::Setup(id)));
        }
        Ok(None)
    }

    /// A tool's include setup (spec 05 "Include setup"): `<pack id of the tool>/tools/<tool>`, for a pack's tool
    /// whose tool file declares Forge's layer (`config.layering`).
    pub fn include_setup(&self, tool: &ToolId) -> Option<SetupId> {
        let t = self.tools.get(tool)?;
        let pack = t.provenance.owner.pack()?;
        t.config.as_ref()?.layering.as_ref()?;
        SetupId::parse(&format!("{pack}/tools/{tool}")).ok()
    }
}
