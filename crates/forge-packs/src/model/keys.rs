//! A `keys` enforcement (spec 04.49–04.55, 04.128): the configuration files it reads and its assertions, each
//! operation with only the parameters it takes, every regular expression compiled as it is read.

use std::collections::BTreeMap;

use forge_core::keypath::{KeyPath, Segments};
use forge_core::version::Version;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::ids::{ActionId, SetupId, ToolId};
use crate::model::values::{DataFormat, Pattern, Template, True};
use crate::wire::rule::Assert;

/// A `keys` enforcement.
#[derive(Debug, Clone)]
pub struct Keys {
    /// The files it reads (`files`).
    pub files: Vec<KeysFile>,
    /// The tool whose configuration locations it reads too (`config`).
    pub config: Option<ToolId>,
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
    /// Whether one of its assertions compares the change with its base: with no base it does not apply.
    pub fn compares_with_base(&self) -> bool {
        self.asserts.iter().any(|a| matches!(a.check, KeyCheck::Compare(_)))
    }
}

/// A file a `keys` enforcement reads: a glob or path relative to the unit, its format, the table holding the
/// settings, and whether it holds for `pick: first` without its table.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeysFile {
    /// The glob or path.
    #[schemars(with = "String")]
    pub file: forge_core::glob::Glob,
    /// Its format; absent: the `config-formats` data's.
    pub format: Option<DataFormat>,
    /// The table holding the settings, a key path (an INI file's section is its one name).
    #[schemars(with = "Option<String>")]
    pub table: Option<Segments>,
    /// It holds for `pick: first` without its table.
    pub always: Option<True>,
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

/// The `keys` operations (spec 04 Formats), as written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(transform = crate::wire::words)]
pub enum KeyOp {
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

impl DurationUnit {
    /// Its length in seconds.
    pub fn seconds(self) -> u64 {
        match self {
            DurationUnit::Days => 86_400,
            DurationUnit::Minutes => 60,
            DurationUnit::Seconds => 1,
        }
    }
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
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeySet {
    /// The file the names are read from.
    pub file: String,
    /// Read in each package of the unit's workspace.
    pub workspaces: Option<True>,
    /// A document where this holds gives no names.
    pub unless: Option<KeyIf>,
    /// Where the names are, and what `{set}` says for them.
    #[schemars(length(min = 1))]
    pub keys: Vec<KeySetKey>,
}

/// Names of a set and what `{set}` says for them.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeySetKey {
    /// The key path.
    #[schemars(with = "String")]
    pub key: KeyPath,
    /// What `{set}` says.
    #[serde(rename = "as")]
    pub as_: String,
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
#[derive(Debug, Clone, Default)]
pub struct Loosen {
    /// The levels, lowest first (each one name or several).
    pub levels: Vec<Vec<String>>,
    /// Numbers compared instead, this way.
    pub stricter: Option<Stricter>,
    /// The level of an unset value (`ignore`: not compared).
    pub unset: Option<String>,
    /// A removed value reads its inherited one.
    pub inherit: bool,
}

/// `at-least`'s parameters.
#[derive(Debug, Clone, Default)]
pub struct AtLeast {
    /// The duration (default: the release cooldown).
    pub at_least: Option<String>,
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
        file: String,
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

/// One `keys` assertion, read from its text by the loader.
#[derive(Debug, Clone)]
pub struct KeyAssert {
    /// The key paths, the first present one read.
    pub keys: Vec<KeyPath>,
    /// What it checks.
    pub check: KeyCheck,
    /// The finding's message.
    pub says: Template,
    /// The key paths its `{entry.<path>}` placeholders read, by their text.
    pub entry_paths: BTreeMap<String, KeyPath>,
    /// The one file it reads, instead of the enforcement's: a glob compiled at load.
    pub file: Option<forge_core::glob::Glob>,
    /// A precondition on the document.
    pub if_: Option<KeyIf>,
    /// How the entries of a value are read.
    pub entries: EntryRead,
}

impl TryFrom<Assert> for KeyAssert {
    type Error = String;

