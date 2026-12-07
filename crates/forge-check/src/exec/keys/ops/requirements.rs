//! The requirements on values (04.53, 04.128): `at-least`, `contains-any`, `present`, `in-set`.

use std::collections::BTreeMap;

use fancy_regex::Regex;
use forge_packs::model::keys::{AtLeast, KeySet};
use serde_json::Value;

use forge_core::keypath::{KeyPath, Match, text};

use super::super::doc::show;
use super::entries::entries;
use super::{Assertion, Failing, Hit, Loaded, all_matches, has_any, render};

/// "3 days", "36 hours", "90 seconds".
fn duration_words(secs: u64) -> String {
    let plural = |n: u64, w: &str| format!("{n} {w}{}", if n == 1 { "" } else { "s" });
    if secs.is_multiple_of(86_400) {
        plural(secs / 86_400, "day")
    } else if secs.is_multiple_of(3600) {
        plural(secs / 3600, "hour")
    } else {
        plural(secs, "second")
    }
}

/// A duration in seconds: `3d`, `72h`, `90s`, `500ms`, `2w`, `5m`; `7 days`, `36 hours`, `2 weeks`; ISO 8601's
/// `P1W`, `P3D`, `PT72H`.
fn duration_seconds(v: &str) -> Option<f64> {
    let v = v.trim().to_lowercase();
    let num = |s: &str| s.parse::<f64>().ok();
    let short = Regex::new(r"^([0-9]+(?:\.[0-9]+)?)(ms|s|m|h|d|w)$").ok()?;
    if let Ok(Some(c)) = short.captures(&v) {
        let n = num(c.get(1)?.as_str())?;
        let unit = match c.get(2)?.as_str() {
            "ms" => 0.001,
            "s" => 1.0,
            "m" => 60.0,
            "h" => 3600.0,
            "d" => 86_400.0,
            _ => 604_800.0,
        };
        return Some(n * unit);
    }
    let iso = Regex::new(r"^p(?:([0-9]+)w)?(?:([0-9]+)d)?(?:t(?:([0-9]+)h)?(?:([0-9]+)m)?(?:([0-9]+)s)?)?$").ok()?;
    if v.len() > 1
        && !v.ends_with('t')
        && let Ok(Some(c)) = iso.captures(&v)
    {
        let part = |i: usize, s: f64| c.get(i).and_then(|m| num(m.as_str())).map_or(0.0, |n| n * s);
        return Some(part(1, 604_800.0) + part(2, 86_400.0) + part(3, 3600.0) + part(4, 60.0) + part(5, 1.0));
    }
    let words = Regex::new(r"^([0-9]+)[ \t]*(weeks?|days?|hours?|minutes?|seconds?)$").ok()?;
    if let Ok(Some(c)) = words.captures(&v) {
        let n = num(c.get(1)?.as_str())?;
        let unit = match c.get(2)?.as_str().chars().next() {
            Some('w') => 604_800.0,
            Some('d') => 86_400.0,
            Some('h') => 3600.0,
            Some('m') => 60.0,
            _ => 1.0,
        };
        return Some(n * unit);
    }
    None
}

