//! The files beside a file ([`Beside`]), and what a rule asks of them: a companion that holds a line (04.59), related
//! files that name what the file declares or mention it (04.63). A run's `files_via` finds its files here too (04.129).

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::path::Path;

use forge_core::glob::Filling;
use forge_core::lines::Traced;
use forge_core::relpath::{dir_of, join, name_of};
use forge_core::template::Template;
use forge_core::text::{Dollar, has_word};
use forge_model::{Places, ProjectFacts, ScopePath};
use forge_packs::model::file_set::{Beside, BesidePath, FileSet, OwnPath, RelatedRule};
use forge_packs::model::files::{Asks, Lacking, Names, NoCompanion, Says, Unmatched, Unmentioned};
use forge_packs::model::values::{FilePatterns, Pattern};

use super::sets::{Set, is_comment, matches};
use super::{Said, Tree};
use crate::exec::UnitData;

/// The unit-relative path a filled template names: an empty value is no segment (`{dir}/x` at the unit's top is `x`);
/// `None` when it names no path in the repository.
pub(super) fn path_of(filled: &str) -> Option<String> {
    filled.split('/').try_fold(String::new(), |at, seg| join(&at, seg))
}

/// The file name without its last extension.
fn stem_of(p: &str) -> &str {
    let n = name_of(p);
    n.rsplit_once('.').map_or(n, |(s, _)| s)
}

/// Where the files beside one are looked for: a unit, and those of its files there may be.
pub(crate) struct Around<'a> {
    pub(crate) root: &'a Path,
    pub(crate) facts: &'a ProjectFacts<'a>,
    pub(crate) unit: &'a UnitData,
    /// Unit-relative.
    pub(crate) files: Cow<'a, [String]>,
}

impl Around<'_> {
    fn is_there(&self, rel: &str) -> bool {
        self.root.join(self.unit.repo_path(rel)).is_file()
    }

    /// What `hole` is for `file`.
    fn own<'f>(&self, beside: &Beside, file: &'f str, hole: OwnPath) -> Cow<'f, str> {
        match hole {
            OwnPath::File => file.into(),
            OwnPath::Dir => dir_of(file).into(),
            OwnPath::Name => name_of(file).into(),
            OwnPath::Stem => stem_of(file).into(),
            OwnPath::Module => self.module_of(beside, file).into(),
        }
    }

    /// The path below the outermost of the directories, from the file's own up, that each hold a marker of a package,
    /// without its extension: `experimental/client` for `pkg/experimental/client.py`.
    fn module_of(&self, beside: &Beside, path: &str) -> String {
        let marked = |d: &str| beside.package.iter().filter_map(|k| join(d, k.as_str())).any(|k| self.is_there(&k));
        let mut d = dir_of(path).to_owned();
        let mut m = stem_of(path).to_owned();
        let mut top = String::new();
        while !d.is_empty() && marked(&d) {
            if !top.is_empty() {
                m = format!("{top}/{m}");
            }
            top = name_of(&d).to_owned();
            d = dir_of(&d).to_owned();
        }
        m
    }

    /// `text` filled from `file`; `None` when it names no path in the repository.
    pub(super) fn fill(&self, beside: &Beside, text: &Template<OwnPath>, file: &str) -> Option<String> {
        path_of(&text.fill(|hole| self.own(beside, file, *hole)))
    }

    /// The files beside `file`, in the order `beside` gives them; one at a path, whether or not it is there.
    pub(super) fn of(&self, beside: &Beside, file: &str) -> Vec<String> {
        let listed = |is: &dyn Fn(&str) -> bool| self.files.iter().filter(|f| is(f)).cloned().collect();
        let one = |path: &BesidePath| -> Vec<String> {
            match path {
                BesidePath::At(text) => self.fill(beside, text, file).into_iter().collect(),
                BesidePath::Glob(glob) => {
                    let glob = glob.fill(|hole| Filling::Text(self.own(beside, file, *hole)));
                    listed(&|f| glob.is_match(f))
                }
                BesidePath::Renamed(name) => {
                    let renamed = name.first(name_of(file)).and_then(|name| join(dir_of(file), &name));
                    renamed.filter(|f| f != file).into_iter().collect()
                }
                BesidePath::Same { files, text } => {
                    let Some(mine) = self.fill(beside, text, file) else {
                        return Vec::new();
                    };
                    let same = |f: &str| self.fill(beside, text, f).is_some_and(|its| its == mine);
                    listed(&|f| self.holds(files, f) && f != file && same(f))
                }
            }
        };
        beside.paths.iter().flat_map(one).collect()
    }

    /// Those of [`Around::of`] that are there.
    pub(super) fn there(&self, beside: &Beside, file: &str) -> impl Iterator<Item = String> {
        self.of(beside, file).into_iter().filter(|f| self.is_there(f))
    }

    fn holds(&self, files: &FilePatterns, rel: &str) -> bool {
        let path = self.unit.repo_path(rel);
        files.is_match(|e| self.facts.takes(e, &self.unit.dir, ScopePath::Repository(&path)))
    }
}

