//! The files beside a file ([`BesidePath`]), and what a rule asks of them (04.59, 04.63): that one is there, what it
//! holds, that it has the names the file declares or mentions it, that git ignores it. A run's `files_via` finds its files
//! here too (04.129).

use std::collections::BTreeSet;
use std::path::Path;

use forge_core::glob::Filling;
use forge_core::lines::Traced;
use forge_core::relpath::{dir_of, join, name_of, stem_of, under};
use forge_core::template::Template;
use forge_core::text::{Dollar, has_word};
use forge_packs::model::file_set::{BesidePath, OwnPath, RelatedRule};
use forge_packs::model::files::{Beside, Names};

use super::sets::{Asked, Set, without_comments};
use super::{FileOf, Hit, Tree};
use crate::exec::UnitData;

/// What `hole` is for `file`.
fn own(file: &str, hole: OwnPath) -> &str {
    match hole {
        OwnPath::File => file,
        OwnPath::Dir => dir_of(file),
        OwnPath::Stem => stem_of(file),
    }
}

/// `text` filled from `file`, a unit-relative path: an empty value is no segment (`{dir}/x` at the unit's top is `x`), a
/// `/` at its end is kept; `None` when it names no path in the repository.
fn filled(text: &Template<OwnPath>, file: &str) -> Option<String> {
    let text = text.fill(|hole| own(file, *hole).into());
    let path = text.split('/').try_fold(String::new(), |at, seg| join(&at, seg))?;
    Some(if text.ends_with('/') { path + "/" } else { path })
}

/// Where the files beside one are looked for: a unit, and those of its files there may be.
pub(crate) struct Around<'a> {
    pub(crate) root: &'a Path,
    pub(crate) unit: &'a UnitData,
    /// Unit-relative.
    pub(crate) files: &'a [String],
}

impl Around<'_> {
    fn is_there(&self, rel: &str) -> bool {
        self.root.join(self.unit.repo_path(rel)).is_file()
    }

    /// The files beside `file`, in the order of `paths`; one at a path, whether or not it is there.
    fn of(&self, paths: &[BesidePath], file: &str) -> Vec<String> {
        let one = |path: &BesidePath| -> Vec<String> {
            match path {
                BesidePath::At(text) => filled(text, file).into_iter().collect(),
                BesidePath::Glob(glob) => {
                    let glob = glob.fill(|hole| Filling::Text(own(file, *hole).into()));
                    self.files.iter().filter(|f| glob.is_match(f)).cloned().collect()
                }
                BesidePath::Renamed(name) => {
                    let renamed = name.first(name_of(file)).and_then(|name| join(dir_of(file), &name));
                    // the step may leave the name as it is: that is no other file
                    renamed.filter(|f| f != file).into_iter().collect()
                }
            }
        };
        paths.iter().flat_map(one).collect()
    }
}

/// 04.129: the run's files (repository paths) mapped through the `related` rules of a data: each file takes the first rule
/// about it, and is replaced by the files its `related` templates name that exist (a template with a wildcard: the unit's
/// files it matches); a file no rule is about is dropped. Repository paths, sorted, each once.
pub(crate) fn files_via(around: &Around<'_>, rules: &[RelatedRule], files: &[String]) -> Vec<String> {
    let of = |f: &String| -> Vec<String> {
        let rel = around.unit.relative(f);
        let rule = rules.iter().find(|r| r.is_about(&rel));
        let beside = rule.into_iter().flat_map(|r| around.of(&r.related, &rel));
        beside.filter(|p| around.is_there(p)).map(|p| around.unit.repo_path(&p)).collect()
    };
    files.iter().flat_map(of).collect::<BTreeSet<_>>().into_iter().collect()
}

/// Files looked for beside others of a tree.
pub(super) struct Paths<'t> {
    tree: &'t Tree<'t>,
    paths: &'t [BesidePath],
    /// Whether every one there is meant, else the first.
    every: bool,
}

