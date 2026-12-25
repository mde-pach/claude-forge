//! A `settings` enforcement (spec 04.49–04.55, 04.128): the configuration files it reads and its checks, each with
//! only what it takes, every text compiled.

use std::borrow::Cow;

use forge_core::glob::Glob;
use forge_core::keypath::{self, KeyPath, Segments};
use forge_core::pattern::{self, Fixed};
use forge_core::template::{Hole, Template, one_of};
use forge_core::version::Version;
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::fields::{OneOrMany, one_or_many};
use crate::ids::{ActionId, SetupId, ToolId};
use crate::model::values::{DataFormat, LiteralPath, Pattern};

/// A `settings` enforcement.
#[derive(Debug, Clone)]
pub struct Settings {
    /// Where it reads.
    pub places: Places,
    /// A file missing before or after the change is compared as an empty one (`missing_file: empty`).
    pub missing_is_empty: bool,
    /// The setup action that a file created during a turn gets (`new_file_gets`).
    pub new_file_gets: Option<(SetupId, ActionId)>,
    /// What the tool has selected.
    pub selection: Option<Selection>,
    /// The checks.
    pub checks: Vec<Check>,
}

impl Settings {
    /// The tool whose config, the one it reads for the unit, this judges (a `must` on a tool, 04.50): the unit's
    /// wherever it is, a directory above it included.
    pub fn unit_config(&self) -> Option<&ToolId> {
        match &self.places {
            Places::Tool(tool) if self.checks.iter().any(|c| matches!(c.test, Test::Must { .. })) => Some(tool),
            _ => None,
        }
    }

    /// Whether every check compares the change with its base: with no base it does not apply.
    pub(crate) fn compares_with_base(&self) -> bool {
        self.checks.iter().all(|c| matches!(c.test, Test::Never(_)))
    }
}

/// The places a `settings` enforcement reads (04.50).
#[derive(Debug, Clone)]
pub enum Places {
    /// Each of these files.
    Files(Vec<Place>),
    /// The first of these files that exists, before the change and after it.
    FirstExisting(Vec<Place>),
    /// The configuration files of a tool: each that changed for a `never`, the one it reads for the unit for a `must`.
    Tool(ToolId),
}

/// A file whose settings are read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// Its path, or a glob, relative to the unit.
    pub file: Glob,
    /// Its format.
    pub format: DataFormat,
    /// The table holding the settings (an INI file's section is its one name).
    pub key: Option<Segments>,
}

/// What a tool has selected: each entry that starts with one of the prefixes at these keys.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "SettingsSelection")]
pub struct Selection {
    /// The keys that hold the selected prefixes.
    #[serde(deserialize_with = "one_or_many")]
    #[schemars(with = "OneOrMany<String>")]
    pub prefixes_in: Vec<KeyPath>,
    /// The prefix that selects everything.
    pub all: Option<String>,
    /// What was selected before the change when those keys held nothing.
    #[serde(default)]
    pub default_before: Vec<String>,
}

/// A setting that holds one of these entries (`when`, `unless`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct When {
    /// The key path.
    #[schemars(with = "String")]
    pub key: KeyPath,
    /// The entries, one of which it has.
    #[serde(deserialize_with = "one_or_many")]
    #[schemars(with = "OneOrMany<String>")]
    pub have_one_of: Vec<String>,
}

/// How a text is cut into entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(transform = crate::wire::words)]
pub enum Cut {
    /// At spaces.
    Words,
    /// At line ends; the spaces of a line do not count.
    Lines,
    /// At commas; `--name=a,b` is `--name=a` and `--name=b`.
    Commas,
    /// The pieces that `only` finds.
    Matches,
}

/// Which entries of a value count (04 Formats `settings`).
#[derive(Debug, Clone, Default)]
pub struct Entries {
    /// The cuts of a text, one after the other.
    pub cuts: Vec<Cut>,
    /// Only entries that one of these matches; empty: all.
    pub only: Vec<Pattern>,
    /// Not these.
    pub except: Vec<String>,
}

/// One value a pack writes for a setting: a text, a number, true or false, compared as text without case; `re:…` is a
/// regular expression.
#[derive(Debug, Clone)]
pub enum SettingValue {
    /// This text.
    Text(String),
    /// A text it matches.
    Matches(Pattern),
}

impl SettingValue {
    /// Whether `text`, a value as text, is it.
    pub fn is(&self, text: &str) -> bool {
        match self {
            SettingValue::Text(t) => t.eq_ignore_ascii_case(text),
            SettingValue::Matches(p) => p.is_match(text),
        }
    }
}

