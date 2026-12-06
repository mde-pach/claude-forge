//! The `keys` operations (04 Formats): the comparisons of a changed file with its base copy (04.51, 04.52), the
//! requirements asked of each side (04.53, 04.128), and the finding's message with its placeholders.

use std::collections::BTreeMap;

use fancy_regex::Regex;
use forge_core::output::{Note, NoteKind};
use forge_core::version::{Prerelease, Version, VersionRange, compare_dotted};
use forge_packs::model::keys::{
    AtLeast, By, EntryRead, KeyAssert, KeyIf, KeySet, Loosen, NewEntries, Split, Stricter, Switch, VersionAtLeast,
};
use forge_packs::model::values::{DataFormat, Pattern};
use serde_json::Value;

use super::doc::{number, show, text, truthy};
use super::path::{KeyPath, Match, inherited};

/// An assertion ready to judge: its key paths (as written, and parsed), its message and how it reads entries.
#[derive(Debug, Clone)]
pub(crate) struct Assertion<'k> {
    /// The assertion as the rule gives it.
    pub(crate) k: &'k KeyAssert,
    pub(crate) keys: &'k [String],
    pub(crate) paths: Vec<KeyPath>,
    pub(crate) says: &'k str,
    pub(crate) e: &'k EntryRead,
}

impl Assertion<'_> {
    /// The first key path's first alternative, as findings name an unset key.
    fn first_key(&self) -> String {
        self.keys.first().and_then(|k| k.split('|').next()).unwrap_or("").to_owned()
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
        h.vars.insert("key".into(), format!("{}{}", l.table, m.keys.join(".")));
        h.at = m.keys.iter().rev().map(|k| (k.clone(), false)).collect();
        h
    }

    fn named(l: &Loaded, key: &str) -> Hit {
        let mut h = Hit::default();
        h.vars.insert("key".into(), format!("{}{key}", l.table));
        h.at = vec![(key.rsplit('.').next().unwrap_or(key).to_owned(), false)];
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

fn paths(keys: &[String]) -> Vec<KeyPath> {
    keys.iter().filter_map(|k| KeyPath::parse(k).ok()).collect()
}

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
    for (i, m) in all_matches(&a.paths, b) {
        out.push((i, m.caps.clone(), (Some(m), None)));
    }
    for (i, m) in all_matches(&a.paths, n) {
        match out.iter_mut().find(|(j, c, p)| *j == i && *c == m.caps && p.1.is_none()) {
            Some(x) => x.2.1 = Some(m),
            None => out.push((i, m.caps.clone(), (None, Some(m)))),
        }
    }
    out.into_iter().map(|(_, _, p)| p).collect()
}

/// Whether the document's key has one of `any` (`if`).
pub(crate) fn has_any(c: &KeyIf, doc: &Value) -> bool {
    let Ok(p) = KeyPath::parse(&c.key) else {
        return false;
    };
    p.matches(doc).iter().any(|m| {
        let items: Vec<String> = match &m.value {
            Value::Array(a) => a.iter().map(text).collect(),
            Value::Object(o) => o.keys().cloned().collect(),
            v => vec![text(v)],
        };
        items.iter().any(|i| c.any.contains(i))
    })
}

// ---------------------------------------------------------------- entries

