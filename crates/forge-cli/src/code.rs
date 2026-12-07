//! The code compiled into this Forge: the registry of pack code (forge-ecosystems and forge-extensions), which is
//! also forge-model's ecosystem code (resolution 163).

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