impl<'t> Paths<'t> {
    pub(super) fn new(tree: &'t Tree<'t>, paths: &'t [BesidePath], every: bool) -> Paths<'t> {
        Paths { tree, paths, every }
    }

    /// Those that may be beside `file`, there or not.
    fn of(&self, file: &str) -> Vec<String> {
        self.tree.around().of(self.paths, file)
    }

    /// Of `all`, those meant that are there.
    fn meant(&self, all: &[String]) -> Vec<String> {
        let there = all.iter().filter(|p| self.tree.exists(p));
        there.take(if self.every { usize::MAX } else { 1 }).cloned().collect()
    }

    /// The first that is there beside `file`.
    pub(super) fn first(&self, file: &str) -> Option<String> {
        self.of(file).into_iter().find(|p| self.tree.exists(p))
    }

    /// Whether the change can have touched one of them, by their names alone.
    pub(super) fn may_have_changed(&self) -> bool {
        let named = |path: &BesidePath| match path {
            BesidePath::At(text) => {
                let name = text.fill(|_| "*".into());
                let name = forge_packs::model::guard::Wild::new(name_of(&name));
                self.tree.changed().any(|p| name.matches(name_of(&p)))
            }
            BesidePath::Glob(_) | BesidePath::Renamed(_) => true,
        };
        self.paths.iter().any(named)
    }

    /// Whether the change made, changed or removed the one meant beside `file`, or one that would come before it.
    pub(super) fn changed(&self, file: &str) -> bool {
        let all = self.of(file);
        let chosen = if self.every { None } else { all.iter().position(|p| self.tree.exists(p)) };
        all[..chosen.map_or(all.len(), |i| i + 1)].iter().any(|p| self.tree.is_changed(p))
    }
}

/// What the files of `set` have beside them, as `asks` says it must be. Whether any was asked.
pub(super) fn beside(tree: &Tree<'_>, set: &Set<'_>, asks: &Beside) -> (bool, Vec<Hit>) {
    let paths = Paths::new(tree, &asks.paths, asks.every);
    // the directories whose ignore file the change touched: it holds for its own directory and below
    let ignoring: Vec<&str> = match asks.git_ignored {
        Some(_) => tree.changed_anywhere().filter(|p| name_of(p) == ".gitignore").map(|p| dir_of(p)).collect(),
        None => Vec::new(),
    };
    let touched = paths.may_have_changed();
    let again = |file: &str| {
        let ignored = |p: &String| ignoring.iter().any(|dir| under(dir, &tree.repo(p)));
        (touched && paths.changed(file)) || (!ignoring.is_empty() && paths.of(file).iter().any(ignored))
    };
    let asked = set.asked((touched || !ignoring.is_empty()).then_some(&again));
    let any = !asked.is_empty();
    let check = Check { tree, set, asks };
    let mut hits = Vec::new();
    let mut ignorable: Vec<Hit> = Vec::new();
    for Asked { file, dir, .. } in asked {
        let all = paths.of(&file.path);
        let there = paths.meant(&all);
        let from = hits.len();
        if there.is_empty() && !asks.every {
            hits.extend(check.none(&file, all.first()));
        }
        hits.extend(there.iter().filter_map(|other| check.content(&file, other)));
        hits.extend(check.names(&file, &all, &there));
        if asks.git_ignored.is_some() {
            let meant = if there.is_empty() && !asks.every { &all[..all.len().min(1)] } else { &there[..] };
            let of = |other: &String| Hit { at: Some(other.clone()), ..check.hit(&file, Some(other)) };
            ignorable.extend(meant.iter().map(of).map(|hit| Hit { dir: dir.clone(), ..hit }));
        }
        hits[from..].iter_mut().for_each(|hit| hit.dir.clone_from(&dir));
    }
    if let Some(want) = asks.git_ignored {
        let paths: Vec<String> = ignorable.iter().filter_map(|hit| Some(tree.repo(hit.at.as_deref()?))).collect();
        // a file git tracks is not ignored, but its patterns may name it
        let ignored = tree.git().ignored(&paths, want);
        let is_ignored = |hit: &Hit| hit.at.as_ref().is_some_and(|p| ignored.contains(&tree.repo(p)));
        hits.extend(ignorable.into_iter().filter(|hit| is_ignored(hit) != want));
    }
    (any, hits)
}

/// One such check over a tree.
struct Check<'t> {
    tree: &'t Tree<'t>,
    set: &'t Set<'t>,
    asks: &'t Beside,
}

