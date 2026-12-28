//! A `grep` enforcement (spec 04.30–04.40): a pattern compiled at load (a table's once for each row its entry selects),
//! asked of each line or of each logical record whose syntax a data gives; or the installs of a file's commands.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use forge_core::holes;
use forge_core::lines::{Traced, logical};
use forge_core::pattern::Captures;
use forge_core::template::{Hole, Template};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::model::file_set::EntryFiles;
use crate::model::items::Ratchet;
use crate::model::values::Pattern;

/// A `grep` enforcement.
#[derive(Debug, Clone)]
pub struct Grep {
    /// The files it is about.
    pub of: EntryFiles,
    /// What it asks of the number of matches; `None`: that there is none.
    pub mode: Option<Ratchet>,
    /// What it looks for.
    pub looks_for: LooksFor,
    /// The logical records it reads; `None`: the lines.
    pub records: Option<Records>,
}

/// What a grep looks for.
#[derive(Debug, Clone)]
pub enum LooksFor {
    /// A pattern: as it is written, or once for each row its entry selects.
    Patterns(Vec<GrepPattern>),
    /// The commands that install (04.40).
    Installs(InstallKind, Option<Template<InstallHole>>),
}

/// A pattern (04.33–04.36), compiled for the row it was written for.
#[derive(Debug, Clone)]
pub struct GrepPattern {
    /// The pattern.
    pub pattern: Pattern,
    /// Its message; absent: the rule's description.
    pub says: Option<Template<SaysHole>>,
    /// The row of the table it was written for.
    pub(crate) row: Row,
    /// The matches it leaves out.
    pub(crate) unless_key: Option<UnlessKey>,
}

/// A row of a table: its key and its scalar fields, as text.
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
pub enum SaysHole {
    /// `{key}`: the row's key.
    Key,
    /// `{<n>}`: a group of the match.
    Group(usize),
    /// `{<field>}`: a field of the row.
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
    /// The message of the match `caps`; `None` without `says`.
    pub fn message(&self, caps: &Captures<'_>) -> Option<String> {
        let says = self.says.as_ref()?;
        Some(says.fill(|hole| match hole {
            SaysHole::Key => Cow::Borrowed(self.row.key.as_str()),
            SaysHole::Group(n) => Cow::Owned(caps.get(*n).map_or("", |m| m.as_str()).to_owned()),
            SaysHole::Field(field) => Cow::Borrowed(&self.row.fields[field]),
        }))
    }

    /// Where the match `caps` stands in its text: at the last group its message names, else where it starts.
    pub fn place(&self, caps: &Captures<'_>) -> usize {
        let named = self.says.iter().flat_map(Template::holes).filter_map(|hole| match hole {
            SaysHole::Group(n) => caps.get(*n),
            SaysHole::Key | SaysHole::Field(_) => None,
        });
        named.map(|m| m.start()).max().or(caps.get(0).map(|m| m.start())).unwrap_or(0)
    }

    /// Whether `unless_key` leaves the match `caps` out (04.36).
    pub fn leaves_out(&self, caps: &Captures<'_>) -> bool {
        self.unless_key.as_ref().is_some_and(|u| caps.get(u.group).is_some_and(|m| u.keys.contains(m.as_str())))
    }
}

/// Which installs are reported (04.40).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::fields::words)]
pub enum InstallKind {
    /// The record's first install of the project's dependencies.
    Any,
    /// An install that does not take the lock as it is.
    Unlocked,
    /// An install of packages the command names.
    Packages,
}

holes! {
    /// What the message of an install holds.
    pub InstallHole {
        /// The command.
        Command,
        /// The form of it that takes the lock (`unlocked` alone).
        Locked,
    }
}

/// The logical records a grep reads.
#[derive(Debug, Clone)]
pub struct Records {
    /// How they are written.
    pub syntax: RecordSyntax,
    /// Records count only after one that matches this, in their stage.
    pub after: Option<Pattern>,
}

/// The record syntax a data gives (`data/<name>.yaml`, 04.38).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordSyntax {
    /// A line it matches goes on on the next one.
    pub continued: Option<Pattern>,
    /// A line it matches is a comment.
    pub comment: Option<Pattern>,
    /// The head that starts a record; its first group is the record's key.
    pub head: Pattern,
    /// The key that starts a stage.
    pub stage: Option<String>,
    /// The key whose records are commands (`installs`).
    pub commands: Option<String>,
}

/// A logical record.
pub struct Record {
    /// Its text, continued lines joined.
    pub text: Traced,
    /// Its key.
    pub key: String,
    /// Where what follows its head starts.
    pub body: usize,
}

impl Record {
    /// Whether its key is `key`, in any case.
    pub fn is(&self, key: Option<&str>) -> bool {
        key.is_some_and(|key| key.eq_ignore_ascii_case(&self.key))
    }
}

impl RecordSyntax {
    /// The records of `text`; a line that starts none is left out.
    pub fn records(&self, text: &str) -> Vec<Record> {
        let comment = |l: &str| self.comment.as_ref().is_some_and(|c| c.is_match(l));
        let record = |text: Traced| {
            let head = self.head.captures(&text.text)?;
            let key = head.get(1).map_or("", |m| m.as_str()).to_owned();
            let body = head.get(0).map_or(0, |m| m.end());
            Some(Record { key, body, text })
        };
        logical(text, comment, |l| Some(self.continued.as_ref()?.find(l)?.start()))
            .into_iter()
            .filter_map(record)
            .collect()
    }

    /// The syntax a data's entries give.
    pub(crate) fn of(entries: &BTreeMap<String, Value>) -> Result<RecordSyntax, String> {
        let map: serde_json::Map<String, Value> = entries.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        serde_json::from_value(Value::Object(map)).map_err(|e| format!("its record syntax: {e}"))
    }
}
