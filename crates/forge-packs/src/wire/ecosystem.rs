//! `ecosystem.yaml` (spec 03 Formats).

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Deserialize;

use super::condition::{Condition, Place};
use super::{OneOrMany, True};

/// Ecosystems, facts, signals, dependency sources, locks, tool runs, workspaces, libraries, publishing evidence
/// and languages a pack declares.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct EcosystemFile {
    pub(crate) ecosystems: Option<IndexMap<String, Ecosystem>>,
    pub(crate) facts: Option<IndexMap<String, Fact>>,
    pub(crate) signals: Option<IndexMap<String, Vec<Signal>>>,
    pub(crate) dependencies: Option<Vec<DepSource>>,
    pub(crate) locks: Option<Vec<Lock>>,
    pub(crate) tool_runs: Option<Vec<ToolRun>>,
    pub(crate) workspaces: Option<Workspaces>,
    pub(crate) libraries: Option<Vec<Library>>,
    pub(crate) publish: Option<Vec<Publish>>,
    pub(crate) languages: Option<IndexMap<String, Language>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Ecosystem {
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) description: String,
    pub(crate) label: Option<String>,
    pub(crate) names: Option<String>,
    pub(crate) modules: Option<String>,
    pub(crate) import_names: Option<IndexMap<String, Vec<String>>>,
    pub(crate) manager: Option<String>,
    pub(crate) installed: Option<Installed>,
    pub(crate) environment: Option<Environment>,
    pub(crate) run_pinned: Option<Vec<String>>,
    pub(crate) install: Option<Vec<String>>,
    pub(crate) write_deps: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ManifestFormat {
    Toml,
    Json,
    Text,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Installed {
    pub(crate) manifest: String,
    pub(crate) format: ManifestFormat,
    pub(crate) name: String,
    pub(crate) version: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Environment {
    pub(crate) label: String,
    pub(crate) rank: u32,
    pub(crate) dir: String,
    pub(crate) bin: String,
    pub(crate) marker: Option<String>,
    pub(crate) variable: Option<String>,
    pub(crate) runtime: Option<Runtime>,
    pub(crate) base: Base,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Runtime {
    pub(crate) exe: String,
    pub(crate) version: String,
    pub(crate) packages: String,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum BaseAs {
    Link,
    Packages,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Base {
    #[serde(rename = "as")]
    pub(crate) as_: BaseAs,
    pub(crate) prepare: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fact {
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) description: String,
    pub(crate) otherwise: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Signal {
    pub(crate) rank: u32,
    pub(crate) value: Option<String>,
    pub(crate) pinned: Option<True>,
    #[serde(rename = "in")]
    pub(crate) places: Option<Vec<Place>>,
    pub(crate) when: Option<Condition>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct DepSource {
    pub(crate) rank: u32,
    pub(crate) name: Option<String>,
    pub(crate) ecosystem: String,
    pub(crate) files: OneOrMany<String>,
    pub(crate) format: ManifestFormat,
    pub(crate) strict: Option<bool>,
    pub(crate) replaces: Option<bool>,
    #[schemars(length(min = 1))]
    pub(crate) read: Vec<DepRead>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct DepRead {
    pub(crate) key: Option<String>,
    pub(crate) form: String,
    pub(crate) skip: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Lock {
    pub(crate) rank: u32,
    pub(crate) ecosystem: String,
    pub(crate) lock: String,
    pub(crate) reader: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ToolRun {
    pub(crate) rank: u32,
    pub(crate) ecosystem: String,
    pub(crate) lock: Option<Vec<String>>,
    pub(crate) manager: Option<String>,
    pub(crate) alone: Option<bool>,
    pub(crate) declared: Option<String>,
    pub(crate) run: Option<Vec<String>>,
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
pub(crate) struct Members {
    pub(crate) file: String,
    pub(crate) json: Option<String>,
    pub(crate) toml: Option<String>,
    pub(crate) yaml: Option<String>,
    pub(crate) exclude: Option<bool>,
    pub(crate) default: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Library {
    pub(crate) ecosystem: String,
    pub(crate) file: String,
    pub(crate) when: Condition,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Publish {
    pub(crate) ecosystem: String,
    pub(crate) ci: Vec<String>,
    pub(crate) matches: String,
    pub(crate) files: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Language {
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) description: String,
    #[schemars(length(min = 1))]
    pub(crate) files: Vec<String>,
    pub(crate) grammar: Option<String>,
    pub(crate) parses: Option<Vec<String>>,
    pub(crate) example: Option<String>,
    pub(crate) ecosystem: Option<String>,
    pub(crate) modules: Option<Modules>,
    pub(crate) types: Option<Types>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Modules {
    pub(crate) strip: String,
    pub(crate) index: Option<String>,
    pub(crate) roots: Option<Vec<String>>,
    pub(crate) separator: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Types {
    pub(crate) tool: String,
    pub(crate) edits: Vec<String>,
}
