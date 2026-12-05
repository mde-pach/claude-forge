//! The `typescript` pack's extensions and its children's (each module names its pack).

mod env_example;
mod prisma_drops;
mod public_api;
mod snapshot_stale;
mod test_runners;

use forge_sdk::Registry;

/// Registers the extensions of `typescript` and of its children.
pub fn register(r: &mut Registry) {
    env_example::register(r);
    snapshot_stale::register(r);
    public_api::register(r);
    prisma_drops::register(r);
    test_runners::register(r);
}
