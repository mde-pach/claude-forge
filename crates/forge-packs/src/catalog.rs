//! The [`Catalog`]: every loaded pack and item, validated and resolved, by id. A value: no global cache; the
//! caller keeps it for as long as a command runs.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::template::placeholders;
use serde_json::Value;

use crate::ids::{
    CapabilityId, CatalogueId, CodeName, CommandId, DataName, Decidable, PackId, RoleName, RuleId, SetupId, ToolId,
};
use crate::issues::Issues;
use crate::model::code::{CodeEntry, CodeKind};
use crate::model::ecosystem::EcosystemIndex;
use crate::model::items::{Action, Capability, Catalogue, Pack, Policy, Rule, Setup};
use crate::model::support::{CommandModel, Data, Role, Tool};
use crate::model::values::DataEntry;

/// Everything the loaded packs and the project layer define, checked (spec 02).
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    pub(crate) packs: BTreeMap<PackId, Pack>,
    pub(crate) rules: BTreeMap<RuleId, Rule>,
    pub(crate) policies: BTreeMap<RuleId, Policy>,
    pub(crate) capabilities: BTreeMap<CapabilityId, Capability>,
    pub(crate) catalogues: BTreeMap<CatalogueId, Catalogue>,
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
    /// A catalogue.
    catalogue,
    /// Every catalogue, by id.
    catalogues: CatalogueId => Catalogue;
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
    /// Where a setup comes from: a setup file's, or the tool file of the tool whose include setup it is (spec 05
    /// "Include setup"). Its owner is what its decisions are looked up through (07.10).
    pub fn setup_provenance(&self, id: &SetupId) -> Option<&crate::model::Provenance> {
        self.setups
            .get(id)
            .map(|s| &s.provenance)
            .or_else(|| self.tools.values().find(|t| t.include_setup().as_ref() == Some(id)).map(|t| &t.provenance))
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

    /// The value of an entry the loader found.
    pub fn entry(&self, entry: &DataEntry) -> &Value {
        &self.data[entry.data()].entries[entry.key()]
    }

    /// The engine data, each name in its type (03.56).
    pub fn engine(&self) -> &crate::model::data::EngineData {
        &self.engine
    }

    /// A code entry by kind and name.
    pub fn code_entry(&self, kind: CodeKind, name: &CodeName) -> Option<&CodeEntry> {
        self.code.get(&(kind, name.clone()))
    }

    /// Every tool `rule` runs: those its enforcements call, its fix's, those its extensions' code entries declare and
    /// those its shell commands name in `{op:<tool>/<op>}`.
    pub fn tools_run(&self, rule: &Rule) -> BTreeSet<ToolId> {
        let mut tools: BTreeSet<ToolId> =
            rule.enforce.iter().filter_map(|e| e.tool_check().map(|t| t.tool.clone())).collect();
        for action in rule.actions() {
            tools.extend(action.tools().iter().cloned());
            match action {
                Action::Extension { code, .. } => {
                    tools.extend(self.code_entry(code.kind(), code.name()).into_iter().flat_map(|c| c.tools.clone()));
                }
                Action::Shell { script, .. } => tools.extend(
                    placeholders(script)
                        .into_iter()
                        .filter_map(|p| p.strip_prefix("op:")?.split_once('/'))
                        .filter_map(|(tool, _)| ToolId::parse(tool).ok()),
                ),
                Action::Tool { .. } | Action::Function { .. } => {}
            }
        }
        tools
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
        if let Ok(id) = CatalogueId::parse(text)
            && self.catalogues.contains_key(&id)
        {
            return Ok(Some(Decidable::Catalogue(id)));
        }
        if let Ok(id) = SetupId::parse(text)
            && self.setup_provenance(&id).is_some()
        {
            return Ok(Some(Decidable::Setup(id)));
        }
        Ok(None)
    }
}
