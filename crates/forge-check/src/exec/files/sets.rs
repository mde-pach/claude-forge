//! Which files a file set names (04.57), judged in the rule's unit: the one evaluator of [`FileSet`].

use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;

use forge_core::glob::Polarity;
use forge_core::relpath::{dir_of, name_of, under, upward};
use forge_packs::model::ecosystem::{EcosystemIndex, Language};
use forge_packs::model::file_set::{Change, EntryFiles, FileSet, Ignored};
use forge_packs::model::file_test::Nearest;
use forge_packs::model::steps::Part;
use forge_packs::model::values::{FilePattern, FilePatterns, LiteralPath};

use super::{FileOf, Tree};

/// The lines of `text`, the file `path`, but those that are only a comment in its language (03.58).
pub(super) fn without_comments(ecosystems: &EcosystemIndex, path: &str, text: &str) -> String {
    let prefixes = ecosystems.comment_prefixes(path);
    let comment = |line: &&str| prefixes.iter().any(|p| line.trim_start().starts_with(p.as_str()));
    text.lines().filter(|line| !comment(line)).collect::<Vec<_>>().join("\n")
}

/// `text` without each part of it.
fn without_part(part: &Part, text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let parts = part.ranges(&lines);
    let left = lines.iter().enumerate().filter(|(i, _)| !parts.iter().any(|p| p.contains(i)));
    left.map(|(_, line)| *line).collect::<Vec<_>>().join("\n")
}

/// A file a set asks about.
pub(super) struct Asked<'t> {
    pub(super) file: FileOf<'t>,
    /// The line of its text now it was told by.
    pub(super) line: Option<u32>,
    /// The directory of the nearest file.
    pub(super) dir: Option<String>,
}

/// A file set in a tree.
pub(crate) struct Set<'t> {
    tree: &'t Tree<'t>,
    of: &'t FileSet,
    /// What the change is to have made of a file, where the set does not say; empty: anything.
    otherwise: &'static [Change],
    /// Whether its files are of the rule's scope, and of which language.
    scoped: Option<Option<&'t Language>>,
    /// Whether each nearest file found is one meant.
    nearest: RefCell<BTreeMap<String, bool>>,
}

impl<'t> Set<'t> {
    /// A set of any files of the repository.
    pub(super) fn new(tree: &'t Tree<'t>, of: &'t FileSet) -> Set<'t> {
        Set { tree, of, otherwise: &[], scoped: None, nearest: RefCell::default() }
    }

    /// The files of an entry, of the rule's scope: those the change made one of `otherwise` of, where it does not say.
    pub(crate) fn of_the_scope(tree: &'t Tree<'t>, of: &'t EntryFiles, otherwise: &'static [Change]) -> Set<'t> {
        let languages = &tree.exec.catalog.ecosystems().languages;
        let language = of.language.as_ref().and_then(|name| languages.get(name));
        Set { scoped: Some(language), otherwise, ..Set::new(tree, &of.set) }
    }

    /// Of `paths`, there or not, those that are the set's; whatever the change made of them, where it does not say.
    pub(crate) fn take(&self, mut paths: Vec<String>) -> Vec<String> {
        paths.retain(|path| self.names(path));
        if self.of.is_of_places() {
            return paths;
        }
        let file = |path| FileOf::new(self.tree, path);
        let asked = paths.into_iter().filter_map(|path| match self.of.change.as_slice() {
            [] => self.passes(file(path)),
            _ => self.asks(file(path), false),
        });
        let asked = asked.collect();
        self.with_attribute(asked).into_iter().map(|asked| asked.file.path).collect()
    }

    /// Whether `path` is one of the files the set names.
    pub(super) fn names(&self, path: &str) -> bool {
        self.of.files.as_ref().is_none_or(|files| self.tree.holds(files, path))
            && self.scoped.is_none_or(|language| {
                self.tree.in_scope(path) && language.is_none_or(|l| l.files.is_match(name_of(path)))
            })
    }

    /// Whether an including entry can hold something here: a role whose patterns name nothing here holds nothing (04.58);
    /// one that names files that do not exist yet can.
    pub(super) fn can_hold(&self) -> bool {
        let roles = self.tree.exec.engine.facts.roles();
        self.of.files.iter().flat_map(FilePatterns::entries).any(|entry| match entry {
            FilePattern::Glob { polarity, .. } => *polarity == Polarity::Include,
            FilePattern::Role { polarity, role, .. } => {
                *polarity == Polarity::Include && roles.get(role).is_some_and(|r| !r.patterns().is_empty())
            }
        })
    }

