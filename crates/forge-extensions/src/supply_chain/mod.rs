//! The `supply-chain` pack's extensions.

mod new_deps;

use forge_sdk::Registry;

/// Registers the `supply-chain` pack's extensions.
pub fn register(r: &mut Registry) {
    new_deps::register(r);
}
