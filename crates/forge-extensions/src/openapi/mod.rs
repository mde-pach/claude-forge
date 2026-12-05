//! The `openapi` pack's extensions.

mod specs;

use forge_sdk::Registry;

/// Registers the `openapi` pack's extensions.
pub fn register(r: &mut Registry) {
    specs::register(r);
}
