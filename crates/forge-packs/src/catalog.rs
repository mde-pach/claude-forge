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
    pub(crate) code: BTreeMap<(CodeKind, CodeName), CodeEntry>,
    pub(crate) warnings: Issues,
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

    /// A pack.
    pub fn pack(&self, id: &PackId) -> Option<&Pack> {
        self.packs.get(id)
    }

    /// Every pack, by id (a parent before its children).
    pub fn packs(&self) -> impl Iterator<Item = &Pack> {
        self.packs.values()
    }

    /// A rule.
    pub fn rule(&self, id: &RuleId) -> Option<&Rule> {
        self.rules.get(id)
    }

    /// Every rule, by id.
    pub fn rules(&self) -> impl Iterator<Item = &Rule> {
        self.rules.values()
    }

    /// A policy.
    pub fn policy(&self, id: &RuleId) -> Option<&Policy> {
        self.policies.get(id)
    }

    /// Every policy, by id.
    pub fn policies(&self) -> impl Iterator<Item = &Policy> {
        self.policies.values()
    }

    /// A capability.
    pub fn capability(&self, id: &CapabilityId) -> Option<&Capability> {
        self.capabilities.get(id)
    }

    /// Every capability, by id.
    pub fn capabilities(&self) -> impl Iterator<Item = &Capability> {
        self.capabilities.values()
    }

    /// A setup.
    pub fn setup(&self, id: &SetupId) -> Option<&Setup> {
        self.setups.get(id)
    }

    /// Every setup, by id.
    pub fn setups(&self) -> impl Iterator<Item = &Setup> {
        self.setups.values()
    }

    /// A role.
    pub fn role(&self, name: &RoleName) -> Option<&Role> {
        self.roles.get(name)
    }

    /// Every role, by name.
    pub fn roles(&self) -> impl Iterator<Item = &Role> {
        self.roles.values()
    }

    /// A tool.
    pub fn tool(&self, id: &ToolId) -> Option<&Tool> {
        self.tools.get(id)
    }

    /// Every tool, by id.
    pub fn tools(&self) -> impl Iterator<Item = &Tool> {
        self.tools.values()
    }

    /// A command model.
    pub fn command(&self, id: &CommandId) -> Option<&CommandModel> {
        self.commands.get(id)
    }

    /// Every command model, by id.
    pub fn commands(&self) -> impl Iterator<Item = &CommandModel> {
        self.commands.values()
    }

    /// The merged ecosystem declarations.
    pub fn ecosystems(&self) -> &EcosystemIndex {
        &self.ecosystems
    }

    /// One data name's merged entries.
    pub fn data(&self, name: &DataName) -> Option<&Data> {
        self.data.get(name)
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
        t.config.get("layering")?;
        SetupId::parse(&format!("{pack}/tools/{tool}")).ok()
    }

    /// The items a pack holds (not those of its children), as decidables.
    pub fn items_of(&self, pack: &PackId) -> Vec<Decidable> {
        let owned = |p: Option<&PackId>| p == Some(pack);
        let mut out: Vec<Decidable> = Vec::new();
        out.extend(
            self.rules.values().filter(|r| owned(r.provenance.owner.pack())).map(|r| Decidable::Rule(r.id.clone())),
        );
        out.extend(
            self.policies.values().filter(|r| owned(r.provenance.owner.pack())).map(|r| Decidable::Rule(r.id.clone())),
        );
        out.extend(
            self.capabilities
                .values()
                .filter(|r| owned(r.provenance.owner.pack()))
                .map(|r| Decidable::Capability(r.id.clone())),
        );
        out.extend(
            self.setups.values().filter(|r| owned(r.provenance.owner.pack())).map(|r| Decidable::Setup(r.id.clone())),
        );
        out
    }
}
