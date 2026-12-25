//! A rule's `settings` enforcement as written (spec 04 Formats `settings`).

use std::borrow::Cow;

use forge_core::glob::Glob;
use forge_core::keypath::{KeyPath, Segments};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::{OneOrMany, True, marker, one_or_many};
use crate::fields::part;
use crate::model::settings::{Cut, SettingValue, When};
use crate::model::values::{LiteralPath, Pattern};

/// Checks of the values in the project's configuration files.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Settings {
    /// The files whose settings are checked.
    pub(crate) settings: Places,
    /// How a file that the change created or deleted is compared: with an empty one. Left out: it is not.
    pub(crate) missing_file: Option<MissingFile>,
    /// The setup action (`<setup id>#<action id>`) that a file created during a turn gets first.
    pub(crate) new_file_gets: Option<String>,
    /// The entries a tool has selected, for the checks with `only_if`.
    pub(crate) selection: Option<Selection>,
    #[schemars(length(min = 1))]
    pub(crate) check: Vec<Check>,
}

/// The files a `settings` enforcement checks.
#[derive(Debug, Clone, JsonSchema)]
#[schemars(with = "PlacesFile", rename = "SettingsFiles")]
pub(crate) enum Places {
    /// The configuration files of this tool.
    Tool(String),
    /// Each of these files.
    Files(Vec<File>),
    /// The first of these files that exists.
    FirstExisting(Vec<File>),
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct FirstExisting {
    /// The files, the first that exists read.
    first_existing: Vec<File>,
}

#[derive(JsonSchema)]
#[schemars(untagged)]
#[expect(dead_code, reason = "the schema of `settings`")]
enum PlacesFile {
    /// A tool's id: with `never`, each of its configuration files that changed; with `must`, the one it reads for the
    /// unit.
    Tool(String),
    /// Each of these files.
    Files(Vec<File>),
    /// The first of these files that exists.
    First(FirstExisting),
}

// a text is a tool, a list the files, a mapping the first of them, each read with its own error
impl<'de> Deserialize<'de> for Places {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Places, D::Error> {
        let read = match Value::deserialize(d)? {
            Value::String(tool) => Ok(Places::Tool(tool)),
            files @ Value::Array(_) => part(&files, "").map(Places::Files),
            first => part(&first, "").map(|FirstExisting { first_existing }| Places::FirstExisting(first_existing)),
        };
        read.map_err(serde::de::Error::custom)
    }
}

/// A file whose settings are checked: a path or glob relative to the unit, and the table of it that holds them.
#[derive(Debug, Clone, JsonSchema)]
#[schemars(with = "FileFile", rename = "SettingsFile")]
pub(crate) struct File {
    pub(crate) file: Glob,
    pub(crate) key: Option<Segments>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "SettingsPart")]
struct FilePart {
    /// The path or glob.
    #[schemars(with = "String")]
    file: Glob,
    /// The table that holds the settings, a key path (an INI file's section is its one name).
    #[schemars(with = "String")]
    key: Segments,
}

#[derive(JsonSchema)]
#[schemars(untagged)]
#[expect(dead_code, reason = "the schema of a file")]
enum FileFile {
    /// A path or glob relative to the unit.
    Whole(String),
    /// A part of such a file.
    Part(FilePart),
}