impl<'de> Deserialize<'de> for SettingValue {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<SettingValue, D::Error> {
        let value = Value::deserialize(d)?;
        match value.as_str().and_then(Pattern::after_re) {
            Some(re) => re.map(SettingValue::Matches).map_err(serde::de::Error::custom),
            None if value.is_string() || value.is_number() || value.is_boolean() => {
                Ok(SettingValue::Text(keypath::text(&value)))
            }
            None => Err(serde::de::Error::custom("a setting's value is a text, a number, true or false")),
        }
    }
}

impl JsonSchema for SettingValue {
    fn schema_name() -> Cow<'static, str> {
        "SettingValue".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "A text, a number, true or false, compared as text without case; `re:…` is a regular expression.",
            "type": ["string", "number", "boolean"],
        })
    }
}

/// The levels of a `never: lower`, lowest first.
#[derive(Debug, Clone)]
pub struct Levels {
    /// The values of each level.
    pub levels: Vec<Vec<String>>,
    /// The level of a setting that is not there; `None`: it is not compared.
    pub unset: Option<usize>,
}

/// A change that is refused (04.51, 04.52).
#[derive(Debug, Clone)]
pub enum Never {
    /// An entry the base did not have; `selected`: only one that the selection covered before.
    Add {
        /// `only_if: was_selected`.
        selected: bool,
    },
    /// An entry the base had; `selected`: only one that the selection covers no longer.
    Remove {
        /// `only_if: no_longer_selected`.
        selected: bool,
    },
    /// Another value, or none.
    Change,
    /// Another value.
    AddOrChange,
    /// A lower level.
    Lower(Levels),
    /// A smaller number, or none.
    LowerOrRemove,
    /// A bigger number, or none: 0 or less is no limit.
    RaiseOrRemoveLimit,
    /// Off, where it was on.
    TurnOffOrRemove,
    /// One of these values, where it had none of them.
    Become(Vec<SettingValue>),
    /// A value that is none of these, where it had one of them or no value.
    BecomeOther(Vec<SettingValue>),
}

/// A file a check reads beside the checked one.
#[derive(Debug, Clone)]
pub struct OtherFile {
    /// Its path.
    pub path: LiteralPath,
    /// Its format.
    pub format: DataFormat,
}

/// The names a check is about: those another file lists (`listed_in`).
#[derive(Debug, Clone)]
pub struct ListedIn {
    /// The file.
    pub file: OtherFile,
    /// Where it lists them.
    pub keys: Vec<KeyPath>,
    /// It is read in every package of the unit's workspace.
    pub every_package: bool,
    /// A file where this holds lists nothing.
    pub unless: Option<When>,
}

/// What a value must be (04.53, 04.128).
#[derive(Debug, Clone)]
pub enum Must {
    /// It is there.
    BeSet,
    /// A duration at least this long.
    LastAtLeast {
        /// The duration, in seconds.
        seconds: u64,
        /// The seconds of a bare number's unit; `None`: a bare number is no duration.
        unit: Option<u64>,
        /// A text like `3d` is a duration.
        text: bool,
    },
    /// A version requirement that allows nothing older.
    AllowNothingBelow {
        /// The program whose version it is: a value may name it (`npm@11.10.0`), and one that names another is not
        /// about it.
        program: Option<String>,
        /// The oldest version.
        version: Version,
    },
    /// It holds one of these entries.
    HaveOneOf(Vec<String>),
    /// Its text matches.
    Match {
        /// The regular expression.
        pattern: Pattern,
        /// Only the names listed there.
        listed_in: Option<ListedIn>,
    },
    /// A version in the ranges another file holds.
    BeInRangeOf {
        /// The other file.
        file: OtherFile,
        /// The ranges' key paths.
        keys: Vec<KeyPath>,
    },
    /// A version requirement on the major version of these; `None`: the key's matches on each other's.
    SameMajorAs(Option<Vec<KeyPath>>),
}

/// What a check tests.
#[derive(Debug, Clone)]
pub enum Test {
    /// A change that is refused: the file is compared with its base.
    Never(Never),
    /// What the value must be, before the change and after it.
    Must {
        /// The requirement.
        must: Must,
        /// A setting that is not there fails it.
        missing_fails: bool,
    },
}

/// One check of a `settings` enforcement.
#[derive(Debug, Clone)]
pub struct Check {
    /// The key paths of the setting, the first alternative of each that exists read.
    pub keys: Vec<KeyPath>,
    /// Checked only where this holds.
    pub when: Option<When>,
    /// What it tests.
    pub test: Test,
    /// The finding's message.
    pub says: Template<SettingHole>,
    /// Which entries of a value count.
    pub entries: Entries,
    /// The key that holds the value where the setting is a map.
    pub value_at: Option<String>,
}

