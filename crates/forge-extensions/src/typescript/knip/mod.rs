//! The extensions of the `typescript/knip` pack.

use forge_core::Report;

use crate::Ext;

pub mod unused;

/// `forge_knip`: the project's knip, its issues attributed to the change.
pub fn knip(x: &Ext<'_>, _args: &[String]) -> Report {
    unused::run(&x.project())
}
