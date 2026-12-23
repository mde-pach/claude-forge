//! The `keys` operations (04 Formats): the comparisons of a changed file with its base copy (04.51, 04.52), the
//! requirements asked of each side (04.53, 04.128).

mod entries;
mod requirements;
mod values;
mod versions;

use std::collections::BTreeMap;

use forge_packs::model::keys::{KeyAssert, KeyIf, KeyWord};
use forge_packs::model::values::DataFormat;
use serde_json::Value;

use forge_core::keypath::{KeyPath, Match, Segments, text};

pub(crate) use self::entries::{coverage, entries_hits};
pub(crate) use self::requirements::{at_least, contains_any, in_set, presence, set_names};
pub(crate) use self::values::{Way, loosened, switched, unchanged};
pub(crate) use self::versions::{same_major, satisfies, version_at_least};

/// The assertion's first key path's first alternative, as findings name an unset key.
fn first_key(a: &KeyAssert) -> KeyPath {
    a.keys.first().map(KeyPath::first).unwrap_or_default()
}

/// A file read on one side.
#[derive(Debug, Clone)]
pub(crate) struct Loaded {
    /// Repository-relative.
    pub(crate) path: String,
    pub(crate) format: DataFormat,
    /// The table holding the settings.
    pub(crate) table: Option<Segments>,
    pub(crate) text: Option<String>,
    /// The settings (its table; `Null` when the table is absent); `None`: the file is absent or does not parse.
    pub(crate) doc: Option<Value>,
    pub(crate) error: Option<String>,
}

impl Loaded {
    /// What `{table}` says: `tool.ruff.`, an INI file's `[pytest] ` (its section, the table's one key: 04.50 refuses
    /// more at load), or nothing.
    pub(crate) fn shown_table(&self) -> String {
        match (&self.table, self.format) {
            (None, _) => String::new(),
            (Some(t), DataFormat::Ini) => format!("[{}] ", t.segments().first().map_or("", String::as_str)),
            (Some(t), _) => format!("{t}."),
        }
    }
}

/// One finding before it is written: what its message's placeholders hold, and where in the file it is.
#[derive(Debug, Clone, Default)]
pub(crate) struct Hit {
    pub(crate) vars: BTreeMap<KeyWord, String>,
    pub(crate) caps: Vec<String>,
    /// The entry it is about: what the agent reads, and its value.
    pub(crate) entry: Option<(String, Value)>,
    /// Where its keys are in the file's settings, the first one found giving its line.
    pub(crate) at: Vec<Segments>,
    /// It is about a key the file lacks.
    pub(crate) lacking: bool,
}

impl Hit {
    pub(crate) fn of(m: &Match, l: &Loaded) -> Hit {
        let key = format!("{}{}", l.shown_table(), m.path());
        Hit { caps: m.caps.clone(), at: vec![m.place.clone()], ..Hit::default() }.var(KeyWord::Key, key)
    }

    fn named(l: &Loaded, key: &KeyPath) -> Hit {
        let at = key.literal().into_iter().collect();
        Hit { at, lacking: true, ..Hit::default() }.var(KeyWord::Key, format!("{}{key}", l.shown_table()))
    }

    fn var(mut self, word: KeyWord, v: impl Into<String>) -> Hit {
        self.vars.insert(word, v.into());
        self
    }

    fn entry(self, shown: &str, v: &Value) -> Hit {
        Hit { entry: Some((shown.to_owned(), v.clone())), ..self }
    }
}

/// What a requirement found failing: what it is about (for the base to fail it too), the hit, and the other file
/// it read (a finding about two files is placed in the one the change touched).
pub(crate) type Failing = (String, Hit, Option<String>);

/// Every match of `ps` in `doc`, with its path's index.
fn all_matches(ps: &[KeyPath], doc: &Value) -> Vec<(usize, Match)> {
    ps.iter().enumerate().flat_map(|(i, p)| p.matches(doc).into_iter().map(move |m| (i, m))).collect()
}

/// A value read at the assertion's `object_key` when it is a map that has it.
fn read<'v>(a: &KeyAssert, v: &'v Value) -> &'v Value {
    match (&a.entries.object_key, v) {
        (Some(k), Value::Object(o)) => o.get(k).unwrap_or(v),
        _ => v,
    }
}

/// Matches of both sides paired by path and wildcards: (base, now).
type Pair = (Option<Match>, Option<Match>);

fn pairs(a: &KeyAssert, b: &Value, n: &Value) -> Vec<Pair> {
    let mut out: Vec<(usize, Vec<String>, Pair)> = Vec::new();
    for (i, m) in all_matches(&a.keys, b) {
        out.push((i, m.caps.clone(), (Some(m), None)));
    }
    for (i, m) in all_matches(&a.keys, n) {
        match out.iter_mut().find(|(j, c, p)| *j == i && *c == m.caps && p.1.is_none()) {
            Some(x) => x.2.1 = Some(m),
            None => out.push((i, m.caps.clone(), (None, Some(m)))),
        }
    }
    out.into_iter().map(|(_, _, p)| p).collect()
}

/// Whether the document's key has one of `any` (`if`).
pub(crate) fn has_any(c: &KeyIf, doc: &Value) -> bool {
    c.key.matches(doc).iter().any(|m| texts(&m.value).iter().any(|i| c.any.contains(i)))
}

/// The texts a value holds: a list's items, a map's keys, a scalar.
fn texts(v: &Value) -> Vec<String> {
    match v {
        Value::Array(a) => a.iter().map(text).collect(),
        Value::Object(o) => o.keys().cloned().collect(),
        Value::Null => Vec::new(),
        v => vec![text(v)],
    }
}

/// What `path` reaches in an entry, its texts joined by spaces (`{entry.<path>}`).
pub(crate) fn texts_at(path: &KeyPath, entry: &Value) -> String {
    path.matches(entry).iter().flat_map(|m| texts(&m.value)).collect::<Vec<_>>().join(" ")
}
