//! The `python` pack's extensions and its children's (each module names its pack).

mod alembic;
mod condor;
mod drf_permissions;
mod env_example;
mod import_linter;
mod pinned_requirements;
mod public_api;
mod pytest_settings;
mod whole;

use forge_sdk::Registry;

/// Registers the extensions of `python` and of its children.
pub fn register(r: &mut Registry) {
    condor::register(r);
    env_example::register(r);
    import_linter::register(r);
    public_api::register(r);
    pinned_requirements::register(r);
    drf_permissions::register(r);
    alembic::register(r);
    pytest_settings::register(r);
}
