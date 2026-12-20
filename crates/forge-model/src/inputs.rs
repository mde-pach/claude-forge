//! The files the plan's conditions read (09.18, 09.20): the globs of every plan-time `files`, `sources`, `content`
//! and `key` atom of a pack's or an item's `when`, and the repository files they matched when the plan was built.
//! A session plan cache keys on them, so a file that newly matches rebuilds the plan.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::glob::{Dialect, Glob};
use forge_packs::Catalog;
use forge_packs::model::condition::Atom;
use forge_packs::model::values::Polarity;

use crate::files::RepoFiles;

/// What the plan's conditions read of the repository's files.
#[derive(Debug, Clone, Default)]
pub struct ConditionInputs {
    globs: Vec<Glob>,
    matched: BTreeSet<String>,
}

impl ConditionInputs {
    /// The globs of the catalog's conditions, and the repository files they match.
    pub(crate) fn of(catalog: &Catalog, files: &RepoFiles) -> ConditionInputs {
        let mut written: BTreeMap<String, Glob> = BTreeMap::new();
        let mut add = |atoms: Vec<&Atom>| {
            for atom in atoms {
                match atom {
                    Atom::Files { globs, .. } | Atom::Sources(globs) | Atom::Content { files: globs, .. } => {
                        written.extend(
                            globs
                                .entries()
                                .iter()
                                .filter(|e| e.polarity == Polarity::Include)
                                .map(|e| (e.glob.as_str().to_owned(), e.glob.clone())),
                        );
                    }
                    Atom::Key(k) => {
                        written.insert(k.file.clone(), (*k.file_glob).clone());
                    }
                    _ => {}
                }
            }
        };
        for pack in catalog.packs() {
            add(pack.when.atoms());
            for norm in &pack.norms {
                add(norm.when.atoms());
            }
        }
        for r in catalog.rules() {
            add(r.when.atoms());
        }
        for p in catalog.policies() {
            add(p.when.atoms());
        }
        for c in catalog.capabilities() {
            add(c.when.atoms());
        }
        for s in catalog.setups() {
            add(s.when.atoms());
        }
        ConditionInputs { globs: written.into_values().collect(), matched: BTreeSet::new() }
            .with_matches(files.paths().iter().map(String::as_str))
    }

    /// The inputs of these globs (as [`ConditionInputs::globs`] gave them, kept in Forge's state), with no file
    /// matched yet; `None` when one does not compile: what kept them does not read.
    pub fn from_globs(globs: impl IntoIterator<Item = String>) -> Option<ConditionInputs> {
        let globs = globs.into_iter().map(|g| Glob::new(&g, Dialect::FILES).ok()).collect::<Option<_>>()?;
        Some(ConditionInputs { globs, matched: BTreeSet::new() })
    }

    fn with_matches<'p>(mut self, paths: impl Iterator<Item = &'p str>) -> ConditionInputs {
        self.matched = self.matching(paths);
        self
    }

    /// The globs, as written.
    pub fn globs(&self) -> Vec<String> {
        self.globs.iter().map(|g| g.as_str().to_owned()).collect()
    }

    /// The repository files they matched when the plan was built.
    pub fn matched(&self) -> &BTreeSet<String> {
        &self.matched
    }

    /// The paths of `paths` (repository paths) a glob may match in some unit: matched from the repository root or
    /// from any directory on the path, a glob ending in `/` by a directory holding the file. It may hold more than
    /// the conditions matched; it never misses one.
    pub fn matching<'p>(&self, paths: impl Iterator<Item = &'p str>) -> BTreeSet<String> {
        paths
            .filter(|path| {
                let tails = std::iter::once(*path).chain(path.match_indices('/').map(|(i, _)| &path[i + 1..]));
                tails.into_iter().any(|tail| self.globs.iter().any(|g| g.is_match(tail)))
            })
            .map(str::to_owned)
            .collect()
    }
}
