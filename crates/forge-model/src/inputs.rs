//! The files the plan's conditions read (09.18, 09.20): the globs of every plan-time `files`, `sources`, `content`
//! and `key` atom of a pack's or an item's `when`, and the repository files they matched when the plan was built.
//! A session plan cache keys on them, so a file that newly matches rebuilds the plan.

use std::collections::BTreeSet;

use forge_core::glob::{Dialect, Glob};
use forge_packs::Catalog;
use forge_packs::model::condition::{Atom, Condition, Time};
use forge_packs::model::items::Activation;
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
        let mut written: BTreeSet<String> = BTreeSet::new();
        let mut add = |atoms: Vec<&Atom>| {
            for atom in atoms {
                match atom {
                    Atom::Files { globs, .. }
                    | Atom::Sources(globs)
                    | Atom::Content { files: globs, .. } => {
                        written.extend(
                            globs
                                .entries()
                                .iter()
                                .filter(|e| e.polarity == Polarity::Include)
                                .map(|e| e.glob.as_str().to_owned()),
                        );
                    }
                    Atom::Key(k) => {
                        written.insert(k.file.clone());
                    }
                    _ => {}
                }
            }
        };
        fn atoms<T: Time>(c: &Condition<T>) -> Vec<&Atom> {
            c.atoms()
        }
        for pack in catalog.packs() {
            if let Activation::When(c) = &pack.activation {
                add(atoms(c));
            }
            for norm in &pack.norms {
                add(atoms(&norm.when));
            }
        }
        for r in catalog.rules() {
            add(atoms(&r.when));
        }
        for p in catalog.policies() {
            add(atoms(&p.when));
        }
        for c in catalog.capabilities() {
            add(atoms(&c.when));
        }
        for s in catalog.setups() {
            add(atoms(&s.when));
        }
        ConditionInputs::from_globs(written).with_matches(files.paths().iter().map(String::as_str))
    }

    /// The inputs of these globs (as [`ConditionInputs::globs`] gave them), with no file matched yet.
    pub fn from_globs(globs: impl IntoIterator<Item = String>) -> ConditionInputs {
        ConditionInputs {
            globs: globs
                .into_iter()
                .filter_map(|g| Glob::new(&g, Dialect::FILES).ok())
                .collect(),
            matched: BTreeSet::new(),
        }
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
                let tails = std::iter::once(*path)
                    .chain(path.match_indices('/').map(|(i, _)| &path[i + 1..]));
                tails.into_iter().any(|tail| {
                    self.globs.iter().any(|g| {
                        if g.as_str().ends_with('/') {
                            tail.match_indices('/')
                                .any(|(i, _)| g.is_match(&tail[..=i]))
                        } else {
                            g.is_match(tail)
                        }
                    })
                })
            })
            .map(str::to_owned)
            .collect()
    }
}
