//! The requirements on versions (04.54): `version-at-least`, `satisfies`, `same-major`.

use fancy_regex::Regex;
use forge_core::output::{Note, NoteKind};
use forge_core::version::{Prerelease, Version, VersionRange, compare_dotted};
use forge_packs::model::keys::VersionAtLeast;
use forge_packs::model::values::Pattern;
use serde_json::Value;

use forge_core::keypath::{Match, text};

use super::{Assertion, Failing, Hit, Loaded, all_matches, paths};

/// The lowest version a range allows (`>=11.10`, `^4.1.0`, `11.12.0`); `None` when it is no range or names no lower
/// version (`*`, `latest`, `workspace:*`, a git source, `<5`).
fn lowest(range: &str) -> Option<Version> {
    VersionRange::parse(range.trim()).ok()?.lowest().filter(|v| v.to_string() != "0.0.0")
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
    let below = |v: &String| lowest(v).is_some_and(|lo| compare_dotted(&lo.to_string(), want).is_lt());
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
    let raw = text(&m.value).trim().to_owned();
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
        let (Some(x), Some(y)) = (lowest(&have).map(|v| v.major()), lowest(&spec).map(|v| v.major())) else {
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
            lowest(&v).map(|x| (m, v, x.major()))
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