/// An entry: what it is compared as, what the agent reads, its value.
struct Entry {
    key: String,
    shown: String,
    value: Value,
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

fn split_text(a: &Assertion<'_>, s: &str) -> Vec<String> {
    let parts = |sep: &str| s.split(sep).map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect();
    match &a.e.split {
        None => vec![s.to_owned()],
        Some(Split::Words) => words(s, &a.e.value_flags),
        Some(Split::Lines) => parts("\n"),
        Some(Split::On(sep)) => parts(sep),
    }
}

fn entries(a: &Assertion<'_>, v: Option<&Value>) -> Vec<Entry> {
    let Some(v) = v else { return Vec::new() };
    let mut raw: Vec<(String, Value)> = Vec::new();
    let string = |x: String| (x.clone(), Value::String(x));
    if a.e.patterns.is_empty() {
        match v {
            Value::Null => {}
            Value::Array(items) => {
                for i in items {
                    match i {
                        Value::String(s) => raw.extend(split_text(a, s).into_iter().map(string)),
                        Value::Object(_) | Value::Array(_) => raw.push((i.to_string(), i.clone())),
                        other => raw.push((text(other), other.clone())),
                    }
                }
            }
            Value::Object(o) => raw.extend(o.keys().cloned().map(string)),
            Value::String(s) => raw.extend(split_text(a, s).into_iter().map(string)),
            other => raw.push((text(other), other.clone())),
        }
    } else {
        let s = text(v);
        for p in &a.e.patterns {
            for c in p.regex().captures_iter(&s).flatten() {
                let m = c.get(1).or_else(|| c.get(0)).map_or("", |m| m.as_str()).trim().to_owned();
                raw.push(string(m));
            }
        }
    }
    // with a group, the entry is what `matching` captured; else the whole entry
    if let Some(r) = a.e.matching.as_ref().map(Pattern::regex) {
        raw = raw
            .into_iter()
            .filter_map(|(s, v)| {
                let c = r.captures(&s).ok()??;
                Some(match c.get(1) {
                    Some(m) => string(m.as_str().to_owned()),
                    None => (s, v),
                })
            })
            .collect();
    }
    if let Some(sep) = &a.e.each {
        raw = raw
            .into_iter()
            .flat_map(|(s, v)| {
                if v.is_string() {
                    s.split(sep.as_str())
                        .map(str::trim)
                        .filter(|x| !x.is_empty())
                        .map(|x| string(x.to_owned()))
                        .collect()
                } else {
                    vec![(s, v)]
                }
            })
            .collect();
    }
    // a value the allowlist holds is not an entry the comparisons count
    if let Some(r) = &a.e.allowed {
        raw.retain(|(s, _)| !r.is_match(s));
    }
    let mut out: Vec<Entry> = Vec::new();
    for (s, v) in raw {
        let s = if a.e.ignore_space { s.replace(' ', "") } else { s };
        let shown = if v.is_object() { "{…}".to_owned() } else { s.clone() };
        if !out.iter().any(|e| e.key == s) {
            out.push(Entry { key: s, shown, value: v });
        }
    }
    out
}

/// Whether the assertion compares matches (a path ending in a wildcard, nothing splitting their values) rather than
/// the entries of values.
fn by_match(a: &Assertion<'_>, p: &KeyPath) -> bool {
    p.ends_wild() && a.e.whole()
}

/// The entries `to` has and `from` has not (`no-new-entries` from base to now, with its parameters `new`; reversed,
/// without them, what was removed). `l` is the file the hits are said about.
pub(crate) fn entries_hits(
    a: &Assertion<'_>,
    (from, to): (&Value, &Value),
    l: &Loaded,
    new: Option<&NewEntries>,
) -> Vec<Hit> {
    // `by` on a new entry: only what the base's selection covered counts
    let selected: Option<Vec<String>> = new.and_then(|n| n.by.by.as_ref().map(|by| (n, by))).map(|(n, by)| {
        let set: Vec<String> =
            all_matches(&paths(by), from).iter().flat_map(|(_, m)| entries(a, Some(&m.value))).map(|e| e.key).collect();
        if set.is_empty() { n.by_default.clone() } else { set }
    });
    let all = new.and_then(|n| n.by.all.as_deref());
    let counts = |entry: &str| {
        selected.as_ref().is_none_or(|sel| sel.iter().any(|s| all == Some(s.as_str()) || entry.starts_with(s.as_str())))
    };
    let values_matching = new.and_then(|n| n.values_matching.as_ref());
    let mut out = Vec::new();
    let (bm, nm) = (all_matches(&a.paths, from), all_matches(&a.paths, to));
    for (i, m) in &nm {
        let had = bm.iter().find(|(j, x)| j == i && x.caps == m.caps);
        if by_match(a, &a.paths[*i]) {
            // with `values_matching`, an entry is new when its value newly matches: one the base held with a value
            // that did not match is new too (R208)
            if had.is_some_and(|(_, x)| values_matching.is_none_or(|vm| vm.is_match(&text(read(a, &x.value))))) {
                continue;
            }
            if !counts(&text(read(a, &m.value))) && !counts(m.caps.last().map_or("", |c| c)) {
                continue;
            }
            if let Some(vm) = values_matching
                && !vm.is_match(&text(read(a, &m.value)))
            {
                continue;
            }
            let entry = m.caps.last().cloned().unwrap_or_default();
            let h = Hit::of(m, l).entry(&entry, &m.value);
            let h = if new.is_some() {
                h.var("before", "unset").var("after", show(Some(read(a, &m.value))))
            } else {
                h.var("before", show(Some(read(a, &m.value)))).var("after", "unset")
            };
            out.push(h);
            continue;
        }
        let had: Vec<Entry> = entries(a, had.map(|x| &x.1.value));
        for e in entries(a, Some(&m.value)) {
            if !had.iter().any(|h| h.key == e.key) && counts(&e.key) {
                out.push(Hit::of(m, l).entry(&e.shown, &e.value));
            }
        }
    }
    out
}

/// `coverage-by-prefix`: each base entry no entry of `by` (or of the key itself) covers now.
pub(crate) fn coverage(a: &Assertion<'_>, by: &By, b: &Value, n: &Value, l: &Loaded) -> Vec<Hit> {
    let keys = by.by.as_deref().unwrap_or(a.keys);
    let now: Vec<Entry> = all_matches(&paths(keys), n).iter().flat_map(|(_, m)| entries(a, Some(&m.value))).collect();
    let covered =
        |e: &str| now.iter().any(|s| by.all.as_deref() == Some(s.key.as_str()) || e.starts_with(s.key.as_str()));
    let mut out = Vec::new();
    for (_, m) in all_matches(&a.paths, b) {
        for e in entries(a, Some(&m.value)) {
            if !covered(&e.key) {
                out.push(Hit::of(&m, l).entry(&e.shown, &e.value));
            }
        }
    }
    out
}

// ---------------------------------------------------------------- values

/// Whether a value is on: equal to `value`, set to anything but `unless`, or true.
fn on(a: &Assertion<'_>, sw: &Switch, v: Option<&Value>) -> bool {
    let Some(v) = v.map(|v| read(a, v)) else {
        return false;
    };
    if v.is_null() {
        return false;
    }
    if let Some(want) = &sw.value {
        return text(v).eq_ignore_ascii_case(&text(want));
    }
    if let Some(off) = &sw.unless {
        return !text(v).eq_ignore_ascii_case(&text(off));
    }
    truthy(v)
}

/// Which way `stays-on` / `stays-off` watch a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Way {
    /// `stays-on`: a value turned off.
    StaysOn,
    /// `stays-off`: a value turned on.
    StaysOff,
}

