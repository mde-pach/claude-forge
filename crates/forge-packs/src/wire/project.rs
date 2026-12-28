//! `forge.yaml` and `.forge/personal/forge.yaml` (spec 07 Formats).

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::fields::OneOrMany;

/// The project's configuration: pack selection, decisions, accepted findings, role changes, pack settings.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProjectFile {
    pub(crate) packs: Option<Packs>,
    /// Who each item binds, by pack or item id.
    pub(crate) decisions: Option<IndexMap<String, crate::model::project::Decision>>,
    pub(crate) accept: Option<Vec<Accept>>,
    pub(crate) roles: Option<IndexMap<String, RoleChange>>,
    /// Pack settings, keyed by pack id, each in its pack's declared shape.
    pub(crate) settings: Option<IndexMap<String, Value>>,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Packs {
    pub(crate) add: Option<Vec<String>>,
    pub(crate) remove: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// `files`, `text` or both: the loader says so when neither is given (07.29).
pub(crate) struct Accept {
    pub(crate) rule: String,
    pub(crate) files: Option<OneOrMany<String>>,
    pub(crate) text: Option<String>,
    #[schemars(length(min = 1))]
    pub(crate) reason: String,
}

/// `{add: [glob]}` or `{set: [glob]}`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("oneOf" = [{"required": ["add"]}, {"required": ["set"]}]))]
pub(crate) struct RoleChange {
    #[schemars(length(min = 1))]
    pub(crate) add: Option<Vec<String>>,
    #[schemars(length(min = 1))]
    pub(crate) set: Option<Vec<String>>,
}

/// One person's own decisions: what they take, and what they leave out of a pack they take.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PersonalFile {
    pub(crate) decisions: Option<IndexMap<String, crate::model::project::PersonalDecision>>,
}