    /// The files the set names, there or removed by the change, of the unit first.
    pub(super) fn all(&self) -> impl Iterator<Item = FileOf<'t>> {
        let tree = self.tree;
        let removed = tree.changed_anywhere().map(|p| tree.path_of(p)).filter(|p| !tree.exists(p));
        let outside =
            tree.exec.engine.facts.files().paths().iter().map(|p| tree.path_of(p)).filter(|p| p.starts_with('/'));
        let all = tree.project().iter().cloned().chain(removed).chain(outside);
        all.filter(|p| self.names(p)).map(|p| FileOf::new(tree, p))
    }

    /// Whether two texts of `path` are the same, but for what the set ignores.
    fn same(&self, path: &str, was: &str, now: &str) -> bool {
        let ecosystems = self.tree.exec.catalog.ecosystems();
        let left = |text: &str| {
            let without = |text: String, ignored: &Ignored| match ignored {
                Ignored::Comments => without_comments(ecosystems, path, &text),
                Ignored::Matches(pattern) => pattern.replace_all(&text, "").into_owned(),
                Ignored::Part(part) => without_part(part, &text),
            };
            let left = self.of.ignore.iter().fold(text.to_owned(), without);
            left.lines().filter(|line| !line.trim().is_empty()).map(str::to_owned).collect::<Vec<_>>()
        };
        !self.of.ignore.is_empty() && left(was) == left(now)
    }

    /// What the change made of `file`, but for what the set ignores.
    pub(super) fn made(&self, file: &FileOf<'_>) -> Option<Change> {
        file.made(|was, now| self.same(&file.path, was, now))
    }

    /// Whether the set asks about `file`; its git attribute, asked of many files at once, aside. `again`: whatever the
    /// change made of it.
    fn asks(&self, file: FileOf<'t>, again: bool) -> Option<Asked<'t>> {
        let of = self.of;
        let change = if of.change.is_empty() { self.otherwise } else { &of.change };
        let asked = if again || change.is_empty() {
            self.tree.exists(&file.path)
        } else {
            self.made(&file).is_some_and(|made| change.contains(&made))
        };
        if asked { self.passes(file) } else { None }
    }

    /// `file`, there or not, when it is as the set asks, whatever the change made of it.
    fn passes(&self, file: FileOf<'t>) -> Option<Asked<'t>> {
        let of = self.of;
        if !self.sized(&file) || (of.executable && !self.executable(&file.path)) {
            return None;
        }
        let line = self.held(&file)?;
        let dir = match &of.nearest {
            Some(nearest) => Some(self.nearest(nearest, &file.path)?),
            None => None,
        };
        Some(Asked { file, line, dir })
    }

    /// The files the set asks about: those the change made something of, and, where the set does not say what, those whose
    /// nearest file changed or that `again` names; in the full report, every file.
    pub(super) fn asked(&self, again: Option<&dyn Fn(&str) -> bool>) -> Vec<Asked<'t>> {
        let tree = self.tree;
        let file = |path: String| FileOf::new(tree, path);
        let of = |path: &String| self.names(path);
        if tree.exec.whole() {
            let all = tree.project().iter().filter(|p| of(p));
            return self.with_attribute(all.filter_map(|p| self.asks(file(p.clone()), true)).collect());
        }
        let mut asked: Vec<Asked<'t>> = tree.changed().filter(of).filter_map(|p| self.asks(file(p), false)).collect();
        let moved = self.moved();
        if self.of.change.is_empty() && (again.is_some() || !moved.is_empty()) {
            let below = |p: &String| moved.iter().any(|dir| under(dir, p));
            let again = |p: &&String| below(p) || again.is_some_and(|again| again(p));
            let others = tree.project().iter().filter(|p| !tree.is_changed(p) && of(p)).filter(again);
            asked.extend(others.filter_map(|p| self.asks(file(p.clone()), true)));
        }
        self.with_attribute(asked)
    }

    /// The first file of the change of the repository the set asks about.
    pub(super) fn first_changed(&self) -> bool {
        let tree = self.tree;
        let changed = tree.changed_anywhere().filter(|p| !p.starts_with('/')).map(|p| tree.path_of(p));
        let changed = changed.filter(|p| self.names(p));
        let mut asked = changed.filter_map(|p| self.asks(FileOf::new(tree, p), false));
        if self.of.attribute.is_some() {
            !self.with_attribute(asked.collect()).is_empty()
        } else {
            asked.next().is_some()
        }
    }

    /// The directories whose nearest file is one the change made, changed or removed.
    fn moved(&self) -> Vec<String> {
        let names: Vec<&str> = self.of.nearest.iter().flat_map(|n| &n.files).map(LiteralPath::as_str).collect();
        let of = |path: String| {
            let dir =
                names.iter().find_map(|name| path.strip_suffix(name).filter(|d| d.is_empty() || d.ends_with('/')));
            dir.map(|dir| dir.trim_end_matches('/').to_owned())
        };
        self.tree.changed().filter_map(of).collect()
    }

    /// Of `asked`, those that have or lack the attribute, as the set asks.
    fn with_attribute(&self, mut asked: Vec<Asked<'t>>) -> Vec<Asked<'t>> {
        if let Some(attribute) = &self.of.attribute {
            let path = |a: &Asked<'_>| self.tree.repo(&a.file.path);
            let paths: Vec<String> = asked.iter().map(path).collect();
            // without git's answer no file has the attribute
            let held = self.tree.git().attribute(&attribute.name, &paths).unwrap_or_default();
            asked.retain(|a| attribute.holds(held.get(&path(a)).map(String::as_str)));
        }
        asked
    }

    /// Whether `file` holds what the set asks, and the line of its text now that says so. It is read as it is now; as it
    /// was, where only a file that was there is asked for, or this one is not there any more.
    fn held(&self, file: &FileOf<'_>) -> Option<Option<u32>> {
        let of = self.of;
        if of.holds.is_empty() && of.not.is_empty() {
            return Some(None);
        }
        let as_it_was = !of.change.is_empty() && !of.change.contains(&Change::Created);
        let now = if as_it_was { None } else { file.now() };
        let is_now = now.is_some();
        let text = now.or_else(|| file.was())?;
        let format = self.tree.exec.catalog.engine().format_of(&file.path).ok();
        let document = OnceCell::new();
        let document = || document.get_or_init(|| format?.parse(&text).ok()).clone();
        let (line, value) = of.holds.places(&text, &document)?;
        if of.not.iter().any(|test| test.holds(&text, &document)) {
            return None;
        }
        let of_value = value.and_then(|value| format?.line_of(&text, &value.place));
        let line = line.map(|line| u32::try_from(line).unwrap_or(u32::MAX)).into_iter().chain(of_value).min();
        Some(line.filter(|_| is_now))
    }

    /// With `size_over`, whether the file is over it and the change did not only take it further past it.
    fn sized(&self, file: &FileOf<'_>) -> bool {
        let (Some(limit), tree) = (self.of.size_over, self.tree) else {
            return true;
        };
        let over = |size: Option<u64>| size.is_some_and(|size| size > limit);
        let size = std::fs::metadata(tree.abs(&file.path)).ok().map(|m| m.len());
        let was = || file.size_then().and_then(|size| u64::try_from(size).ok());
        over(size) && !(tree.is_changed(&file.path) && over(was()))
    }

    fn executable(&self, path: &str) -> bool {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::metadata(self.tree.abs(path)).is_ok_and(|m| m.permissions().mode() & 0o100 != 0)
    }

    /// The directory of the nearest file above `path`; `None`: there is none, or it is not one meant.
    fn nearest(&self, nearest: &Nearest, path: &str) -> Option<String> {
        let tree = self.tree;
        let names: Vec<&str> = nearest.files.iter().map(LiteralPath::as_str).collect();
        let (dir, _, found) = upward(dir_of(path), &names).find(|(_, _, f)| tree.exists(f))?;
        let passes = || {
            let file = FileOf::new(tree, found.clone());
            let text = file.now();
            let format = || tree.exec.catalog.engine().format_of(&found).ok();
            nearest.passes(text.as_deref(), &|| format()?.parse(text.as_deref()?).ok())
        };
        let mut known = self.nearest.borrow_mut();
        let passes = *known.entry(found.clone()).or_insert_with(passes);
        passes.then(|| dir.to_owned())
    }
}
