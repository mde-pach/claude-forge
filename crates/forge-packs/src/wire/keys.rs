//! A rule's `keys` enforcement as written (spec 04 Formats `keys`).

use forge_core::glob::Glob;
use forge_core::keypath::{KeyPath, Segments};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::{OneOrMany, True};
use crate::model::keys::{Absent, DurationUnit, KeyIf, Pick, Presence, Stricter};
use crate::model::values::{DataFormat, LiteralPath, Pattern};

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Keys {
    pub(crate) files: Option<Vec<KeysFile>>,
    pub(crate) config: Option<String>,
    pub(crate) pick: Option<Pick>,
    pub(crate) absent: Option<Absent>,
    pub(crate) setup: Option<KeysSetup>,
    #[schemars(length(min = 1))]
    pub(crate) assert: Vec<Assert>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct KeysSetup {
    pub(crate) setup: String,
    pub(crate) action: String,
}

/// A file a `keys` enforcement reads: a glob or path relative to the unit, its format, the table holding the
/// settings, and whether it holds for `pick: first` without its table.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct KeysFile {
    /// The glob or path.
    #[schemars(with = "String")]
    pub(crate) file: Glob,
    /// Its format; absent: the `config-formats` data's.
    pub(crate) format: Option<DataFormat>,
    /// The table holding the settings, a key path (an INI file's section is its one name).
    #[schemars(with = "Option<String>")]
    pub(crate) table: Option<Segments>,
    /// It holds for `pick: first` without its table.
    pub(crate) always: Option<True>,
}

/// The `keys` operations (spec 04 Formats), as written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(transform = crate::wire::words)]
pub(crate) enum KeyOp {
    /// `no-new-entries`.
    NoNewEntries,
    /// `no-removed-entries`.
    NoRemovedEntries,
    /// `coverage-by-prefix`.
    CoverageByPrefix,
    /// `stays-on`.
    StaysOn,
    /// `stays-off`.
    StaysOff,
    /// `unchanged`.
    Unchanged,
    /// `no-loosen`.
    NoLoosen,
    /// `at-least`.
    AtLeast,
    /// `version-at-least`.
    VersionAtLeast,
    /// `contains-any`.
    ContainsAny,
    /// `satisfies`.
    Satisfies,
    /// `same-major`.
    SameMajor,
    /// `in-set`.
    InSet,
}

/// One assertion: a key path, an operation, its parameters and the entry parameters.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Assert {
    #[schemars(with = "OneOrMany<String>")]
    pub(crate) key: OneOrMany<KeyPath>,
    pub(crate) op: Option<KeyOp>,
    pub(crate) present: Option<Presence>,
    #[schemars(length(min = 1))]
    pub(crate) says: String,
    pub(crate) file: Option<LiteralPath>,
    // entry parameters
    pub(crate) split: Option<String>,
    pub(crate) value_flags: Option<Vec<String>>,
    pub(crate) each: Option<String>,
    pub(crate) allowed: Option<Pattern>,
    pub(crate) patterns: Option<Vec<Pattern>>,
    pub(crate) matching: Option<Pattern>,
    pub(crate) ignore_space: Option<True>,
    pub(crate) values_matching: Option<Pattern>,
    pub(crate) object_key: Option<String>,
    pub(crate) inherit: Option<True>,
    #[serde(rename = "if")]
    pub(crate) if_: Option<KeyIf>,
    // operation parameters
    #[schemars(with = "Option<OneOrMany<String>>")]
    pub(crate) by: Option<OneOrMany<KeyPath>>,
    pub(crate) all: Option<String>,
    pub(crate) by_default: Option<Vec<String>>,
    pub(crate) value: Option<Value>,
    pub(crate) unless: Option<Value>,
    pub(crate) levels: Option<Vec<OneOrMany<String>>>,
    pub(crate) stricter: Option<Stricter>,
    pub(crate) unset: Option<String>,
    pub(crate) at_least: Option<String>,
    pub(crate) unit: Option<DurationUnit>,
    pub(crate) durations: Option<True>,
    pub(crate) version: Option<String>,
    pub(crate) pattern: Option<Pattern>,
    pub(crate) required: Option<True>,
    pub(crate) of: Option<KeyRef>,
    #[schemars(with = "Option<OneOrMany<String>>")]
    pub(crate) with: Option<OneOrMany<KeyPath>>,
    pub(crate) set: Option<KeySet>,
    pub(crate) values: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct KeyRef {
    pub(crate) file: LiteralPath,
    #[schemars(with = "OneOrMany<String>")]
    pub(crate) key: OneOrMany<KeyPath>,
}

/// The names an `in-set` holds entries to.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct KeySet {
    /// The file the names are read from.
    pub file: LiteralPath,
    /// Read in each package of the unit's workspace.
    pub(crate) workspaces: Option<True>,
    /// A document where this holds gives no names.
    pub(crate) unless: Option<KeyIf>,
    /// Where the names are, and what `{set}` says for them.
    #[schemars(length(min = 1))]
    pub(crate) keys: Vec<KeySetKey>,
}

/// Names of a set and what `{set}` says for them.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct KeySetKey {
    /// The key path.
    #[schemars(with = "String")]
    pub(crate) key: KeyPath,
    /// What `{set}` says.
    #[serde(rename = "as")]
    pub(crate) as_: String,
}
