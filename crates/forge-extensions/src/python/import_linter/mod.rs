//! The extensions of the `python/import-linter` pack.

use forge_core::Report;

use crate::Ext;

pub mod contracts;

/// `forge_import_linter`: the project's lint-imports, its broken contracts placed on files.
pub fn import_linter(x: &Ext<'_>, _args: &[String]) -> Report {
    contracts::run(&x.project())
}
