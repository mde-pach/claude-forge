//! The requirements on values (04.53, 04.128): `at-least`, `contains-any`, `present`, `in-set`.

use std::collections::BTreeMap;

use forge_packs::model::keys::{AtLeast, DAY, HOUR, KeyAssert, KeySet, KeySetKey, KeyWord, duration};
use serde_json::Value;

use forge_core::keypath::{KeyPath, Match, text};

use super::super::doc::show;
use super::entries::entries;
use super::{Failing, Hit, Loaded, all_matches, first_key, has_any, texts};

/// "3 days", "36 hours", "90 seconds".
fn duration_words(secs: u64) -> String {
    let plural = |n: u64, w: &str| format!("{n} {w}{}", if n == 1 { "" } else { "s" });
    if secs.is_multiple_of(DAY) {
        plural(secs / DAY, "day")
    } else if secs.is_multiple_of(HOUR) {
        plural(secs / HOUR, "hour")
    } else {
        plural(secs, "second")
    }
}

/// `at-least`: a duration below `at_least`, or unset.
pub(crate) fn at_least(a: &KeyAssert, p: &AtLeast, doc: &Value, l: &Loaded) -> Vec<Failing> {
    let want_secs = p.seconds;
    let m = all_matches(&a.keys, doc).into_iter().next();
    let value = m.as_ref().map(|(_, m)| m.value.clone());
    #[expect(clippy::cast_precision_loss, reason = "seconds of a duration")]
    let unit = p.unit.map(|u| u.seconds() as f64);
    let secs = value.as_ref().and_then(|v| match v {
        Value::Number(n) => n.as_f64().and_then(|n| unit.map(|u| n * u)),
        Value::String(s) => match s.trim().parse::<f64>() {
            Ok(n) => unit.map(|u| n * u),
            Err(_) if p.durations => duration(s),
            Err(_) => None,
        },
        _ => None,
    });
    #[expect(clippy::cast_precision_loss, reason = "seconds of a duration")]
    let (ok, want, words) = match p.unit {
        Some(u) => {
            let per = u.seconds();
            let want = want_secs.div_ceil(per).max(1);
            (secs.is_some_and(|s| s / per as f64 >= want as f64), want.to_string(), duration_words(want * per))
        }
        None => (secs.is_some_and(|s| s >= want_secs as f64), duration_words(want_secs), duration_words(want_secs)),
    };
    if ok {
        return Vec::new();
    }
    let key = first_key(a);
    let h = match &m {
        Some((_, m)) => Hit::of(m, l),
        None => Hit::named(l, &key),
    };
    vec![(
        key.to_string(),
        h.var(KeyWord::Value, show(value.as_ref())).var(KeyWord::Want, want).var(KeyWord::Duration, words),
        None,
    )]
}

/// `contains-any`: a list holding none of `values`.
pub(crate) fn contains_any(a: &KeyAssert, values: &[String], doc: &Value, l: &Loaded) -> Vec<Failing> {
    let m = all_matches(&a.keys, doc).into_iter().next();
    let have = entries(a, m.as_ref().map(|(_, m)| &m.value));
    let norm = |s: &str| {
        if a.entries.ignore_space { s.replace(' ', "") } else { s.to_owned() }
    };
    if have.iter().any(|e| values.iter().any(|v| norm(v) == e.key)) {
        return Vec::new();
    }
    let key = first_key(a);
    let h = match &m {
        Some((_, m)) => Hit::of(m, l),
        None => Hit::named(l, &key),
    };
    vec![(key.to_string(), h, None)]
}

/// `present: required` (a key path holding no value) and `present: forbidden` (one holding a value), 04.128.
pub(crate) fn presence(a: &KeyAssert, required: bool, doc: &Value, l: &Loaded) -> Vec<Failing> {
    let found: Vec<Match> =
        all_matches(&a.keys, doc).into_iter().map(|(_, m)| m).filter(|m| !m.value.is_null()).collect();
    if required {
        if !found.is_empty() {
            return Vec::new();
        }
        let key = first_key(a);
        return vec![(key.to_string(), Hit::named(l, &key).var(KeyWord::Value, "unset"), None)];
    }
    found.iter().map(|m| (m.path(), Hit::of(m, l).var(KeyWord::Value, show(Some(&m.value))), None)).collect()
}

/// The names of an `in-set` set: from the documents its sources read (in order, the first giving a name winning),
/// each with what `{set}` says for it.
pub(crate) fn set_names(set: &KeySet, docs: &[Value]) -> BTreeMap<String, String> {
    let read = docs.iter().filter(|doc| !set.unless.as_ref().is_some_and(|c| has_any(c, doc)));
    let mut out = BTreeMap::new();
    for doc in read {
        for KeySetKey { key, says } in &set.keys {
            for m in key.matches(doc) {
                let said = says.fill(|wildcard| wildcard.of(&m.caps).into());
                for n in names_of(key, &m) {
                    out.entry(n).or_insert_with(|| said.clone());
                }
            }
        }
    }
    out
}

/// The names a match of a set's key gives: its last capture under a wildcard, else its value's texts.
fn names_of(p: &KeyPath, m: &Match) -> Vec<String> {
    if p.ends_wild() {
        return m.caps.last().cloned().into_iter().collect();
    }
    texts(&m.value)
}

/// `in-set`: each entry at `key` whose name (its last capture) is in the set, and whose value `allowed` does not
/// match; what fails is the entry with its value.
pub(crate) fn in_set(a: &KeyAssert, doc: &Value, l: &Loaded, names: &BTreeMap<String, String>) -> Vec<Failing> {
    let allowed = a.entries.allowed.as_ref();
    let mut out = Vec::new();
    for (_, m) in all_matches(&a.keys, doc) {
        let Some(said) = m.caps.last().and_then(|n| names.get(n)) else {
            continue;
        };
        let value = text(&m.value);
        if allowed.is_some_and(|r| r.is_match(&value)) {
            continue;
        }
        let what = format!("{}\0{value}", m.path());
        out.push((what, Hit::of(&m, l).var(KeyWord::Value, value).var(KeyWord::Set, said.clone()), None));
    }
    out
}
