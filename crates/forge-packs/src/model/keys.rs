//! A `keys` enforcement (spec 04.49–04.55, 04.128): the configuration files it reads and its assertions, each
//! operation with only the parameters it takes, every text compiled.

use forge_core::glob::Glob;
use forge_core::keypath::{KeyPath, Segments};
use forge_core::pattern::{self, Fixed};
use forge_core::template::{Hole, Template, one_of};
use forge_core::version::Version;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::ids::{ActionId, SetupId, ToolId};
use crate::model::values::{DataFormat, LiteralPath, Pattern};

/// A `keys` enforcement.
#[derive(Debug, Clone)]
pub struct Keys {
    /// Where it reads.
    pub places: KeyPlaces,
    /// Which places it reads.
    pub pick: Pick,
    /// How a file missing on one side of a comparison is read.
    pub absent: Option<Absent>,
    /// The setup action whose write the assertions guard (`setup`).
    pub setup: Option<(SetupId, ActionId)>,
    /// The assertions.
    pub asserts: Vec<KeyAssert>,
}

impl Keys {
    /// The tool whose config, the one it reads for the unit, this judges (`pick: first`, 04.50): the unit's wherever it
    /// is, a directory above it included.
    pub fn unit_config(&self) -> Option<&ToolId> {
        match &self.places {
            KeyPlaces::Config(tool) if self.pick == Pick::First => Some(tool),
            _ => None,
        }
    }

    /// Whether one of its assertions compares the change with its base: with no base it does not apply.
    pub(crate) fn compares_with_base(&self) -> bool {
        self.asserts.iter().any(|a| matches!(a.check, KeyCheck::Compare(_)))
    }
}

/// The places a `keys` enforcement reads (04.50).
#[derive(Debug, Clone)]
pub enum KeyPlaces {
    /// Its `files`.
    Files(Vec<KeysFile>),
    /// The configuration locations of a tool (`config`).
    Config(ToolId),
}

/// A file a `keys` enforcement reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeysFile {
    /// Its path, or a glob, relative to the unit.
    pub file: Glob,
    /// Its format.
    pub format: DataFormat,
    /// The table holding the settings (an INI file's section is its one name).
    pub table: Option<Segments>,
    /// It holds for `pick: first` without its table.
    pub always: bool,
}

/// Which places a `keys` enforcement reads (04.50).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(transform = crate::wire::words)]
pub enum Pick {
    /// Every matching changed file.
    #[default]
    Each,
    /// The first place that holds, each side on its own.
    First,
}

/// How a file missing on one side of a comparison is read (04.51).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(transform = crate::wire::words)]
pub enum Absent {
    /// As an empty document.
    Empty,
}

/// Whether a key must be present or absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(transform = crate::wire::words)]
pub enum Presence {
    /// It must be present.
    Required,
    /// It must be absent.
    Forbidden,
}

/// Which numbers are stricter (`no-loosen` on numbers).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::wire::words)]
pub enum Stricter {
    /// Higher is stricter.
    Higher,
    /// A limit: lower is stricter, and 0 or less is none.
    Lower,
}

/// The unit of a bare number (`at-least`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(transform = crate::wire::words)]
pub enum DurationUnit {
    /// Days.
    Days,
    /// Minutes.
    Minutes,
    /// Seconds.
    Seconds,
}

/// The seconds of an hour.
pub const HOUR: u64 = 3600;
/// The seconds of a day.
pub const DAY: u64 = 86_400;

impl DurationUnit {
    /// Its length in seconds.
    pub fn seconds(self) -> u64 {
        match self {
            DurationUnit::Days => DAY,
            DurationUnit::Minutes => 60,
            DurationUnit::Seconds => 1,
        }
    }
}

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

/// A precondition on the document (`if`): the key's entries include one of `any`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeyIf {
    /// The key path.
    #[schemars(with = "String")]
    pub key: KeyPath,
    /// The entries, one of which it includes.
    pub any: Vec<String>,
}

/// The names an `in-set` holds entries to.
#[derive(Debug, Clone)]
pub struct KeySet {
    /// The file the names are read from.
    pub file: OtherFile,
    /// Read in each package of the unit's workspace.
    pub workspaces: bool,
    /// A document where this holds gives no names.
    pub unless: Option<KeyIf>,
    /// Where the names are, and what `{set}` says for them.
    pub keys: Vec<KeySetKey>,
}

/// One file a requirement reads beside the asserted one.
#[derive(Debug, Clone)]
pub struct OtherFile {
    /// Its path.
    pub path: LiteralPath,
    /// Its format.
    pub format: DataFormat,
}

