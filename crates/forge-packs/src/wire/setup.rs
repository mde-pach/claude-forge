//! `setups/<name>/setup.yaml` (spec 05 Formats).

use forge_core::template::Template;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::condition::Condition;
use crate::model::setup::{ActionHole, IgnoreEdit, IniEdit, JsonEdit, TomlEdit, WhyHole, YamlEdit};

/// A change Forge proposes to the project's own files: actions run in order, under one question.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetupFile {
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) title: String,
    pub(crate) order: Option<i64>,
    pub(crate) when: Option<Condition>,
    #[schemars(with = "Option<String>", regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) why: Option<Template<WhyHole>>,
    #[schemars(length(min = 1))]
    pub(crate) actions: Vec<Action>,
    pub(crate) replaces: Option<Vec<String>>,
    /// The kind of dependencies its packages are (05.82): the project adds and installs them.
    pub(crate) needs: Option<Needs>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Needs {
    pub(crate) ecosystem: String,
    pub(crate) role: crate::model::items::NeedRole,
}

/// One step: common fields and exactly one action key.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("oneOf" = [
    {"required": ["toml"]}, {"required": ["json"]}, {"required": ["yaml"]}, {"required": ["ini"]},
    {"required": ["ignore"]}, {"required": ["add"]}, {"required": ["template"]},
    {"required": ["operation"]}, {"required": ["delete"]}, {"required": ["extension"]}
]))]
pub(crate) struct Action {
    #[schemars(regex(pattern = r"^[a-z][a-z0-9-]*$"))]
    pub(crate) id: Option<String>,
    pub(crate) when: Option<Condition>,
    pub(crate) after: Option<Vec<String>>,
    #[schemars(with = "String", regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) what: Template<ActionHole>,
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) why: Option<String>,
    #[schemars(with = "Option<String>", regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) failed: Option<Template<ActionHole>>,
    pub(crate) toml: Option<TomlEdit>,
    pub(crate) json: Option<JsonEdit>,
    pub(crate) yaml: Option<YamlEdit>,
    pub(crate) ini: Option<IniEdit>,
    pub(crate) ignore: Option<IgnoreEdit>,
    pub(crate) add: Option<Add>,
    pub(crate) template: Option<TemplateFile>,
    pub(crate) operation: Option<Operation>,
    pub(crate) delete: Option<String>,
    pub(crate) extension: Option<Extension>,
}

/// A tool's package, or a package, to add as a dependency (exactly one of `tool` and `package`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Add {
    pub(crate) tool: Option<String>,
    pub(crate) package: Option<String>,
    /// The package's version requirement, in its ecosystem's syntax (with `package`).
    pub(crate) version: Option<String>,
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