/// `stays-on` and `stays-off`.
pub(crate) fn switched(
    a: &Assertion<'_>,
    sw: &Switch,
    (b, n): (&Value, &Value),
    (bl, nl): (&Loaded, &Loaded),
    way: Way,
) -> Vec<Hit> {
    let mut out = Vec::new();
    for (bm, nm) in pairs(a, b, n) {
        let (vb, vn) = (bm.as_ref().map(|m| &m.value), nm.as_ref().map(|m| &m.value));
        let hit = match way {
            Way::StaysOff => on(a, sw, vn) && !on(a, sw, vb),
            Way::StaysOn => on(a, sw, vb) && !on(a, sw, vn),
        };
        if !hit {
            continue;
        }
        let h = match (&nm, &bm) {
            (Some(m), _) => Hit::of(m, nl),
            (None, Some(m)) => Hit::of(m, bl),
            _ => continue,
        };
        out.push(h.var("before", show(vb.map(|v| read(a, v)))).var("after", show(vn.map(|v| read(a, v)))));
    }
    out
}

/// `unchanged`: a value differing from the base's.
pub(crate) fn unchanged(a: &Assertion<'_>, (b, n): (&Value, &Value), (bl, nl): (&Loaded, &Loaded)) -> Vec<Hit> {
    let wild = a.paths.iter().any(KeyPath::ends_wild);
    let mut out = Vec::new();
    for (bm, nm) in pairs(a, b, n) {
        // over a wildcard, what was removed is not a change of a value
        if wild && nm.is_none() {
            continue;
        }
        let (vb, vn) = (bm.as_ref().map(|m| &m.value), nm.as_ref().map(|m| &m.value));
        if vb == vn {
            continue;
        }
        let h = match (&nm, &bm) {
            (Some(m), _) => Hit::of(m, nl),
            (None, Some(m)) => Hit::of(m, bl),
            _ => continue,
        };
        out.push(h.var("before", show(vb)).var("after", show(vn)));
    }
    out
}

