//! The extensions of the `docker` pack: a Dockerfile's stage graph.

use forge_core::Report;

use crate::Ext;

pub mod compose;
mod dockerfiles;

/// `forge_docker_nonroot`: the final stage runs as a non-root user.
pub fn docker_nonroot(x: &Ext<'_>, args: &[String]) -> Report {
    dockerfiles::nonroot(&x.cx(), args)
}
