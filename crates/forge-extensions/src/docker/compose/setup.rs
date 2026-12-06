//! The setup action `compose-services`: the development packages that start, in the tests, the third-party
//! services the unit's default Compose files run (the data's `compose.files`): the action's `packages`, with each
//! service's Testcontainers module as an extra of the first (`services.extras`) or as a package of its own
//! (`services.package`). Nothing to do where the Compose files run no such service.
//!
//! The services `forge.yaml` names in the pack's `not-dependencies` setting do not count.

use std::collections::{BTreeMap, BTreeSet};

use forge_sdk::setup::{DevPackage, SetupResponse};
use forge_sdk::{Registry, kind};
use serde::Deserialize;

use super::services::{ComposeService, DATA, Data, Settings};
use crate::support::text::and_list;
use crate::support::{ExtError, Setup, propose};

/// Registers `compose-services`.
pub(super) fn register(r: &mut Registry) {
    r.add::<kind::SetupAction>("compose-services", |req, _| propose(req, code)).data::<Data>(DATA);
}

/// The action's value.
#[derive(Debug, Clone, Deserialize)]
struct Value {
    /// The packages added, in order.
    packages: Vec<String>,
    /// How the services' modules are added.
    services: Modules,
}

/// The services' Testcontainers modules: written into the first package (`extras`, with `{package}` and
/// `{modules}`, the modules joined by `,`), or one package each (`package`, with `{module}`).
#[derive(Debug, Clone, Deserialize)]
struct Modules {
    /// The first package with the modules as extras (`"{package}[{modules}]"`).
    #[serde(default)]
    extras: Option<String>,
    /// One package per module (`"@testcontainers/{module}"`).
    #[serde(default)]
    package: Option<String>,
    /// A module's name here, when it differs (`postgres: postgresql`).
    #[serde(default)]
    rename: BTreeMap<String, String>,
    /// Modules without a package here.
    #[serde(default)]
    skip: Vec<String>,
}

fn code(setup: &Setup<'_>) -> Result<SetupResponse, ExtError> {
    let value: Value = setup.value()?;
    let data: Data = setup.data(DATA)?;
    let settings = setup.req.settings::<Option<Settings>>()?.unwrap_or_default();
    let mut services: Vec<ComposeService> = Vec::new();
    for f in &data.compose.files {
        if let Some(text) = setup.read(f)? {
            services.extend(data.third_party_services(&text, &settings));
        }
    }
    if services.is_empty() {
        return Ok(SetupResponse::NothingToDo);
    }
    let modules: BTreeSet<String> = services
        .iter()
        .filter_map(|s| data.module_of(&s.image))
        .filter(|m| !value.services.skip.iter().any(|s| s == m))
        .map(|m| value.services.rename.get(m).cloned().unwrap_or_else(|| m.to_owned()))
        .collect();
    let mut packages = value.packages.clone();
    if let (Some(t), false, Some(first)) = (&value.services.extras, modules.is_empty(), packages.first_mut()) {
        let joined = modules.iter().cloned().collect::<Vec<_>>().join(",");
        *first = forge_core::template::fill(t, &[("package", first), ("modules", &joined)]);
    }
    if let Some(t) = &value.services.package {
        packages.extend(modules.iter().map(|m| forge_core::template::fill(t, &[("module", m)])));
    }
    let names: Vec<String> = services.iter().map(|s| s.name.clone()).collect();
    Ok(SetupResponse::Proposed {
        what: format!("add {} for the Compose services {}", and_list(&packages), and_list(&names)),
        edits: Vec::new(),
        packages: packages.into_iter().map(|name| DevPackage { name, version: String::new() }).collect(),
    })
}