/// 04.129: the run's files (repository paths) mapped through the `related` rules of a data: each file takes the
/// first rule whose `named` globs match its unit-relative path or name, and is replaced by the files its `related`
/// templates name that exist (a template with a wildcard: the unit's files it matches); a file no rule names is
/// dropped. Repository paths, sorted, each once.
pub(crate) fn files_via(around: &Around<'_>, rules: &[RelatedRule], files: &[String]) -> Vec<String> {
    let of = |f: &String| {
        let rel = around.unit.relative(f);
        let rule = rules.iter().find(|r| r.named.is_match(&rel));
        rule.into_iter().flat_map(|r| around.there(&r.related, &rel)).map(|p| around.unit.repo_path(&p)).collect()
    };
    files.iter().flat_map(|f| -> Vec<String> { of(f) }).collect::<BTreeSet<_>>().into_iter().collect()
}

/// What a file set asks of the files beside each of its files.
pub(super) fn beside(tree: &Tree<'_>, set: &FileSet, beside: &Beside, asks: &Asks) -> Vec<Said> {
    let check = Check { tree, set: Set::new(tree, set), beside, around: tree.around() };
    match asks {
        Asks::Line { line, places, says, unmatched } => check.companions(line, places, (says, unmatched)),
        Asks::Names { names, says } => {
            check.declared(names).flat_map(|(f, names)| check.every_name(&f, &names, says)).collect()
        }
        Asks::Mention { names, text, says } => {
            check.declared(names).flat_map(|(f, found)| check.unmentioned(&f, &found, (names, text, says))).collect()
        }
    }
}

/// One such check over a tree.
struct Check<'t, 'a> {
    tree: &'t Tree<'a>,
    set: Set<'t, 'a>,
    beside: &'t Beside,
    around: Around<'t>,
}

