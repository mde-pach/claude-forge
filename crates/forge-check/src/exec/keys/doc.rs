//! Configuration files as values (04.49): a table taken out of a file read by its format, values shown and
//! compared as text, and the line of a key found for a finding (04.55).

use forge_core::keypath::{Segments, text};
use serde_json::Value;

use super::ops::{Hit, Loaded};

/// A value as the agent reads it: `unset` when absent, `{…}` for a map.
pub(crate) fn show(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "unset".into(),
        Some(Value::Array(a)) => format!("[{}]", a.iter().map(|x| show(Some(x))).collect::<Vec<_>>().join(", ")),
        Some(Value::Object(_)) => "{…}".into(),
        Some(x) => text(x),
    }
}

/// A number, from a number or a text holding one.
pub(crate) fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// The line of `l` a hit is about, from 1: its entry's, else its key's, else, for a key it had, that of the nearest
/// table around it; `None` when the file lacks them.
pub(crate) fn line(l: &Loaded, h: &Hit) -> Option<u32> {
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
