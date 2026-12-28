//! A rule's `check` of settings as written (spec 04 Formats `check`).

use std::borrow::Cow;

use forge_core::glob::Glob;
use forge_core::keypath::{KeyPath, Segments};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::files::Entry;
use super::{OneOrMany, one_or_many};
use crate::fields::part;
use crate::model::file_test::KeyTest;
use crate::model::settings::{Cut, SettingValue};
use crate::model::values::{LiteralPath, Pattern, Place};

/// Values in configuration files.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub(crate) struct Settings {
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    #[schemars(with = "crate::fields::Flat<Entry>")]
    pub(crate) entry: Entry,
    /// Where the settings are, when it is not all of `files`.
    pub(crate) settings: Option<Places>,
    /// A file the change created or deleted is compared with an empty one; left out, it is not compared.
    pub(crate) missing_file: Option<MissingFile>,
    /// What a file the change created gets before it is checked.
    pub(crate) new_file: Option<NewFile>,
    /// What is asked of each setting.
    #[schemars(length(min = 1))]
    pub(crate) check: Vec<Check>,
}

/// What a file the change created gets.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "SettingsNewFile")]
pub(crate) struct NewFile {
    /// An action of a setup: `python/uv/setup#cooldown`.
    #[schemars(regex(pattern = r"^[a-z0-9/-]+#[a-z0-9-]+$"))]
    pub(crate) setup: String,
}

/// Where settings are.
#[derive(Debug, Clone, JsonSchema)]
#[schemars(untagged, rename = "SettingsPlaces")]
pub(crate) enum Places {
    /// A tool: with `never`, each of its configuration files that changed; with `must`, the one it reads for the unit.
    Tool(String),
    /// Tables of files.
    Files(#[schemars(length(min = 1))] Vec<File>),
    /// The first file there is.
    First(First),
}

/// The files, the first there is read.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "SettingsFirst")]
pub(crate) struct First {
    #[schemars(length(min = 2))]
    pub(crate) first: Vec<File>,
}

// a text is a tool, a list the files, a mapping the first of them, each read with its own error
impl<'de> Deserialize<'de> for Places {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Places, D::Error> {
        let read = match Value::deserialize(d)? {
            Value::String(tool) => Ok(Places::Tool(tool)),
            files @ Value::Array(_) => part(&files, "").map(Places::Files),
            first => part(&first, "").map(Places::First),
        };
        read.map_err(serde::de::Error::custom)
    }
}

/// A file, or the table of it that holds the settings.
#[derive(Debug, Clone, JsonSchema)]
#[schemars(untagged, rename = "SettingsFile")]
pub(crate) enum File {
    /// A path or glob relative to the unit.
    Whole(#[schemars(with = "String")] Glob),
    Table(Table),
}

/// A table of files.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "SettingsTable")]
pub(crate) struct Table {
    /// Paths or globs relative to the unit.
    #[schemars(with = "OneOrMany<String>")]
    pub(crate) files: OneOrMany<Glob>,
    /// The table that holds the settings, a key path (an INI file's section is its one name).
    #[schemars(with = "String")]
    pub(crate) key: Segments,
}

// a text is a whole file, a mapping a table of one, each read with its own error
impl<'de> Deserialize<'de> for File {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<File, D::Error> {
        let read = match Value::deserialize(d)? {
            path @ Value::String(_) => part(&path, "").map(File::Whole),
            table => part(&table, "").map(File::Table),
        };
        read.map_err(serde::de::Error::custom)
    }
}

/// How a file missing before or after the change is compared.
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(transform = crate::wire::words)]
pub(crate) enum MissingFile {
    /// As a file without settings.
    Empty,
}

/// One setting, and the change it may not have (`never`) or what it must be (`must`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "SettingsCheck")]
pub(crate) struct Check {
    /// Where the setting is; `a|b` is the first that is there, a list all of them.
    #[serde(deserialize_with = "one_or_many")]
    #[schemars(with = "OneOrMany<String>")]
    pub(crate) key: Vec<KeyPath>,
    /// Only where another setting is so.
    pub(crate) when: Option<KeyTest>,
    /// The change it may not have.
    pub(crate) never: Option<Never>,
    /// What it must be.
    pub(crate) must: Option<Must>,
    /// Beside `must`: what a setting that is not there is.
    pub(crate) missing: Option<Missing>,
    /// How its text is cut into entries, one cut after the other.
    #[serde(default, deserialize_with = "one_or_many")]
    #[schemars(with = "Option<OneOrMany<Cut>>")]
    pub(crate) entries: Vec<Cut>,
    /// Only these entries. `selected`, for a tool's codes: with `add`, one that the configuration selected before the
    /// change; with `remove`, one that it selects no longer. `re:…`: those that match, or match one of a list.
    pub(crate) only: Option<Only>,
    /// Where the value is when the setting is a map: `level` in `{level: error}`.
    pub(crate) value_at: Option<String>,
    /// Beside `lower`: the values from the lowest, equal ones in a list; `unset` is a setting that is not there, which
    /// without it is not compared.
    #[schemars(length(min = 2))]
    pub(crate) levels: Option<Vec<OneOrMany<String>>>,
    /// Beside a duration: what a number alone counts.
    pub(crate) numbers_are: Option<Unit>,
    /// Only the names that are listed there; `{listed_at}` is the key that lists one.
    pub(crate) listed_in: Option<ValueAt>,
    /// The message for this setting; left out, the entry's.
    #[schemars(length(min = 1))]
    pub(crate) says: Option<String>,
}

/// Which entries count.
#[derive(Debug, Clone)]
pub(crate) enum Only {
    /// Codes that the tool's configuration selected, or selects no longer.
    Selected,
    /// Those one of these matches.
    Matching(Vec<Pattern>),
}

impl JsonSchema for Only {
    fn schema_name() -> Cow<'static, str> {
        "OnlyEntries".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "`selected`, or the entries that `re:…` matches, or one of a list of them.",
            "anyOf": [
                {"type": "string", "pattern": "^(selected$|re:.)"},
                {"type": "array", "items": {"type": "string", "pattern": "^re:."}, "minItems": 1},
            ],
        })
    }
}

