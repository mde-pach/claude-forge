//! Which files a file set names (04.57), judged in the rule's unit: the one evaluator of [`FileSet`].

use forge_core::glob::Polarity;
use forge_core::relpath::{ancestors, dir_of, join};
use forge_packs::model::ecosystem::EcosystemIndex;
use forge_packs::model::file_set::{Change, FileSet, Ignore, Ignored};
use forge_packs::model::values::{Anchor, DataFormat, FilePattern, FilePatterns};

use super::Tree;

/// Whether `path` (unit-relative, or a `/` path of another unit) matches a file-pattern list judged in the unit (04.7,
/// 04.57). A unit glob is about the unit's own files: it takes no `/` path.
pub(super) fn matches(tree: &Tree<'_>, patterns: &FilePatterns, path: &str) -> bool {
    let (elsewhere, path) = (path.starts_with('/'), tree.repo(path));
    let of_the_unit = |e: &FilePattern| matches!(e, FilePattern::Glob { anchor: Anchor::Unit, .. });
    patterns.is_match(|e| !(elsewhere && of_the_unit(e)) && tree.takes(e, &path))
}

/// Whether `line` is only a comment in the language of `path` (03.58).
pub(super) fn is_comment(ecosystems: &EcosystemIndex, path: &str, line: &str) -> bool {
    ecosystems.comment_prefixes(path).iter().any(|p| line.trim_start().starts_with(p.as_str()))
}

/// The lines of `text`, the file `path`, that `ignore` leaves, in order.
fn left(tree: &Tree<'_>, ignore: &Ignore, path: &str, text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let taken = |ignored: &Ignored, at: usize| match ignored {
        Ignored::Comments => is_comment(tree.exec.catalog.ecosystems(), path, lines[at]).then_some(at + 1),
        Ignored::Part(part) => part.ends(&lines, at),
    };
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(line) = lines.get(at) {
        let blank = line.trim().is_empty().then_some(at + 1);
        match blank.or_else(|| ignore.parts.iter().find_map(|ignored| taken(ignored, at))) {
            Some(next) => at = next,
            None => {
                out.push(if ignore.indent { line.trim() } else { line }.to_owned());
                at += 1;
            }
        }
    }
    let Some(only) = &ignore.only else {
        return out;
    };
    let text = out.join("\n");
    only.find_iter(&text).map(|m| m.as_str().split_whitespace().collect::<Vec<_>>().join(" ")).collect()
}

/// A file set in a tree.
#[derive(Clone, Copy)]
pub(super) struct Set<'t, 'a> {
    tree: &'t Tree<'a>,
    of: &'t FileSet,
}

impl<'t, 'a> Set<'t, 'a> {
    pub(super) fn new(tree: &'t Tree<'a>, of: &'t FileSet) -> Set<'t, 'a> {
        Set { tree, of }
    }

    /// Whether an including entry can hold something here: a role whose patterns name nothing here holds nothing
    /// (04.58); one that names files that do not exist yet can.
    pub(super) fn holds_any(&self) -> bool {
        self.of.files.iter().flat_map(FilePatterns::entries).any(|e| match e {
            FilePattern::Glob { polarity, .. } => *polarity == Polarity::Include,
            FilePattern::Role { polarity, role } => *polarity == Polarity::Include && self.tree.role_named(role),
        })
    }

    /// Whether `path` is one of the files the set names (the rule's files when it names none).
    pub(super) fn names(&self, path: &str) -> bool {
        let named = match &self.of.files {
            Some(files) => matches(self.tree, files, path),
            None => self.tree.in_scope(path),
        };
        named && self.of.matching.as_ref().is_none_or(|m| m.is_match(path))
    }

    /// Whether the set asks for `path`, whatever in it changed; its git attribute, asked of many files at once, aside.
    pub(super) fn asks(&self, path: &str) -> bool {
        let change = &self.of.change;
        self.names(path)
            && (change.is_empty() || change.contains(&self.tree.change_of(path)))
            && self.held(path).is_some()
            && self.sized(path)
            && (self.of.nearest.is_none() || self.nearest(path).is_some())
    }

    /// Whether what the change made of `path` counts: its texts differ as `ignore` reads them.
    fn counts(&self, path: &str) -> bool {
        self.of.ignore.is_none() || !self.same(path, self.tree.base(path).as_deref(), self.tree.now(path).as_deref())
    }

    /// Whether two texts of `path` are the same, but for what the set ignores.
    pub(super) fn same(&self, path: &str, was: Option<&str>, now: Option<&str>) -> bool {
        let left = |ignore, text: Option<&str>| left(self.tree, ignore, path, text.unwrap_or_default());
        self.of.ignore.as_ref().map_or_else(|| was == now, |ignore| left(ignore, was) == left(ignore, now))
    }

    /// The files of the set among `pool`.
    pub(super) fn select<'s>(
        &'s self,
        pool: impl IntoIterator<Item = String> + 's,
    ) -> Box<dyn Iterator<Item = String> + 's> {
        let asked = pool.into_iter().filter(|f| self.asks(f) && self.counts(f));
        let Some(attribute) = &self.of.attribute else {
            return Box::new(asked);
        };
        let asked: Vec<String> = asked.collect();
        let set = self.tree.attribute(&attribute.name, &asked);
        Box::new(asked.into_iter().filter(move |f| attribute.holds(set.get(f).map(String::as_str))))
    }

    /// What the content test finds in `path` (the first group, when it has one); `None`: it does not hold. The file is
    /// read as it is now; as it was, where only a file that was there is asked for, or this one is not there any more.
    pub(super) fn held(&self, path: &str) -> Option<Option<String>> {
        let Some(content) = &self.of.content else {
            return Some(None);
        };
        let (change, tree) = (&self.of.change, self.tree);
        let as_it_was = !change.is_empty() && !change.contains(&Change::Created);
        let now = if as_it_was { None } else { tree.now(path) };
        let text = now.or_else(|| tree.base(path).filter(|_| change.contains(&Change::Deleted)))?;
        content.test(&text)
    }

    /// With `size_over`, whether the file is over it and the change did not only take it further past it.
    fn sized(&self, path: &str) -> bool {
        let (Some(limit), tree) = (self.of.size_over, self.tree) else {
            return true;
        };
        let over = |size: Option<u64>| size.is_some_and(|size| size > limit);
        let size = std::fs::metadata(tree.exec.root.join(tree.repo(path))).ok().map(|m| m.len());
        let in_change = !tree.exec.whole() && tree.is_changed(path) && tree.in_base(path);
        over(size) && !(in_change && over(tree.base(path).map(|t| t.len() as u64)))
    }

    /// The directory of the nearest file the set asks for above `path`; `None`: there is none, or it is not one meant.
    pub(super) fn nearest(&self, path: &str) -> Option<String> {
        let (nearest, tree) = (self.of.nearest.as_ref()?, self.tree);
        let file = |dir: &str| join(dir, nearest.file.as_str()).filter(|f| tree.exists(f));
        let (dir, file) = ancestors(dir_of(path)).find_map(|dir| Some((dir, file(dir)?)))?;
        let read = |format: DataFormat| format.parse(&tree.now(&file)?).ok();
        nearest.passes(nearest.format.and_then(read).as_ref()).then(|| dir.to_owned())
    }
}
