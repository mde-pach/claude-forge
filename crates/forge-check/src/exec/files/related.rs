//! `related` (04.63): the names a changed file declares, which its related files must name (or, with `mention`,
//! the file's own template in one of them).

use std::borrow::Cow;
use std::collections::BTreeSet;

use forge_core::glob::Filling;
use forge_core::template::Template;
use forge_core::text::{Dollar, has_word};
use forge_packs::model::files::{
    Lacking, OwnPath, Related, RelatedAsks, RelatedFiles, RelatedRule, Says, Unmentioned, Via, ViaPath,
};
use forge_packs::model::values::LiteralPath;

use super::sets::{Comments, dir_of, join, matches, name_of, path_of};
use super::{Said, Tree};

/// The file name without its last extension.
fn stem_of(p: &str) -> &str {
    let n = name_of(p);
    n.rsplit_once('.').map_or(n, |(s, _)| s)
}

/// The path below the outermost of the directories, from the file's own up, that each hold one of `markers` (a
/// package), without its extension: `experimental/client` for `pkg/experimental/client.py`.
fn module_of(tree: &Tree<'_>, path: &str, markers: &[LiteralPath]) -> String {
    let mut d = dir_of(path).to_owned();
    let mut m = stem_of(path).to_owned();
    let mut top = String::new();
    while !d.is_empty() && markers.iter().filter_map(|k| join(&d, k.as_str())).any(|k| tree.exists(&k)) {
        if !top.is_empty() {
            m = format!("{top}/{m}");
        }
        top = name_of(&d).to_owned();
        d = dir_of(&d).to_owned();
    }
    m
}

/// `related` (04.63).
pub(super) fn related(tree: &Tree<'_>, t: &Related) -> Vec<Said> {
    let comments = if t.comments { Comments::of(tree) } else { Comments::default() };
    let check = Check { tree, t, comments, project: tree.project() };
    let mut out = Vec::new();
    for f in tree.existing().into_iter().filter(|f| check.in_set(f)) {
        let Some(now) = tree.now(&f) else { continue };
        let base = if tree.in_base(&f) { tree.base(&f) } else { None };
        let names = t.names.names(&now, base.as_deref());
        if names.is_empty() {
            continue;
        }
        let related = check.related_of(&f);
        match &t.asks {
            RelatedAsks::Mention { text, established, says } => {
                let first = related.first().filter(|first| !established || check.established(&f, text, first));
                if let Some(first) = first.filter(|_| !check.mentioned(&f, text, &related)) {
                    out.extend(names.iter().map(|(name, line)| check.unmentioned(&f, first, (name, *line), says)));
                }
            }
            RelatedAsks::Names(says) => out.extend(check.every_name(&f, &related, &names, says)),
        }
    }
    out
}

/// One `related` check over a tree: the data, the project's files.
struct Check<'r, 'a> {
    tree: &'r Tree<'a>,
    t: &'r Related,
    comments: Comments<'a>,
    project: Vec<String>,
}

impl Check<'_, '_> {
    /// A template filled from `path`; `None` when it names no path in the repository.
    fn template(&self, template: &Template<OwnPath>, path: &str) -> Option<String> {
        path_of(&template.fill(|hole| match hole {
            OwnPath::File => path.into(),
            OwnPath::Dir => dir_of(path).into(),
            OwnPath::Name => name_of(path).into(),
            OwnPath::Stem => stem_of(path).into(),
            OwnPath::Module => module_of(self.tree, path, &self.t.package).into(),
        }))
    }

    /// Whether the check judges a file: one of its `files` (else in scope) whose name is one of `named`.
    fn in_set(&self, f: &str) -> bool {
        let by_files = match &self.t.files {
            Some(files) => matches(self.tree, files, f),
            None => self.tree.in_scope(f),
        };
        by_files && self.t.named.as_ref().is_none_or(|n| matches(self.tree, n, name_of(f)))
    }

    /// A related file's text, its comment lines left out.
    fn text_of(&self, p: &str) -> Option<String> {
        self.tree.now(p).map(|x| self.comments.strip(p, &x))
    }

