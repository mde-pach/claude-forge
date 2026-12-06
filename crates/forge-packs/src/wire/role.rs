//! `roles/<name>.yaml` (spec 03 Formats).

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::Deserialize;

use crate::model::role_config::Part;
use crate::model::support::RoleMarker;

/// A named set of repository files.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RoleFile {
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) description: String,
    /// Default patterns (`!glob` excludes).
    pub(crate) files: Option<Vec<String>>,
    /// Patterns read from a tool's configuration.
    pub(crate) config: Option<Vec<Part>>,
    /// Umbrella roles whose patterns include this role's.
    pub(crate) part_of: Option<Vec<String>>,
    /// What the role's files are, for the engine (03.51).
    #[serde(default)]
    pub(crate) marks: BTreeSet<RoleMarker>,
}
