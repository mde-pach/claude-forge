//! The requirements on versions (04.54): `version-at-least`, `satisfies`, `same-major`.

use forge_core::output::{Note, NoteKind};
use forge_core::version::{Version, VersionRange};
use forge_packs::model::keys::{KeyAssert, KeyWord, VersionAtLeast};
use serde_json::Value;

use forge_core::keypath::{KeyPath, Match, Segments, text};

use super::{Failing, Hit, Loaded, all_matches, first_key};

/// `version-at-least`: a value allowing below `version` (`want`: the parameter, or the setup's value).
pub(crate) fn version_at_least(
    a: &KeyAssert,
    p: &VersionAtLeast,
    want: &Version,
    doc: &Value,
    l: &Loaded,
) -> Vec<Failing> {
    let mut values: Vec<String> = Vec::new();
    let mut at: Vec<Segments> = Vec::new();
    for (_, m) in all_matches(&a.keys, doc) {
        let t = text(&m.value);
        let v = match &p.pattern {
            Some(re) => match re.first_or_whole(&t) {
                Some(version) => version.trim().to_owned(),
                None => continue,
            },
            None => t,
        };
        at.push(m.place);
        values.push(v);
    }
    let below = |v: &String| VersionRange::lowest_of(v).is_some_and(|lo| lo < *want);
    let pins = if p.required {
        let old = values.iter().any(|v| VersionRange::lowest_of(v).is_none() || below(v));
        (values.is_empty() || old).then(|| if values.is_empty() { "nothing".to_owned() } else { values.join(", ") })
    } else {
        let old: Vec<&str> = values.iter().filter(|v| below(v)).map(String::as_str).collect();
        (!old.is_empty()).then(|| old.join(", "))
    };
    let Some(pins) = pins else { return Vec::new() };
    let key = first_key(a);
    let mut h = Hit::named(l, &key)
        .var(KeyWord::Pins, pins)
        .var(KeyWord::Value, if values.is_empty() { "unset".to_owned() } else { values.join(", ") })
        .var(KeyWord::Want, want.to_string());
    if !at.is_empty() {
        (h.at, h.lacking) = (at, false);
    }
    vec![(String::new(), h, None)]
}

/// `satisfies`: the version at `key` outside a range at `of` (`other`: the other file, read on the same side).
pub(crate) fn satisfies(
    a: &KeyAssert,
    (file, key): (&str, &[KeyPath]),
    doc: &Value,
    l: &Loaded,
    other: Option<&Value>,
) -> Vec<Failing> {
    let Some(odoc) = other else { return Vec::new() };
    let Some((_, m)) = all_matches(&a.keys, doc).into_iter().next() else {
        return Vec::new();
    };
    let raw = text(&m.value).trim().to_owned();
    // A version file names a release line as a version manager reads it: `22` is any 22.x (04 Formats `satisfies`).
    let line = VersionRange::parse(raw.strip_prefix('v').unwrap_or(&raw)).ok();
    let mut out = Vec::new();
    for (_, r) in all_matches(key, odoc) {
        let range = text(&r.value);
        let holds = line.as_ref().is_some_and(|l| VersionRange::parse(&range).is_ok_and(|rg| l.allows_any(&rg)));
        if holds {
            continue;
        }
        let range_key = r.path();
        let mut h = Hit::of(&m, l)
            .var(KeyWord::Value, raw.clone())
            .var(KeyWord::Range, range)
            .var(KeyWord::RangeKey, range_key.clone());
        h.at.clear();
        out.push((range_key, h, Some(file.to_owned())));
    }
    out
}

/// `same-major`: ranges at `key` and `with` whose lowest majors differ; a pair that is not two ranges is a note.
pub(crate) fn same_major(
    a: &KeyAssert,
    with: Option<&[KeyPath]>,
    doc: &Value,
    l: &Loaded,
) -> (Vec<Failing>, Vec<Note>) {
    let (mut out, mut notes) = (Vec::new(), Vec::new());
    let Some(with) = with else {
        return (among(a, doc, l), notes);
    };
    let Some((_, m)) = all_matches(&a.keys, doc).into_iter().next() else {
        return (out, notes);
    };
    let have = text(&m.value);
    let name = m.keys.last().cloned().unwrap_or_default();
    for w in with {
        let Some((_, o)) = all_matches(std::slice::from_ref(w), doc).into_iter().next() else {
            continue;
        };
        let spec = text(&o.value);
        let other = o.keys.last().cloned().unwrap_or_default();
        let (Some(x), Some(y)) =
            (VersionRange::lowest_of(&have).map(|v| v.major()), VersionRange::lowest_of(&spec).map(|v| v.major()))
        else {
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
            .var(KeyWord::Name, name.clone())
            .var(KeyWord::Value, have.clone())
            .var(KeyWord::Major, x.to_string())
            .var(KeyWord::With, other)
            .var(KeyWord::WithValue, spec)
            .var(KeyWord::WithMajor, y.to_string());
        out.push((w.to_string(), h, None));
    }
    (out, notes)
}

/// `same-major` without `with`: the key's matches held to the first one that names a lower version; each range on
/// another major is a finding. A value that is no version range (`workspace:*`, a git source) is not compared.
fn among(a: &KeyAssert, doc: &Value, l: &Loaded) -> Vec<Failing> {
    let ranged: Vec<(Match, String, u64)> = all_matches(&a.keys, doc)
        .into_iter()
        .filter_map(|(_, m)| {
            let v = text(&m.value);
            VersionRange::lowest_of(&v).map(|x| (m, v, x.major()))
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
                .var(KeyWord::Name, name.clone())
                .var(KeyWord::Value, value.clone())
                .var(KeyWord::Major, major.to_string())
                .var(KeyWord::With, other.clone())
                .var(KeyWord::WithValue, spec.clone())
                .var(KeyWord::WithMajor, y.to_string());
            (o.path(), h, None)
        })
        .collect()
}
