//! The extensions of the `typescript/dependency-cruiser` pack.

use forge_core::Report;

use crate::Ext;

pub mod cruise;

/// `forge_depcruise`: the project's dependency-cruiser, its violations attributed to the change.
pub fn depcruise(x: &Ext<'_>, _args: &[String]) -> Report {
    cruise::run(&x.project())
}
