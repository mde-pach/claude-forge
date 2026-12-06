//! A `grep` enforcement (spec 04.30–04.42): line patterns, written directly or rendered for each record of a data
//! table, or read over logical records whose syntax a data gives.

use std::collections::BTreeMap;

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::ids::DataName;
use crate::model::items::PatternMode;
use crate::model::values::Pattern;

/// A `grep` enforcement.
#[derive(Debug, Clone)]
pub struct Grep {
    /// What it counts.
    pub mode: PatternMode,
    /// The one pattern written directly (`pattern`).
    pub pattern: Option<String>,
    /// The patterns written as entries (`patterns`).
    pub patterns: Vec<GrepPattern>,
    /// The patterns ignore case.
    pub ignore_case: bool,
    /// Prose files are left out (`prose: true`).
    pub prose: bool,
    /// The finding's message; absent: the rule's description.
    pub says: Option<String>,
    /// The data table its entries' patterns are rendered for (`table`), checked to exist.
    pub table: Option<DataName>,
    /// The logical records it reads (`records`).
    pub records: Option<Records>,
}

/// One `patterns` entry (04.33–04.36).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GrepPattern {
    /// The pattern; with `rows`, `{key}` and `{<field>}` of each selected record are filled in.
    pub pattern: String,
    /// The records of the table it is rendered for.
    pub rows: Option<IndexMap<String, RowTest>>,
    /// Its message.
    pub says: Option<String>,
    /// A group whose match leaves the finding out.
    pub unless: Option<GrepUnless>,
    /// The group whose position is the finding's.
    pub at: Option<u32>,
}

/// A record selector: a value (equal), a list (one of them), `{present: bool}`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum RowTest {
    /// The field is present, or absent.
    Present(RowPresent),
    /// The field is one of these.
    OneOf(Vec<Value>),
    /// The field is this.
    Equals(Value),
}

/// `{present: bool}`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RowPresent {
    /// Whether the field is present.
    pub present: bool,
}

/// Whether a record's fields pass every test of `rows` (04.34).
pub fn selects(rows: &IndexMap<String, RowTest>, fields: &Value) -> bool {
    rows.iter().all(|(field, test)| {
        let v = fields.get(field).unwrap_or(&Value::Null);
        match test {
            RowTest::Present(p) => p.present != v.is_null(),
            RowTest::OneOf(items) => items.contains(v),
            RowTest::Equals(other) => other == v,
        }
    })
}

/// An entry's `unless` (04.36): the finding is left out when its group matches `matches`, or is the key of a
/// record `rows` selects.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GrepUnless {
    /// The group.
    pub group: u32,
    /// A pattern the group matches.
    pub matches: Option<String>,
    /// The records whose keys the group may be.
    pub rows: Option<IndexMap<String, RowTest>>,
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

/// Which installs `installs` reports (04.40).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(transform = crate::wire::words)]
pub enum InstallsWhich {
    /// The record's first install of the project's dependencies.
    Any,
    /// Each install that does not take the lock as it is.
    Unlocked,
}

/// `installs: {which, says}` (04.40).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Installs {
    /// Which installs.
    pub which: InstallsWhich,
    /// The message of each kind of finding.
    pub says: IndexMap<String, String>,
}

/// A `records` grep: the record syntax of its data, the keys it reads, and what it asks besides its patterns.
#[derive(Debug, Clone)]
pub struct Records {
    /// The data giving the syntax.
    pub data: DataName,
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
