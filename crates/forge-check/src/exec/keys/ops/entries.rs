//! The entries of values (04.51): what a value holds as entries, and the comparisons that count them:
//! `no-new-entries`, `no-removed-entries`, `coverage-by-prefix`.

use forge_packs::model::keys::{By, KeyAssert, KeyWord, NewEntries, Split};
use forge_packs::model::values::Pattern;
use serde_json::Value;

use forge_core::keypath::{KeyPath, Match, text};

use super::super::doc::show;
use super::{Hit, Loaded, all_matches, read};

/// An entry: what it is compared as, what the agent reads, its value.
pub(super) struct Entry {
    pub(super) key: String,
    pub(super) shown: String,
    pub(super) value: Value,
}

/// A raw entry: its text and its value.
type Raw = (String, Value);

/// A text as an entry.
fn string(x: String) -> Raw {
    (x.clone(), Value::String(x))
}

fn words(s: &str, value_flags: &[String]) -> Vec<String> {
    let w: Vec<&str> = s.split_whitespace().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < w.len() {
        if value_flags.iter().any(|f| f == w[i]) && i + 1 < w.len() {
            out.push(format!("{} {}", w[i], w[i + 1]));
            i += 2;
        } else {
            out.push(w[i].to_owned());
            i += 1;
        }
    }
    out
}

fn split_text(a: &KeyAssert, s: &str) -> Vec<Raw> {
    let parts = |sep: &str| s.split(sep).map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect();
    let split = match &a.entries.split {
        None => vec![s.to_owned()],
        Some(Split::Words) => words(s, &a.entries.value_flags),
        Some(Split::Lines) => parts("\n"),
        Some(Split::On(sep)) => parts(sep),
    };
    split.into_iter().map(string).collect()
}

/// The entries a value holds as written: a list's items (a text item split), a map's keys, a text split, a scalar.
fn written(a: &KeyAssert, v: &Value) -> Vec<Raw> {
    let item = |i: &Value| match i {
        Value::String(s) => split_text(a, s),
        Value::Object(_) | Value::Array(_) => vec![(i.to_string(), i.clone())],
        other => vec![(text(other), other.clone())],
    };
    match v {
        Value::Null => Vec::new(),
        Value::Array(items) => items.iter().flat_map(item).collect(),
        Value::Object(o) => o.keys().cloned().map(string).collect(),
        Value::String(s) => split_text(a, s),
        other => vec![(text(other), other.clone())],
    }
}

/// The entries the assertion's patterns capture in a value's text (each its first group, else its match).
fn captured(a: &KeyAssert, v: &Value) -> Vec<Raw> {
    let s = text(v);
    let found = |p: &Pattern| -> Vec<Raw> { p.firsts_or_wholes(&s).map(|x| string(x.trim().to_owned())).collect() };
    a.entries.patterns.iter().flat_map(found).collect()
}

/// An entry as `matching` keeps it: what its group captured, else the whole entry; `None` when it does not match.
fn matching(r: &Pattern, (s, v): Raw) -> Option<Raw> {
    let c = r.captures(&s)?;
    Some(match c.get(1) {
        Some(m) => string(m.as_str().to_owned()),
        None => (s, v),
    })
}

/// A text entry split on `each`.
fn each(sep: &str, (s, v): Raw) -> Vec<Raw> {
    if !v.is_string() {
        return vec![(s, v)];
    }
    s.split(sep).map(str::trim).filter(|x| !x.is_empty()).map(|x| string(x.to_owned())).collect()
}

/// The entries of a value, as the assertion reads them, each once.
pub(super) fn entries(a: &KeyAssert, v: Option<&Value>) -> Vec<Entry> {
    let Some(v) = v else { return Vec::new() };
    let mut raw = if a.entries.patterns.is_empty() { written(a, v) } else { captured(a, v) };
    if let Some(r) = &a.entries.matching {
        raw = raw.into_iter().filter_map(|e| matching(r, e)).collect();
    }
    if let Some(sep) = &a.entries.each {
        raw = raw.into_iter().flat_map(|e| each(sep, e)).collect();
    }
    // a value the allowlist holds is not an entry the comparisons count
    if let Some(r) = &a.entries.allowed {
        raw.retain(|(s, _)| !r.is_match(s));
    }
    let mut out: Vec<Entry> = Vec::new();
    for (s, value) in raw {
        let key = if a.entries.ignore_space { s.replace(' ', "") } else { s };
        if out.iter().all(|e| e.key != key) {
            let shown = if value.is_object() { "{…}".to_owned() } else { key.clone() };
            out.push(Entry { key, shown, value });
        }
    }
    out
}

