//! A role's config parts (spec 03 Formats, `roles/<name>.yaml`: Part): the patterns each part that applies gives,
//! its templates filled with the values read from its source.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::glob::{Dialect, Glob, has_wildcard};
use forge_packs::model::role_config::{Each, Nearest, Part, RoleValue};
use forge_packs::model::support::Role;
use serde_json::Value;

use super::PatternSource;
use super::source::{Doc, read_source, read_value};
use crate::doc;
use crate::files::{RepoFiles, dirname};

/// Patterns as written, with where they come from.
type Patterns = Vec<(String, PatternSource)>;

/// The values read, by name.
type Read = BTreeMap<String, Vec<String>>;

/// A role's patterns from its config parts: the parts that apply, in order; `None` when none does.
pub(super) fn from_config(role: &Role, files: &RepoFiles, notes: &mut Vec<String>) -> Option<Patterns> {
    let mut out = Vec::new();
    let mut applied = false;
    for part in &role.config {
        let given = read_part(part, files, notes).or_else(|| {
            (!part.otherwise.is_empty())
                .then(|| part.otherwise.iter().map(|g| (g.clone(), PatternSource::Default)).collect())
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
        return Some(p.patterns.iter().map(|g| (g.clone(), PatternSource::Default)).collect());
    }
    let doc = p.from.iter().find_map(|s| read_source(s, files))?;
    let templates: Vec<String> = p.patterns.iter().chain(p.each.iter().flat_map(|e| &e.files)).cloned().collect();
    let read = apply_values(files, &doc, Recipe { values: &p.values, needs: &p.needs, templates: &templates }, notes)?;
    match &p.each {
        None => Some(filled(&p.patterns, &read, &PatternSource::Config(doc.file))),
        Some(each) => each_file(each, &read, files, notes),
    }
}

/// An `each` part: its values and patterns read in each file its `files` give (and its `matches` keeps).
fn each_file(each: &Each, read: &Read, files: &RepoFiles, notes: &mut Vec<String>) -> Option<Patterns> {
    let mut targets: Vec<String> = Vec::new();
    for entry in each.files.iter().flat_map(|t| fill(t, read)) {
        let found = if has_wildcard(&entry) { glob_files(&entry, files, notes) } else { vec![entry] };
        for f in found {
            if !targets.contains(&f) {
                targets.push(f);
            }
        }
    }
    targets.retain(|f| each.matches.as_ref().is_none_or(|re| re.is_match(f)));
    let recipe = Recipe { values: &each.values, needs: &each.needs, templates: &each.patterns };
    let mut out = Vec::new();
    for f in targets {
        let Some(text) = files.text(&f) else { continue };
        let doc = Doc { file: f.clone(), value: Value::String(text.to_string()) };
        if let Some(read) = apply_values(files, &doc, recipe, notes) {
            out.extend(filled(&each.patterns, &read, &PatternSource::Config(f)));
        }
    }
    (!out.is_empty()).then_some(out)
}

/// The repository files a glob reaches; a glob that does not compile is noted.
fn glob_files(entry: &str, files: &RepoFiles, notes: &mut Vec<String>) -> Vec<String> {
    match Glob::new(entry, Dialect::FILES) {
        Ok(glob) => files.paths().iter().filter(|f| glob.is_match(f) && files.reaches(entry, f)).cloned().collect(),
        Err(e) => {
            notes.push(e.to_string());
            Vec::new()
        }
    }
}

/// Templates filled with the values read, each pattern from `source`.
fn filled(templates: &[String], read: &Read, source: &PatternSource) -> Patterns {
    templates.iter().flat_map(|t| fill(t, read)).map(|g| (g, source.clone())).collect()
}

/// Each manifest whose key equals the value selects its directory, down to the manifests below it that do not
/// (excluded). Templates without `{dir}` are given once.
fn nearest(n: &Nearest, templates: &[String], files: &RepoFiles) -> Option<Patterns> {
    let suffix = format!("/{}", n.file);
    let skipped = |f: &str| dirname(f).split('/').any(|seg| n.skip.iter().any(|s| s == seg));
    let manifests: Vec<&String> =
        files.paths().iter().filter(|f| (**f == n.file || f.ends_with(&suffix)) && !skipped(f)).collect();
    let selects = |f: &&&String| {
        let value = files.text(f).and_then(|t| n.format.parse(&t).ok()).and_then(|v| doc::navigate(&v, &n.key));
        value.is_some_and(|v| v.as_str() == Some(n.equals.as_str()))
    };
    let selected: BTreeSet<String> = manifests.iter().filter(selects).map(|f| dirname(f).to_owned()).collect();
    if selected.is_empty() {
        return None;
    }
    let below_selected = |d: &&str| selected.iter().any(|e| e.is_empty() || d.starts_with(&format!("{e}/")));
    let excluded: Vec<&str> =
        manifests.iter().map(|f| dirname(f)).filter(|d| !selected.contains(*d)).filter(below_selected).collect();
    let with = |d: &str| BTreeMap::from([("dir".to_owned(), vec![d.to_owned()])]);
    let (dir_templates, plain): (Vec<&String>, Vec<&String>) =
        templates.iter().partition(|t| !vars_of(t, &|v| v == "dir").is_empty());
    let mut patterns: Vec<String> = plain.into_iter().cloned().collect();
    for t in &dir_templates {
        patterns.extend(selected.iter().flat_map(|d| fill(t, &with(d))));
    }
    for t in &dir_templates {
        patterns.extend(excluded.iter().flat_map(|d| fill(t, &with(d))).map(|p| format!("!{p}")));
    }
    let source = PatternSource::Config(n.file.clone());
    Some(patterns.into_iter().map(|g| (g, source.clone())).collect())
}

/// The `{name}`s of a template that `known` accepts, in order, each once.
fn vars_of(template: &str, known: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in forge_core::template::placeholders(template).into_iter().filter(|n| known(n)) {
        if !out.iter().any(|v| v == name) {
            out.push(name.to_owned());
        }
    }
    out
}

/// A template with its values put in: one pattern per combination of items (the first value outermost); an
/// empty path segment collapses (`{dir}/**` with `dir` empty is `**`).
fn fill(template: &str, values: &Read) -> Vec<String> {
    let vars = vars_of(template, &|n| values.contains_key(n));
    if vars.is_empty() {
        return vec![template.to_owned()];
    }
    let mut combos: Vec<Vec<(&str, &str)>> = vec![Vec::new()];
    for v in &vars {
        combos = combos
            .iter()
            .flat_map(|c| values[v].iter().map(|x| c.iter().copied().chain([(v.as_str(), x.as_str())]).collect()))
            .collect();
    }
    let collapse = |p: String| {
        let (bang, rest) = p.strip_prefix('!').map_or(("", p.as_str()), |r| ("!", r));
        let segs: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
        format!("{bang}{}", segs.join("/"))
    };
    combos.into_iter().map(|c| collapse(forge_core::template::fill(template, &c))).collect()
}

/// What a part (or its `each`) reads from a source: its values, the values it needs, its templates.
#[derive(Clone, Copy)]
struct Recipe<'a> {
    values: &'a BTreeMap<String, RoleValue>,
    needs: &'a [String],
    templates: &'a [String],
}

/// Values, `needs` and templates against one source; `None`: they do not apply.
fn apply_values(files: &RepoFiles, doc: &Doc, recipe: Recipe<'_>, notes: &mut Vec<String>) -> Option<Read> {
    let Recipe { values, needs, templates } = recipe;
    let mut read = BTreeMap::new();
    let mut nonempty = Vec::new();
    for (name, spec) in values {
        let items = read_value(files, doc, spec, notes).ok()?;
        if !items.is_empty() {
            nonempty.push(name.clone());
            read.insert(name.clone(), items);
        } else if let Some(d) = &spec.default {
            read.insert(name.clone(), d.clone());
        }
    }
    if !needs.is_empty() && !needs.iter().any(|w| nonempty.contains(w)) {
        return None;
    }
    let all_read =
        templates.iter().flat_map(|t| vars_of(t, &|n| values.contains_key(n))).all(|v| read.contains_key(&v));
    all_read.then_some(read)
}
