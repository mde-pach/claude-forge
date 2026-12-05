//! The `kubernetes` pack's extensions.

pub mod helm;
mod manifests;

use forge_sdk::Registry;

/// Registers the `kubernetes` pack's extensions and its children's.
pub fn register(r: &mut Registry) {
    manifests::register(r);
    helm::register(r);
}
