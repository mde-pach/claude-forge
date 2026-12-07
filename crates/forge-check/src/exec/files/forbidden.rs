//! `forbidden` (04.62): files that do not belong in the change, each placed once (04.66).

use std::collections::{BTreeMap, BTreeSet};

use forge_packs::model::files::{Forbidden, Placement};

use super::sets::{Globs, Sel, dir_of, join, name_of};
use super::{Said, Tree};

/// Files that do not belong in the change (04.62): each finding with the file it judged (its attribution), a path
/// placed once, a finding under a directory that has one being that directory's (04.66).
pub(super) fn forbidden(tree: &Tree<'_>, t: &Forbidden, says: &str) -> Result<Vec<(Said, String)>, String> {
    let sel = Sel::of(tree, t.files.as_deref(), t.content.as_ref(), None)?;
    let check = Check { tree, t, sel, project: tree.project() };
    let (domain, mut asked_by) = check.domain()?;
    let candidates: Vec<String> = domain.into_iter().filter(|f| check.candidate(f)).collect();
    let attribute = t.attribute.as_deref().map(|a| {
        let name = a.trim_start_matches('!').split('=').next().unwrap_or(a);
        (a, tree.attribute(name, &candidates))
    });
    let mut placed: Vec<(String, Said, String)> = Vec::new();
    for f in candidates {
        let held = attribute.as_ref().is_none_or(|(spec, set)| attribute_holds(spec, set.get(&f)));
        if !held || !check.sized(&f) {
            continue;
        }
        let Some(vars) = check.vars(&f) else { continue };
        let Some(at) = check.at(&f).filter(|at| placed.iter().all(|(p, _, _)| p != at)) else {
            continue;
        };
        let refs: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let message = forge_core::template::fill(says, &refs);
        let judged = asked_by.remove(&f).unwrap_or(f);
        placed.push((at.clone(), Said { at: Some(at), line: None, message }, judged));
    }
    let dirs: Vec<String> = placed.iter().filter(|(p, _, _)| p.ends_with('/')).map(|(p, _, _)| p.clone()).collect();
    Ok(placed
        .into_iter()
        .filter(|(at, _, _)| !dirs.iter().any(|d| d != at && at.starts_with(d.as_str())))
        .map(|(_, said, judged)| (said, judged))
        .collect())
}

/// One `forbidden` check over a tree: the data, its set, the project's files.
struct Check<'r, 'a> {
    tree: &'r Tree<'a>,
    t: &'r Forbidden,
    sel: Sel<'r>,
    project: Vec<String>,
}

impl Check<'_, '_> {
    fn has(&self, p: &str) -> bool {
        self.sel.has(self.tree, p)
    }

    /// The set's files: changed ones (every project file in the full report), without `files` the rule's files;
    /// and those asked because a `depends_on` file changed, each with that file (R206: the change's finding,
    /// attributed to it).
    fn domain(&self) -> Result<(BTreeSet<String>, BTreeMap<String, String>), String> {
        let tree = self.tree;
        let mut domain: BTreeSet<String> = match (self.t.files.is_some(), tree.whole()) {
            (false, _) => tree.scope().filter(|p| tree.exists(p)).cloned().collect(),
            (true, true) => self.project.iter().cloned().collect(),
            (true, false) => tree.existing().into_iter().collect(),
        };
        let Some(depends_on) = self.t.depends_on.as_ref().filter(|_| !tree.whole()) else {
            return Ok((domain, BTreeMap::new()));
        };
        // A changed file of `depends_on` holds for its own directory and below: the set's files there are asked.
        let deps = Globs::new(tree, depends_on)?;
        let dirs: Vec<(String, &String)> = tree
            .changed()
            .iter()
            .filter(|f| deps.has(tree, f))
            .map(|f| (if dir_of(f).is_empty() { String::new() } else { format!("{}/", dir_of(f)) }, f))
            .collect();
        let asked_by = |f: &String| dirs.iter().find(|(d, _)| f.starts_with(d.as_str())).map(|(_, dep)| (*dep).clone());
        let asked: BTreeMap<String, String> = self
            .project
            .iter()
            .filter(|f| self.has(f) && !domain.contains(*f))
            .filter_map(|f| Some((f.clone(), asked_by(f)?)))
            .collect();
        domain.extend(asked.keys().cloned());
        Ok((domain, asked))
    }

