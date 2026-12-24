//! The setup action `compose-services`: the development packages that start, in a language's tests, the third-party
//! services the unit's default Compose files run (the data's `compose.files`) that the language's code uses (its
//! service pack active: `python/postgres`): the action's `packages`, with each service's Testcontainers module as an
//! extra of the first (`services.extras`) or as a package of its own (`services.package`). Nothing to do where the
//! language's code uses none of them.
//!
//! The services `forge.yaml` names in the pack's `not-dependencies` setting do not count.

use std::collections::{BTreeMap, BTreeSet};

use forge_sdk::setup::{DevPackage, SetupResponse};
use serde::Deserialize;

use super::services::{DATA, Data, Settings};
use crate::support::{ExtError, Setup};
use forge_core::template::{Hole, Template, one_of};

/// The action's value.
#[derive(Debug, Clone, Deserialize)]
struct Value {
    /// The language whose tests start the services (the data's `testcontainers.languages`).
    language: String,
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
    extras: Option<Template<ExtrasHole>>,
    /// One package per module (`"@testcontainers/{module}"`).
    #[serde(default)]
    package: Option<Template<ModuleHole>>,
    /// A module's name here, when it differs (`postgres: postgresql`).
    #[serde(default)]
    rename: BTreeMap<String, String>,
    /// Modules without a package here.
    #[serde(default)]
    skip: Vec<String>,
}

/// What the first package with the modules as extras holds.
#[derive(Debug, Clone, Copy, strum::EnumString, strum::VariantNames)]
#[strum(serialize_all = "snake_case")]
enum ExtrasHole {
    /// `{package}`: the package.
    Package,
    /// `{modules}`: the modules, joined by `,`.
    Modules,
}

impl Hole for ExtrasHole {
    fn parse(name: &str) -> Result<ExtrasHole, String> {
        one_of(name)
    }
}

/// What a module's own package holds.
#[derive(Debug, Clone, Copy, strum::EnumString, strum::VariantNames)]
#[strum(serialize_all = "snake_case")]
enum ModuleHole {
    /// `{module}`: the module.
    Module,
}

impl Hole for ModuleHole {
    fn parse(name: &str) -> Result<ModuleHole, String> {
        one_of(name)
    }
}

pub(crate) fn code(setup: &Setup<'_>) -> Result<SetupResponse, ExtError> {
    let value: Value = setup.value()?;
    let data: Data = setup.data(DATA)?;
    let settings = setup.req.settings::<Option<Settings>>()?.unwrap_or_default();
    let lang = data.testcontainers.languages.iter().find(|l| l.language == value.language).ok_or_else(|| {
        ExtError::Unusable {
            what: format!("the language {}", value.language),
            why: format!("the data {DATA} names no such language"),
        }
    })?;
    let all = data.third_party_services(setup.unit(), &data.compose.files, &settings)?;
    let used = data.used_by(&all, lang, &setup.req.active_packs);
    if used.is_empty() {
        return Ok(SetupResponse::NothingToDo);
    }
    let modules: BTreeSet<String> = used
        .iter()
        .map(|(_, m)| m.as_str())
        .filter(|m| !value.services.skip.iter().any(|s| s == m))
        .map(|m| value.services.rename.get(m).cloned().unwrap_or_else(|| m.to_owned()))
        .collect();
    let mut packages = value.packages.clone();
    if let (Some(t), false, Some(first)) = (&value.services.extras, modules.is_empty(), packages.first_mut()) {
        let joined = modules.iter().cloned().collect::<Vec<_>>().join(",");
        *first = t.fill(|hole| match hole {
            ExtrasHole::Package => first.as_str().into(),
            ExtrasHole::Modules => joined.as_str().into(),
        });
    }
    if let Some(t) = &value.services.package {
        packages.extend(modules.iter().map(|m| t.fill(|ModuleHole::Module| m.as_str().into())));
    }
    Ok(SetupResponse::Proposed {
        edits: Vec::new(),
        packages: packages.into_iter().map(|name| DevPackage { name, version: String::new() }).collect(),
        whys: Vec::new(),
    })
}
