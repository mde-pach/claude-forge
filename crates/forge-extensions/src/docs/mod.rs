//! The `docs` pack's extensions.

mod mentions;

use forge_sdk::Registry;

/// Registers the `docs` pack's extensions.
pub fn register(r: &mut Registry) {
    mentions::register(r);
}
