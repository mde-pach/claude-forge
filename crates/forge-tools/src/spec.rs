//! [`ToolSpecs`]: every tool of a Catalog, by id, as a plain value (no global cache). Each tool's sections are
//! typed once, by forge-packs (its readers, diagnostics, audit, config, pin and serve); this crate borrows them.

use std::collections::BTreeMap;
use std::sync::Arc;

use forge_packs::Catalog;
use forge_packs::ids::{EcosystemId, ToolId};
use forge_packs::model::support::Tool;

/// Every tool of a Catalog, by id. A value the caller keeps for as long as a command runs.
#[derive(Debug, Clone, Default)]
pub struct ToolSpecs {
    by_id: BTreeMap<ToolId, Arc<Tool>>,
}

impl ToolSpecs {
    /// Every tool of `catalog`. Called once, by forge-project, for its tool table (clippy `disallowed_methods`).
    pub fn from_catalog(catalog: &Catalog) -> ToolSpecs {
        ToolSpecs { by_id: catalog.tools().map(|t| (t.id.clone(), Arc::new(t.clone()))).collect() }
    }

    /// A tool.
    pub fn get(&self, id: &ToolId) -> Option<&Arc<Tool>> {
        self.by_id.get(id)
    }

    /// Every tool, by id.
    pub fn iter(&self) -> impl Iterator<Item = &Arc<Tool>> {
        self.by_id.values()
    }

    /// The pinned tool that installs packages of `ecosystem` (`provision.installs.ecosystem`, 06.89).
    pub fn installer(&self, ecosystem: &EcosystemId) -> Option<&Arc<Tool>> {
        self.by_id
            .values()
            .find(|s| s.provision.as_ref().and_then(|p| p.installs.as_ref()).is_some_and(|i| i.ecosystem == *ecosystem))
    }
}
