//! `related` (04.63): the names a changed file declares, which its related files must name (or, with `mention`,
//! the file's own template in one of them).

use std::collections::BTreeSet;

use fancy_regex::Regex;
use serde::Deserialize;

use super::sets::{Block, BlockW, Comments, Globs, SetW, dir_of, fill, join, name_of, regex};
use super::{Said, Tree};

#[derive(Debug, Clone, Deserialize)]
pub(super) struct NameSourceW {
    pattern: Option<String>,
    within: Option<BlockW>,
    has: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct NamesW {
    first: Vec<NameSourceW>,
    #[serde(default)]
    new: bool,
    #[serde(default)]
    known: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct RelatedFilesW {
    #[serde(default)]
    templates: Vec<String>,
    #[serde(default)]
    files: Vec<String>,
    same: Option<String>,
}

/// `related` as written.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct RelatedW {
    #[serde(flatten)]
    set: SetW,
    #[serde(default)]
    named: Vec<String>,
    names: NamesW,
    related: RelatedFilesW,
    #[serde(default)]
    package: Vec<String>,
    mention: Option<String>,
    #[serde(default)]
    established: bool,
    #[serde(default)]
    comments: bool,
}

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
    let filled = fill(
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

/// A name source, compiled.
struct Source {
    within: Option<Block>,
    pattern: Option<Regex>,
    has: Option<Regex>,
}

impl Source {
    fn new(s: &NameSourceW) -> Result<Source, String> {
        Ok(Source {
            within: s.within.as_ref().map(Block::new).transpose()?,
            pattern: s.pattern.as_deref().map(regex).transpose()?,
            has: s.has.as_deref().map(regex).transpose()?,
        })
    }

    /// The names of `lines`, with their line; `None`: the source does not apply.
    fn names(&self, lines: &[&str]) -> Option<Vec<(String, u32)>> {
        let blocks = match &self.within {
            None if lines.is_empty() => Vec::new(),
            None => vec![(0, lines.len() - 1)],
            Some(b) => b.ranges(lines),
        };
        if self.within.is_some() && blocks.is_empty() {
            return None;
        }
        let line_no = |i: usize| u32::try_from(i + 1).unwrap_or(u32::MAX);
        let mut out = Vec::new();
        for (a, b) in blocks {
            match &self.pattern {
                Some(p) => {
                    for (i, l) in lines.iter().enumerate().take(b + 1).skip(a) {
                        for c in p.captures_iter(l).filter_map(Result::ok) {
                            if let Some(m) = c.get(1) {
                                out.push((m.as_str().to_owned(), line_no(i)));
                            }
                        }
                    }
                }
                None => {
                    let held =
                        self.has.as_ref().is_none_or(|h| lines[a..=b].iter().any(|l| h.is_match(l).unwrap_or(false)));
                    let name = self
                        .within
                        .as_ref()
                        .and_then(|blk| blk.from.captures(lines[a]).ok().flatten())
                        .and_then(|c| c.get(1).map(|m| m.as_str().to_owned()));
                    if let (true, Some(n)) = (held, name) {
                        out.push((n, line_no(a)));
                    }
                }
            }
        }
        Some(out)
    }
}

/// A file's names, as `names` reads them.
struct NameReader {
    first: Vec<Source>,
    new: bool,
    known: Vec<Regex>,
}

impl NameReader {
    fn new(n: &NamesW) -> Result<NameReader, String> {
        Ok(NameReader {
            first: n.first.iter().map(Source::new).collect::<Result<_, _>>()?,
            new: n.new,
            known: n.known.iter().map(|k| regex(k)).collect::<Result<_, _>>()?,
        })
    }

    /// The names a file declares now, by the first source that applies, each once; with `new`, those its base copy
    /// (`None`: it had none) did not have, by any source or `known`.
    fn names(&self, now: &str, base: Option<&str>) -> Vec<(String, u32)> {
        let lines: Vec<&str> = now.lines().collect();
        let found = self.first.iter().find_map(|s| s.names(&lines)).unwrap_or_default();
        let mut seen = BTreeSet::new();
        let mut names: Vec<(String, u32)> = found.into_iter().filter(|(n, _)| seen.insert(n.clone())).collect();
        if self.new {
            let mut then: BTreeSet<String> = BTreeSet::new();
            if let Some(b) = base {
                let lines: Vec<&str> = b.lines().collect();
                then.extend(self.first.iter().filter_map(|s| s.names(&lines)).flatten().map(|(n, _)| n));
                for k in &self.known {
                    for l in &lines {
                        for c in k.captures_iter(l).filter_map(Result::ok) {
                            if let Some(m) = c.get(1) {
                                then.insert(m.as_str().to_owned());
                            }
                        }
                    }
                }
            }
            names.retain(|(n, _)| !then.contains(n));
        }
        names
    }
}

/// `related` (04.63).
pub(super) fn related(tree: &Tree<'_>, t: &RelatedW, common: &SetW, says: &str) -> Result<Vec<Said>, String> {
    let set = t.set.or(common);
    let globs = Globs::new(tree, set.files.as_deref().unwrap_or_default())?;
    let named = Globs::new(tree, &t.named)?;
    let in_set = |f: &str| {
        let by_files = if set.files.is_some() { globs.has(tree, f) } else { tree.in_scope(f) };
        by_files && (t.named.is_empty() || named.has(tree, name_of(f)))
    };
    let reader = NameReader::new(&t.names)?;
    let comments = if t.comments { Comments::of(tree) } else { Comments::default() };
    // A related file's text, its comment lines left out.
    let text_of = |p: &str| tree.now(p).map(|x| comments.strip(p, &x));
    let same_globs = Globs::new(tree, &t.related.files)?;
    let project = tree.project();
    let related_of = |f: &str| -> Vec<String> {
        match &t.related.same {
            Some(key) => {
                let mine = template(tree, key, f, &t.package);
                project
                    .iter()
                    .filter(|x| same_globs.has(tree, x) && x.as_str() != f)
                    .filter(|x| template(tree, key, x, &t.package) == mine)
                    .cloned()
                    .collect()
            }
            None => t.related.templates.iter().map(|x| template(tree, x, f, &t.package)).collect(),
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
                if t.established {
                    // The first related file names another file of the set in this directory that declares names.
                    let Some(text) = text_of(first) else { continue };
                    let d = dir_of(&f);
                    let in_use = project.iter().any(|g| {
                        *g != f
                            && dir_of(g) == d
                            && in_set(g)
                            && has_word(&text, &template(tree, m, g, &t.package))
                            && tree.now(g).is_some_and(|x| !reader.names(&x, None).is_empty())
                    });
                    if !in_use {
                        continue;
                    }
                }
                let mine = template(tree, m, &f, &t.package);
                if related.iter().any(|r| text_of(r).is_some_and(|x| has_word(&x, &mine))) {
                    continue;
                }
                let first = tree.repo(first);
                for (name, line) in names {
                    let message = fill(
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
                        let message = fill(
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

/// 04.129: the run's files (repository paths) mapped through the `related` entry of the data `data`: each file takes
/// the first rule whose `named` globs match its unit-relative path, and is replaced by the files its `related`
/// templates name that exist (a template with a wildcard: the unit's files it matches); a file no rule names is
/// dropped. Repository paths, sorted, each once.
pub(crate) fn files_via(
    root: &std::path::Path,
    catalog: &forge_packs::Catalog,
    data: &str,
    unit: &crate::exec::UnitData,
    files: &[String],
) -> Vec<String> {
    use forge_core::glob::{Dialect, Glob};
    #[derive(Deserialize)]
    struct Rule {
        named: Vec<String>,
        related: Vec<String>,
    }
    let rules: Vec<(Vec<Glob>, Vec<String>)> = catalog
        .all_data()
        .find(|d| d.name.as_str() == data)
        .and_then(|d| d.entries.get("related"))
        .and_then(|v| serde_json::from_value::<Vec<Rule>>(v.clone()).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.named.iter().filter_map(|g| Glob::new(g, Dialect::FILES).ok()).collect(), r.related))
        .collect();
    let mut out = BTreeSet::new();
    for f in files {
        let rel = unit.relative(f);
        // `named` is matched against the file's name, and its unit-relative path (a glob with a `/`)
        let named_by = |g: &Glob| g.is_match(&rel) || g.is_match(name_of(&rel));
        let Some((_, templates)) = rules.iter().find(|(named, _)| named.iter().any(named_by)) else {
            continue;
        };
        for t in templates {
            let filled = join(
                "",
                &fill(
                    t,
                    &[("file", rel.as_str()), ("dir", dir_of(&rel)), ("name", name_of(&rel)), ("stem", stem_of(&rel))],
                ),
            );
            if filled.contains(['*', '?', '[', '{']) {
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
