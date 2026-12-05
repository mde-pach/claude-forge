//! What the composition root (forge-cli) gives the hooks: the code compiled into this Forge and the ports built
//! from it. The hooks build everything else (catalog, plan, tools, checks) from these and the World.

use std::path::Path;

use forge_check::UnitViews;
use forge_model::{EcosystemCode, ProjectFacts};
use forge_packs::Inventory;
use forge_sdk::Registry;

/// The units of a repository as tool resolution sees them, built from the project facts (forge-tools' `UnitView`
/// port; the composition root implements it over the ecosystems' data).
pub trait UnitViewsOf: Sync {
    /// The views of `facts`' units in the repository at `root`.
    fn views<'a>(&'a self, facts: &'a ProjectFacts<'a>, root: &'a Path) -> Box<dyn UnitViews + 'a>;
}

/// The code and ports this Forge is built with.
#[derive(Clone, Copy)]
pub struct Engine<'e> {
    /// What the binary is built with (pack extensions, grammars, data schemas), for loading the packs.
    pub inventory: &'e dyn Inventory,
    /// The ecosystem packs' code (forms, lock readers, names).
    pub ecosystems: &'e (dyn EcosystemCode + Sync),
    /// The pack extensions.
    pub registry: &'e Registry,
    /// The units' views for tool resolution.
    pub units: &'e dyn UnitViewsOf,
    /// This Forge's executable: what runs `forge serve types` (09.29).
    pub forge: &'e Path,
}

impl std::fmt::Debug for Engine<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine")
            .field("forge", &self.forge)
            .finish_non_exhaustive()
    }
}