impl<'t> Check<'t, '_> {
    /// Each file and its companion, the first there is (04.59).
    fn companions(
        &self,
        line: &Pattern,
        places: &FilePatterns,
        (says, unmatched): (&Says<NoCompanion>, &Says<Unmatched>),
    ) -> Vec<Said> {
        let tree = self.tree;
        // Every file of the set when a companion may have changed, else the changed ones.
        let every = tree.changed().iter().any(|f| matches(tree, places, f));
        let files = if every { tree.project() } else { tree.existing() };
        let mut out = Vec::new();
        for f in files.into_iter().filter(|f| self.set.names(f) && tree.exists(f)) {
            let paths = self.around.of(self.beside, &f);
            let chosen = paths.iter().position(|x| tree.exists(x));
            // The change touched the pair: the file, its companion, or one that came before it.
            let upto = chosen.map_or(paths.len(), |i| i + 1);
            if !tree.is_changed(&f) && !paths[..upto].iter().any(|x| tree.is_changed(x)) {
                continue;
            }
            let message = match chosen.map(|i| &paths[i]) {
                None => tree.say(says, |NoCompanion::File| tree.repo(&f).into()),
                Some(p) if tree.now(p).is_some_and(|text| line.line_in(&text).is_some()) => continue,
                Some(p) => tree.say(unmatched, |hole| match hole {
                    Unmatched::File => tree.repo(&f).into(),
                    Unmatched::Companion => tree.repo(p).into(),
                }),
            };
            out.push(Said { at: Some(f), line: None, message });
        }
        out
    }

    /// Each file of the set that declares names its base copy had not, with them (04.63).
    fn declared(&self, names: &'t Names) -> impl Iterator<Item = (String, Vec<Traced>)> {
        let tree = self.tree;
        let new = move |f: String| {
            let base = if tree.in_base(&f) { tree.base(&f) } else { None };
            let found = names.names(&tree.now(&f)?, base.as_deref());
            (!found.is_empty()).then_some((f, found))
        };
        self.set.select(tree.existing()).filter_map(new).collect::<Vec<_>>().into_iter()
    }

    /// A related file's text, its comment lines left out.
    fn text_of(&self, p: &str) -> Option<String> {
        let ecosystems = self.tree.exec.catalog.ecosystems();
        let text = self.tree.now(p)?;
        Some(text.lines().filter(|l| !is_comment(ecosystems, p, l)).collect::<Vec<_>>().join("\n"))
    }

    /// Every name in each related file there: one finding per file that lacks some.
    fn every_name(&self, f: &str, names: &[Traced], says: &Says<Lacking>) -> Vec<Said> {
        let tree = self.tree;
        let lacking = |r: String| {
            let text = self.text_of(&r).unwrap_or_default();
            let missing = names.iter().map(|n| n.text.as_str()).filter(|n| !has_word(&text, n, Dollar::Sign));
            let missing: Vec<&str> = missing.collect();
            let message = || {
                tree.say(says, |hole| match hole {
                    Lacking::File => tree.repo(f).into(),
                    Lacking::Dir => tree.repo(dir_of(f)).into(),
                    Lacking::Stem => stem_of(f).into(),
                    Lacking::Related => tree.repo(&r).into(),
                    Lacking::Missing => missing.join(", ").into(),
                })
            };
            (!missing.is_empty()).then(|| Said { at: None, line: None, message: message() })
        };
        self.around.there(self.beside, f).filter_map(lacking).collect()
    }

    /// A finding for each name of `f` at its line, when no related file mentions `f` and the first one mentions another
    /// file of the set beside it that declares names.
    fn unmentioned(
        &self,
        f: &str,
        found: &[Traced],
        (names, text, says): (&Names, &Template<OwnPath>, &Says<Unmentioned>),
    ) -> Vec<Said> {
        let tree = self.tree;
        let related = self.around.of(self.beside, f);
        let mention = |g: &str| self.around.fill(self.beside, text, g);
        let Some((first, mine)) = related.first().zip(mention(f)) else {
            return Vec::new();
        };
        let established = || {
            let Some(text) = self.text_of(first) else {
                return false;
            };
            let declares = |g: &String| tree.now(g).is_some_and(|x| !names.names(&x, None).is_empty());
            let sibling = |g: &&String| *g != f && dir_of(g) == dir_of(f) && self.set.names(g);
            let named = |g: &String| mention(g).is_some_and(|t| has_word(&text, &t, Dollar::Sign));
            self.around.files.iter().filter(sibling).any(|g| named(g) && declares(g))
        };
        let holds = |r: &String| self.text_of(r).is_some_and(|x| has_word(&x, &mine, Dollar::Sign));
        if related.iter().any(holds) || !established() {
            return Vec::new();
        }
        let said = |name: &Traced| {
            let message = tree.say(says, |hole| match hole {
                Unmentioned::File => tree.repo(f).into(),
                Unmentioned::Dir => tree.repo(dir_of(f)).into(),
                Unmentioned::Stem => stem_of(f).into(),
                Unmentioned::Related => tree.repo(first).into(),
                Unmentioned::Name => name.text.as_str().into(),
            });
            Said { at: Some(f.to_owned()), line: Some(name.line()), message }
        };
        found.iter().map(said).collect()
    }
}
