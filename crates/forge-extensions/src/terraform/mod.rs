//! The extensions of the `terraform` pack: Forge's pinned tflint and its rulesets.

use forge_core::Report;

use crate::Ext;

mod tools;

/// `forge_tflint`: tflint with Forge's config and the providers' rulesets.
pub fn tflint(x: &Ext<'_>, args: &[String]) -> Report {
    tools::tflint(&x.cx(), args)
}
