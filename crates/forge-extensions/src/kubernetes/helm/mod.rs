//! The `kubernetes/helm` pack's extensions.

mod lint;

use forge_sdk::Registry;

/// Registers the `kubernetes/helm` pack's extensions.
pub fn register(r: &mut Registry) {
    lint::register(r);
}