impl<'de> Deserialize<'de> for Only {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Only, D::Error> {
        let written = OneOrMany::<String>::deserialize(d)?;
        if matches!(&written, OneOrMany::One(word) if word == "selected") {
            return Ok(Only::Selected);
        }
        let read = |text: &String| match Pattern::after_re(text) {
            Some(pattern) => pattern.map_err(serde::de::Error::custom),
            None => Err(serde::de::Error::custom(format!("{text:?}: only takes `selected`, or a pattern `re:…`"))),
        };
        written.as_slice().iter().map(read).collect::<Result<_, _>>().map(Only::Matching)
    }
}

/// A change of a setting that is refused.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Never {
    /// An entry of a list, a key of a map, or the setting itself is added.
    Add,
    /// An entry of a list, a key of a map, or the setting itself is removed.
    Remove,
    /// The value differs, or is removed.
    Change,
    /// The value differs; removing it is fine.
    AddOrChange,
    /// The value goes to a lower one of `levels`.
    Lower,
    /// A number gets smaller, or is removed.
    LowerOrRemove,
    /// A limit gets bigger, or there is none anymore: it is removed, 0 or less.
    RaiseOrRemoveLimit,
    /// A value that was on (true, 1, yes, on) is anything else.
    TurnOffOrRemove,
    /// It gets this value, or one of these. A setting that is not there has none.
    Become(OneOrMany<SettingValue>),
}

/// What a setting must be.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Must {
    /// It is there.
    BeSet,
    /// A duration at least this long (`3d`), or a version requirement that allows nothing older than this
    /// version (`0.9.17`; `npm@11.10.0`: a value that names another program is passed over).
    AtLeast(String),
    /// It holds one of these entries.
    HaveOneOf(OneOrMany<String>),
    /// Its value matches this regular expression.
    Matches(Pattern),
    /// It is a version in the range that another file holds.
    BeInRangeOf(ValueAt),
    /// Its version requirement is on the same major version.
    SameMajorAs(SameMajor),
}

/// A value in another file.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ValueAt {
    /// The file.
    pub(crate) files: LiteralPath,
    /// Where the value is; of several, each is read.
    #[serde(deserialize_with = "one_or_many")]
    #[schemars(with = "OneOrMany<String>")]
    pub(crate) key: Vec<KeyPath>,
    /// Where the file is looked for; left out, in the unit and the directories above it, the nearest read.
    #[serde(rename = "in")]
    pub(crate) places: Option<OneOrMany<Place>>,
}

/// What a version requirement shares its major version with.
#[derive(Debug, Clone)]
pub(crate) enum SameMajor {
    /// The key's matches with each other.
    EachOther,
    /// The key with each of these.
    Keys(Vec<KeyPath>),
}

impl JsonSchema for SameMajor {
    fn schema_name() -> Cow<'static, str> {
        "SameMajor".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "`each_other`: the key's matches are compared; a list of key paths: the key is compared with each.",
            "anyOf": [{"const": "each_other"}, {"type": "array", "items": {"type": "string"}, "minItems": 1}],
        })
    }
}

impl<'de> Deserialize<'de> for SameMajor {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<SameMajor, D::Error> {
        let read = match Value::deserialize(d)? {
            Value::String(word) if word == "each_other" => Ok(SameMajor::EachOther),
            keys => part(&keys, "").map(SameMajor::Keys),
        };
        read.map_err(serde::de::Error::custom)
    }
}

/// Whether a setting that is not there is reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(transform = crate::wire::words)]
pub(crate) enum Missing {
    /// It is.
    Reported,
    /// It is fine.
    Allowed,
}

/// What a number alone counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(transform = crate::wire::words, rename = "DurationUnit")]
pub(crate) enum Unit {
    /// Days.
    Days,
    /// Minutes.
    Minutes,
    /// Seconds.
    Seconds,
}
