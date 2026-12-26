//! A `grep` enforcement (spec 04.30–04.42): line patterns, each compiled at load (a table's once per record its entry
//! selects), or read over logical records whose syntax a data gives.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use forge_core::pattern::Captures;
use forge_core::template::{Hole, Template, one_of};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::model::items::PatternMode;
use crate::model::values::Pattern;

/// A `grep` enforcement.
#[derive(Debug, Clone)]
pub struct Grep {
    /// What it counts.
    pub mode: PatternMode,
    /// Its patterns: `pattern`, each entry of `patterns`, and an entry with `rows` once per record they select.
    pub patterns: Vec<GrepPattern>,
    /// Prose files are read too (`prose: true`).
    pub prose: bool,
    /// The logical records it reads (`records`).
    pub records: Option<Records>,
}

/// A line pattern (04.33–04.36), compiled for the record it was written for.
#[derive(Debug, Clone)]
pub struct GrepPattern {
    /// The pattern.
    pub pattern: Pattern,
    /// Its message; absent: the rule's description.
    pub(crate) says: Option<Template<SaysHole>>,
    /// The record of the table it was written for.
    pub(crate) row: Row,
    /// The matches it leaves out.
    pub(crate) unless_key: Option<UnlessKey>,
}

/// A record of a table: its key and its scalar fields, as text.
#[derive(Debug, Clone, Default)]
pub(crate) struct Row {
    pub(crate) key: String,
    pub(crate) fields: BTreeMap<String, String>,
}

/// A match is left out when the group is a key of the table (`unless_key`, 04.36).
#[derive(Debug, Clone)]
pub(crate) struct UnlessKey {
    pub(crate) group: usize,
    pub(crate) keys: BTreeSet<String>,
}

/// What a grep's `says` holds (04.35).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SaysHole {
    /// `{key}`: the record's key.
    Key,
    /// `{<n>}`: a group of the match.
    Group(usize),
    /// `{<field>}`: a field of the table's record.
    Field(String),
}

impl Hole for SaysHole {
    fn parse(name: &str) -> Result<SaysHole, String> {
        Ok(match name.parse() {
            Ok(group) => SaysHole::Group(group),
            Err(_) if name == "key" => SaysHole::Key,
            Err(_) => SaysHole::Field(name.to_owned()),
        })
    }
}

impl GrepPattern {
    /// The message of the match `caps`, whose logical record's key is `key` (04.39); `None` without `says`.
    pub fn message(&self, caps: &Captures<'_>, key: Option<&str>) -> Option<String> {
        let says = self.says.as_ref()?;
        Some(says.fill(|hole| match hole {
            SaysHole::Key => Cow::Owned(key.unwrap_or(&self.row.key).to_owned()),
            SaysHole::Group(n) => Cow::Owned(caps.get(*n).map_or("", |m| m.as_str()).to_owned()),
            SaysHole::Field(field) => Cow::Borrowed(&self.row.fields[field]),
        }))
    }

    /// Whether `unless_key` leaves the match `caps` out (04.36).
    pub fn leaves_out(&self, caps: &Captures<'_>) -> bool {
        self.unless_key.as_ref().is_some_and(|u| caps.get(u.group).is_some_and(|m| u.keys.contains(m.as_str())))
    }
}

/// `after: {key, pattern}` (04.39): records count only after a record of one of the keys matching the pattern.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordAfter {
    /// The keys.
    pub key: Vec<String>,
    /// The pattern.
    pub pattern: Pattern,
}

/// The installs reported, each kind with its message (04.40).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("minProperties" = 1))]
pub struct Installs {
    /// The record's first install of the project's dependencies.
    pub any: Option<Template<CommandHole>>,
    /// An install that does not take the lock as it is.
    pub unlocked: Option<Template<UnlockedHole>>,
    /// An install of packages the command names.
    pub packages: Option<Template<CommandHole>>,
}

/// What the message of an install holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::VariantNames)]
#[strum(serialize_all = "lowercase")]
pub enum CommandHole {
    /// The command.
    Command,
}

impl Hole for CommandHole {
    fn parse(name: &str) -> Result<CommandHole, String> {
        one_of(name)
    }
}

/// What the message of an install that does not take the lock holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::VariantNames)]
#[strum(serialize_all = "lowercase")]
pub enum UnlockedHole {
    /// The command.
    Command,
    /// The form of it that takes the lock.
    Locked,
}

impl Hole for UnlockedHole {
    fn parse(name: &str) -> Result<UnlockedHole, String> {
        one_of(name)
    }
}

/// A `records` grep: the record syntax of its data, the keys it reads, and what it asks besides its patterns.
#[derive(Debug, Clone)]
pub struct Records {
    /// The syntax.
    pub syntax: RecordSyntax,
    /// The record keys read; empty: every one.
    pub key: Vec<String>,
    /// Records count only after this one.
    pub after: Option<RecordAfter>,
    /// The installs reported.
    pub installs: Option<Installs>,
}

/// The record syntax a data gives (`data/<name>.yaml`, 04.38).
#[derive(Debug, Clone, Deserialize)]
pub struct RecordSyntax {
    /// A line it matches goes on on the next one.
    pub continued: Option<Pattern>,
    /// A line it matches is a comment.
    pub comment: Option<Pattern>,
    /// The head that starts a record; its first group is the record's key.
    pub head: Pattern,
    /// The key that starts a stage.
    pub stage: Option<String>,
}

impl RecordSyntax {
    /// The syntax a data's entries give.
    pub(crate) fn of(entries: &BTreeMap<String, Value>) -> Result<RecordSyntax, String> {
        let map: serde_json::Map<String, Value> = entries.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        serde_json::from_value(Value::Object(map)).map_err(|e| format!("its record syntax: {e}"))
    }
}
