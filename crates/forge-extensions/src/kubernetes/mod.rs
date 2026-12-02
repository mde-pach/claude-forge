//! The extensions of the `kubernetes` pack.

use forge_core::Report;

use crate::Ext;

pub mod helm;
mod manifests;

/// `forge_kube_manifests`: the Kubernetes manifests, read from their content.
pub fn kube_manifests(x: &Ext<'_>, args: &[String]) -> Report {
    manifests::kube_manifests(&x.cx(), args)
}