/// Names of a set and what `{set}` says for them.
#[derive(Debug, Clone)]
pub struct KeySetKey {
    /// The key path.
    pub key: KeyPath,
    /// What `{set}` says.
    pub says: Template<Captured>,
}

/// How a text value splits into entries (`split`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Split {
    /// By whitespace, a value flag kept with its value.
    Words,
    /// By line.
    Lines,
    /// By a separator.
    On(String),
}

/// What makes the entries of a value (04 Formats `keys`, entry parameters).
#[derive(Debug, Clone, Default)]
pub struct EntryRead {
    /// How a text splits.
    pub split: Option<Split>,
    /// Flags kept with their value by `split: words`.
    pub value_flags: Vec<String>,
    /// A separator each entry splits by again.
    pub each: Option<String>,
    /// Entries it matches are not counted.
    pub allowed: Option<Pattern>,
    /// The entries are these patterns' captures in the value's text.
    pub patterns: Vec<Pattern>,
    /// Only entries it matches, as its first group.
    pub matching: Option<Pattern>,
    /// Spaces are left out of entries.
    pub ignore_space: bool,
    /// A map value is read at this key.
    pub object_key: Option<String>,
}

impl EntryRead {
    /// Whether nothing splits a value: entries are a wildcard's matches.
    pub fn whole(&self) -> bool {
        self.patterns.is_empty() && self.split.is_none() && self.matching.is_none() && self.each.is_none()
    }
}

/// A `by` selection: only entries under what it covers count.
#[derive(Debug, Clone, Default)]
pub struct By {
    /// The keys whose entries cover.
    pub by: Option<Vec<KeyPath>>,
    /// The entry that covers everything.
    pub all: Option<String>,
}

/// A value read as on or off (`stays-on`, `stays-off`).
#[derive(Debug, Clone, Default)]
pub struct Switch {
    /// On when equal to it.
    pub value: Option<Value>,
    /// On when set to anything but it.
    pub unless: Option<Value>,
}

/// `no-new-entries`' parameters.
#[derive(Debug, Clone, Default)]
pub struct NewEntries {
    /// Only entries under the base's `by` count.
    pub by: By,
    /// What `by` covers when the base has none of it.
    pub by_default: Vec<String>,
    /// A wildcard's value counts as new when it newly matches this.
    pub values_matching: Option<Pattern>,
}

/// `no-loosen`'s parameters.
#[derive(Debug, Clone)]
pub struct Loosen {
    /// What orders the values.
    pub order: Order,
    /// A removed value reads its inherited one.
    pub inherit: bool,
}

/// What orders the values of a `no-loosen`.
#[derive(Debug, Clone)]
pub enum Order {
    /// Their level.
    Levels {
        /// The levels, lowest first (each one name or several).
        levels: Vec<Vec<String>>,
        /// The level of an unset value; `None`: it is not compared (`unset: ignore`).
        unset: Option<usize>,
    },
    /// Their number.
    Number(Stricter),
}

/// `at-least`'s parameters.
#[derive(Debug, Clone)]
pub struct AtLeast {
    /// The duration, in seconds.
    pub seconds: u64,
    /// The unit of a bare number.
    pub unit: Option<DurationUnit>,
    /// Texts like `3d` are read as durations.
    pub durations: bool,
}

/// `version-at-least`'s parameters.
#[derive(Debug, Clone, Default)]
pub struct VersionAtLeast {
    /// The version (default: the setup action's value).
    pub version: Option<Version>,
    /// The range is this pattern's first group of the value.
    pub pattern: Option<Pattern>,
    /// A value is required, and one that names no version fails.
    pub required: bool,
}

/// What a comparison of a changed file with its base copy asserts (04.51, 04.52).
#[derive(Debug, Clone)]
pub enum Comparison {
    /// No entry the base did not have.
    NoNewEntries(NewEntries),
    /// No entry the base had removed.
    NoRemovedEntries,
    /// Each base entry still covered by an entry of `by`.
    CoverageByPrefix(By),
    /// A value on at the base stays on.
    StaysOn(Switch),
    /// A value off at the base stays off.
    StaysOff(Switch),
    /// A value stays as the base had it.
    Unchanged,
    /// A value is not lowered.
    NoLoosen(Loosen),
}

/// What a requirement asks of each file now and at its base (04.53, 04.128).
#[derive(Debug, Clone)]
pub enum Requirement {
    /// The key is present or absent.
    Present(Presence),
    /// A duration at least this long.
    AtLeast(AtLeast),
    /// Version ranges allowing nothing below a version.
    VersionAtLeast(VersionAtLeast),
    /// A list holding one of these.
    ContainsAny(Vec<String>),
    /// A version inside a range at a key of another file.
    Satisfies {
        /// The other file.
        file: OtherFile,
        /// The range's key paths.
        key: Vec<KeyPath>,
    },
    /// Ranges on one major version.
    SameMajor {
        /// The key paths held to the key's; absent: the key's matches to each other.
        with: Option<Vec<KeyPath>>,
    },
    /// Entries named in a set have the allowed values.
    InSet(KeySet),
}

