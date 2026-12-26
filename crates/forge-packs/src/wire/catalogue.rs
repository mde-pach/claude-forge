//! `catalogues/<name>.yaml` (spec 05 Formats).

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value};

use super::condition::Condition;
use crate::model::items::{CatalogueCase, Reach};

/// What the project holds of one kind, listed for the agent.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CatalogueFile {
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) description: String,
    pub(crate) scope: Scope,
    pub(crate) entry: Entry,
    pub(crate) reach: Reach,
    pub(crate) when: Option<Condition>,
    #[schemars(length(min = 1))]
    pub(crate) tests: Vec<CatalogueCase>,
    pub(crate) replaces: Option<Vec<String>>,
}

/// The files a catalogue reads: one language, and optionally globs and `@role`s as a rule's scope (04.5–04.8).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Scope {
    pub(crate) language: String,
    pub(crate) files: Option<Vec<String>>,
}

/// What one entry is: an ast-grep rule object and the metavariable that names it.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Entry {
    pub(crate) rule: Map<String, Value>,
    pub(crate) constraints: Option<Map<String, Value>>,
    /// The metavariable, without `$`.
    #[schemars(regex(pattern = r"^[A-Z_][A-Z0-9_]*$"))]
    pub(crate) name: String,
}
