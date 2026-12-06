//! `related` (04.63): the names a changed file declares, which its related files must name (or, with `mention`,
//! the file's own template in one of them).

use std::collections::BTreeSet;

use forge_packs::model::files::{Related, RelatedRule};

use super::sets::{Comments, Globs, dir_of, join, name_of};
use super::{Said, Tree};

/// The file name without its last extension.
fn stem_of(p: &str) -> &str {
    let n = name_of(p);
    n.rsplit_once('.').map_or(n, |(s, _)| s)
}

/// The path below the outermost of the directories, from the file's own up, that each hold one of `markers` (a
/// package), without its extension: `experimental/client` for `pkg/experimental/client.py`.
fn module_of(tree: &Tree<'_>, path: &str, markers: &[String]) -> String {
    let mut d = dir_of(path).to_owned();
    let mut m = stem_of(path).to_owned();
    let mut top = String::new();
    while !d.is_empty() && markers.iter().any(|k| tree.exists(&format!("{d}/{k}"))) {
        if !top.is_empty() {
            m = format!("{top}/{m}");
        }
        top = name_of(&d).to_owned();
        d = dir_of(&d).to_owned();
    }
    m
}

/// A template filled from `path`: `{file}`, `{dir}`, `{name}`, `{stem}`, `{module}`; empty segments collapsed.
fn template(tree: &Tree<'_>, t: &str, path: &str, markers: &[String]) -> String {
    let module = if t.contains("{module}") { module_of(tree, path, markers) } else { String::new() };
    let filled = forge_core::template::fill(
        t,
        &[("file", path), ("dir", dir_of(path)), ("name", name_of(path)), ("stem", stem_of(path)), ("module", &module)],
    );
    join("", &filled)
}

/// Whether `name` is a word of `text` (not next to a letter, a digit or `_`).
fn has_word(text: &str, name: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    !name.is_empty()
        && text.match_indices(name).any(|(i, _)| {
            !text[..i].chars().next_back().is_some_and(word) && !text[i + name.len()..].chars().next().is_some_and(word)
        })
}

/// `related` (04.63).
pub(super) fn related(tree: &Tree<'_>, t: &Related, says: &str) -> Result<Vec<Said>, String> {
    let globs = Globs::new(tree, t.files.as_deref().unwrap_or_default())?;
    let named_list = t.named.as_deref().unwrap_or_default();
    let named = Globs::new(tree, named_list)?;
    let in_set = |f: &str| {
        let by_files = if t.files.is_some() { globs.has(tree, f) } else { tree.in_scope(f) };
        by_files && (named_list.is_empty() || named.has(tree, name_of(f)))
    };
    let reader = &t.names;
    let package = t.package.as_deref().unwrap_or_default();
    let comments = if t.comments.is_some() { Comments::of(tree) } else { Comments::default() };
    // A related file's text, its comment lines left out.
    let text_of = |p: &str| tree.now(p).map(|x| comments.strip(p, &x));
    let same_globs = Globs::new(tree, t.related.files.as_deref().unwrap_or_default())?;
    let project = tree.project();
    let related_of = |f: &str| -> Vec<String> {
        match &t.related.same {
            Some(key) => {
                let mine = template(tree, key, f, package);
                project
                    .iter()
                    .filter(|x| same_globs.has(tree, x) && x.as_str() != f)
                    .filter(|x| template(tree, key, x, package) == mine)
                    .cloned()
                    .collect()
            }
            None => t.related.templates.iter().flatten().map(|x| template(tree, x, f, package)).collect(),
        }
    };
    let mut out = Vec::new();
    for f in tree.existing().into_iter().filter(|f| in_set(f)) {
        let Some(now) = tree.now(&f) else { continue };
        let base = if tree.in_base(&f) { tree.base(&f) } else { None };
        let names = reader.names(&now, base.as_deref());
        if names.is_empty() {
            continue;
        }
        let related = related_of(&f);
        let file = tree.repo(&f);
        let stem = stem_of(&f).to_owned();
        let dir = tree.repo(dir_of(&f));
        match &t.mention {
            // The file's mention in one of its related files.
            Some(m) => {
                let Some(first) = related.first() else {
                    continue;
                };
                if t.established.is_some() {
                    // The first related file names another file of the set in this directory that declares names.
                    let Some(text) = text_of(first) else { continue };
                    let d = dir_of(&f);
                    let in_use = project.iter().any(|g| {
                        *g != f
                            && dir_of(g) == d
                            && in_set(g)
                            && has_word(&text, &template(tree, m, g, package))
                            && tree.now(g).is_some_and(|x| !reader.names(&x, None).is_empty())
                    });
                    if !in_use {
                        continue;
                    }
                }
                let mine = template(tree, m, &f, package);
                if related.iter().any(|r| text_of(r).is_some_and(|x| has_word(&x, &mine))) {
                    continue;
                }
                let first = tree.repo(first);
                for (name, line) in names {
                    let message = forge_core::template::fill(
                        says,
                        &[("file", &file), ("dir", &dir), ("stem", &stem), ("related", &first), ("name", &name)],
                    );
                    out.push(Said { at: Some(f.clone()), line: Some(line), message });
                }
            }
            // Every name in each related file there.
            None => {
                for r in related.iter().filter(|r| tree.exists(r)) {
                    let text = text_of(r).unwrap_or_default();
                    let missing: Vec<&str> =
                        names.iter().filter(|(n, _)| !has_word(&text, n)).map(|(n, _)| n.as_str()).collect();
                    if !missing.is_empty() {
                        let message = forge_core::template::fill(
                            says,
                            &[
                                ("file", &file),
                                ("dir", &dir),
                                ("stem", &stem),
                                ("related", &tree.repo(r)),
                                ("missing", &missing.join(", ")),
                            ],
                        );
                        out.push(Said { at: None, line: None, message });
                    }
                }
            }
        }
    }
    Ok(out)
}

/// 04.129: the run's files (repository paths) mapped through the `related` rules of a data: each file takes the
/// first rule whose `named` globs match its unit-relative path or name, and is replaced by the files its `related`
/// templates name that exist (a template with a wildcard: the unit's files it matches); a file no rule names is
/// dropped. Repository paths, sorted, each once.
pub(crate) fn files_via(
    root: &std::path::Path,
    rules: &[RelatedRule],
    unit: &crate::exec::UnitData,
    files: &[String],
) -> Vec<String> {
    use forge_core::glob::{Dialect, Glob};
    let mut out = BTreeSet::new();
    for f in files {
        let rel = unit.relative(f);
        let Some(rule) = rules.iter().find(|r| r.named.is_match(&rel)) else {
            continue;
        };
        for t in &rule.related {
            let filled = join(
                "",
                &forge_core::template::fill(
                    t,
                    &[("file", rel.as_str()), ("dir", dir_of(&rel)), ("name", name_of(&rel)), ("stem", stem_of(&rel))],
                ),
            );
            if forge_core::glob::has_wildcard(&filled) {
                if let Ok(g) = Glob::new(&filled, Dialect::FILES) {
                    out.extend(unit.listing.iter().filter(|p| g.is_match(p)).map(|p| unit.repo_path(p)));
                }
            } else if root.join(unit.repo_path(&filled)).is_file() {
                out.insert(unit.repo_path(&filled));
            }
        }
    }
    out.into_iter().collect()
}