    /// Whether a file of the domain is one of the set there now, its content tested, added when `added` asks.
    fn candidate(&self, f: &str) -> bool {
        let tree = self.tree;
        let added = self.t.added.is_none() || tree.created(f);
        self.has(f) && tree.exists(f) && self.sel.test(tree.now(f).as_deref()).is_some() && added
    }

    /// With `size_over`, whether the file is over it and the change did not only take it further past it.
    fn sized(&self, f: &str) -> bool {
        let Some(limit) = self.t.size_over else {
            return true;
        };
        let tree = self.tree;
        let over = |s: Option<u64>| s.is_some_and(|s| s > limit);
        let size = std::fs::metadata(tree.exec.root.join(tree.repo(f))).ok().map(|m| m.len());
        let in_change = !tree.whole() && tree.is_changed(f) && tree.in_base(f);
        over(size) && !(in_change && over(tree.base(f).map(|t| t.len() as u64)))
    }

    /// The message's values for a file: `{file}`, and with `copy_of` the `{original}` it copies (`None`: it is no
    /// copy).
    fn vars(&self, f: &str) -> Option<Vec<(&'static str, String)>> {
        let mut vars = vec![("file", self.tree.repo(f))];
        let Some(copy) = &self.t.copy_of else {
            return Some(vars);
        };
        let name = name_of(f);
        if !copy.pattern.is_match(name) {
            return None;
        }
        let orig = join(dir_of(f), &copy.pattern.regex().replace(name, copy.original.as_str()));
        if orig == f || !self.tree.exists(&orig) {
            return None;
        }
        vars.push(("original", self.tree.repo(&orig)));
        Some(vars)
    }

    /// Where a finding is placed (`at`): the file, the shallowest directory wholly of the set, the nearest one
    /// holding a marker, or a sibling path not ignored; `None`: nowhere.
    fn at(&self, f: &str) -> Option<String> {
        let whole = |d: &String| {
            let prefix = format!("{d}/");
            self.project.iter().filter(|p| p.starts_with(&prefix)).all(|p| self.has(p))
        };
        match &self.t.at {
            None => Some(f.to_owned()),
            Some(Placement::Directory) => {
                Some(ancestors(f).into_iter().find(whole).map_or_else(|| f.to_owned(), |d| format!("{d}/")))
            }
            Some(Placement::Marker(marker)) => {
                let marked = |d: &String| marker.iter().any(|m| self.tree.exists(&join(d, m)));
                ancestors(f).into_iter().find(marked).map(|d| format!("{d}/"))
            }
            Some(Placement::Sibling(name)) => Some(join(dir_of(f), name)).filter(|sib| !self.tree.ignored(sib)),
        }
    }
}

/// An attribute test: `name` (set) or `name=value`; `!` before it negates it.
fn attribute_holds(spec: &str, value: Option<&String>) -> bool {
    if let Some(spec) = spec.strip_prefix('!') {
        return !attribute_holds(spec, value);
    }
    match (spec.split_once('='), value) {
        (_, None) => false,
        (Some((_, want)), Some(v)) => v == want,
        (None, Some(v)) => v != "false",
    }
}

/// The ancestors of a path, shallowest first (`a`, `a/b` for `a/b/c`).
fn ancestors(f: &str) -> Vec<String> {
    let parts: Vec<&str> = f.split('/').collect();
    (1..parts.len()).map(|n| parts[..n].join("/")).collect()
}
