//! The entries of values (04.51): what a value holds as entries, and those one document has and another lacks.

use forge_core::keypath::{Match, text};
use forge_packs::model::settings::{Check, Cut, Entries, SettingWord};
use forge_packs::model::value_at::all_matches;
use serde_json::Value;

use super::hit::{Hit, show};
use super::tree::Loaded;

/// An entry: what it is compared as, what the agent reads, its value.
pub(super) struct Entry {
    pub(super) key: String,
    shown: String,
    value: Value,
}

/// `s` cut at commas; an option keeps its name (`--name=a,b` is `--name=a` and `--name=b`).
fn commas(s: &str) -> Vec<String> {
    let (name, values) = match s.split_once('=') {
        Some((name, values)) if name.starts_with('-') && !name.contains(',') => (format!("{name}="), values),
        _ => (String::new(), s),
    };
    values.split(',').map(str::trim).filter(|v| !v.is_empty()).map(|v| format!("{name}{v}")).collect()
}

/// A text cut as the check says, one cut after the other.
pub(super) fn cut(cuts: &[Cut], s: &str) -> Vec<String> {
    cuts.iter().fold(vec![s.to_owned()], |parts, cut| {
        let each = |s: &String| -> Vec<String> {
            match cut {
                Cut::Words => s.split_whitespace().map(str::to_owned).collect(),
                Cut::Lines => s.lines().map(|l| l.trim().replace(' ', "")).filter(|l| !l.is_empty()).collect(),
                Cut::Commas => commas(s),
                Cut::Matches => vec![s.clone()], // `entries` finds its pieces in the whole value
            }
        };
        parts.iter().flat_map(each).collect()
    })
}

/// The entries a value holds: a list's items and a text, cut, a map's keys, a number or a boolean.
fn written(cuts: &[Cut], v: &Value) -> Vec<(String, Value)> {
    let texts =
        |s: &str| -> Vec<(String, Value)> { cut(cuts, s).into_iter().map(|s| (s.clone(), Value::String(s))).collect() };
    match v {
        Value::Null => Vec::new(),
        Value::Array(items) => items
            .iter()
            .flat_map(|i| match i {
                Value::String(s) => texts(s),
                Value::Object(_) | Value::Array(_) => vec![(i.to_string(), i.clone())],
                other => vec![(text(other), other.clone())],
            })
            .collect(),
        Value::Object(o) => o.keys().map(|k| (k.clone(), Value::String(k.clone()))).collect(),
        Value::String(s) => texts(s),
        other => vec![(text(other), other.clone())],
    }
}

/// Whether an entry counts: one of `only` matches it, and it is none of `except`.
fn counts(e: &Entries, entry: &str) -> bool {
    (e.only.is_empty() || e.only.iter().any(|p| p.is_match(entry))) && !e.except.iter().any(|x| x == entry)
}

/// The entries of a value that count, each once.
pub(super) fn entries(e: &Entries, v: &Value) -> Vec<Entry> {
    let raw = if e.cuts == [Cut::Matches] {
        let whole = text(v);
        let found = e.only.iter().flat_map(|p| p.find_iter(&whole)).map(|m| m.as_str().trim().to_owned());
        found.filter(|s| !e.except.contains(s)).map(|s| (s.clone(), Value::String(s))).collect()
    } else {
        let mut raw = written(&e.cuts, v);
        raw.retain(|(s, _)| counts(e, s));
        raw
    };
    let mut out: Vec<Entry> = Vec::new();
    for (key, value) in raw {
        if out.iter().all(|e| e.key != key) {
            let shown = if value.is_object() { "{…}".to_owned() } else { key.clone() };
            out.push(Entry { key, shown, value });
        }
    }
    out
}

/// Which of two documents has what a hit is about: the change's, or its base's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Way {
    /// An entry the change added.
    Added,
    /// One it removed.
    Removed,
}

/// The entries that `to` has and `from` lacks, of those `covered` holds for; `l` is the file they are said about. A
/// path that ends in a wildcard has its matches as entries, each named by what the wildcard matched, unless a text is
/// cut.
pub(super) fn gained(
    c: &Check,
    (from, to): (&Value, &Value),
    l: &Loaded,
    way: Way,
    covered: impl Fn(&str) -> bool,
) -> Vec<Hit> {
    let had = all_matches(&c.keys, from);
    let change = |h: Hit, value: String| {
        let (before, after) = match way {
            Way::Added => ("unset".to_owned(), value),
            Way::Removed => (value, "unset".to_owned()),
        };
        h.var(SettingWord::Before, before).var(SettingWord::After, after)
    };
    let mut out = Vec::new();
    for (i, m) in all_matches(&c.keys, to) {
        let had: Option<&Match> = had.iter().find(|(j, x)| *j == i && x.caps == m.caps).map(|(_, x)| x);
        if c.entries.cuts.is_empty() && c.keys[i].ends_wild() {
            let name = m.caps.last().map_or("", String::as_str);
            if had.is_none() && counts(&c.entries, name) && covered(name) {
                out.push(change(Hit::of(&m, l).entry(name, &m.value), show(Some(value_at(c, &m.value)))));
            }
            continue;
        }
        let had = had.map(|x| entries(&c.entries, &x.value)).unwrap_or_default();
        let new = entries(&c.entries, &m.value).into_iter().filter(|e| had.iter().all(|h| h.key != e.key));
        out.extend(new.filter(|e| covered(&e.key)).map(|e| change(Hit::of(&m, l).entry(&e.shown, &e.value), e.shown)));
    }
    out
}

/// A value, read at the check's `value_at` when it is a map that has it.
pub(super) fn value_at<'v>(c: &Check, v: &'v Value) -> &'v Value {
    match (&c.value_at, v) {
        (Some(k), Value::Object(o)) => o.get(k).unwrap_or(v),
        _ => v,
    }
}
