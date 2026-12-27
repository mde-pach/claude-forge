//! A role's config parts (spec 03 Formats, `roles/<name>.yaml`: Part): the patterns each part that counts gives, its
//! templates filled with the values read from its source.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::glob::{Dialect, Filling, GlobEntry, GlobTemplate, Polarity};
use forge_core::relpath::{dir_of, under};
use forge_packs::model::data::EngineData;
use forge_packs::model::file_test::Nearest;
use forge_packs::model::role_config::{From, Invalid, NEAREST_DIR, Part, RoleGlob, RoleHole, RoleValue};
use forge_packs::model::support::Role;
use forge_packs::model::values::LiteralPath;

use super::source::{Doc, read_source, read_value};
use super::{PatternSource, RolePattern, pattern};
use crate::files::RepoFiles;
use crate::patterns::PathPattern;

/// The values read, by name: a project's setting is a glob, `!glob` excludes.
type Read = BTreeMap<String, Vec<GlobEntry>>;

/// The project's files, and the formats of their names.
type Project<'a> = (&'a RepoFiles, &'a EngineData);

/// A role's patterns from its config parts: the parts that count, in order; `None` when none does.
pub(super) fn from_config(role: &Role, project: Project<'_>, notes: &mut Vec<String>) -> Option<Vec<RolePattern>> {
    let counted: Vec<_> = role.config.iter().filter_map(|part| read_part(part, project, notes)).collect();
    (!counted.is_empty()).then(|| counted.into_iter().flatten().collect())
}

/// What a part gives; `None`: it does not count.
fn read_part(part: &Part, project: Project<'_>, notes: &mut Vec<String>) -> Option<Vec<RolePattern>> {
    let (sources, values) = match &part.from {
        From::Nothing => return Some(filled(&part.patterns, &Read::new(), &PatternSource::Default)),
        From::Nearest(nearest) => return below_nearest(nearest, &part.patterns, project),
        From::First(sources, values) => (sources, values),
    };
    let docs = sources.iter().map(|s| read_source(s, project.0, project.1)).find(|docs| !docs.is_empty())?;
    let of_doc = |doc: Doc| {
        let read = read_values(&doc, values, &part.patterns, notes)?;
        Some(filled(&part.patterns, &read, &PatternSource::Config(doc.file)))
    };
    let counted: Vec<_> = docs.into_iter().filter_map(of_doc).collect();
    (!counted.is_empty()).then(|| counted.into_iter().flatten().collect())
}

/// Patterns filled with the values read, each from `source`; one that excludes, or filled with a value that does,
/// excludes.
fn filled(patterns: &[RoleGlob], read: &Read, source: &PatternSource) -> Vec<RolePattern> {
    let of = |p: &RoleGlob, e: GlobEntry| match p.polarity {
        Polarity::Include => e,
        Polarity::Exclude => GlobEntry { polarity: Polarity::Exclude, ..e },
    };
    let all = patterns.iter().flat_map(|p| fill(&p.glob, read).into_iter().map(move |e| of(p, e)));
    all.map(|entry| pattern(entry, source.clone())).collect()
}

