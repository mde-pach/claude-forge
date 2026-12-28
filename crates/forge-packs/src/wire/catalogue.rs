//! `catalogues/<name>.yaml` (spec 05 Formats).

use schemars::JsonSchema;
use serde::Deserialize;

use super::rule::Reads;
use crate::model::ast::Search;
use crate::model::items::{CatalogueCase, Reach};

/// What the project holds of one kind, listed for the agent.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CatalogueFile {
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) description: String,
    /// The files read.
    #[schemars(extend("required" = ["language"]))]
    pub(crate) scope: Reads,
    /// What one is: an ast-grep rule whose `$NAME` is its name.
    pub(crate) entry: Search,
    pub(crate) reach: Reach,
    #[schemars(length(min = 1))]
    pub(crate) tests: Vec<CatalogueCase>,
    pub(crate) replaces: Option<Vec<String>>,
}
