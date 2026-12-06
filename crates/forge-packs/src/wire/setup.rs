//! `setups/<name>/setup.yaml` (spec 05 Formats).

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value};

use super::OneOrMany;
use super::condition::Condition;

/// A change Forge proposes to the project's own files: actions run in order, under one question.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetupFile {
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) title: String,
    pub(crate) order: Option<i64>,
    pub(crate) when: Option<Condition>,
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) why: Option<String>,
    #[schemars(length(min = 1))]
    pub(crate) actions: Vec<Action>,
    pub(crate) replaces: Option<Vec<String>>,
}

/// One step: common fields and exactly one action key.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("oneOf" = [
    {"required": ["toml"]}, {"required": ["json"]}, {"required": ["yaml"]}, {"required": ["ini"]},
    {"required": ["ignore"]}, {"required": ["tool-config"]}, {"required": ["add"]}, {"required": ["template"]},
    {"required": ["operation"]}, {"required": ["delete"]}, {"required": ["extension"]}
]))]
pub(crate) struct Action {
    #[schemars(regex(pattern = r"^[a-z][a-z0-9-]*$"))]
    pub(crate) id: Option<String>,
    pub(crate) when: Option<Condition>,
    pub(crate) after: Option<Vec<String>>,
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) what: String,
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) why: Option<String>,
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) failed: Option<String>,
    pub(crate) toml: Option<TomlEdit>,
    pub(crate) json: Option<JsonEdit>,
    pub(crate) yaml: Option<YamlEdit>,
    pub(crate) ini: Option<IniEdit>,
    pub(crate) ignore: Option<IgnoreEdit>,
    #[serde(rename = "tool-config")]
    pub(crate) tool_config: Option<ToolConfigEdit>,
    pub(crate) add: Option<Add>,
    pub(crate) template: Option<TemplateFile>,
    pub(crate) operation: Option<Operation>,
    pub(crate) delete: Option<String>,
    pub(crate) extension: Option<Extension>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TomlEdit {
    pub(crate) file: String,
    pub(crate) table: String,
    pub(crate) keys: Map<String, Value>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct JsonEdit {
    pub(crate) file: String,
    pub(crate) pointer: String,
    pub(crate) value: Value,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct YamlEdit {
    pub(crate) file: String,
    pub(crate) list: Option<String>,
    pub(crate) key: String,
    pub(crate) value: Value,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct IniEdit {
    pub(crate) file: String,
    pub(crate) section: String,
    pub(crate) keys: IndexMap<String, String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct IgnoreEdit {
    pub(crate) file: Option<String>,
    /// One ignore file per file of this role (`@role`).
    pub(crate) per: Option<IgnorePer>,
    pub(crate) header: String,
    #[schemars(length(min = 1))]
    pub(crate) patterns: Vec<String>,
    /// Regexes: a file holding a line matching one already ignores what the patterns would.
    pub(crate) unless: Option<Vec<String>>,
}

/// A role (one ignore file per file of it), or a role with where its ignore file goes (resolution 71).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum IgnorePer {
    Role(String),
    Placed(IgnorePlaced),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct IgnorePlaced {
    pub(crate) role: String,
    /// Where the ignore file goes, first existing wins.
    pub(crate) file: OneOrMany<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ToolConfigEdit {
    pub(crate) tool: String,
    pub(crate) settings: Map<String, Value>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum Add {
    Packages(AddPackages),
    Tool(AddTool),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AddPackages {
    #[schemars(length(min = 1))]
    pub(crate) packages: Vec<Package>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Package {
    pub(crate) name: String,
    pub(crate) version: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AddTool {
    pub(crate) tool: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TemplateFile {
    pub(crate) file: String,
    pub(crate) template: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Operation {
    pub(crate) tool: String,
    pub(crate) op: String,
    pub(crate) creates: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Extension {
    pub(crate) name: String,
    pub(crate) value: Value,
}
