//! `files` enforcements (04.56–04.66): pairs, immutable files, forbidden files, related names. Each form's fields
//! are read once into typed values; the run's change (or the project, in the full report) is read through one
//! [`Tree`], whose paths are relative to the rule's unit (04.7). Pairs, immutable files and related names compare
//! with the base themselves (self-attributed); a forbidden file is attributed by the file it names (04.66).

mod forbidden;
mod immutable;
mod pair;
mod related;
mod sets;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use forge_core::fs::Content;
use forge_core::output::{Finding, Location};
use forge_packs::model::files::{self, FilesCheck, FilesForm, Says};

use super::{Done, Exec, Job};
use crate::change::Change;
use crate::outcome::{Candidate, Ran, RuleRun};
pub(crate) use related::files_via;

/// The change (or the project) as one `files` job reads it: paths relative to the rule's unit.
pub(super) struct Tree<'a> {
    exec: &'a Exec<'a>,
    job: &'a Job<'a>,
    change: Option<&'a Change>,
    /// The changed paths in the unit, sorted.
    changed: Vec<String>,
    /// The job's files (in the rule's scope), unit-relative.
    scope: BTreeSet<String>,
    /// Each role's files in the unit, unit-relative.
    roles: BTreeMap<String, BTreeSet<String>>,
}

impl<'a> Tree<'a> {
    fn new(exec: &'a Exec<'a>, job: &'a Job<'a>) -> Tree<'a> {
        let rel = |p: &String| Self::rel_of(&job.unit.dir, p);
        let change = exec.coverage.change();
        Tree {
            exec,
            job,
            change,
            changed: change.map(|c| c.changed.iter().filter_map(rel).collect()).unwrap_or_default(),
            scope: job.files.iter().filter_map(rel).collect(),
            roles: job.unit.roles.iter().map(|(n, fs)| (n.clone(), fs.iter().cloned().collect())).collect(),
        }
    }

    /// A repository path relative to the unit `dir`; `None` outside it (or outside the repository).
    fn rel_of(dir: &str, path: &str) -> Option<String> {
        forge_core::relpath::within(dir, path).filter(|r| !r.starts_with('/')).map(str::to_owned)
    }

    /// A path as the repository's: a unit-relative one, or a repository path (`/` before it).
    pub(super) fn repo(&self, rel: &str) -> String {
        rel.strip_prefix('/').map_or_else(|| self.job.unit.repo_path(rel), str::to_owned)
    }

    fn abs(&self, rel: &str) -> PathBuf {
        self.exec.root.join(self.repo(rel))
    }

    /// Whether the run judges the whole project.
    pub(super) fn whole(&self) -> bool {
        self.change.is_none()
    }

    pub(super) fn exists(&self, rel: &str) -> bool {
        self.abs(rel).is_file()
    }

    /// The file's text now: a changed one's as git has it, so that it compares with its base copy.
    pub(super) fn now(&self, rel: &str) -> Option<String> {
        if self.is_changed(rel) {
            Content::read(&self.abs(rel)).text()
        } else {
            forge_core::fs::read_lossy(&self.abs(rel))
        }
    }

    /// The file as the base had it: a changed file's base copy (none when the base lacked it), any other as it is.
    pub(super) fn base(&self, rel: &str) -> Option<String> {
        self.exec.coverage.text_at_base(self.exec.root, &self.repo(rel))
    }

    pub(super) fn is_changed(&self, rel: &str) -> bool {
        self.exec.coverage.is_changed(&self.repo(rel))
    }

    /// Whether the base had the file (in the whole project: every file).
    pub(super) fn in_base(&self, rel: &str) -> bool {
        self.whole() || self.exec.coverage.existed(self.exec.root, &self.repo(rel))
    }

    /// A changed file the base did not have, there now.
    pub(super) fn created(&self, rel: &str) -> bool {
        self.exec.coverage.created(&self.repo(rel))
    }

    /// The changed paths in the unit.
    pub(super) fn changed(&self) -> &[String] {
        &self.changed
    }

    /// The changed files there now.
    pub(super) fn existing(&self) -> Vec<String> {
        self.changed.iter().filter(|p| self.exists(p)).cloned().collect()
    }

    /// The changed files there now, of the unit and, as `/` paths, of the rest of the repository.
    pub(super) fn existing_anywhere(&self) -> Vec<String> {
        let changed = self.change.map(|c| c.changed.iter()).into_iter().flatten();
        let outside = changed.filter(|p| !p.starts_with('/') && Self::rel_of(&self.job.unit.dir, p).is_none());
        let outside = outside.map(|p| format!("/{p}")).filter(|p| self.exists(p));
        self.existing().into_iter().chain(outside).collect()
    }

    /// The unit's files (excluded ones left out), with the change's files there now.
    pub(super) fn project(&self) -> Vec<String> {
        let mut all: BTreeSet<String> = self.job.unit.listing.iter().cloned().collect();
        all.extend(self.existing());
        all.into_iter().collect()
    }

    /// The job's files: changed and in the rule's scope (deleted ones included), or every file in scope.
    pub(super) fn scope(&self) -> impl Iterator<Item = &String> {
        self.scope.iter()
    }

    pub(super) fn in_scope(&self, rel: &str) -> bool {
        self.scope.contains(rel)
    }

    /// Whether a role's patterns name something here (it is configured), whether or not it has files yet.
    pub(super) fn role_named(&self, name: &str) -> bool {
        !self.job.unit.unnamed.contains(name)
    }

    /// Whether `rel` is one of the role's files in the unit.
    pub(super) fn in_role(&self, name: &str, rel: &str) -> bool {
        self.roles.get(name).is_some_and(|fs| fs.contains(rel))
    }

    /// `says` filled: what its form gives by `value`, and the entries of data by the unit's facts (04.64).
    pub(super) fn say<'v, H>(&'v self, says: &'v Says<H>, mut value: impl FnMut(&'v H) -> Cow<'v, str>) -> String {
        says.fill(|hole| match hole {
            files::Said::Form(hole) => value(hole),
            files::Said::Entry(e) => {
                let fact = self.job.unit.facts.get(e.fact.as_str()).map_or("", String::as_str);
                let entry =
                    self.exec.catalog.data(e.data.as_str()).and_then(|d| d.entries.get(fact)?.get(&e.key)?.as_str());
                entry.unwrap_or(fact).into()
            }
        })
    }

    fn git(&self) -> forge_core::world::git::GitRepo {
        self.exec.world.git.repo(self.exec.root)
    }

    /// Whether git ignores the path.
    pub(super) fn ignored(&self, rel: &str) -> bool {
        self.git().is_ignored(&self.repo(rel))
    }

    /// The value git's attribute `attr` has for each of `paths` (unit-relative) where it is set or has a value.
    pub(super) fn attribute(&self, attr: &str, paths: &[String]) -> BTreeMap<String, String> {
        let paths: Vec<String> = paths.iter().map(|p| self.repo(p)).collect();
        // without git's answer no file has the attribute
        let found = self.git().attribute(attr, &paths).unwrap_or_default();
        found.into_iter().filter_map(|(p, v)| Some((Self::rel_of(&self.job.unit.dir, &p)?, v))).collect()
    }
}

