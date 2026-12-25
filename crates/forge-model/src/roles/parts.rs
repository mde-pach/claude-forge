//! A role's config parts (spec 03 Formats, `roles/<name>.yaml`: Part): the patterns each part that applies gives,
//! its templates filled with the values read from its source.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::glob::{Dialect, Filling, GlobEntry, GlobTemplate, Polarity};
use forge_packs::model::role_config::{Each, NEAREST_DIR, Nearest, Part, RoleGlob, RoleHole, RoleValue};
use forge_packs::model::support::Role;
use serde_json::Value;

use super::PatternSource;
use super::source::{Doc, read_source, read_value};
use forge_core::relpath::dir_of;

use crate::files::RepoFiles;
use crate::patterns::{By, PathPattern};

/// Patterns, with where they come from.
type Patterns = Vec<(GlobEntry, PatternSource)>;

/// The values read, by name: a project's setting is a glob, `!glob` excludes.
type Read = BTreeMap<String, Vec<GlobEntry>>;

/// A role's patterns from its config parts: the parts that apply, in order; `None` when none does.
pub(super) fn from_config(role: &Role, files: &RepoFiles, notes: &mut Vec<String>) -> Option<Patterns> {
    let mut out = Vec::new();
    let mut applied = false;
    for part in &role.config {
        let given = read_part(part, files, notes).or_else(|| {
            let otherwise = part.otherwise.entries();
            (!otherwise.is_empty()).then(|| otherwise.iter().map(|g| (g.clone(), PatternSource::Default)).collect())
        });
        applied |= given.is_some();
        out.extend(given.into_iter().flatten());
    }
    applied.then_some(out)
}

/// What a part gives; `None`: it does not apply.
fn read_part(p: &Part, files: &RepoFiles, notes: &mut Vec<String>) -> Option<Patterns> {
    if let Some(n) = &p.nearest {
        return nearest(n, &p.patterns, files);
    }
    if p.from.is_empty() {
        return Some(filled(&p.patterns, &Read::new(), &PatternSource::Default));
    }
    let doc = p.from.iter().find_map(|s| read_source(s, files))?;
    let templates: Vec<_> = globs_of(&p.patterns).chain(p.each.iter().flat_map(|e| &e.files)).collect();
    let read = apply_values(files, &doc, Recipe { values: &p.values, needs: &p.needs, templates: &templates }, notes)?;
    match &p.each {
        None => Some(filled(&p.patterns, &read, &PatternSource::Config(doc.file))),
        Some(each) => each_file(each, &read, files, notes),
    }
}

/// The templates of a part's patterns.
fn globs_of(patterns: &[RoleGlob]) -> impl Iterator<Item = &GlobTemplate<RoleHole>> {
    patterns.iter().map(|p| &p.glob)
}