/// `at-least`: a duration below `at_least`, or unset.
pub(crate) fn at_least(a: &Assertion<'_>, p: &AtLeast, doc: &Value, l: &Loaded, cooldown: u64) -> Vec<Failing> {
    let want_secs = match p.at_least.as_deref() {
        Some("cooldown") | None => cooldown,
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a whole number of seconds")]
        Some(d) => duration_seconds(d).map_or(cooldown, |s| s as u64),
    };
    let m = all_matches(&a.paths, doc).into_iter().next();
    let value = m.as_ref().map(|(_, m)| m.value.clone());
    #[expect(clippy::cast_precision_loss, reason = "seconds of a duration")]
    let unit = p.unit.map(|u| u.seconds() as f64);
    let secs = value.as_ref().and_then(|v| match v {
        Value::Number(n) => n.as_f64().and_then(|n| unit.map(|u| n * u)),
        Value::String(s) => match s.trim().parse::<f64>() {
            Ok(n) => unit.map(|u| n * u),
            Err(_) if p.durations => duration_seconds(s),
            Err(_) => None,
        },
        _ => None,
    });
    #[expect(clippy::cast_precision_loss, reason = "seconds of a duration")]
    let (ok, want, duration) = match p.unit {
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
    let key = a.first_key();
    let h = match &m {
        Some((_, m)) => Hit::of(m, l),
        None => Hit::named(l, &key),
    };
    vec![(key, h.var("value", show(value.as_ref())).var("want", want).var("duration", duration), None)]
}

/// `contains-any`: a list holding none of `values`.
pub(crate) fn contains_any(a: &Assertion<'_>, values: &[String], doc: &Value, l: &Loaded) -> Vec<Failing> {
    let m = all_matches(&a.paths, doc).into_iter().next();
    let have = entries(a, m.as_ref().map(|(_, m)| &m.value));
    let norm = |s: &str| {
        if a.e.ignore_space { s.replace(' ', "") } else { s.to_owned() }
    };
    if have.iter().any(|e| values.iter().any(|v| norm(v) == e.key)) {
        return Vec::new();
    }
    let key = a.first_key();
    let h = match &m {
        Some((_, m)) => Hit::of(m, l),
        None => Hit::named(l, &key),
    };
    vec![(key, h, None)]
}

/// `present: required` (a key path holding no value) and `present: forbidden` (one holding a value), 04.128.
pub(crate) fn presence(a: &Assertion<'_>, required: bool, doc: &Value, l: &Loaded) -> Vec<Failing> {
    let found: Vec<Match> =
        all_matches(&a.paths, doc).into_iter().map(|(_, m)| m).filter(|m| !m.value.is_null()).collect();
    if required {
        if !found.is_empty() {
            return Vec::new();
        }
        let key = a.first_key();
        return vec![(key.clone(), Hit::named(l, &key).var("value", "unset"), None)];
    }
    found.iter().map(|m| (m.keys.join("."), Hit::of(m, l).var("value", show(Some(&m.value))), None)).collect()
}

/// The names of an `in-set` set: from the documents its sources read (in order, the first giving a name winning),
/// each with what `{set}` says for it.
pub(crate) fn set_names(set: &KeySet, docs: &[Value]) -> BTreeMap<String, String> {
    let keys: Vec<(KeyPath, &str)> =
        set.keys.iter().filter_map(|k| Some((KeyPath::parse(&k.key).ok()?, k.as_.as_str()))).collect();
    let read = docs.iter().filter(|doc| !set.unless.as_ref().is_some_and(|c| has_any(c, doc)));
    let mut out = BTreeMap::new();
    for doc in read {
        for (p, as_) in &keys {
            for m in p.matches(doc) {
                let said = render(as_, &BTreeMap::new(), &m.caps, None);
                for n in names_of(p, &m) {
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
    match &m.value {
        Value::Array(a) => a.iter().map(text).collect(),
        Value::Null | Value::Object(_) => Vec::new(),
        v => vec![text(v)],
    }
}

/// `in-set`: each entry at `key` whose name (its last capture) is in the set, and whose value `allowed` does not
/// match; what fails is the entry with its value.
pub(crate) fn in_set(a: &Assertion<'_>, doc: &Value, l: &Loaded, names: &BTreeMap<String, String>) -> Vec<Failing> {
    let allowed = a.e.allowed.as_ref();
    let mut out = Vec::new();
    for (_, m) in all_matches(&a.paths, doc) {
        let Some(said) = m.caps.last().and_then(|n| names.get(n)) else {
            continue;
        };
        let value = text(&m.value);
        if allowed.is_some_and(|r| r.is_match(&value)) {
            continue;
        }
        let what = format!("{}\0{value}", m.keys.join("."));
        out.push((what, Hit::of(&m, l).var("value", value).var("set", said.clone()), None));
    }
    out
}
