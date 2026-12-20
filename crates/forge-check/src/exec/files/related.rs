//! `related` (04.63): the names a changed file declares, which its related files must name (or, with `mention`,
//! the file's own template in one of them).

use std::collections::BTreeSet;

use forge_packs::model::files::{Related, RelatedRule};

use forge_packs::model::values::FilePatterns;

use super::sets::{Comments, Globs, dir_of, join, name_of, path_of};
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
    while !d.is_empty() && markers.iter().filter_map(|k| join(&d, k)).any(|k| tree.exists(&k)) {
        if !top.is_empty() {
            m = format!("{top}/{m}");
        }
        top = name_of(&d).to_owned();
        d = dir_of(&d).to_owned();
    }
    m
}

/// A template filled from `path`: `{file}`, `{dir}`, `{name}`, `{stem}`, `{module}`; empty segments collapsed.
fn template(tree: &Tree<'_>, t: &str, path: &str, markers: &[String]) -> Option<String> {
    let module = if t.contains("{module}") { module_of(tree, path, markers) } else { String::new() };
    path_of(
        t,
        &[("file", path), ("dir", dir_of(path)), ("name", name_of(path)), ("stem", stem_of(path)), ("module", &module)],
    )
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
    let check = Check {
        tree,
        t,
        says,
        files: t.files.as_ref().map(|f| Globs::new(f, None)).transpose()?,
        named: t.named.as_ref().map(|f| Globs::new(f, None)).transpose()?,
        same: Globs::new(t.related.files.as_ref().unwrap_or(&FilePatterns::default()), None)?,
        comments: if t.comments.is_some() { Comments::of(tree) } else { Comments::default() },
        project: tree.project(),
    };
    let mut out = Vec::new();
    for f in tree.existing().into_iter().filter(|f| check.in_set(f)) {
        let Some(now) = tree.now(&f) else { continue };
        let base = if tree.in_base(&f) { tree.base(&f) } else { None };
        let names = t.names.names(&now, base.as_deref());
        if names.is_empty() {
            continue;
        }
        let related = check.related_of(&f);
        match &t.mention {
            Some(m) => out.extend(check.mention(&f, m, &related, names)),
            None => out.extend(check.every_name(&f, &related, &names)),
        }
    }
    Ok(out)
}

/// One `related` check over a tree: the data, its globs, the project's files.
struct Check<'r, 'a> {
    tree: &'r Tree<'a>,
    t: &'r Related,
    says: &'r str,
    files: Option<Globs>,
    named: Option<Globs>,
    /// The files `same` compares.
    same: Globs,
    comments: Comments<'a>,
    project: Vec<String>,
}

impl Check<'_, '_> {
    fn template(&self, template_: &str, path: &str) -> Option<String> {
        template(self.tree, template_, path, self.t.package.as_deref().unwrap_or_default())
    }

    /// Whether the check judges a file: one of its `files` (else in scope) whose name is one of `named`.
    fn in_set(&self, f: &str) -> bool {
        let by_files = match &self.files {
            Some(files) => files.has(self.tree, f),
            None => self.tree.in_scope(f),
        };
        let by_name = self.named.as_ref().is_none_or(|n| n.has(self.tree, name_of(f)));
        by_files && by_name
    }

    /// A related file's text, its comment lines left out.
    fn text_of(&self, p: &str) -> Option<String> {
        self.tree.now(p).map(|x| self.comments.strip(p, &x))
    }

    /// A file's related files: the project's files with the same key, or its templates filled.
    fn related_of(&self, f: &str) -> Vec<String> {
        let Some(key) = &self.t.related.same else {
            return self.t.related.templates.iter().flatten().filter_map(|x| self.template(x, f)).collect();
        };
        let Some(mine) = self.template(key, f) else {
            return Vec::new();
        };
        let same = |x: &&String| {
            self.same.has(self.tree, x) && x.as_str() != f && self.template(key, x).as_ref() == Some(&mine)
        };
        self.project.iter().filter(same).cloned().collect()
    }

    /// The file's mention (`m` filled) in one of its related files: each name is reported when none has it.
    fn mention(&self, f: &str, m: &str, related: &[String], names: Vec<(String, u32)>) -> Vec<Said> {
        let Some(mine) = self.template(m, f) else {
            return Vec::new();
        };
        let Some(first) = related.first().filter(|first| self.established(f, m, first)) else {
            return Vec::new();
        };
        if related.iter().any(|r| self.text_of(r).is_some_and(|x| has_word(&x, &mine))) {
            return Vec::new();
        }
        let first = self.tree.repo(first);
        let said = |(name, line): (String, u32)| Said {
            at: Some(f.to_owned()),
            line: Some(line),
            message: self.say(f, &first, ("name", &name)),
        };
        names.into_iter().map(said).collect()
    }

    /// With `established`, whether the first related file names another file of the set in this directory that
    /// declares names; without it, always.
    fn established(&self, f: &str, m: &str, first: &str) -> bool {
        if self.t.established.is_none() {
            return true;
        }
        let Some(text) = self.text_of(first) else {
            return false;
        };
        let declares = |g: &String| self.tree.now(g).is_some_and(|x| !self.t.names.names(&x, None).is_empty());
        let sibling = |g: &&String| *g != f && dir_of(g) == dir_of(f) && self.in_set(g);
        let named = |g: &String| self.template(m, g).is_some_and(|t| has_word(&text, &t));
        self.project.iter().filter(sibling).any(|g| named(g) && declares(g))
    }

    /// Every name in each related file there: one finding per file that lacks some.
    fn every_name(&self, f: &str, related: &[String], names: &[(String, u32)]) -> Vec<Said> {
        let lacking = |r: &String| {
            let text = self.text_of(r).unwrap_or_default();
            let missing: Vec<&str> =
                names.iter().filter(|(n, _)| !has_word(&text, n)).map(|(n, _)| n.as_str()).collect();
            let message =
                (!missing.is_empty()).then(|| self.say(f, &self.tree.repo(r), ("missing", &missing.join(", "))));
            message.map(|message| Said { at: None, line: None, message })
        };
        related.iter().filter(|r| self.tree.exists(r)).filter_map(lacking).collect()
    }

    /// The data's `says` for a file and a related file, with one more value.
    fn say(&self, f: &str, related: &str, last: (&str, &str)) -> String {
        let (file, dir) = (self.tree.repo(f), self.tree.repo(dir_of(f)));
        let vars = [("file", file.as_str()), ("dir", &dir), ("stem", stem_of(f)), ("related", related), last];
        forge_core::template::fill(self.says, &vars)
    }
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
            let vars =
                [("file", rel.as_str()), ("dir", dir_of(&rel)), ("name", name_of(&rel)), ("stem", stem_of(&rel))];
            if forge_core::glob::has_wildcard(&forge_core::template::fill(t, &vars)) {
                if let Ok(g) = Glob::new(&forge_core::template::fill_glob(t, &vars), Dialect::FILES) {
                    out.extend(unit.listing.iter().filter(|p| g.is_match(p)).map(|p| unit.repo_path(p)));
                }
            } else if let Some(filled) = path_of(t, &vars)
                && root.join(unit.repo_path(&filled)).is_file()
            {
                out.insert(unit.repo_path(&filled));
            }
        }
    }
    out.into_iter().collect()
}
