//! The file edits of setup actions (spec 05 Formats, `actions`): the same types are the file's schema and the model.

use forge_core::keypath::Segments;
use forge_core::template::{Hole, Template, one_of};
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
    pub(crate) file: String,
    /// The table, as a key path.
    #[schemars(with = "String")]
    pub table: Segments,
    /// The keys and their values.
    pub keys: Map<String, Value>,
}

/// `json`: sets a value at a pointer when absent.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JsonEdit {
    /// The file, relative to the unit.
    pub(crate) file: String,
    /// The key path, written as a JSON pointer.
    #[serde(deserialize_with = "crate::model::values::pointer")]
    #[schemars(with = "String")]
    pub pointer: Segments,
    /// The value.
    pub value: Value,
}

/// `yaml`: adds a key at the top level, or to each item of a top-level list (05.92).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct YamlEdit {
    /// The file, relative to the unit.
    pub(crate) file: String,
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
    pub(crate) file: String,
    /// The section (`""`: before the first header).
    pub section: String,
    /// The keys and their values.
    pub keys: IndexMap<String, String>,
}

/// `ignore`: adds patterns to the ignore file of each file of a role, else to one file of the unit (05.93).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IgnoreEdit {
    /// Where the ignore file goes (`{path}`, `{dir}` with `per`): the first that exists, else the last.
    #[schemars(length(min = 1))]
    pub file: Vec<Template<IgnoreHole>>,
    /// One ignore file per file of this role; absent: one file of the unit.
    #[schemars(with = "Option<String>")]
    pub per: Option<crate::ids::RoleName>,
    /// The comment line written before the patterns.
    pub header: String,
    /// The patterns.
    #[schemars(length(min = 1))]
    pub patterns: Vec<String>,
    /// A file holding a line one of these matches already ignores what the patterns would.
    #[serde(default)]
    pub unless: Vec<Pattern>,
}

/// What an ignore file's place holds, with `per` (05.93).
#[derive(Debug, Clone, Copy, strum::EnumString, strum::VariantNames)]
#[strum(serialize_all = "snake_case")]
pub enum IgnoreHole {
    /// `{path}`: the role file's path.
    Path,
    /// `{dir}`: its directory, a `/` after it.
    Dir,
}

/// What an action's `what` and `failed` hold.
#[derive(Debug, Clone, Copy, strum::EnumString, strum::VariantNames)]
#[strum(serialize_all = "snake_case")]
pub enum ActionHole {
    /// `{files}`: the files it changes.
    Files,
}

/// What a setup's `why` holds.
#[derive(Debug, Clone, Copy, strum::EnumString, strum::VariantNames)]
#[strum(serialize_all = "snake_case")]
pub enum WhyHole {
    /// `{why}`: its actions' `why`, joined.
    Why,
}

impl Hole for IgnoreHole {
    fn parse(name: &str) -> Result<IgnoreHole, String> {
        one_of(name)
    }
}

impl Hole for ActionHole {
    fn parse(name: &str) -> Result<ActionHole, String> {
        one_of(name)
    }
}

impl Hole for WhyHole {
    fn parse(name: &str) -> Result<WhyHole, String> {
        one_of(name)
    }
}