/// A finding of a form: where it is (unit-relative; `None`: about the change as a whole) and what it says.
pub(super) struct Said {
    pub(super) at: Option<String>,
    pub(super) line: Option<u32>,
    pub(super) message: String,
}

/// Runs a `files` enforcement.
pub(crate) fn run(exec: &Exec<'_>, job: &Job<'_>, check: &FilesCheck) -> Done {
    if exec.whole() && !matches!(check.form, FilesForm::Forbidden(_)) {
        return Done::of(RuleRun::NotApplicable);
    }
    let tree = Tree::new(exec, job);
    let own = |said: Vec<Said>| -> Vec<Candidate> {
        said.into_iter().map(|s| Candidate { finding: located(&tree, s), origin: exec.self_origin() }).collect()
    };
    let found = match &check.form {
        FilesForm::Pair(p) => own(pair::pair(&tree, p)),
        FilesForm::Companion(c) => own(pair::companion(&tree, c)),
        FilesForm::Immutable(m) => own(immutable::immutable(&tree, m)),
        FilesForm::Related(r) => own(related::related(&tree, r)),
        FilesForm::Forbidden(f) => {
            let by_file = |(said, judged): (Said, String)| Candidate {
                finding: located(&tree, said),
                origin: exec.origin_by_file(Some(&tree.repo(&judged))),
            };
            forbidden::forbidden(&tree, f).into_iter().map(by_file).collect()
        }
    };
    Done::of(RuleRun::Ran(if found.is_empty() { Ran::Clean } else { Ran::Found(found) }))
}

/// The finding of a form, placed at its path.
fn located(tree: &Tree<'_>, said: Said) -> Finding {
    let f = Finding::new(tree.job.rule.id.clone(), super::rule_severity(tree.job.rule), said.message);
    // a directory is `<dir>/` (04.62)
    let slash = |p: &str| if p.ends_with('/') { "/" } else { "" };
    match (said.at, said.line) {
        (Some(p), Some(l)) => f.at(Location::line(tree.repo(&p), l)),
        (Some(p), None) => f.at(Location::file(tree.repo(&p) + slash(&p))),
        (None, _) => f,
    }
}
