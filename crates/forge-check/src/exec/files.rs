//! `files` enforcements (04.56–04.66): pairs, immutable files, forbidden files, related names. Each form's fields
//! are read once into typed values; the run's change (or the project, in the full report) is read through one
//! [`Tree`], whose paths are relative to the rule's unit (04.7). Pairs, immutable files and related names compare
//! with the base themselves (self-attributed); a forbidden file is attributed by the file it names (04.66).

mod beside;
mod forbidden;
mod needs;
mod sets;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use forge_core::fs::Content;
use forge_core::output::{Finding, Location};
use forge_model::{Places, ScopePath};
use forge_packs::ids::RoleName;
use forge_packs::model::file_set::{Change, FileSet};
use forge_packs::model::files::{self, Changed, FilesCheck, FilesForm, Says};
use forge_packs::model::values::FilePatterns;

use super::{Done, Exec, Job};
use crate::change;
use crate::outcome::{Candidate, Ran, RuleRun};
pub(crate) use beside::{Around, files_via};
use sets::Set;

/// The change (or the project) as one `files` job reads it: paths relative to the rule's unit.
pub(super) struct Tree<'a> {
    exec: &'a Exec<'a>,
    job: &'a Job<'a>,
    change: Option<&'a change::Change>,
    /// The changed paths in the unit, sorted.
    changed: Vec<String>,
    /// The job's files (in the rule's scope), unit-relative.
    scope: BTreeSet<String>,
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
        self.exec.whole() || self.exec.coverage.existed(self.exec.root, &self.repo(rel))
    }

    /// What the change made of a file.
    pub(super) fn change_of(&self, rel: &str) -> Change {
        if self.exec.coverage.created(&self.repo(rel)) {
            Change::Created
        } else if self.exists(rel) {
            Change::Modified
        } else {
            Change::Deleted
        }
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

    /// Where the files beside one are looked for.
    pub(super) fn around(&self) -> Around<'_> {
        let facts = self.exec.engine.facts;
        Around { root: self.exec.root, facts, unit: &self.job.unit, files: self.project().into() }
    }

    /// The job's files: changed and in the rule's scope (deleted ones included), or every file in scope.
    pub(super) fn scope(&self) -> impl Iterator<Item = &String> {
        self.scope.iter()
    }

    pub(super) fn in_scope(&self, rel: &str) -> bool {
        self.scope.contains(rel)
    }

    /// Whether a role's patterns name something here (it is configured), whether or not it has files yet.
    pub(super) fn role_named(&self, name: &RoleName) -> bool {
        self.exec.engine.facts.roles().get(name).is_some_and(|r| !r.patterns().is_empty())
    }

    /// Whether a file-pattern list judged in the unit holds `rel` (04.7, 04.57).
    pub(super) fn holds(&self, files: &FilePatterns, rel: &str) -> bool {
        self.exec.engine.facts.holds(files, &self.job.unit.dir, ScopePath::Repository(&self.repo(rel)))
    }

    /// `says` filled: what its form gives by `value`, and the commands of the manager a fact names (04.64).
    pub(super) fn say<'v, H>(&'v self, says: &'v Says<H>, mut value: impl FnMut(&'v H) -> Cow<'v, str>) -> String {
        says.fill(|hole| match hole {
            files::Said::Form(hole) => value(hole),
            files::Said::Manager(m) => {
                let name = self.job.unit.facts.get(m.fact.as_str()).map_or("", String::as_str);
                let manager = self.exec.catalog.ecosystems().managers.get(name);
                manager.and_then(|manager| manager.command(m.command)).unwrap_or(name).into()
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
    let set = &check.set;
    let found = match &check.form {
        FilesForm::Needs(needs) => own(needs::needs(&tree, set, needs)),
        FilesForm::Beside(beside, asks) => own(beside::beside(&tree, set, beside, asks)),
        FilesForm::Unchanged(says) => own(unchanged(&tree, set, says)),
        FilesForm::Forbidden(f) => {
            let by_file = |(said, judged): (Said, String)| Candidate {
                finding: located(&tree, said),
                origin: exec.origin_by_file(Some(&tree.repo(&judged))),
            };
            forbidden::forbidden(&tree, set, f).into_iter().map(by_file).collect()
        }
    };
    Done::of(RuleRun::Ran(if found.is_empty() { Ran::Clean } else { Ran::Found(found) }))
}

/// Files the base had that the change modified or deleted (04.61).
fn unchanged(tree: &Tree<'_>, set: &FileSet, says: &Says<Changed>) -> Vec<Said> {
    let set = Set::new(tree, set);
    let mut out = Vec::new();
    for f in tree.changed().iter().filter(|f| set.asks(f)) {
        let Some(was) = tree.base(f) else { continue };
        let what = match tree.now(f) {
            None => "deleted",
            Some(now) if !set.same(f, Some(&was), Some(&now)) => "modified",
            Some(_) => continue,
        };
        let message = tree.say(says, |hole| match hole {
            Changed::File => tree.repo(f).into(),
            Changed::What => what.into(),
        });
        out.push(Said { at: Some(f.clone()), line: None, message });
    }
    out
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
