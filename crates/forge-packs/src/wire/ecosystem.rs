//! `ecosystem.yaml` (spec 03 Formats).

use forge_core::glob::Glob;
use forge_core::template::Template;
use indexmap::IndexMap;

use crate::model::ecosystem::{Create, DeclareHole, OtherHole};
use crate::model::environment::{Environment, Installed, LaunchHole, Otherwise, Way};
use crate::model::values::{DataFormat, True};
use crate::model::workspace::Members;
use schemars::JsonSchema;
use serde::Deserialize;

use super::OneOrMany;
use super::condition::{Condition, Place};

/// Ecosystems, managers, facts, signals, dependency sources, locks, environments, workspaces, libraries, publishing
/// evidence and languages a pack declares.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct EcosystemFile {
    pub(crate) ecosystems: Option<IndexMap<String, Ecosystem>>,
    pub(crate) managers: Option<IndexMap<String, Manager>>,
    pub(crate) facts: Option<IndexMap<String, Fact>>,
    pub(crate) signals: Option<IndexMap<String, Vec<Signal>>>,
    pub(crate) dependencies: Option<Vec<DepSource>>,
    pub(crate) locks: Option<Vec<Lock>>,
    pub(crate) environments: Option<Vec<EnvEntry>>,
    pub(crate) workspaces: Option<Workspaces>,
    pub(crate) languages: Option<IndexMap<String, Language>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Ecosystem {
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    #[expect(dead_code, reason = "for who reads the file")]
    pub(crate) description: String,
    pub(crate) label: Option<String>,
    pub(crate) names: Option<String>,
    pub(crate) modules: Option<String>,
    pub(crate) import_names: Option<IndexMap<String, Vec<String>>>,
    pub(crate) manager: Option<String>,
    pub(crate) create: Option<Create>,
    pub(crate) installed: Option<Installed>,
    pub(crate) environment: Option<Environment>,
    pub(crate) install: Option<crate::model::environment::Install>,
    pub(crate) write_deps: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Manager {
    pub(crate) ecosystem: String,
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) says: Template<OtherHole>,
    pub(crate) add: Option<String>,
    pub(crate) requirements: Option<String>,
    pub(crate) sync: Option<String>,
    pub(crate) declare: Option<Template<DeclareHole>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fact {
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    #[expect(dead_code, reason = "for who reads the file")]
    pub(crate) description: String,
    pub(crate) otherwise: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Signal {
    pub(crate) rank: u32,
    pub(crate) value: Option<String>,
    pub(crate) source: Option<String>,
    #[serde(rename = "in")]
    pub(crate) places: Option<OneOrMany<Place>>,
    pub(crate) when: Option<Condition>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct DepSource {
    pub(crate) rank: u32,
    pub(crate) name: Option<String>,
    pub(crate) ecosystem: String,
    #[schemars(with = "OneOrMany<String>")]
    pub(crate) files: OneOrMany<Glob>,
    pub(crate) format: DataFormat,
    pub(crate) strict: Option<bool>,
    pub(crate) replaces: Option<bool>,
    #[schemars(length(min = 1))]
    pub(crate) read: Vec<DepRead>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct DepRead {
    #[schemars(with = "Option<String>")]
    pub(crate) key: Option<forge_core::keypath::KeyPath>,
    pub(crate) form: String,
    pub(crate) skip: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Lock {
    pub(crate) rank: u32,
    pub(crate) ecosystem: String,
    pub(crate) manager: String,
    pub(crate) lock: String,
    pub(crate) creates: Option<True>,
    pub(crate) manifest: String,
    pub(crate) reader: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct EnvEntry {
    pub(crate) ecosystem: String,
    pub(crate) manager: String,
    pub(crate) when: Option<Condition>,
    #[serde(default)]
    pub(crate) find: Vec<Way>,
    #[serde(default)]
    pub(crate) otherwise: Otherwise,
    #[schemars(length(min = 1))]
    pub(crate) launch: Option<Vec<Template<LaunchHole>>>,
    pub(crate) runtime: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Workspaces {
    pub(crate) packages: Option<Vec<String>>,
    pub(crate) skip: Option<Vec<String>>,
    pub(crate) members: Option<Vec<Members>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Language {
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    #[expect(dead_code, reason = "for who reads the file")]
    pub(crate) description: String,
    #[schemars(length(min = 1))]
    pub(crate) files: Vec<String>,
    #[schemars(length(min = 1))]
    pub(crate) comments: Option<Vec<String>>,
    pub(crate) grammar: Option<String>,
    pub(crate) parses: Option<Vec<String>>,
    pub(crate) example: Option<String>,
    pub(crate) ecosystem: Option<String>,
    pub(crate) types: Option<String>,
}