/// A word a check's message can hold in braces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, strum::EnumString, strum::VariantNames)]
#[strum(serialize_all = "snake_case")]
pub enum SettingWord {
    /// The file.
    File,
    /// The table of the file holding the settings, before a key.
    Table,
    /// The key's path.
    Key,
    /// The entry.
    Entry,
    /// The value before the change.
    Before,
    /// The value after it.
    After,
    /// The value.
    Value,
    /// The least duration, as the setting writes it.
    Want,
    /// The least duration, in words.
    Duration,
    /// The range of the other file.
    Range,
    /// That range's key path.
    RangeKey,
    /// The key's name.
    Name,
    /// The key's major version.
    Major,
    /// The name of the key compared with it.
    With,
    /// That key's value.
    WithValue,
    /// That key's major version.
    WithMajor,
    /// The key path that lists the name.
    ListedAt,
}

impl Test {
    /// The words its messages can hold, beside the file, its table and the key.
    pub(crate) fn words(&self) -> &'static [SettingWord] {
        use SettingWord as W;
        match self {
            Test::Never(Never::Add { .. } | Never::Remove { .. }) => &[W::Entry, W::Before, W::After],
            Test::Never(_) => &[W::Before, W::After],
            Test::Must { must, .. } => match must {
                Must::BeSet | Must::HaveOneOf(_) => &[],
                Must::LastAtLeast { .. } => &[W::Value, W::Want, W::Duration],
                Must::AllowNothingBelow { .. } | Must::Match { listed_in: None, .. } => &[W::Value],
                Must::Match { listed_in: Some(_), .. } => &[W::Value, W::ListedAt],
                Must::BeInRangeOf { .. } => &[W::Value, W::Range, W::RangeKey],
                Must::SameMajorAs(_) => &[W::Name, W::Value, W::Major, W::With, W::WithValue, W::WithMajor],
            },
        }
    }
}

/// A placeholder of a check's message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingHole {
    /// A word of the check.
    Word(SettingWord),
    /// `{1}`…: what the wildcard of this number of the key matched, from 1.
    Captured(usize),
    /// `{entry.<path>}`: a key of the entry, its texts joined by spaces.
    EntryAt(KeyPath),
}

impl Hole for SettingHole {
    fn parse(name: &str) -> Result<SettingHole, String> {
        if name.starts_with(|c: char| c.is_ascii_digit()) {
            let number = name.parse().ok().filter(|n| *n > 0).map(SettingHole::Captured);
            return number.ok_or_else(|| "{1} is what the first wildcard matched, {2} the second".to_owned());
        }
        match name.strip_prefix("entry.") {
            Some(path) => KeyPath::parse(path).map(SettingHole::EntryAt),
            None => one_of(name).map(SettingHole::Word),
        }
    }
}

/// The seconds of an hour.
pub const HOUR: u64 = 3600;
/// The seconds of a day.
pub const DAY: u64 = 86_400;

/// `3d`, `1.5h`, `500ms`; `7 days`, `36 hours`.
static AMOUNT: Fixed =
    pattern::fixed(r"^([0-9]+(?:\.[0-9]+)?)(ms|[smhdw])$|^([0-9]+)[ \t]*(week|day|hour|minute|second)s?$");
/// ISO 8601: `P1W`, `P3D`, `PT72H`.
static ISO: Fixed = pattern::fixed(r"^p(?:([0-9]+)w)?(?:([0-9]+)d)?(?:t(?:([0-9]+)h)?(?:([0-9]+)m)?(?:([0-9]+)s)?)?$");

/// The seconds a text gives as a duration: `3d`, `72h`, `90s`, `500ms`, `2w`, `5m`; `7 days`, `36 hours`, `2 weeks`;
/// ISO 8601's `P1W`, `P3D`, `PT72H`.
pub fn duration(text: &str) -> Option<f64> {
    let text = text.trim().to_lowercase();
    #[expect(clippy::cast_precision_loss, reason = "the seconds of a unit")]
    let of = |number: &str, unit: &str| {
        let seconds = match unit {
            "ms" => 0.001,
            "s" | "second" => 1.0,
            "m" | "minute" => 60.0,
            "h" | "hour" => HOUR as f64,
            "d" | "day" => DAY as f64,
            _ => (7 * DAY) as f64,
        };
        number.parse::<f64>().ok().map(|n| n * seconds)
    };
    if let Some(c) = AMOUNT.captures(&text) {
        let (number, unit) = c.get(1).zip(c.get(2)).or_else(|| c.get(3).zip(c.get(4)))?;
        return of(number.as_str(), unit.as_str());
    }
    let c = ISO.captures(&text).filter(|_| text.len() > 1 && !text.ends_with('t'))?;
    let part = |(i, unit): (usize, &str)| c.get(i).and_then(|m| of(m.as_str(), unit));
    Some([(1, "w"), (2, "d"), (3, "h"), (4, "m"), (5, "s")].into_iter().filter_map(part).sum())
}
