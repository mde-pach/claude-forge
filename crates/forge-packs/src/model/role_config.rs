//! A role's patterns read from tools' configuration (spec 03 Formats, `roles/<name>.yaml` `config`: Part, Source,
//! Value): the file format and the model are one type, its expressions compiled as they are read. forge-model's
//! roles read them.

use std::collections::BTreeMap;

use schemars::{JsonSchema, Schema};
use serde::{Deserialize, Deserializer};

use crate::model::condition::ValueKind;
use crate::model::values::{DataFormat, Pattern};
use crate::wire::{OneOrMany, True};

/// One part of a role's `config`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Part {
    /// The sources, the first found read; empty (with no `nearest`): the part always applies.
    #[serde(default)]
    pub from: Vec<Source>,
    /// The values read, by name (`{name}` in `patterns`).
    #[serde(default)]
    pub values: BTreeMap<String, RoleValue>,
    /// The pattern templates.
    #[serde(default)]
    pub patterns: Vec<String>,
    /// It applies only when one of these values was read non-empty.
    #[serde(default)]
    pub needs: Vec<String>,
    /// It does not apply when one of these values' keys is in the source.
    #[serde(default)]
    pub unless: Vec<String>,
    /// The patterns when it does not apply.
    #[serde(default)]
    pub otherwise: Vec<String>,
    /// Each matching file read in turn as the source.
    pub each: Option<Each>,
    /// The manifests whose key selects their directory.
    pub nearest: Option<Nearest>,
}

/// A part's `each`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Each {
    /// The file templates.
    pub files: Vec<String>,
    /// The expression a file's path matches.
    pub matches: Option<Pattern>,
    /// The values read from each file.
    pub values: BTreeMap<String, RoleValue>,
    /// It gives patterns only when one of these values was read non-empty.
    #[serde(default)]
    pub needs: Vec<String>,
    /// The pattern templates.
    pub patterns: Vec<String>,
}

/// A part's `nearest`: each `file` manifest whose `key` equals `equals` gives `{dir}`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Nearest {
    /// The manifest's file name.
    pub file: String,
    /// Directory names whose manifests are not read.
    #[serde(default)]
    pub skip: Vec<String>,
    /// How it parses.
    pub format: DataFormat,
    /// The dotted key.
    pub key: String,
    /// The value that selects.
    pub equals: String,
}

/// Where a part or a value reads: `{exists: path}`, or `{file}` read as its `format` (absent: text) at its `key`,
/// or the first capture of `regex` in its text.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// The file.
    pub file: Option<String>,
    /// A path whose presence (a file, or a directory holding one) is the source.
    pub exists: Option<String>,
    /// How the file parses; absent: its text.
    pub format: Option<DataFormat>,
    /// The dotted key; several: the tables found, merged in order; absent: the whole document.
    #[serde(default, deserialize_with = "one_or_many")]
    #[schemars(with = "OneOrMany<String>")]
    pub key: Vec<String>,
    /// The expression whose first capture is the value.
    pub regex: Option<Pattern>,
    /// A missing key reads as an empty table.
    #[serde(default)]
    #[schemars(with = "Option<True>", transform = no_default)]
    pub even_empty: bool,
    /// The kind the value must be.
    pub is: Option<ValueKind>,
}

/// How a value is read and changed, in the field order of the spec.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[expect(clippy::struct_excessive_bools, reason = "each is a marker of the file format (`list: true`)")]
pub struct RoleValue {
    /// The dotted key (`*` every entry, `a|b` the first present); absent: the source's value.
    pub key: Option<String>,
    /// Its own source.
    pub from: Option<Source>,
    /// Expressions: every match's capture of the first, then within each the first match's capture of each next.
    #[serde(default, deserialize_with = "patterns")]
    #[schemars(with = "OneOrMany<String>")]
    pub regex: Vec<Pattern>,
    /// The value is a list.
    #[serde(default)]
    #[schemars(with = "Option<True>", transform = no_default)]
    pub list: bool,
    /// How a list written as a string splits.
    pub split: Option<Split>,
    /// Blank items are dropped and the others trimmed.
    #[serde(default)]
    #[schemars(with = "Option<True>", transform = no_default)]
    pub skip_empty: bool,
    /// The expression whose captures are the items.
    pub extract: Option<Pattern>,
    /// The expression an item must match.
    pub matches: Option<Pattern>,
    /// The prefix an item must have, removed.
    pub strip_prefix: Option<String>,
    /// A dotted module path becomes a path.
    #[serde(default)]
    #[schemars(with = "Option<True>", transform = no_default)]
    pub module_path: bool,
    /// A prefix removed from an item.
    pub here: Option<String>,
    /// What an item's path is relative to.
    pub path: Option<PathBase>,
    /// The expression whose match makes an item its directory.
    pub dirname_if: Option<Pattern>,
    /// Empty items are dropped.
    #[serde(default)]
    #[schemars(with = "Option<True>", transform = no_default)]
    pub nonempty: bool,
    /// The items when none is read.
    #[serde(default, deserialize_with = "some_one_or_many")]
    #[schemars(with = "OneOrMany<String>", transform = no_default)]
    pub default: Option<Vec<String>>,
    /// What an invalid item does.
    #[serde(default)]
    pub invalid: Invalid,
    /// The note an invalid item gives (`{source}`, `{value}`, `{raw}`).
    pub note: Option<String>,
}

/// How a list written as a string splits (`split`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Split {
    /// The separator (`whitespace`: any run of blanks).
    pub sep: Option<String>,
    /// The key whose value chooses the separator in `map`.
    pub by: Option<String>,
    /// Separators by that value.
    #[serde(default)]
    pub map: BTreeMap<String, String>,
    /// The separator for a value `map` lacks.
    pub other: Option<String>,
    /// The value when the key is absent.
    pub default: Option<String>,
    /// The files it applies to; empty: every file.
    #[serde(rename = "in", default)]
    pub in_: Vec<String>,
}

/// What a path read is relative to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum PathBase {
    /// The repository root.
    Repo,
    /// The directory of the file it was read from.
    File,
}

/// What an invalid item does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Invalid {
    /// It is dropped.
    #[default]
    Drop,
    /// The part does not apply.
    Fail,
}

fn one_or_many<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    OneOrMany::deserialize(d).map(OneOrMany::into_vec)
}

fn patterns<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Pattern>, D::Error> {
    OneOrMany::deserialize(d).map(OneOrMany::into_vec)
}

fn some_one_or_many<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<String>>, D::Error> {
    one_or_many(d).map(Some)
}

/// A marker's schema (`true` or absent, R78) and an optional list's: no `default` beside it.
fn no_default(schema: &mut Schema) {
    schema.remove("default");
}
