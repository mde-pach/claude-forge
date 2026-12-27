//! `forbidden` (04.62): files that do not belong in the change, each placed once (04.66).

use std::collections::{BTreeMap, BTreeSet};

use forge_core::relpath::{ancestors, dir_of, join, name_of, under};
use forge_packs::model::file_set::FileSet;
use forge_packs::model::files::{Forbade, Forbidden, Placement};

use super::beside::Around;
use super::sets::Set;
use super::{Said, Tree};

/// Files that do not belong in the change (04.62): each finding with the file it judged (its attribution), a path
/// placed once, a finding under a directory that has one being that directory's (04.66).
pub(super) fn forbidden(tree: &Tree<'_>, set: &FileSet, t: &Forbidden) -> Vec<(Said, String)> {
    let check = Check { tree, t, named: set.files.is_some(), set: Set::new(tree, set), around: tree.around() };
    let (domain, mut asked_by) = check.domain();
    let mut placed: Vec<(String, Said, String)> = Vec::new();
    for f in check.set.select(domain.into_iter().filter(|f| tree.exists(f))) {
        let original = match &t.original {
            Some(beside) => match check.around.there(beside, &f).next() {
                Some(original) => tree.repo(&original),
                None => continue,
            },
            None => String::new(),
        };
        let Some(at) = check.at(&f).filter(|at| placed.iter().all(|(p, _, _)| p != at)) else {
            continue;
        };
        let message = tree.say(&t.says, |hole| match hole {
            Forbade::File => tree.repo(&f).into(),
            Forbade::Original => original.as_str().into(),
        });
        let judged = asked_by.remove(&f).unwrap_or(f);
        placed.push((at.clone(), Said { at: Some(at), line: None, message }, judged));
    }
    let dirs: Vec<String> = placed.iter().filter(|(p, _, _)| p.ends_with('/')).map(|(p, _, _)| p.clone()).collect();
    placed
        .into_iter()
        .filter(|(at, _, _)| !dirs.iter().any(|d| d != at && at.starts_with(d.as_str())))
        .map(|(_, said, judged)| (said, judged))
        .collect()
}

/// One `forbidden` check over a tree.
struct Check<'r, 'a> {
    tree: &'r Tree<'a>,
    t: &'r Forbidden,
    set: Set<'r, 'a>,
    /// Whether the set names its files, else they are the rule's.
    named: bool,
    around: Around<'r>,
}

impl Check<'_, '_> {
    /// The set's files: changed ones (every project file in the full report), without `files` the rule's files;
    /// and those whose `unignored_sibling` a changed `.gitignore` may no longer ignore, each with that file (the
    /// change's finding, attributed to it).
    fn domain(&self) -> (BTreeSet<String>, BTreeMap<String, String>) {
        let tree = self.tree;
        let mut domain: BTreeSet<String> = match (self.named, tree.exec.whole()) {
            (false, _) => tree.scope().filter(|p| tree.exists(p)).cloned().collect(),
            (true, true) => self.around.files.iter().cloned().collect(),
            (true, false) => tree.existing().into_iter().collect(),
        };
        if self.t.unignored.is_none() || tree.exec.whole() {
            return (domain, BTreeMap::new());
        }
        // An ignore file holds for its own directory and below: the set's files there are asked.
        let ignores: Vec<&String> = tree.changed().iter().filter(|f| name_of(f) == ".gitignore").collect();
        let asked_by = |f: &String| ignores.iter().find(|i| under(dir_of(i), f)).map(|i| (*i).clone());
        let asked: BTreeMap<String, String> = self
            .around
            .files
            .iter()
            .filter(|f| self.set.names(f) && !domain.contains(*f))
            .filter_map(|f| Some((f.clone(), asked_by(f)?)))
            .collect();
        domain.extend(asked.keys().cloned());
        (domain, asked)
    }

    /// Where a finding is placed (04.62): the `unignored_sibling`, else as `at` says, the file, or the shallowest
    /// directory wholly of the set or holding a marker; `None`: nowhere.
    fn at(&self, f: &str) -> Option<String> {
        if let Some(beside) = &self.t.unignored {
            return self.around.of(beside, f).into_iter().find(|sibling| !self.tree.ignored(sibling));
        }
        let whole = |d: &&str| self.around.files.iter().filter(|p| under(d, p)).all(|p| self.set.names(p));
        // the directories above `f`, shallowest first, the repository root aside
        let dirs = || ancestors(dir_of(f)).filter(|d| !d.is_empty()).collect::<Vec<_>>().into_iter().rev();
        match &self.t.at {
            None => Some(f.to_owned()),
            Some(Placement::Directory) => Some(dirs().find(whole).map_or_else(|| f.to_owned(), |d| format!("{d}/"))),
            Some(Placement::Marker(marker)) => {
                let marked = |d: &&str| marker.iter().filter_map(|m| join(d, m.as_str())).any(|m| self.tree.exists(&m));
                dirs().find(marked).map(|d| format!("{d}/"))
            }
        }
    }
}