/// An `each` part: its values and patterns read in each file its `files` give (and its `matches` keeps).
fn each_file(each: &Each, read: &Read, files: &RepoFiles, notes: &mut Vec<String>) -> Option<Patterns> {
    let mut targets: Vec<String> = Vec::new();
    for GlobEntry { glob, .. } in each.files.iter().flat_map(|t| fill(t, read)) {
        let found = if glob.is_literal() {
            vec![glob.as_str().to_owned()]
        } else {
            let pattern = PathPattern { polarity: Polarity::Include, by: By::Repository, glob };
            files.matching(&[pattern]).into_iter().map(str::to_owned).collect()
        };
        for f in found {
            if !targets.contains(&f) {
                targets.push(f);
            }
        }
    }
    targets.retain(|f| each.matches.as_ref().is_none_or(|re| re.is_match(f)));
    let templates: Vec<_> = globs_of(&each.patterns).collect();
    let recipe = Recipe { values: &each.values, needs: &each.needs, templates: &templates };
    let mut out = Vec::new();
    for f in targets {
        let Some(text) = files.contains(&f).then(|| files.text(&f)).flatten() else { continue };
        let doc = Doc { file: f.clone(), value: Value::String(text.to_string()) };
        if let Some(read) = apply_values(files, &doc, recipe, notes) {
            out.extend(filled(&each.patterns, &read, &PatternSource::Config(f)));
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Patterns filled with the values read, each from `source`; one that excludes, or filled with a value that does,
/// excludes.
fn filled(patterns: &[RoleGlob], read: &Read, source: &PatternSource) -> Patterns {
    let one = |p: &RoleGlob| {
        fill(&p.glob, read)
            .into_iter()
            .map(|e| if p.polarity == Polarity::Exclude { excluding(e) } else { e })
            .collect()
    };
    patterns.iter().flat_map(|p| -> Vec<GlobEntry> { one(p) }).map(|g| (g, source.clone())).collect()
}

/// `entry`, excluding.
fn excluding(entry: GlobEntry) -> GlobEntry {
    GlobEntry { polarity: Polarity::Exclude, ..entry }
}

/// Each manifest whose key equals the value selects its directory, down to the manifests below it that do not
/// (excluded). Templates without `{dir}` are given once.
fn nearest(n: &Nearest, templates: &[RoleGlob], files: &RepoFiles) -> Option<Patterns> {
    let named = PathPattern::of_name(n.file.clone());
    let skipped = |f: &str| dir_of(f).split('/').any(|seg| n.skip.iter().any(|s| s == seg));
    let manifests: Vec<&str> = files.matching(&[named]).into_iter().filter(|f| !skipped(f)).collect();
    let selects = |f: &&&str| {
        let value = n.format.and_then(|as_| files.document(f, as_)).and_then(Result::ok).and_then(|v| n.key.value(&v));
        value.is_some_and(|v| v.as_str() == Some(n.equals.as_str()))
    };
    let selected: BTreeSet<String> = manifests.iter().filter(selects).map(|f| dir_of(f).to_owned()).collect();
    if selected.is_empty() {
        return None;
    }
    let below_selected = |d: &&str| selected.iter().any(|e| forge_core::relpath::under(e, d));
    let excluded: Vec<&str> =
        manifests.iter().map(|f| dir_of(f)).filter(|d| !selected.contains(*d)).filter(below_selected).collect();
    let named = |p: &&RoleGlob| p.glob.holes().any(|h| h.as_str() == NEAREST_DIR);
    let (in_dir, plain): (Vec<&RoleGlob>, Vec<&RoleGlob>) = templates.iter().partition(named);
    let at = |p: &RoleGlob, d: &str| GlobEntry {
        polarity: p.polarity,
        glob: p.glob.fill(|_| Filling::Text(d.to_owned().into())),
    };
    let mut patterns: Vec<GlobEntry> = plain.into_iter().map(|p| at(p, "")).collect();
    patterns.extend(in_dir.iter().flat_map(|p| selected.iter().map(|d| at(p, d))));
    patterns.extend(in_dir.iter().flat_map(|p| excluded.iter().map(|d| excluding(at(p, d)))));
    let source = PatternSource::Config(n.file.to_string());
    Some(patterns.into_iter().map(|g| (g, source.clone())).collect())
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

/// What a part (or its `each`) reads from a source: its values, the values it needs, its templates.
#[derive(Clone, Copy)]
struct Recipe<'a> {
    values: &'a BTreeMap<String, RoleValue>,
    needs: &'a [String],
    templates: &'a [&'a GlobTemplate<RoleHole>],
}

/// Values, `needs` and templates against one source; `None`: they do not apply.
fn apply_values(files: &RepoFiles, doc: &Doc, recipe: Recipe<'_>, notes: &mut Vec<String>) -> Option<Read> {
    let Recipe { values, needs, templates } = recipe;
    let mut read = BTreeMap::new();
    let mut nonempty = Vec::new();
    for (name, spec) in values {
        let mut items = read_value(files, doc, spec, notes).ok()?;
        if !items.is_empty() {
            nonempty.push(name.clone());
        } else if let Some(d) = &spec.default {
            items.clone_from(d);
        } else {
            continue;
        }
        // a setting that is no glob gives no pattern: it is said under the role (03.47)
        let globs = items.iter().filter_map(|i| match GlobEntry::parse(i, Dialect::FILES) {
            Ok(entry) => Some(entry),
            Err(e) => {
                notes.push(e.to_string());
                None
            }
        });
        read.insert(name.clone(), globs.collect());
    }
    if !needs.is_empty() && !needs.iter().any(|w| nonempty.contains(w)) {
        return None;
    }
    let all_read = templates.iter().flat_map(|t| t.holes()).all(|h| read.contains_key(h.as_str()));
    all_read.then_some(read)
}
