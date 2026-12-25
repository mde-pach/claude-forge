//! `must` (04.53, 04.128): asked of each file now and at its base; what fails now and did not at the base, or fails in
//! a file the change created, is the change's.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::keypath::{KeyPath, Match, text};
use forge_core::output::{Finding, Location};
use forge_packs::model::settings::{Check, DAY, HOUR, ListedIn, Must, Places, SettingWord, duration};
use serde_json::Value;

use super::entries::{cut, entries};
use super::hit::{Hit, all_matches, holds, show, texts};
use super::tree::Loaded;
use super::{Eval, Side, versions};

/// What a check found failing in a file.
pub(super) struct Failing {
    /// What it is about: the base failing the same is not the change's.
    what: String,
    hit: Hit,
    /// The other file it read: a finding about two files is placed in the one the change touched.
    other: Option<String>,
}

impl Failing {
    pub(super) fn new(what: impl Into<String>, hit: Hit) -> Failing {
        Failing { what: what.into(), hit, other: None }
    }

    pub(super) fn beside(self, other: &str) -> Failing {
        Failing { other: Some(other.to_owned()), ..self }
    }
}

/// What fails on a side: its file, what it is about, and the finding.
type Failed = (String, String, Finding);

impl Eval<'_> {
    pub(super) fn must(&mut self, c: &Check, must: &Must, missing_fails: bool) {
        let tree = self.tree;
        let now = self.fails(c, must, missing_fails, Side::Now);
        let base = if tree.whole() { Vec::new() } else { self.fails(c, must, missing_fails, Side::Base) };
        // where one file is chosen, the base may have chosen another
        let each = matches!(self.settings.places, Places::Files(_));
        let key = |(file, what, _): &Failed| (each.then(|| file.clone()), what.clone());
        let before: BTreeSet<_> = base.iter().map(key).collect();
        for f in now {
            let placed = f.2.location.as_ref().map_or("", |l| l.path.as_str());
            if tree.whole() || tree.exec.coverage.created(placed) || !before.contains(&key(&f)) {
                self.findings.push(f.2);
            }
        }
    }

    /// The files checked on a side: each, the first that exists, or the one the tool reads for the unit.
    fn read(&self, side: Side) -> Vec<Loaded> {
        let load = |(f, p): &(String, _)| self.load(side, f, p);
        match &self.settings.places {
            Places::Files(_) => self.files.iter().map(load).collect(),
            Places::FirstExisting(_) => self.first(side).map(load).into_iter().collect(),
            Places::Tool(tool) => self.configured(tool, side).into_iter().collect(),
        }
    }

    fn fails(&mut self, c: &Check, must: &Must, missing_fails: bool, side: Side) -> Vec<Failed> {
        let mut out = Vec::new();
        for l in self.read(side) {
            if l.error.is_some() {
                if side == Side::Now && self.tree.read(Side::Base, &l.path) != l.text {
                    self.unparsed(&l);
                }
                continue;
            }
            // an absent file has none of its settings
            let doc = l.doc.clone().unwrap_or(Value::Null);
            if !holds(c.when.as_ref(), &doc) {
                continue;
            }
            for f in self.failing((c, must, missing_fails), side, &doc, &l) {
                let finding = self.placed(c, &l, &f);
                out.push((l.path.clone(), f.what, finding));
            }
        }
        out
    }

    /// What fails in a file read on `side` (`doc`: its settings).
    fn failing(
        &mut self,
        (c, must, missing_fails): (&Check, &Must, bool),
        side: Side,
        doc: &Value,
        l: &Loaded,
    ) -> Vec<Failing> {
        let tree = self.tree;
        let found: Vec<Match> =
            all_matches(&c.keys, doc).into_iter().map(|(_, m)| m).filter(|m| !m.value.is_null()).collect();
        let missing = || missing_fails.then(|| Hit::lacking(&c.keys, l).var(SettingWord::Value, "unset"));
        let about_key = |hit: Option<Hit>| -> Vec<Failing> { hit.map(|h| Failing::new("", h)).into_iter().collect() };
        match must {
            Must::BeSet => about_key(if found.is_empty() { missing() } else { None }),
            Must::LastAtLeast { seconds, unit, text } => {
                let (least, want) = least(*seconds, *unit);
                let short = |m: &Match| lasts(&m.value, *unit, *text).is_none_or(|s| s < least);
                let hit = match found.first() {
                    None => missing(),
                    Some(m) => short(m).then(|| Hit::of(m, l).var(SettingWord::Value, show(Some(&m.value)))),
                };
                about_key(hit.map(|h| h.var(SettingWord::Want, want).var(SettingWord::Duration, words(least))))
            }
            Must::AllowNothingBelow { program, version } => {
                about_key(versions::below(c, &found, (program.as_deref(), version), l, missing))
            }
            Must::HaveOneOf(wanted) => {
                let wanted: Vec<String> = wanted.iter().flat_map(|w| cut(&c.entries.cuts, w)).collect();
                about_key(match found.first() {
                    None => missing(),
                    Some(m) => {
                        let has = entries(&c.entries, &m.value).iter().any(|e| wanted.contains(&e.key));
                        (!has).then(|| Hit::of(m, l))
                    }
                })
            }
            Must::Match { .. } if found.is_empty() => about_key(missing()),
            Must::Match { pattern, listed_in } => {
                let listed = listed_in.as_ref().map(|listed| names(listed, &tree.listing(side, listed)));
                let failing = |m: &Match| {
                    let listed_at = match &listed {
                        Some(names) => names.get(m.caps.last()?)?.as_str(),
                        None => "",
                    };
                    let value = text(&m.value);
                    (!pattern.is_match(&value)).then(|| {
                        let what = format!("{}\0{value}", m.path());
                        let hit = Hit::of(m, l).var(SettingWord::ListedAt, listed_at).var(SettingWord::Value, value);
                        Failing::new(what, hit)
                    })
                };
                found.iter().filter_map(failing).collect()
            }
            Must::BeInRangeOf { file, keys } => {
                let path = file.path.as_str();
                let other = tree.document(side, &tree.repo(path), file.format);
                let ranges = other.map(|doc| all_matches(keys, &doc)).unwrap_or_default();
                let out = found.first().map(|m| versions::out_of_range(m, &ranges, l)).unwrap_or_default();
                out.into_iter().map(|f| f.beside(path)).collect()
            }
            Must::SameMajorAs(None) => versions::other_majors(&found, l),
            Must::SameMajorAs(Some(with)) => {
                let Some(m) = found.first() else { return Vec::new() };
                let (out, notes) = versions::majors_beside(m, with, doc, l);
                if side == Side::Now {
                    self.notes.extend(notes);
                }
                out
            }
        }
    }

    /// The finding of what fails: one about two files (`other`) is placed in the one the change touched.
    fn placed(&self, c: &Check, l: &Loaded, f: &Failing) -> Finding {
        let mut finding = self.finding(c, l, &f.hit);
        let changed = |p: &str| self.tree.exec.coverage.is_changed(p);
        if let Some(other) = f.other.as_ref().map(|o| self.tree.repo(o))
            && !changed(&l.path)
            && changed(&other)
        {
            finding.location = Some(Location::file(other));
        }
        finding
    }
}