    fn try_from(a: Assert) -> Result<KeyAssert, String> {
        let keys = a.key.into_vec();
        let at = keys.first().map(ToString::to_string).unwrap_or_default();
        let fail = |why: String| format!("the assertion of {at}: {why}");
        // `{entry.<path>}` in the message reads a key path of the entry
        let entry_paths = crate::model::values::placeholders(a.says.as_str())
            .into_iter()
            .filter_map(|n| n.strip_prefix("entry."))
            .map(|p| {
                let path = KeyPath::parse(p).map_err(|e| fail(format!("the placeholder {{entry.{p}}}: {e}")))?;
                Ok((p.to_owned(), path))
            })
            .collect::<Result<_, String>>()?;
        // Each parameter an operation takes, by name; a parameter given to another operation is refused.
        let mut given: Vec<&'static str> = Vec::new();
        let mut take = |name: &'static str, set: bool| {
            if set {
                given.push(name);
            }
        };
        take("by", a.by.is_some());
        take("all", a.all.is_some());
        take("by_default", a.by_default.is_some());
        take("values_matching", a.values_matching.is_some());
        take("value", a.value.is_some());
        take("unless", a.unless.is_some());
        take("levels", a.levels.is_some());
        take("stricter", a.stricter.is_some());
        take("unset", a.unset.is_some());
        take("inherit", a.inherit.is_some());
        take("at_least", a.at_least.is_some());
        take("unit", a.unit.is_some());
        take("durations", a.durations.is_some());
        take("version", a.version.is_some());
        take("pattern", a.pattern.is_some());
        take("required", a.required.is_some());
        take("values", a.values.is_some());
        take("of", a.of.is_some());
        take("with", a.with.is_some());
        take("set", a.set.is_some());
        let by = || By { by: a.by.clone().map(|b| b.into_vec()), all: a.all.clone() };
        let switch = || Switch { value: a.value.clone(), unless: a.unless.clone() };
        let (check, takes): (KeyCheck, &[&str]) = match (a.op, a.present) {
            (None, Some(p)) => (KeyCheck::Require(Requirement::Present(p)), &[]),
            (Some(op), None) => match op {
                KeyOp::NoNewEntries => (
                    KeyCheck::Compare(Comparison::NoNewEntries(NewEntries {
                        by: by(),
                        by_default: a.by_default.clone().unwrap_or_default(),
                        values_matching: a.values_matching.clone(),
                    })),
                    &["by", "all", "by_default", "values_matching"],
                ),
                KeyOp::NoRemovedEntries => (KeyCheck::Compare(Comparison::NoRemovedEntries), &[]),
                KeyOp::CoverageByPrefix => (KeyCheck::Compare(Comparison::CoverageByPrefix(by())), &["by", "all"]),
                KeyOp::StaysOn => (KeyCheck::Compare(Comparison::StaysOn(switch())), &["value", "unless"]),
                KeyOp::StaysOff => (KeyCheck::Compare(Comparison::StaysOff(switch())), &["value", "unless"]),
                KeyOp::Unchanged => (KeyCheck::Compare(Comparison::Unchanged), &[]),
                KeyOp::NoLoosen => (
                    KeyCheck::Compare(Comparison::NoLoosen(Loosen {
                        levels: a.levels.clone().unwrap_or_default().into_iter().map(|l| l.into_vec()).collect(),
                        stricter: a.stricter,
                        unset: a.unset.clone(),
                        inherit: a.inherit.is_some(),
                    })),
                    &["levels", "stricter", "unset", "inherit"],
                ),
                KeyOp::AtLeast => (
                    KeyCheck::Require(Requirement::AtLeast(AtLeast {
                        at_least: a.at_least.clone(),
                        unit: a.unit,
                        durations: a.durations.is_some(),
                    })),
                    &["at_least", "unit", "durations"],
                ),
                KeyOp::VersionAtLeast => {
                    let version = match &a.version {
                        Some(v) => Some(Version::parse(v).map_err(|e| fail(format!("the version {v:?}: {e}")))?),
                        None => None,
                    };
                    (
                        KeyCheck::Require(Requirement::VersionAtLeast(VersionAtLeast {
                            version,
                            pattern: a.pattern.clone(),
                            required: a.required.is_some(),
                        })),
                        &["version", "pattern", "required"],
                    )
                }
                KeyOp::ContainsAny => {
                    (KeyCheck::Require(Requirement::ContainsAny(a.values.clone().unwrap_or_default())), &["values"])
                }
                KeyOp::Satisfies => {
                    let of = a.of.clone().ok_or_else(|| fail("satisfies needs of".to_owned()))?;
                    (KeyCheck::Require(Requirement::Satisfies { file: of.file, key: of.key.into_vec() }), &["of"])
                }
                KeyOp::SameMajor => (
                    KeyCheck::Require(Requirement::SameMajor { with: a.with.clone().map(|w| w.into_vec()) }),
                    &["with"],
                ),
                KeyOp::InSet => {
                    let set = a.set.clone().ok_or_else(|| fail("in-set needs set".to_owned()))?;
                    (KeyCheck::Require(Requirement::InSet(set)), &["set"])
                }
            },
            _ => return Err(fail("an assertion gives op or present, one of them".to_owned())),
        };
        if let Some(p) = given.iter().find(|p| !takes.contains(p)) {
            return Err(fail(format!("{p} is not a parameter of its operation")));
        }
        let split = a.split.map(|s| match s.as_str() {
            "words" => Split::Words,
            "lines" => Split::Lines,
            _ => Split::On(s),
        });
        Ok(KeyAssert {
            keys,
            check,
            says: a.says,
            entry_paths,
            file: a
                .file
                .map(|f| forge_core::glob::Glob::new(&f, forge_core::glob::Dialect::FILES))
                .transpose()
                .map_err(|e| fail(e.to_string()))?,
            if_: a.if_,
            entries: EntryRead {
                split,
                value_flags: a.value_flags.unwrap_or_default(),
                each: a.each,
                allowed: a.allowed,
                patterns: a.patterns.unwrap_or_default(),
                matching: a.matching,
                ignore_space: a.ignore_space.is_some(),
                object_key: a.object_key,
            },
        })
    }
}