/// A value's rank on the assertion's levels (or its number).
fn rank(lo: &Loosen, v: &Value) -> Option<f64> {
    if lo.stricter.is_some() {
        return number(v);
    }
    let t = text(v);
    lo.levels.iter().position(|l| l.contains(&t)).and_then(|i| u32::try_from(i).ok()).map(f64::from)
}

/// `no-loosen`: a value lower than the base's.
pub(crate) fn loosened(
    a: &Assertion<'_>,
    lo: &Loosen,
    (b, n): (&Value, &Value),
    (bl, nl): (&Loaded, &Loaded),
) -> Vec<Hit> {
    let mut out = Vec::new();
    let unset = match lo.unset.as_deref() {
        Some("ignore") => None,
        Some(level) => rank(lo, &Value::String(level.to_owned())),
        None => Some(0.0),
    };
    for (bm, nm) in pairs(a, b, n) {
        let vb = bm.as_ref().map(|m| read(a, &m.value).clone());
        let vn = match (&nm, &bm) {
            (Some(m), _) => Some(read(a, &m.value).clone()),
            (None, Some(m)) if lo.inherit => inherited(n, &m.keys).map(|v| read(a, &v).clone()),
            _ => None,
        };
        let lowered = match lo.stricter {
            Some(Stricter::Higher) => {
                let Some(x) = vb.as_ref().and_then(number) else {
                    continue;
                };
                vn.as_ref().and_then(number).is_none_or(|y| y < x)
            }
            Some(Stricter::Lower) => {
                let Some(x) = vb.as_ref().and_then(number).filter(|x| *x > 0.0) else {
                    continue;
                };
                vn.as_ref().and_then(number).is_none_or(|y| y <= 0.0 || y > x)
            }
            None => {
                let rb = vb.as_ref().map_or(unset, |v| rank(lo, v));
                let rn = vn.as_ref().map_or(unset, |v| rank(lo, v));
                matches!((rb, rn), (Some(x), Some(y)) if y < x)
            }
        };
        if !lowered {
            continue;
        }
        let h = match (&bm, &nm) {
            (Some(m), _) => Hit::of(m, bl),
            (None, Some(m)) => Hit::of(m, nl),
            _ => continue,
        };
        out.push(h.var("before", show(vb.as_ref())).var("after", show(vn.as_ref())));
    }
    out
}

// ---------------------------------------------------------------- requirements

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

/// The lowest version a range allows (`>=11.10`, `^4.1.0`, `11.12.0`), or `None`.
fn lowest(range: &str) -> Option<String> {
    let re = Regex::new(r"^(?:>=|\^|~|=|v)?\s*(\d+(?:\.\d+){0,2})(?:[-+]\S*)?(?:\s|$)").ok()?;
    let mut low: Option<String> = None;
    for r in range.split("||").map(str::trim) {
        let v = re.captures(r).ok()??.get(1)?.as_str().to_owned();
        if low.as_deref().is_none_or(|l| compare_dotted(&v, l).is_lt()) {
            low = Some(v);
        }
    }
    low
}