/// The least a duration of `seconds` is where a bare number is in units of `unit` seconds, a whole number of them, and
/// how the setting writes it.
fn least(seconds: u64, unit: Option<u64>) -> (u64, String) {
    match unit {
        Some(unit) => {
            let number = seconds.div_ceil(unit).max(1);
            (number * unit, number.to_string())
        }
        None => (seconds, words(seconds)),
    }
}

/// "3 days", "36 hours", "90 seconds".
fn words(seconds: u64) -> String {
    let (n, word) = if seconds.is_multiple_of(DAY) {
        (seconds / DAY, "day")
    } else if seconds.is_multiple_of(HOUR) {
        (seconds / HOUR, "hour")
    } else {
        (seconds, "second")
    };
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

/// The seconds a value gives as a duration: a bare number in units of `unit` seconds, and with `text` a text like `3d`.
fn lasts(value: &Value, unit: Option<u64>, text: bool) -> Option<u64> {
    let number = match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => return None,
    };
    #[expect(clippy::cast_precision_loss, reason = "the seconds of a unit")]
    let seconds = match number {
        Some(n) => n * unit? as f64,
        None => value.as_str().filter(|_| text).and_then(duration)?,
    };
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "whole seconds; none below 0")]
    Some(seconds as u64)
}

/// The names `listed` lists in `docs`, each with the key path that lists it, the first in order.
fn names(listed: &ListedIn, docs: &[Value]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for doc in docs.iter().filter(|doc| !listed.unless.as_ref().is_some_and(|w| holds(Some(w), doc))) {
        for key in &listed.keys {
            for m in key.matches(doc) {
                for name in listed_names(key, &m) {
                    out.entry(name).or_insert_with(|| m.path());
                }
            }
        }
    }
    out
}

/// The names a match lists: what the wildcard at the end of its key matched, else its value's texts.
fn listed_names(key: &KeyPath, m: &Match) -> Vec<String> {
    if key.ends_wild() { m.caps.last().cloned().into_iter().collect() } else { texts(&m.value) }
}
