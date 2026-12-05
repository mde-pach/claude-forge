//! The `docker/compose` pack's extensions: the compose files' third-party services and the tests that should start
//! them with Testcontainers.

mod advice;
mod services;
mod setup;

use forge_sdk::Registry;

/// Registers the `docker/compose` pack's extensions.
pub fn register(r: &mut Registry) {
    advice::register(r);
    setup::register(r);
}
