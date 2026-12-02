//! The extensions of the `docker/compose` pack.

use forge_core::Report;

use crate::Ext;

pub mod services;
pub mod testcontainers;

/// `forge_testcontainers_advice`: tests beside compose services use Testcontainers.
pub fn testcontainers_advice(x: &Ext<'_>, args: &[String]) -> Report {
    testcontainers::advice(&x.cx(), args)
}