/// Whether the assertion compares matches (a path ending in a wildcard, nothing splitting their values) rather than
/// the entries of values.
fn by_match(a: &KeyAssert, p: &KeyPath) -> bool {
    p.ends_wild() && a.entries.whole()
}

/// Whether an entry counts: with `by` on a new entry, only what the base's selection covered.
fn counted<'n>(a: &KeyAssert, from: &Value, new: Option<&'n NewEntries>) -> impl Fn(&str) -> bool + 'n {
    let selected: Option<Vec<String>> = new.and_then(|n| n.by.by.as_ref().map(|by| (n, by))).map(|(n, by)| {
        let set: Vec<String> =
            all_matches(by, from).iter().flat_map(|(_, m)| entries(a, Some(&m.value))).map(|e| e.key).collect();
        if set.is_empty() { n.by_default.clone() } else { set }
    });
    let all = new.and_then(|n| n.by.all.as_deref());
    move |entry: &str| {
        selected.as_ref().is_none_or(|sel| sel.iter().any(|s| all == Some(s.as_str()) || entry.starts_with(s.as_str())))
    }
}

/// The hit of a match that is new (`added`) or removed: its entry, its value before and after.
fn match_hit(a: &KeyAssert, m: &Match, l: &Loaded, added: bool) -> Hit {
    let entry = m.caps.last().cloned().unwrap_or_default();
    let value = show(Some(read(a, &m.value)));
    let (before, after) = if added { ("unset".to_owned(), value) } else { (value, "unset".to_owned()) };
    Hit::of(m, l).entry(&entry, &m.value).var(KeyWord::Before, before).var(KeyWord::After, after)
}

/// The entries `to` has and `from` has not (`no-new-entries` from base to now, with its parameters `new`; reversed,
/// without them, what was removed). `l` is the file the hits are said about.
pub(crate) fn entries_hits(
    a: &KeyAssert,
    (from, to): (&Value, &Value),
    l: &Loaded,
    new: Option<&NewEntries>,
) -> Vec<Hit> {
    let counts = counted(a, from, new);
    let values_matching = new.and_then(|n| n.values_matching.as_ref());
    // with `values_matching`, an entry is new when its value newly matches: one the base held with a value that did
    // not match is new too
    let matches = |m: &Match| values_matching.is_none_or(|vm| vm.is_match(&text(read(a, &m.value))));
    let bm = all_matches(&a.keys, from);
    let mut out = Vec::new();
    for (i, m) in all_matches(&a.keys, to) {
        let had = bm.iter().find(|(j, x)| *j == i && x.caps == m.caps).map(|(_, x)| x);
        if by_match(a, &a.keys[i]) {
            let counted = counts(&text(read(a, &m.value))) || counts(m.caps.last().map_or("", |c| c));
            if !had.is_some_and(matches) && counted && matches(&m) {
                out.push(match_hit(a, &m, l, new.is_some()));
            }
            continue;
        }
        let had = entries(a, had.map(|x| &x.value));
        let fresh = entries(a, Some(&m.value)).into_iter().filter(|e| had.iter().all(|h| h.key != e.key));
        out.extend(fresh.filter(|e| counts(&e.key)).map(|e| {
            let unset = || "unset".to_owned();
            let (before, after) = if new.is_some() { (unset(), e.shown.clone()) } else { (e.shown.clone(), unset()) };
            Hit::of(&m, l).entry(&e.shown, &e.value).var(KeyWord::Before, before).var(KeyWord::After, after)
        }));
    }
    out
}

/// `coverage-by-prefix`: each base entry no entry of `by` (or of the key itself) covers now.
pub(crate) fn coverage(a: &KeyAssert, by: &By, b: &Value, n: &Value, l: &Loaded) -> Vec<Hit> {
    let keys = by.by.as_deref().unwrap_or(&a.keys);
    let now: Vec<Entry> = all_matches(keys, n).iter().flat_map(|(_, m)| entries(a, Some(&m.value))).collect();
    let covered =
        |e: &str| now.iter().any(|s| by.all.as_deref() == Some(s.key.as_str()) || e.starts_with(s.key.as_str()));
    let mut out = Vec::new();
    for (_, m) in all_matches(&a.keys, b) {
        for e in entries(a, Some(&m.value)) {
            if !covered(&e.key) {
                out.push(Hit::of(&m, l).entry(&e.shown, &e.value));
            }
        }
    }
    out
}
