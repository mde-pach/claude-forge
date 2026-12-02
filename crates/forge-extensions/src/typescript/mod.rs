//! The extensions of the `typescript` pack (its children's test runners share
//! `forge_snapshot_stale`).

use forge_core::Report;

use crate::Ext;

mod env_fields;
pub mod library;
pub mod prisma;
mod runners;
mod snapshots;

pub use runners::test_runners;

/// `forge_snapshot_stale`: output code changed, its snapshot tests did not.
pub fn snapshot_stale(x: &Ext<'_>, _args: &[String]) -> Report {
    snapshots::snapshot_stale(x)
}

/// `forge_env_example_ts`: a Zod env schema's keys are in the `.env` template.
pub fn env_example_ts(x: &Ext<'_>, _args: &[String]) -> Report {
    crate::support::env::env_example(x, &env_fields::SETTINGS)
}
