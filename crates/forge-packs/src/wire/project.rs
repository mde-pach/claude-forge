//! `forge.yaml` and `.forge/personal/forge.yaml` (spec 07 Formats).

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

/// The project's configuration: pack selection, decisions, accepted findings, role changes, pack settings.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProjectFile {
    pub(crate) packs: Option<Packs>,
    /// Who each item binds, by pack or item id.
    pub(crate) decisions: Option<IndexMap<String, Decision>>,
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

/// `project`, `personal`, or `{off: <reason>}`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum Decision {
    Word(DecisionWord),
    Off(Off),
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum DecisionWord {
    Project,
    Personal,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Off {
    #[schemars(length(min = 1))]
    pub(crate) off: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("anyOf" = [{"required": ["file"]}, {"required": ["text"]}]))]
pub(crate) struct Accept {
    pub(crate) rule: String,
    pub(crate) file: Option<String>,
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

/// One person's own decisions: only `personal`.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PersonalFile {
    pub(crate) decisions: Option<IndexMap<String, PersonalWord>>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum PersonalWord {
    Personal,
}