impl Check<'_> {
    fn hit(&self, file: &FileOf<'_>, other: Option<&String>) -> Hit {
        Hit { at: Some(file.path.clone()), beside: other.cloned(), file: file.path.clone(), ..Hit::default() }
    }

    /// `file` has none beside it: that asks for one, unless only what git says of it is asked, or a mention, which a file
    /// that is not there does not make usual.
    fn none(&self, file: &FileOf<'_>, first: Option<&String>) -> Option<Hit> {
        let Beside { paths: _, every: _, content, names, mention, git_ignored } = self.asks;
        let asked = content.is_some() || (names.is_some() && mention.is_none());
        let alone = content.is_none() && names.is_none() && git_ignored.is_none();
        (asked || alone).then(|| self.hit(file, first))
    }

    /// The file beside `file` lacks what it is to hold.
    fn content(&self, file: &FileOf<'_>, other: &String) -> Option<Hit> {
        let content = self.asks.content.as_ref()?;
        let text = FileOf::new(self.tree, other.clone());
        let holds = text.now().is_some_and(|text| content.line(&text).is_some());
        (!holds).then(|| self.hit(file, Some(other)))
    }

    /// What the files beside `file` lack of the names the change adds to it.
    fn names(&self, file: &FileOf<'_>, all: &[String], there: &[String]) -> Vec<Hit> {
        let Some(names) = &self.asks.names else { return Vec::new() };
        let declared = file.now().map(|text| names.of(&text)).unwrap_or_default();
        let new = names.new_in(&declared, file.was().as_deref());
        let Some(first) = new.first() else { return Vec::new() };
        let missing = |of: &[&Traced]| of.iter().map(|n| n.text.as_str()).collect::<Vec<_>>().join(", ");
        let Some(mention) = &self.asks.mention else {
            let lacking = |other: &String| {
                let text = self.text_of(other)?;
                let has = |name: &Traced| has_word(&text, &name.text, Dollar::Sign);
                let lacks: Vec<&Traced> = new.iter().copied().filter(|name| !has(name)).collect();
                let hit = || Hit { at: None, missing: missing(&lacks), ..self.hit(file, Some(other)) };
                (!lacks.is_empty() && declared.iter().any(has)).then(hit)
            };
            return there.iter().filter_map(lacking).collect();
        };
        let Some((usual, mine)) = there.first().zip(filled(mention, &file.path)) else {
            return Vec::new();
        };
        let mentions = |p: &String| self.text_of(p).is_some_and(|text| has_word(&text, &mine, Dollar::Sign));
        if all.iter().any(mentions) || !self.is_usual(usual, mention, names, &file.path) {
            return Vec::new();
        }
        vec![Hit { line: Some(first.line()), missing: missing(&new), ..self.hit(file, Some(usual)) }]
    }

    /// Whether `other` mentions a file of the set next to `file` that declares names.
    fn is_usual(&self, other: &str, mention: &Template<OwnPath>, names: &Names, file: &str) -> bool {
        let Some(text) = self.text_of(other) else { return false };
        let next_to = |f: &&String| *f != file && dir_of(f) == dir_of(file) && self.set.names(f);
        let named = |f: &&String| filled(mention, f).is_some_and(|t| has_word(&text, &t, Dollar::Sign));
        let declares = |f: &String| FileOf::new(self.tree, f.clone()).now().is_some_and(|x| !names.of(&x).is_empty());
        self.tree.project().iter().filter(next_to).filter(named).any(declares)
    }

    /// The text of a file beside another, without its comment lines.
    fn text_of(&self, path: &str) -> Option<String> {
        let ecosystems = self.tree.exec.catalog.ecosystems();
        let file = FileOf::new(self.tree, path.to_owned());
        file.now().map(|text| without_comments(ecosystems, path, &text))
    }
}
