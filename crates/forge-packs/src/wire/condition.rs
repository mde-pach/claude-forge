//! The `when:` Condition (spec 03, Formats "Condition"), one wire type for every site.

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::{OneOrMany, True};

/// A condition: a mapping of atoms and combinators, holding when each of its keys holds.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("minProperties" = 1))]
pub(crate) struct Condition {
    /// Holds when every condition holds.
    pub(crate) all: Option<Vec<Condition>>,
    /// Holds when one condition holds.
    pub(crate) any: Option<Vec<Condition>>,
    /// Holds when the condition does not.
    pub(crate) not: Option<Box<Condition>>,
    /// A file of the unit matches one glob; a glob ending in `/` matches a directory holding a file.
    pub(crate) files: Option<FilesAtom>,
    /// A file of the unit matches one glob and is in no role marked `non_source`.
    pub(crate) sources: Option<Vec<String>>,
    /// A line of a matching file matches the pattern.
    pub(crate) content: Option<ContentAtom>,
    /// A file parses and holds a key.
    pub(crate) key: Option<KeyAtom>,
    /// One of the names is a dependency of the unit, in the range.
    pub(crate) dep: Option<DepAtom>,
    /// The unit's manifests pin that package manager, in the range.
    pub(crate) pin: Option<PinAtom>,
    /// That dependency source declares a dependency in the unit.
    pub(crate) declares: Option<String>,
    /// The unit publishes a library to that ecosystem.
    pub(crate) library: Option<String>,
    /// The repository shows evidence of publishing to that ecosystem.
    pub(crate) published: Option<String>,
    /// Each fact has one of its values in the unit.
    pub(crate) facts: Option<IndexMap<String, OneOrMany<String>>>,
    /// One of the packs is active in the unit.
    pub(crate) packs: Option<Vec<String>>,
    /// One of the roles matches a file of the unit.
    pub(crate) roles: Option<Vec<String>>,
    /// One of the rules is active in the unit and decided `project` or undecided (setup sites only).
    pub(crate) rules: Option<Vec<String>>,
    /// The environment variable is set, not empty, and matches (run time).
    pub(crate) env: Option<EnvAtom>,
    /// The file exists on this machine and a line matches (run time).
    pub(crate) local_file: Option<LocalFileAtom>,
}

/// `unit` or `project` (the unit's project root).
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Place {
    Unit,
    Project,
}

/// Globs, or globs with the places they are matched in.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum FilesAtom {
    Globs(Vec<String>),
    In(FilesIn),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FilesIn {
    pub(crate) globs: Vec<String>,
    /// Where the globs are matched: the unit, the repository root (`project`), or both.
    #[serde(rename = "in")]
    pub(crate) places: OneOrMany<Place>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ContentAtom {
    pub(crate) files: Vec<String>,
    pub(crate) pattern: String,
    #[serde(rename = "in")]
    pub(crate) places: Option<Vec<Place>>,
}

/// The formats a `key` atom reads.
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum KeyFormat {
    Toml,
    Json,
    Jsonc,
    Yaml,
    Ini,
}

/// The kinds `is` tests.
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ValueKind {
    String,
    List,
    Table,
    Bool,
    Number,
    Null,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct KeyAtom {
    /// The file; only a library entry's `key` may leave it out (it reads the entry's `file`).
    pub(crate) file: Option<String>,
    /// The dotted key; `""`: the file parses.
    pub(crate) at: String,
    pub(crate) is: Option<ValueKind>,
    pub(crate) equals: Option<Value>,
    pub(crate) nonempty: Option<True>,
    pub(crate) matches: Option<String>,
    pub(crate) format: Option<KeyFormat>,
    #[serde(rename = "in")]
    pub(crate) places: Option<Vec<Place>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct DepAtom {
    pub(crate) ecosystem: String,
    pub(crate) name: OneOrMany<String>,
    pub(crate) version: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PinAtom {
    pub(crate) manager: String,
    pub(crate) version: Option<String>,
    #[serde(rename = "in")]
    pub(crate) places: Option<Vec<Place>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct EnvAtom {
    pub(crate) var: String,
    pub(crate) matches: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct LocalFileAtom {
    pub(crate) file: String,
    pub(crate) pattern: Option<String>,
    #[serde(rename = "in")]
    pub(crate) places: Option<Vec<Place>>,
}
