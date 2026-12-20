//! The `keys` operations (04 Formats): the comparisons of a changed file with its base copy (04.51, 04.52), the
//! requirements asked of each side (04.53, 04.128), and the finding's message with its placeholders.

mod entries;
mod requirements;
mod values;
mod versions;

use std::collections::BTreeMap;

use forge_packs::model::keys::{EntryRead, KeyAssert, KeyIf};
use forge_packs::model::values::DataFormat;
use serde_json::Value;

use forge_core::keypath::{KeyPath, Match, text};

pub(crate) use self::entries::{coverage, entries_hits};
pub(crate) use self::requirements::{at_least, contains_any, in_set, presence, set_names};
pub(crate) use self::values::{Way, loosened, switched, unchanged};
pub(crate) use self::versions::{same_major, satisfies, version_at_least};

/// An assertion ready to judge: its key paths, its message and how it reads entries.
#[derive(Debug, Clone)]
pub(crate) struct Assertion<'k> {
    /// The assertion as the rule gives it.
    pub(crate) k: &'k KeyAssert,
    pub(crate) keys: &'k [KeyPath],
    pub(crate) says: &'k str,
    pub(crate) e: &'k EntryRead,
}

impl Assertion<'_> {
    /// The first key path's first alternative, as findings name an unset key.
    fn first_key(&self) -> KeyPath {
        self.keys.first().map(KeyPath::first).unwrap_or_default()
    }
}

/// A file read on one side.
#[derive(Debug, Clone)]
pub(crate) struct Loaded {
    /// Repository-relative.
    pub(crate) path: String,
    pub(crate) format: DataFormat,
    /// What `{table}` says.
    pub(crate) table: String,
    pub(crate) text: Option<String>,
    /// The settings (its table; `Null` when the table is absent); `None`: the file is absent or does not parse.
    pub(crate) doc: Option<Value>,
    pub(crate) error: Option<String>,
}

/// One finding before it is written: what the message's placeholders hold, and the names to find its line by.
#[derive(Debug, Clone, Default)]
pub(crate) struct Hit {
    pub(crate) vars: BTreeMap<String, String>,
    pub(crate) caps: Vec<String>,
    pub(crate) entry: Option<Value>,
    /// Names to find its line by, most precise first: (name, a list item).
    pub(crate) at: Vec<(String, bool)>,
}

impl Hit {
    pub(crate) fn of(m: &Match, l: &Loaded) -> Hit {
        let mut h = Hit { caps: m.caps.clone(), ..Hit::default() };
        h.vars.insert("key".into(), format!("{}{}", l.table, m.path()));
        h.at = m.keys.iter().rev().map(|k| (k.clone(), false)).collect();
        h
    }

    fn named(l: &Loaded, key: &KeyPath) -> Hit {
        let mut h = Hit::default();
        h.vars.insert("key".into(), format!("{}{key}", l.table));
        // its last segment, when that names a key, finds its line
        let last = key.depth().and_then(|n| key.split_at(n.checked_sub(1)?)).and_then(|(_, last)| last.literal());
        h.at = last.iter().flat_map(|s| s.segments()).map(|n| (n.clone(), false)).collect();
        h
    }

    fn var(mut self, k: &str, v: impl Into<String>) -> Hit {
        self.vars.insert(k.into(), v.into());
        self
    }

    fn entry(mut self, shown: &str, v: &Value) -> Hit {
        self.vars.insert("entry".into(), shown.to_owned());
        self.entry = Some(v.clone());
        self.at.insert(0, (shown.to_owned(), true));
        self.at.insert(1, (shown.to_owned(), false));
        self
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
fn read<'v>(a: &Assertion<'_>, v: &'v Value) -> &'v Value {
    match (&a.e.object_key, v) {
        (Some(k), Value::Object(o)) => o.get(k).unwrap_or(v),
        _ => v,
    }
}

/// Matches of both sides paired by path and wildcards: (base, now).
type Pair = (Option<Match>, Option<Match>);

fn pairs(a: &Assertion<'_>, b: &Value, n: &Value) -> Vec<Pair> {
    let mut out: Vec<(usize, Vec<String>, Pair)> = Vec::new();
    for (i, m) in all_matches(a.keys, b) {
        out.push((i, m.caps.clone(), (Some(m), None)));
    }
    for (i, m) in all_matches(a.keys, n) {
        match out.iter_mut().find(|(j, c, p)| *j == i && *c == m.caps && p.1.is_none()) {
            Some(x) => x.2.1 = Some(m),
            None => out.push((i, m.caps.clone(), (None, Some(m)))),
        }
    }
    out.into_iter().map(|(_, _, p)| p).collect()
}

/// Whether the document's key has one of `any` (`if`).
pub(crate) fn has_any(c: &KeyIf, doc: &Value) -> bool {
    c.key.matches(doc).iter().any(|m| {
        let items: Vec<String> = match &m.value {
            Value::Array(a) => a.iter().map(text).collect(),
            Value::Object(o) => o.keys().cloned().collect(),
            v => vec![text(v)],
        };
        items.iter().any(|i| c.any.contains(i))
    })
}

// ---------------------------------------------------------------- messages

/// The entry a finding is about, and the key paths its message's `{entry.<path>}` placeholders read (parsed at
/// load).
pub(crate) type EntryOf<'a> = (Option<&'a Value>, &'a BTreeMap<String, KeyPath>);

/// `says` with its placeholders filled: the variables, `{1}`… (the wildcards' matches) and `{entry.<path>}` (a key
/// of the entry, its texts joined by spaces); an unknown placeholder stays as written.
pub(crate) fn render(says: &str, vars: &BTreeMap<String, String>, caps: &[String], entry: EntryOf<'_>) -> String {
    forge_core::template::render(says, |n| fill(n, vars, caps, entry))
}

fn fill(name: &str, vars: &BTreeMap<String, String>, caps: &[String], (entry, paths): EntryOf<'_>) -> Option<String> {
    if let Ok(i) = name.parse::<usize>() {
        return Some(caps.get(i.wrapping_sub(1)).cloned().unwrap_or_default());
    }
    if let Some(path) = name.strip_prefix("entry.").and_then(|p| paths.get(p)) {
        let Some(e) = entry else {
            return Some(String::new());
        };
        let texts: Vec<String> = path
            .matches(e)
            .iter()
            .flat_map(|m| match &m.value {
                Value::Array(a) => a.iter().map(text).collect::<Vec<_>>(),
                v => vec![text(v)],
            })
            .collect();
        return Some(texts.join(" "));
    }
    vars.get(name).cloned()
}
