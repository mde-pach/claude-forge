//! Where a project root's declaration lists its packages (spec 03 Formats, `workspaces.members`): the file format
//! and the model are one type.

use schemars::JsonSchema;
use serde::Deserialize;

use crate::model::values::DataFormat;

/// One workspace declaration: a file of a project root, the key listing its packages (globs).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Members {
    /// The file, relative to the project root.
    pub file: String,
    /// How it parses.
    pub format: DataFormat,
    /// The key path of the list.
    #[schemars(with = "String")]
    pub key: forge_core::keypath::KeyPath,
    /// Whether its globs remove packages instead of adding them.
    #[serde(default)]
    pub exclude: bool,
    /// The globs when the file is there and the key is not.
    pub default: Option<Vec<String>>,
}
