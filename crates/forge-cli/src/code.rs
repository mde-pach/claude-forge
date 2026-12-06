//! The code compiled into this Forge: the registry of pack code (forge-ecosystems and forge-extensions), which is
//! also forge-model's ecosystem code (resolution 163), and the units the session resolves tools in
//! ([`SessionUnits`], forge-hooks' `UnitViewsOf` over forge-app's units).

use std::path::Path;

use forge_app::wiring::FactsUnits;
use forge_check::UnitViews;
use forge_core::world::env::Env;
use forge_hooks::UnitViewsOf;
use forge_model::ProjectFacts;
use forge_sdk::Registry;

/// Every piece of pack code this Forge is built with, and the engine's built-ins.
pub(crate) fn registry() -> Registry {
    let mut registry = Registry::new();
    forge_ecosystems::register(&mut registry);
    forge_extensions::register(&mut registry);
    forge_check::register(&mut registry);
    registry.builtins(forge_guard::builtins());
    registry
}

/// The units of a repository for the session's tool resolution, on this machine.
pub(crate) struct SessionUnits {
    pub(crate) env: Env,
}

impl UnitViewsOf for SessionUnits {
    fn views<'a>(&'a self, facts: &'a ProjectFacts<'a>, root: &'a Path) -> Box<dyn UnitViews + 'a> {
        Box::new(FactsUnits::of_facts(facts, root, &self.env))
    }
}
