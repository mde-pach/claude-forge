//! The extensions of the `code/jscpd` pack.

use forge_core::Report;

use crate::Ext;

pub mod duplicates;

/// `forge_jscpd`: the project's jscpd, its duplicates attributed to the change.
pub fn jscpd(x: &Ext<'_>, _args: &[String]) -> Report {
    duplicates::run(&x.project())
}
