//! `roles/<name>.yaml` (spec 03 Formats).

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Deserialize;

use super::condition::{Place, ValueKind};
use super::{OneOrMany, True};

/// A named set of repository files.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RoleFile {
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) description: String,
    /// Default patterns (`!glob` excludes).
    pub(crate) files: Option<Vec<String>>,
    /// What its globs are relative to: the unit (default) or the repository root.
    #[serde(rename = "in")]
    pub(crate) in_: Option<Place>,
    /// Patterns read from a tool's configuration.
    pub(crate) config: Option<Vec<Part>>,
    /// Umbrella roles whose patterns include this role's.
    pub(crate) part_of: Option<Vec<String>>,
    pub(crate) vendored: Option<True>,
    pub(crate) non_source: Option<True>,
    pub(crate) excluded: Option<True>,
    pub(crate) tests: Option<True>,
    pub(crate) prose: Option<True>,
    pub(crate) tool_cache: Option<True>,
    pub(crate) type_environment: Option<True>,
    pub(crate) packaging: Option<True>,
    pub(crate) formatter_config: Option<True>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Part {
    pub(crate) from: Option<Vec<Source>>,
    pub(crate) values: Option<IndexMap<String, Value>>,
    pub(crate) patterns: Option<Vec<String>>,
    pub(crate) needs: Option<Vec<String>>,
    pub(crate) unless: Option<Vec<String>>,
    pub(crate) otherwise: Option<Vec<String>>,
    pub(crate) each: Option<Each>,
    pub(crate) nearest: Option<Nearest>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Each {
    pub(crate) files: Vec<String>,
    pub(crate) matches: Option<String>,
    pub(crate) values: IndexMap<String, Value>,
    pub(crate) needs: Option<Vec<String>>,
    pub(crate) patterns: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Nearest {
    pub(crate) file: String,
    pub(crate) skip: Option<Vec<String>>,
    pub(crate) json: String,
    pub(crate) equals: String,
}

/// Where a part reads: `{file, ini, even_empty?}`, `{file, toml|json|yaml, is?}`, `{file, text: true}`,
/// `{file, regex}`, `{exists}`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Source {
    pub(crate) file: Option<String>,
    pub(crate) exists: Option<String>,
    pub(crate) ini: Option<String>,
    pub(crate) toml: Option<OneOrMany<String>>,
    pub(crate) json: Option<OneOrMany<String>>,
    pub(crate) yaml: Option<OneOrMany<String>>,
    pub(crate) text: Option<True>,
    pub(crate) regex: Option<String>,
    pub(crate) even_empty: Option<True>,
    pub(crate) is: Option<ValueKind>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum PathBase {
    Repo,
    File,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Invalid {
    Drop,
    Fail,
}

/// A value read from the source, transformed in the field order of the spec.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Value {
    pub(crate) key: Option<String>,
    pub(crate) from: Option<Source>,
    pub(crate) regex: Option<OneOrMany<String>>,
    pub(crate) list: Option<True>,
    pub(crate) split: Option<Split>,
    pub(crate) skip_empty: Option<True>,
    pub(crate) extract: Option<String>,
    pub(crate) matches: Option<String>,
    pub(crate) strip_prefix: Option<String>,
    pub(crate) module_path: Option<True>,
    pub(crate) here: Option<String>,
    pub(crate) path: Option<PathBase>,
    pub(crate) dirname_if: Option<String>,
    pub(crate) nonempty: Option<True>,
    pub(crate) default: Option<OneOrMany<String>>,
    pub(crate) invalid: Option<Invalid>,
    pub(crate) note: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Split {
    pub(crate) sep: Option<String>,
    pub(crate) by: Option<String>,
    pub(crate) map: Option<IndexMap<String, String>>,
    pub(crate) other: Option<String>,
    pub(crate) default: Option<String>,
    #[serde(rename = "in")]
    pub(crate) in_: Option<Vec<String>>,
}