/// `version-at-least`: a value allowing below `version` (`want`: the parameter, or the setup's value).
pub(crate) fn version_at_least(
    a: &Assertion<'_>,
    p: &VersionAtLeast,
    want: &str,
    doc: &Value,
    l: &Loaded,
) -> Vec<Failing> {
    let pattern = p.pattern.as_ref().map(Pattern::regex);
    let mut values: Vec<String> = Vec::new();
    let mut at: Vec<(String, bool)> = Vec::new();
    for (_, m) in all_matches(&a.paths, doc) {
        let t = text(&m.value);
        let v = match &pattern {
            Some(re) => match re.captures(&t) {
                Ok(Some(c)) => c.get(1).or_else(|| c.get(0)).map_or(t.clone(), |x| x.as_str().trim().to_owned()),
                _ => continue,
            },
            None => t,
        };
        at.extend(m.keys.iter().rev().map(|k| (k.clone(), false)));
        values.push(v);
    }
    let below = |v: &String| lowest(v).is_some_and(|lo| compare_dotted(&lo, want).is_lt());
    let pins = if p.required {
        let old = values.iter().any(|v| lowest(v).is_none() || below(v));
        (values.is_empty() || old).then(|| if values.is_empty() { "nothing".to_owned() } else { values.join(", ") })
    } else {
        let old: Vec<&str> = values.iter().filter(|v| below(v)).map(String::as_str).collect();
        (!old.is_empty()).then(|| old.join(", "))
    };
    let Some(pins) = pins else { return Vec::new() };
    let key = a.first_key();
    let mut h = Hit::named(l, &key)
        .var("pins", pins)
        .var("value", if values.is_empty() { "unset".to_owned() } else { values.join(", ") })
        .var("want", want);
    if !at.is_empty() {
        h.at = at;
    }
    vec![(String::new(), h, None)]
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
    let mut out = BTreeMap::new();
    for doc in docs {
        if set.unless.as_ref().is_some_and(|c| has_any(c, doc)) {
            continue;
        }
        for k in &set.keys {
            let Ok(p) = KeyPath::parse(&k.key) else {
                continue;
            };
            for m in p.matches(doc) {
                let names: Vec<String> = if p.ends_wild() {
                    m.caps.last().cloned().into_iter().collect()
                } else {
                    match &m.value {
                        Value::Array(a) => a.iter().map(text).collect(),
                        Value::Null | Value::Object(_) => Vec::new(),
                        v => vec![text(v)],
                    }
                };
                let said = render(&k.as_, &BTreeMap::new(), &m.caps, None);
                for n in names {
                    out.entry(n).or_insert_with(|| said.clone());
                }
            }
        }
    }
    out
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

/// A version as `satisfies` reads it: `22`, `v22.11`, `22.11.0`; a partial version stands for the newest release of
/// its line.
fn full_version(raw: &str) -> Option<Version> {
    let re = Regex::new(r"^v?(\d+)(?:\.(\d+))?(?:\.(\d+))?$").ok()?;
    let c = re.captures(raw.trim()).ok()??;
    let part = |i: usize| c.get(i).map_or("9999", |x| x.as_str());
    Version::parse(&format!("{}.{}.{}", part(1), part(2), part(3))).ok()
}

/// `satisfies`: the version at `key` outside a range at `of` (`other`: the other file, read on the same side).
pub(crate) fn satisfies(
    a: &Assertion<'_>,
    (file, key): (&str, &[String]),
    doc: &Value,
    l: &Loaded,
    other: Option<&Value>,
) -> Vec<Failing> {
    let Some(odoc) = other else { return Vec::new() };
    let Some((_, m)) = all_matches(&a.paths, doc).into_iter().next() else {
        return Vec::new();
    };
    let raw = text(&m.value);
    let version = full_version(&raw);
    let mut out = Vec::new();
    for (_, r) in all_matches(&paths(key), odoc) {
        let range = text(&r.value);
        let holds = version
            .as_ref()
            .is_some_and(|v| VersionRange::parse(&range).is_ok_and(|rg| rg.contains(v, Prerelease::Excluded)));
        if holds {
            continue;
        }
        let range_key = r.keys.join(".");
        let mut h = Hit::of(&m, l).var("value", raw.clone()).var("range", range).var("range_key", range_key.clone());
        h.at.clear();
        out.push((range_key, h, Some(file.to_owned())));
    }
    out
}

/// The lowest major version a range allows; `None` when it names no lower version (`*`, `latest`, `workspace:`, a
/// git source, `<5`).
fn lowest_major(spec: &str) -> Option<u64> {
    let re = Regex::new(r"^(?:\^|~|>=|=|v)?[ \t]*v?([0-9]+)(?:[.]|[ \t]|$)").ok()?;
    let mut best: Option<u64> = None;
    for alt in spec.split("||") {
        let m: u64 = re.captures(alt.trim()).ok()??.get(1)?.as_str().parse().ok()?;
        best = Some(best.map_or(m, |b| b.min(m)));
    }
    best
}

/// `same-major`: ranges at `key` and `with` whose lowest majors differ; a pair that is not two ranges is a note.
pub(crate) fn same_major(
    a: &Assertion<'_>,
    with: Option<&[String]>,
    doc: &Value,
    l: &Loaded,
) -> (Vec<Failing>, Vec<Note>) {
    let (mut out, mut notes) = (Vec::new(), Vec::new());
    let Some(with) = with else {
        return (among(a, doc, l), notes);
    };
    let Some((_, m)) = all_matches(&a.paths, doc).into_iter().next() else {
        return (out, notes);
    };
    let have = text(&m.value);
    let name = m.keys.last().cloned().unwrap_or_default();
    for w in with {
        let Some((_, o)) = all_matches(&paths(std::slice::from_ref(w)), doc).into_iter().next() else {
            continue;
        };
        let spec = text(&o.value);
        let other = o.keys.last().cloned().unwrap_or_default();
        let (Some(x), Some(y)) = (lowest_major(&have), lowest_major(&spec)) else {
            notes.push(Note::new(
                NoteKind::NotEnforced,
                format!(
                    "{}: {name} \"{have}\" and {other} \"{spec}\" are not both version ranges, so their majors were not compared",
                    l.path
                ),
            ));
            continue;
        };
        if x == y {
            continue;
        }
        let h = Hit::of(&o, l)
            .var("name", name.clone())
            .var("value", have.clone())
            .var("major", x.to_string())
            .var("with", other)
            .var("with_value", spec)
            .var("with_major", y.to_string());
        out.push((w.clone(), h, None));
    }
    (out, notes)
}

/// `same-major` without `with`: the key's matches held to the first one that names a lower version; each range on
/// another major is a finding. A value that is no version range (`workspace:*`, a git source) is not compared.
fn among(a: &Assertion<'_>, doc: &Value, l: &Loaded) -> Vec<Failing> {
    let ranged: Vec<(Match, String, u64)> = all_matches(&a.paths, doc)
        .into_iter()
        .filter_map(|(_, m)| {
            let v = text(&m.value);
            lowest_major(&v).map(|x| (m, v, x))
        })
        .collect();
    let Some((first, value, major)) = ranged.first() else {
        return Vec::new();
    };
    let name = first.keys.last().cloned().unwrap_or_default();
    ranged[1..]
        .iter()
        .filter(|(_, _, y)| y != major)
        .map(|(o, spec, y)| {
            let other = o.keys.last().cloned().unwrap_or_default();
            let h = Hit::of(o, l)
                .var("name", name.clone())
                .var("value", value.clone())
                .var("major", major.to_string())
                .var("with", other.clone())
                .var("with_value", spec.clone())
                .var("with_major", y.to_string());
            (o.keys.join("."), h, None)
        })
        .collect()
}

// ---------------------------------------------------------------- messages

/// `says` with its placeholders filled: the variables, `{1}`… (the wildcards' matches) and `{entry.<path>}` (a key
/// of the entry, its texts joined by spaces); an unknown placeholder stays as written.
pub(crate) fn render(says: &str, vars: &BTreeMap<String, String>, caps: &[String], entry: Option<&Value>) -> String {
    let mut out = String::with_capacity(says.len());
    let mut rest = says;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find(['}', '{']).filter(|i| after.as_bytes()[*i] == b'}') else {
            out.push('{');
            rest = after;
            continue;
        };
        let name = &after[..close];
        out.push_str(&fill(name, vars, caps, entry).unwrap_or_else(|| format!("{{{name}}}")));
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    out
}

fn fill(name: &str, vars: &BTreeMap<String, String>, caps: &[String], entry: Option<&Value>) -> Option<String> {
    if let Ok(i) = name.parse::<usize>() {
        return Some(caps.get(i.wrapping_sub(1)).cloned().unwrap_or_default());
    }
    if let Some(p) = name.strip_prefix("entry.") {
        let (Some(e), Ok(path)) = (entry, KeyPath::parse(p)) else {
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