/// What a `keys` assertion checks.
#[derive(Debug, Clone)]
pub enum KeyCheck {
    /// A comparison with the base.
    Compare(Comparison),
    /// A requirement of each side.
    Require(Requirement),
}

/// A word a message of an assertion can hold in braces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, strum::EnumString, strum::VariantNames)]
#[strum(serialize_all = "snake_case")]
pub enum KeyWord {
    /// The file.
    File,
    /// The table of the file holding the settings, before a key.
    Table,
    /// The key's path.
    Key,
    /// The setup action's value of the key.
    Setup,
    /// The entry.
    Entry,
    /// The value at the base.
    Before,
    /// The value now.
    After,
    /// The value.
    Value,
    /// What is asked for.
    Want,
    /// What is asked for, as a duration in words.
    Duration,
    /// The ranges that allow too low a version.
    Pins,
    /// The range of the other file.
    Range,
    /// That range's key path.
    RangeKey,
    /// The key's name.
    Name,
    /// The key's major version.
    Major,
    /// The name of the key held to it.
    With,
    /// That key's value.
    WithValue,
    /// That key's major version.
    WithMajor,
    /// What the set says of the entry.
    Set,
}

impl KeyCheck {
    /// The words its messages can hold, beside the file, its table and the key.
    pub(crate) fn words(&self) -> &'static [KeyWord] {
        use KeyWord as W;
        match self {
            KeyCheck::Compare(c) => match c {
                Comparison::NoNewEntries(_) | Comparison::NoRemovedEntries => &[W::Entry, W::Before, W::After],
                Comparison::CoverageByPrefix(_) => &[W::Entry],
                Comparison::StaysOn(_) | Comparison::StaysOff(_) | Comparison::Unchanged | Comparison::NoLoosen(_) => {
                    &[W::Before, W::After]
                }
            },
            KeyCheck::Require(r) => match r {
                Requirement::Present(_) => &[W::Value],
                Requirement::AtLeast(_) => &[W::Value, W::Want, W::Duration],
                Requirement::VersionAtLeast(_) => &[W::Value, W::Want, W::Pins],
                Requirement::ContainsAny(_) => &[],
                Requirement::Satisfies { .. } => &[W::Value, W::Range, W::RangeKey],
                Requirement::SameMajor { .. } => &[W::Name, W::Value, W::Major, W::With, W::WithValue, W::WithMajor],
                Requirement::InSet(_) => &[W::Value, W::Set],
            },
        }
    }
}

/// A placeholder of an assertion's message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyHole {
    /// A word of the operation.
    Word(KeyWord),
    /// `{1}`…: what a wildcard of the key matched.
    Captured(Captured),
    /// `{entry.<path>}`: a key of the entry, its texts joined by spaces.
    EntryAt(KeyPath),
}

impl Hole for KeyHole {
    fn parse(name: &str) -> Result<KeyHole, String> {
        if name.starts_with(|c: char| c.is_ascii_digit()) {
            return Captured::parse(name).map(KeyHole::Captured);
        }
        match name.strip_prefix("entry.") {
            Some(path) => KeyPath::parse(path).map(KeyHole::EntryAt),
            None => one_of(name).map(KeyHole::Word),
        }
    }
}

/// `{1}`…: what the wildcard of this number, from 1, matched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Captured(usize);

impl Captured {
    /// Its number, from 1.
    pub(crate) fn number(self) -> usize {
        self.0
    }

    /// Its text among `caps`, what a match's wildcards matched.
    pub fn of(self, caps: &[String]) -> &str {
        caps.get(self.0 - 1).map_or("", String::as_str)
    }
}

impl Hole for Captured {
    fn parse(name: &str) -> Result<Captured, String> {
        let number = name.parse().ok().filter(|n| *n > 0);
        number.map(Captured).ok_or_else(|| "{1} is what the first wildcard matched, {2} the second".to_owned())
    }
}

/// One `keys` assertion.
#[derive(Debug, Clone)]
pub struct KeyAssert {
    /// The key paths, the first present one read.
    pub keys: Vec<KeyPath>,
    /// What it checks.
    pub check: KeyCheck,
    /// The finding's message.
    pub says: Template<KeyHole>,
    /// The one file it reads, instead of the enforcement's.
    pub file: Option<KeysFile>,
    /// A precondition on the document.
    pub if_: Option<KeyIf>,
    /// How the entries of a value are read.
    pub entries: EntryRead,
}