    /// A file's related files: the project's files whose text reads as the file's does, or its templates filled.
    fn related_of(&self, f: &str) -> Vec<String> {
        match &self.t.related {
            RelatedFiles::At(templates) => templates.iter().filter_map(|t| self.template(t, f)).collect(),
            RelatedFiles::Same { files, text } => {
                let Some(mine) = self.template(text, f) else {
                    return Vec::new();
                };
                let same = |x: &&String| {
                    matches(self.tree, files, x) && x.as_str() != f && self.template(text, x).as_ref() == Some(&mine)
                };
                self.project.iter().filter(same).cloned().collect()
            }
        }
    }

    /// Whether one of a file's related files holds its mention (`m` filled); a mention naming no path is no question.
    fn mentioned(&self, f: &str, m: &Template<OwnPath>, related: &[String]) -> bool {
        let Some(mine) = self.template(m, f) else {
            return true;
        };
        related.iter().any(|r| self.text_of(r).is_some_and(|x| has_word(&x, &mine, Dollar::Sign)))
    }

    /// The finding of a name of `f` at its line, `first` being its first related file.
    fn unmentioned(&self, f: &str, first: &str, (name, line): (&str, u32), says: &Says<Unmentioned>) -> Said {
        let message = self.tree.say(says, |hole| match hole {
            Unmentioned::File => self.tree.repo(f).into(),
            Unmentioned::Dir => self.tree.repo(dir_of(f)).into(),
            Unmentioned::Stem => stem_of(f).into(),
            Unmentioned::Related => self.tree.repo(first).into(),
            Unmentioned::Name => name.into(),
        });
        Said { at: Some(f.to_owned()), line: Some(line), message }
    }

    /// Whether the first related file names another file of the set in this directory that declares names.
    fn established(&self, f: &str, m: &Template<OwnPath>, first: &str) -> bool {
        let Some(text) = self.text_of(first) else {
            return false;
        };
        let declares = |g: &String| self.tree.now(g).is_some_and(|x| !self.t.names.names(&x, None).is_empty());
        let sibling = |g: &&String| *g != f && dir_of(g) == dir_of(f) && self.in_set(g);
        let named = |g: &String| self.template(m, g).is_some_and(|t| has_word(&text, &t, Dollar::Sign));
        self.project.iter().filter(sibling).any(|g| named(g) && declares(g))
    }

    /// Every name in each related file there: one finding per file that lacks some.
    fn every_name(&self, f: &str, related: &[String], names: &[(String, u32)], says: &Says<Lacking>) -> Vec<Said> {
        let lacking = |r: &String| {
            let text = self.text_of(r).unwrap_or_default();
            let missing: Vec<&str> =
                names.iter().filter(|(n, _)| !has_word(&text, n, Dollar::Sign)).map(|(n, _)| n.as_str()).collect();
            let message = || {
                self.tree.say(says, |hole| match hole {
                    Lacking::File => self.tree.repo(f).into(),
                    Lacking::Dir => self.tree.repo(dir_of(f)).into(),
                    Lacking::Stem => stem_of(f).into(),
                    Lacking::Related => self.tree.repo(r).into(),
                    Lacking::Missing => missing.join(", ").into(),
                })
            };
            (!missing.is_empty()).then(|| Said { at: None, line: None, message: message() })
        };
        related.iter().filter(|r| self.tree.exists(r)).filter_map(lacking).collect()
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
    let mut out = BTreeSet::new();
    for f in files {
        let rel = unit.relative(f);
        let Some(rule) = rules.iter().find(|r| r.named.is_match(&rel)) else {
            continue;
        };
        let value = |hole: &ViaPath| -> Cow<'_, str> {
            match hole {
                ViaPath::File => rel.as_str().into(),
                ViaPath::Dir => dir_of(&rel).into(),
                ViaPath::Name => name_of(&rel).into(),
                ViaPath::Stem => stem_of(&rel).into(),
            }
        };
        for via in &rule.related {
            match via {
                Via::Glob(template) => {
                    let glob = template.fill(|hole| Filling::Text(value(hole)));
                    out.extend(unit.listing.iter().filter(|p| glob.is_match(p)).map(|p| unit.repo_path(p)));
                }
                Via::Path(template) => {
                    let path = path_of(&template.fill(value)).map(|p| unit.repo_path(&p));
                    out.extend(path.filter(|p| root.join(p).is_file()));
                }
            }
        }
    }
    out.into_iter().collect()
}