/// The patterns in the directory of each file of the name that passes, down to the next file of the name. Templates
/// without `{dir}` are given once.
fn below_nearest(nearest: &Nearest, templates: &[RoleGlob], (files, formats): Project<'_>) -> Option<Vec<RolePattern>> {
    let named: Vec<PathPattern> = nearest.files.iter().filter_map(|f| PathPattern::named(f.as_str())).collect();
    let found = files.matching(&named);
    let passes = |f: &&&str| {
        let document = || formats.format_of(f).ok().and_then(|format| files.document(f, format))?.ok();
        nearest.passes(files.text(f).as_deref(), &document)
    };
    let selected: BTreeSet<&str> = found.iter().filter(passes).map(|f| dir_of(f)).collect();
    if selected.is_empty() {
        return None;
    }
    let every: BTreeSet<&str> = found.iter().map(|f| dir_of(f)).collect();
    // the topmost of those below: a directory comes before what it holds
    let next = |dir: &str| {
        let mut next: Vec<String> = Vec::new();
        for below in every.iter().filter(|d| **d != dir && under(dir, d)) {
            if !next.iter().any(|above| under(above, below)) {
                next.push((*below).to_owned());
            }
        }
        next
    };
    let source = PatternSource::Config(nearest.files.iter().map(LiteralPath::as_str).collect::<Vec<_>>().join(", "));
    let at = |p: &RoleGlob, dir: &str| {
        let glob = p.glob.fill(|_| Filling::Text(dir.to_owned().into()));
        pattern(GlobEntry { polarity: p.polarity, glob }, source.clone())
    };
    let in_dir = |p: &RoleGlob| p.glob.holes().any(|h| h.as_str() == NEAREST_DIR);
    let below = |p: &RoleGlob, dir: &str| {
        let RolePattern { pattern, source } = at(p, dir);
        RolePattern { pattern: PathPattern { down_to: next(dir), ..pattern }, source }
    };
    let of = |p| if in_dir(p) { selected.iter().map(|dir| below(p, dir)).collect() } else { vec![at(p, "")] };
    Some(templates.iter().flat_map(of).collect())
}

/// A template with its values put in: one glob per combination of items (the first value outermost), excluding when one
/// of them does.
fn fill(template: &GlobTemplate<RoleHole>, values: &Read) -> Vec<GlobEntry> {
    let mut vars: Vec<&str> = Vec::new();
    for name in template.holes().map(RoleHole::as_str).filter(|n| values.contains_key(*n)) {
        if !vars.contains(&name) {
            vars.push(name);
        }
    }
    let mut combos: Vec<Vec<(&str, &GlobEntry)>> = vec![Vec::new()];
    for v in &vars {
        combos = combos
            .iter()
            .flat_map(|c| values[*v].iter().map(|x| c.iter().copied().chain([(*v, x)]).collect()))
            .collect();
    }
    let one = |c: Vec<(&str, &GlobEntry)>| {
        let item = |h: &RoleHole| c.iter().find(|(n, _)| *n == h.as_str());
        let glob = template.fill(|h| item(h).map_or(Filling::Text("".into()), |(_, e)| Filling::Glob(&e.glob)));
        let excludes = c.iter().any(|(_, e)| e.polarity == Polarity::Exclude);
        GlobEntry { polarity: if excludes { Polarity::Exclude } else { Polarity::Include }, glob }
    };
    combos.into_iter().map(one).collect()
}

/// The values read in `doc`; `None`: the part does not count, since a value its `patterns` name has nothing, or one that
/// says so was refused. What was refused of a value they name is noted (03.47).
fn read_values(
    doc: &Doc,
    values: &BTreeMap<String, RoleValue>,
    patterns: &[RoleGlob],
    notes: &mut Vec<String>,
) -> Option<Read> {
    let mut read = Read::new();
    let mut counts = true;
    for (name, spec) in values {
        let mut taken = read_value(doc, spec);
        counts &= spec.invalid != Invalid::Fail || taken.refused.is_empty();
        if !patterns.iter().flat_map(|p| p.glob.holes()).any(|h| h.as_str() == name) {
            continue;
        }
        notes.append(&mut taken.refused);
        if taken.items.is_empty() {
            taken.items = spec.default.clone().unwrap_or_default();
        }
        // a setting that is no glob gives no pattern: it is said under the role (03.47)
        let globs: Vec<GlobEntry> = (taken.items.iter())
            .filter_map(|i| GlobEntry::parse(i, Dialect::Files).map_err(|e| notes.push(e.to_string())).ok())
            .collect();
        counts &= !globs.is_empty();
        read.insert(name.clone(), globs);
    }
    counts.then_some(read)
}
