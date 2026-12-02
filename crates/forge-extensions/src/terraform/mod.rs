//! The extensions of the `terraform` pack: Forge's pinned tflint (and its rulesets) and trivy.

use forge_core::Report;

use crate::Ext;

mod tools;

/// `forge_tflint`: tflint with Forge's config and the providers' rulesets.
pub fn tflint(x: &Ext<'_>, args: &[String]) -> Report {
    tools::tflint(&x.cx(), args)
}

/// `forge_trivy_config`: trivy's new HIGH and CRITICAL misconfigurations against the base.
pub fn trivy_config(x: &Ext<'_>, args: &[String]) -> Report {
    tools::trivy_config(&x.cx(), args)
}
