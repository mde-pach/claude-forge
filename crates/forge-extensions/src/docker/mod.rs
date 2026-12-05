//! The `docker` pack's extensions.

pub mod compose;
mod nonroot;

use forge_sdk::Registry;

/// Registers the `docker` pack's extensions and its children's.
pub fn register(r: &mut Registry) {
    nonroot::register(r);
    compose::register(r);
}
