//! The versions a `must` asks for (04.53): `at_least`, `be_in_range_of`, `same_major_as`.

use forge_core::keypath::{KeyPath, Match, text};
use forge_core::output::{Note, NoteKind};
use forge_core::version::{DepVersion, Version, VersionRange};
use forge_packs::model::settings::{Check, SettingWord};
use forge_sdk::version::{npm_lowest, pep440_lowest};
use serde_json::Value;

use super::hit::Hit;
use super::must::Failing;
use super::tree::Loaded;

/// What a value asks of `program`: the text after the program's name and before a build (`npm@11.10.0+sha512.…` is
/// `11.10.0`), the whole value where it names none; `None` when it names another program.
fn asked<'v>(value: &'v str, program: Option<&str>) -> Option<&'v str> {
    let value = value.trim();
    let Some(program) = program else { return Some(value) };
    let version = match value.rsplit_once('@') {
        Some((name, version)) if !name.is_empty() => (name == program).then_some(version)?,
        _ => value,
    };
    Some(version.split('+').next().unwrap_or(version))
}

/// The oldest version a requirement allows: of a program, read as npm writes one (`^11.10`, `>=11.10 <12`); else as
/// Python does (`>=0.9.17,<1`, `==0.10.*`), then as npm does. `None` when it is no version requirement.
fn oldest(requirement: &str, program: Option<&str>) -> Option<Version> {
    let known = |v: DepVersion| match v {
        DepVersion::Known(v) => Some(v),
        DepVersion::Unreadable => None,
    };
    // semver reads an empty text as any version
    let written = Some(requirement).filter(|r| !r.is_empty())?;
    let python = || program.is_none().then(|| known(pep440_lowest(written))).flatten();
    python().or_else(|| known(npm_lowest(written)))
}

/// A requirement that allows something older than `least`: one of `found` does, or none of them can be read as a
/// version and a missing one fails (`missing`).
pub(super) fn below(
    c: &Check,
    found: &[Match],
    (program, least): (Option<&str>, &Version),
    l: &Loaded,
    missing: impl Fn() -> Option<Hit>,
) -> Option<Hit> {
    let values: Vec<(&Match, String)> =
        found.iter().filter_map(|m| Some((m, asked(&text(&m.value), program)?.to_owned()))).collect();
    let read: Vec<Version> = values.iter().filter_map(|(_, v)| oldest(v, program)).collect();
    let said = |hit: Hit| {
        let shown: Vec<&str> = values.iter().map(|(_, v)| v.as_str()).collect();
        let at = values.iter().map(|(m, _)| m.place.clone()).collect();
        Hit { at, lacking: false, ..hit }.var(SettingWord::Value, shown.join(", "))
    };
    match (values.is_empty(), read.is_empty()) {
        (true, _) => missing(),
        (false, true) => missing().map(said),
        (false, false) => read.iter().any(|v| v < least).then(|| said(Hit::lacking(&c.keys, l))),
    }
}

/// The ranges that the version `m` holds is out of. A version file names a release line as a version manager reads it:
/// `22` is any 22.x (04 Formats `be_in_range_of`).
pub(super) fn out_of_range(m: &Match, ranges: &[(usize, Match)], l: &Loaded) -> Vec<Failing> {
    let value = text(&m.value).trim().to_owned();
    let line = VersionRange::parse(value.strip_prefix('v').unwrap_or(&value)).ok();
    let mut out = Vec::new();
    for (_, r) in ranges {
        let range = text(&r.value);
        if line.as_ref().is_some_and(|l| VersionRange::parse(&range).is_ok_and(|range| l.allows_any(&range))) {
            continue;
        }
        let hit = Hit::of(m, l)
            .var(SettingWord::Value, value.clone())
            .var(SettingWord::Range, range)
            .var(SettingWord::RangeKey, r.path());
        // about the file, not a line of it
        out.push(Failing::new(r.path(), Hit { at: Vec::new(), ..hit }));
    }
    out
}

/// A dependency and the major version of its requirement.
struct Required {
    name: String,
    value: String,
    major: Option<u64>,
}

impl Required {
    fn of(m: &Match) -> Required {
        let value = text(&m.value);
        let major = VersionRange::lowest_of(&value).map(|v| v.major());
        Required { name: m.keys.last().cloned().unwrap_or_default(), value, major }
    }

    /// The hit about `m`, on the major version `with_major` where this one is on `major`.
    fn beside(&self, major: u64, (m, with, with_major): (&Match, &Required, u64), l: &Loaded) -> Hit {
        Hit::of(m, l)
            .var(SettingWord::Name, self.name.clone())
            .var(SettingWord::Value, self.value.clone())
            .var(SettingWord::Major, major.to_string())
            .var(SettingWord::With, with.name.clone())
            .var(SettingWord::WithValue, with.value.clone())
            .var(SettingWord::WithMajor, with_major.to_string())
    }
}

/// `same_major_as: [keys]`: the settings at `with` on another major version than `m`; a pair that is not two version
/// ranges is a note.
pub(super) fn majors_beside(m: &Match, with: &[KeyPath], doc: &Value, l: &Loaded) -> (Vec<Failing>, Vec<Note>) {
    let (mut out, mut notes) = (Vec::new(), Vec::new());
    let have = Required::of(m);
    for key in with {
        let Some(o) = key.matches(doc).into_iter().next() else { continue };
        let other = Required::of(&o);
        match have.major.zip(other.major) {
            None => notes.push(Note::new(
                NoteKind::NotEnforced,
                format!(
                    "{}: {} \"{}\" and {} \"{}\" are not both version ranges, so their majors were not compared",
                    l.path, have.name, have.value, other.name, other.value
                ),
            )),
            Some((x, y)) if x != y => out.push(Failing::new(key.to_string(), have.beside(x, (&o, &other, y), l))),
            Some(_) => {}
        }
    }
    (out, notes)
}

/// `same_major_as: each_other`: the matches on another major version than the first one that names a lower version. A
/// value that is no version range (`workspace:*`, a git source) is not compared.
pub(super) fn other_majors(found: &[Match], l: &Loaded) -> Vec<Failing> {
    let mut ranged = found.iter().filter_map(|m| {
        let required = Required::of(m);
        required.major.map(|major| (m, required, major))
    });
    let Some((_, first, major)) = ranged.next() else { return Vec::new() };
    ranged
        .filter(|(_, _, other)| *other != major)
        .map(|(m, with, other)| Failing::new(m.path(), first.beside(major, (m, &with, other), l)))
        .collect()
}
