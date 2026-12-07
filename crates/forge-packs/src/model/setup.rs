//! The file edits of setup actions (spec 05 Formats, `actions`): the same types are the file's schema and the model.

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::model::values::Pattern;

/// `toml`: sets the keys a TOML table lacks, deeply (05.81).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TomlEdit {
    /// The file, relative to the unit.
    pub file: String,
    /// The table, as a dotted path.
    pub table: String,
    /// The keys and their values.
    pub keys: Map<String, Value>,
}

impl TomlEdit {
    /// The table's path, segment by segment.
    pub fn table_path(&self) -> Vec<&str> {
        self.table.split('.').collect()
    }
}

/// `json`: sets a value at a pointer when absent.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JsonEdit {
    /// The file, relative to the unit.
    pub file: String,
    /// The JSON pointer.
    pub pointer: String,
    /// The value.
    pub value: Value,
}

impl JsonEdit {
    /// The pointer as a dotted key (`/a/b` is `a.b`).
    pub fn key(&self) -> String {
        self.pointer.trim_start_matches('/').replace('/', ".")
    }
}

/// `yaml`: adds a key at the top level, or to each item of a top-level list (05.92).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct YamlEdit {
    /// The file, relative to the unit.
    pub file: String,
    /// The top-level list whose items get the key; absent: the top level.
    pub list: Option<String>,
    /// The key.
    pub key: String,
    /// The value.
    pub value: Value,
}

/// `ini`: adds the keys a section lacks.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IniEdit {
    /// The file, relative to the unit.
    pub file: String,
    /// The section (`""`: before the first header).
    pub section: String,
    /// The keys and their values.
    pub keys: IndexMap<String, String>,
}

/// `ignore`: adds patterns to the ignore file of each file of a role.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IgnoreEdit {
    /// One ignore file per file of this role.
    pub per: IgnorePer,
    /// The comment line written before the patterns.
    pub header: String,
    /// The patterns.
    #[schemars(length(min = 1))]
    pub patterns: Vec<String>,
    /// A file holding a line one of these matches already ignores what the patterns would.
    #[serde(default)]
    pub unless: Vec<Pattern>,
}

/// A role, with where the ignore file of each of its files goes.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IgnorePer {
    /// The role.
    pub role: String,
    /// Where the ignore file goes (`{path}`, `{dir}`): the first that exists, else the last.
    #[schemars(length(min = 1))]
    pub file: Vec<String>,
}
