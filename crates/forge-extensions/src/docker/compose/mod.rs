//! The extensions of the `docker/compose` pack.

use forge_core::Report;

use crate::Ext;

pub mod services;
pub mod testcontainers;

/// `forge_testcontainers_advice`: tests beside compose services use Testcontainers.
pub fn testcontainers_advice(x: &Ext<'_>, args: &[String]) -> Report {
    testcontainers::advice(&x.cx(), args)
}

/// Offer services `compose-services` (§3.5): the root's Compose services that run a third-party
/// image the code depends on, less those forge.yaml says are not (`docker.compose.not-dependencies`),
/// each with its kind (its Testcontainers module).
pub fn compose_services(
    base: &std::path::Path,
    config: Option<&forge_packs::model::ProjectConfig>,
) -> Vec<crate::offer::Service> {
    let not: Vec<String> = config
        .map(testcontainers::not_dependencies_of)
        .unwrap_or_default();
    let data = services::Data::of(base).unwrap_or_default();
    data.dependency_services(base, &not)
        .iter()
        .map(|s| crate::offer::Service {
            name: s.name.clone(),
            kind: data.service_kind(&s.image).map(str::to_owned),
        })
        .collect()
}
