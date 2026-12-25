//! What a check finds (04.55): the values it shows, what its message's placeholders hold, and the line of the file it is
//! about.

use std::collections::BTreeMap;

use forge_core::keypath::{KeyPath, Match, Segments, text};
use forge_packs::model::settings::{SettingWord, When};
use serde_json::Value;

use super::tree::Loaded;

/// One finding before it is written.
#[derive(Debug, Clone, Default)]
pub(super) struct Hit {
    pub(super) vars: BTreeMap<SettingWord, String>,
    pub(super) caps: Vec<String>,
    /// The entry it is about: what the agent reads, and its value.
    pub(super) entry: Option<(String, Value)>,
    /// Where its keys are in the file's settings, the first one found giving its line.
    pub(super) at: Vec<Segments>,
    /// It is about a key the file lacks.
    pub(super) lacking: bool,
}

impl Hit {
    /// About the setting `m` of `l`.
    pub(super) fn of(m: &Match, l: &Loaded) -> Hit {
        let key = format!("{}{}", l.shown_table(), m.path());
        Hit { caps: m.caps.clone(), at: vec![m.place.clone()], ..Hit::default() }.var(SettingWord::Key, key)
    }

    /// About a setting `l` lacks, the first of `keys`.
    pub(super) fn lacking(keys: &[KeyPath], l: &Loaded) -> Hit {
        let key = keys.first().map(KeyPath::first).unwrap_or_default();
        let at = key.literal().into_iter().collect();
        Hit { at, lacking: true, ..Hit::default() }.var(SettingWord::Key, format!("{}{key}", l.shown_table()))
    }

    pub(super) fn var(mut self, word: SettingWord, v: impl Into<String>) -> Hit {
        self.vars.insert(word, v.into());
        self
    }

    pub(super) fn entry(self, shown: &str, v: &Value) -> Hit {
        Hit { entry: Some((shown.to_owned(), v.clone())), ..self }
    }
}

/// Every match of `keys` in `doc`, with its path's index.
pub(super) fn all_matches(keys: &[KeyPath], doc: &Value) -> Vec<(usize, Match)> {
    keys.iter().enumerate().flat_map(|(i, p)| p.matches(doc).into_iter().map(move |m| (i, m))).collect()
}

/// Whether `when` holds on a document: its setting has one of the entries.
pub(super) fn holds(when: Option<&When>, doc: &Value) -> bool {
    let has = |w: &When| w.key.matches(doc).iter().any(|m| texts(&m.value).iter().any(|t| w.have_one_of.contains(t)));
    when.is_none_or(has)
}

/// The texts a value holds: a list's items, a map's keys, a scalar.
pub(super) fn texts(v: &Value) -> Vec<String> {
    match v {
        Value::Array(a) => a.iter().map(text).collect(),
        Value::Object(o) => o.keys().cloned().collect(),
        Value::Null => Vec::new(),
        v => vec![text(v)],
    }
}

/// A number, from a number or a text holding one.
pub(super) fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// What `path` reaches in an entry, its texts joined by spaces (`{entry.<path>}`).
pub(super) fn texts_at(path: &KeyPath, entry: &Value) -> String {
    path.matches(entry).iter().flat_map(|m| texts(&m.value)).collect::<Vec<_>>().join(" ")
}

/// A value as the agent reads it: `unset` when absent, `{…}` for a map.
pub(super) fn show(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "unset".into(),
        Some(Value::Array(a)) => format!("[{}]", a.iter().map(|x| show(Some(x))).collect::<Vec<_>>().join(", ")),
        Some(Value::Object(_)) => "{…}".into(),
        Some(x) => text(x),
    }
}

/// The line of `l` a hit is about, from 1: its entry's, else its key's, else, for a key it had, that of the nearest
/// table around it; `None` when the file lacks them.
pub(super) fn line(l: &Loaded, h: &Hit) -> Option<u32> {
    let (text, table) = (l.text.as_deref()?, l.table.clone().unwrap_or_default());
    let find = |place: &Segments| l.format.line_of(text, &table.join(place));
    h.at.iter().find_map(|place| {
        let entry = || {
            let (shown, value) = h.entry.as_ref()?;
            find(&place.child(&child(at(l.doc.as_ref()?, place)?, shown, value)?))
        };
        let around = || {
            let above = |p: &Segments| p.split_last().map(|(_, table)| table);
            std::iter::successors(above(place), above).find_map(|p| find(&p)).filter(|_| !h.lacking)
        };
        entry().or_else(|| find(place)).or_else(around)
    })
}

/// The value at `place`, its keys and list indices, in `doc`.
fn at<'v>(doc: &'v Value, place: &Segments) -> Option<&'v Value> {
    place.segments().iter().try_fold(doc, |v, segment| match v {
        Value::Array(items) => items.get(segment.parse::<usize>().ok()?),
        _ => v.get(segment),
    })
}

/// The key or the index, in `within`, of the entry read as `shown` with this `value`: an item of a list that is it or
/// holds it, a key of a map, a line of a text.
fn child(within: &Value, shown: &str, value: &Value) -> Option<String> {
    let bare = |s: &str| s.replace(' ', "");
    let holds = |s: &str| bare(s).contains(&bare(shown));
    match within {
        Value::Array(items) => {
            let index = items.iter().position(|i| i == value).or_else(|| items.iter().position(|i| holds(&text(i))));
            index.map(|i| i.to_string())
        }
        Value::Object(o) => o.contains_key(shown).then(|| shown.to_owned()),
        Value::String(s) => s.lines().position(holds).map(|i| i.to_string()),
        _ => None,
    }
}
