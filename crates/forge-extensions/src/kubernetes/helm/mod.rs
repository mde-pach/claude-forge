//! The extensions of the `kubernetes/helm` pack.

use forge_core::Report;

use crate::Ext;

mod lint;

/// `forge_helm`: `helm lint --strict`, and `helm template` validated by kubeconform.
pub fn helm(x: &Ext<'_>, args: &[String]) -> Report {
    lint::helm(&x.cx(), args)
}