// a text is a whole file, a mapping a part of one, each read with its own error
impl<'de> Deserialize<'de> for File {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<File, D::Error> {
        let read = match Value::deserialize(d)? {
            path @ Value::String(_) => part(&path, "").map(|file| File { file, key: None }),
            shared => part(&shared, "").map(|FilePart { file, key }| File { file, key: Some(key) }),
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

/// What a tool has selected: each entry that starts with one of the prefixes at these keys.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "SettingsSelection")]
pub(crate) struct Selection {
    /// The keys that hold the selected prefixes.
    #[serde(deserialize_with = "one_or_many")]
    #[schemars(with = "OneOrMany<String>")]
    pub(crate) prefixes_in: Vec<KeyPath>,
    /// The prefix that selects everything.
    pub(crate) all: Option<String>,
    /// What was selected before the change when those keys held nothing.
    #[serde(default)]
    pub(crate) default_before: Vec<String>,
}

/// One check of the settings: a change that is refused (`never`) or what a value must be (`must`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "SettingsCheck")]
pub(crate) struct Check {
    /// The key path of the setting; `a|b` is the first that exists, a list all of them.
    #[serde(deserialize_with = "one_or_many")]
    #[schemars(with = "OneOrMany<String>")]
    pub(crate) key: Vec<KeyPath>,
    /// Checked only where another setting holds one of these entries.
    pub(crate) when: Option<When>,
    pub(crate) never: Option<Never>,
    pub(crate) must: Option<Must>,
    /// With `must`: whether a setting that is not there is reported.
    pub(crate) missing: Option<Missing>,
    /// The finding's message.
    #[schemars(length(min = 1))]
    pub(crate) says: String,
    /// How a text is cut into entries; two cuts are made one after the other.
    #[serde(default, deserialize_with = "one_or_many")]
    #[schemars(with = "Option<OneOrMany<Cut>>")]
    pub(crate) entries: Vec<Cut>,
    /// Only the entries that one of these regular expressions matches.
    #[serde(default, deserialize_with = "one_or_many")]
    #[schemars(with = "Option<OneOrMany<Pattern>>")]
    pub(crate) only: Vec<Pattern>,
    /// Not these entries.
    #[serde(default, deserialize_with = "one_or_many")]
    #[schemars(with = "Option<OneOrMany<String>>")]
    pub(crate) except: Vec<String>,
    /// Only an entry that the tool's `selection` covered before (with `add`), or covers no longer (with `remove`).
    pub(crate) only_if: Option<OnlyIf>,
    /// The key that holds the value where the setting is a map (`{level: error}`).
    pub(crate) value_at: Option<String>,
    /// With `never: lower`: the values from the lowest level to the highest, those of one level in a list. `unset`
    /// stands for a setting that is not there, which without it is not compared.
    pub(crate) levels: Option<Vec<OneOrMany<String>>>,
    /// With a duration: how the setting writes one, the unit of a bare number, `text` (`3d`, `7 days`, `P3D`), or both.
    #[serde(default, deserialize_with = "one_or_many")]
    #[schemars(with = "Option<OneOrMany<Unit>>")]
    pub(crate) unit: Vec<Unit>,
    /// With `matches`: only the names listed in another file.
    pub(crate) listed_in: Option<ListedIn>,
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
    /// The value is this one now and was not before. A setting that is not there has no value.
    Become(Become),
}

/// Values a setting may not get.
#[derive(Debug, Clone, JsonSchema)]
#[schemars(with = "BecomeFile")]
pub(crate) enum Become {
    /// One of these.
    One(Vec<SettingValue>),
    /// Any value but these.
    Not(Vec<SettingValue>),
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "BecomeNot")]
struct Not {
    /// Any value but this one, or these.
    #[serde(deserialize_with = "one_or_many")]
    #[schemars(with = "OneOrMany<SettingValue>")]
    not: Vec<SettingValue>,
}

#[derive(JsonSchema)]
#[schemars(untagged)]
#[expect(dead_code, reason = "the schema of `become`")]
enum BecomeFile {
    /// This value.
    One(SettingValue),
    /// One of these values.
    Many(Vec<SettingValue>),
    /// Any other value.
    Not(Not),
}

impl<'de> Deserialize<'de> for Become {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Become, D::Error> {
        let read = match Value::deserialize(d)? {
            other @ Value::Object(_) => part(&other, "").map(|Not { not }| Become::Not(not)),
            one => part::<OneOrMany<SettingValue>>(&one, "").map(|v| Become::One(v.into_vec())),
        };
        read.map_err(serde::de::Error::custom)
    }
}

/// What a setting must be.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Must {
    /// It is there.
    BeSet,
    /// A duration at least this long (`3d`, with `unit`), or a version requirement that allows nothing older than this
    /// version (`0.9.17`; `npm@11.10.0`: a value that names another program is passed over).
    AtLeast(String),
    /// It holds one of these entries.
    HaveOneOf(OneOrMany<String>),
    /// Its value matches this regular expression.
    Matches(Pattern),
    /// It is a version in the range that another file holds.
    BeInRangeOf(OtherKey),
    /// Its version requirement is on the same major version.
    SameMajorAs(SameMajor),
}

/// A setting of another file.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct OtherKey {
    /// The file.
    pub(crate) file: LiteralPath,
    /// The key path, or several, all of them read.
    #[serde(deserialize_with = "one_or_many")]
    #[schemars(with = "OneOrMany<String>")]
    pub(crate) key: Vec<KeyPath>,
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

/// Which entries of a tool's `selection` a check is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(transform = crate::wire::words)]
pub(crate) enum OnlyIf {
    /// It was selected before the change.
    WasSelected,
    /// It is selected no longer.
    NoLongerSelected,
}

/// How a setting writes a duration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(transform = crate::wire::words, rename = "DurationUnit")]
pub(crate) enum Unit {
    /// A number of days.
    Days,
    /// A number of minutes.
    Minutes,
    /// A number of seconds.
    Seconds,
    /// A text: `3d`, `7 days`, `P3D`.
    Text,
}

/// The names another file lists: those a wildcard of `key` matches, else the entries of its value.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListedIn {
    /// The file, from the unit's directory or the nearest one above that has it.
    pub(crate) file: LiteralPath,
    /// The key path, or several; `{listed_at}` is the first that lists the name.
    #[serde(deserialize_with = "one_or_many")]
    #[schemars(with = "OneOrMany<String>")]
    pub(crate) key: Vec<KeyPath>,
    /// The file is read in every package of the unit's workspace.
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    pub(crate) every_package: bool,
    /// A file where this holds lists nothing.
    pub(crate) unless: Option<When>,
}
