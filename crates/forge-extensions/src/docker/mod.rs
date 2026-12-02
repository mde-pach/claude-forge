//! The extensions of the `docker` pack: Dockerfiles read as records and stages.

use forge_core::Report;

use crate::Ext;

pub mod compose;
mod dockerfiles;

/// `forge_docker_nonroot`: the final stage runs as a non-root user.
pub fn docker_nonroot(x: &Ext<'_>, args: &[String]) -> Report {
    dockerfiles::nonroot(&x.cx(), args)
}

/// `forge_docker_secrets`: no ARG or ENV named like a secret.
pub fn docker_secrets(x: &Ext<'_>, args: &[String]) -> Report {
    dockerfiles::secrets(&x.cx(), args)
}

/// `forge_docker_locked`: installs follow the lock.
pub fn docker_locked(x: &Ext<'_>, args: &[String]) -> Report {
    dockerfiles::locked(&x.cx(), args)
}

/// `forge_docker_copy_order`: dependencies are installed before `COPY .`.
pub fn docker_copy_order(x: &Ext<'_>, args: &[String]) -> Report {
    dockerfiles::copy_order(&x.cx(), args)
}
