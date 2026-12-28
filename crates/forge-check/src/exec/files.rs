//! What an enforcement asks of files (04.56–04.66): that they are not there, that another change comes with theirs, or what
//! a file beside each holds. The run's change (or the project, in the full report) is read through one [`Tree`], whose
//! paths are relative to the rule's unit (04.7). Each check gives what it found of a file ([`Hit`]), which the message
//! says as often as it asks (04.60). A finding is the change's own: only what the change can have made true is asked.

mod beside;
mod forbidden;
mod needs;
mod sets;

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::path::PathBuf;

use forge_core::fs::{Content, Held};
use forge_core::output::{Finding, Location};
use forge_core::relpath::dir_of;
use forge_model::{Places, RuleInUnit, ScopePath};
use forge_packs::model::file_set::Change;
use forge_packs::model::files::{Asks, FilesCheck, Found, Per, Said};
use forge_packs::model::items::Rule;
use forge_packs::model::values::FilePatterns;

use super::{Done, Exec, Job};
use crate::change;
use crate::host;
use crate::outcome::{Candidate, Ran, RuleRun};
pub(crate) use beside::{Around, files_via};
pub(crate) use sets::Set;

/// The change (or the project) as a rule reads it in a unit: paths relative to the rule's unit, `/` before one outside it.
pub(crate) struct Tree<'a> {
    exec: &'a Exec<'a>,
    of: &'a Rule,
    unit: &'a host::Held,
    change: Option<&'a change::Change>,
    rule: Option<&'a RuleInUnit<'a>>,
    project: OnceCell<Vec<String>>,
}

impl<'a> Tree<'a> {
    pub(crate) fn new(exec: &'a Exec<'a>, of: &'a Rule, unit: &'a host::Held) -> Tree<'a> {
        let units = exec.plan.rule(&of.id).map(|rule| rule.units.iter());
        let here = |ru: &&RuleInUnit<'a>| exec.engine.facts.units().get(ru.unit).dir() == unit.dir;
        let rule = units.into_iter().flatten().find(here);
        Tree { exec, of, unit, change: exec.coverage.change(), rule, project: OnceCell::new() }
    }

    /// A repository path relative to the unit; `None` outside it (or outside the repository).
    fn rel(&self, path: &str) -> Option<String> {
        forge_core::relpath::within(&self.unit.dir, path).filter(|r| !r.starts_with('/')).map(str::to_owned)
    }

    /// A repository path as the unit's sets are judged on it: relative to it, or with `/` before it outside it.
    pub(crate) fn path_of(&self, path: &str) -> String {
        self.rel(path).unwrap_or_else(|| format!("/{path}"))
    }

    /// A path as the repository's, a directory's `/` kept.
    pub(crate) fn repo(&self, rel: &str) -> String {
        let path = rel.strip_prefix('/').map_or_else(|| self.unit.repo_path(rel), str::to_owned);
        if rel.ends_with('/') && !path.ends_with('/') { path + "/" } else { path }
    }

    fn abs(&self, rel: &str) -> PathBuf {
        self.exec.root.join(self.repo(rel))
    }

    /// Whether a file is there: a link is one when it leads to one.
    pub(super) fn exists(&self, rel: &str) -> bool {
        self.abs(rel).is_file()
    }

    /// Whether the base had it (in the whole project: every file that is there), a link as it leads now.
    pub(super) fn existed(&self, rel: &str) -> bool {
        match self.change.filter(|c| c.is_changed(&self.repo(rel))) {
            None => self.exists(rel),
            Some(c) => match c.base_copy(&self.repo(rel)).map(|copy| Content::read(&copy)) {
                Some(Content::Held(Held::Link(to))) => {
                    let to = String::from_utf8_lossy(&to).into_owned();
                    self.abs(dir_of(rel)).join(to).is_file()
                }
                Some(Content::Held(Held::File(_)) | Content::Unreadable) => true,
                Some(Content::Absent) | None => false,
            },
        }
    }

    /// The bytes of a file now: a changed one's as git has it, so that it compares with its base copy.
    fn now(&self, rel: &str) -> Option<Vec<u8>> {
        let at = self.abs(rel);
        if self.is_changed(rel) { bytes(Content::read(&at)) } else { std::fs::read(at).ok() }
    }

    /// The bytes of a file as the base had it: a changed file's base copy (none when the base lacked it), any other as it
    /// is.
    fn was(&self, rel: &str) -> Option<Vec<u8>> {
        match self.change.filter(|_| self.is_changed(rel)) {
            Some(change) => bytes(Content::read(&change.base_copy(&self.repo(rel))?)),
            None => std::fs::read(self.abs(rel)).ok(),
        }
    }

    pub(super) fn is_changed(&self, rel: &str) -> bool {
        self.exec.coverage.is_changed(&self.repo(rel))
    }

    /// The changed paths of the repository.
    pub(super) fn changed_anywhere(&self) -> impl Iterator<Item = &String> {
        self.change.into_iter().flat_map(|c| &c.changed)
    }

    /// The changed paths in the unit.
    pub(super) fn changed(&self) -> impl Iterator<Item = String> {
        self.changed_anywhere().filter_map(|p| self.rel(p))
    }

    /// The unit's files (excluded ones left out), with the change's files there now.
    pub(super) fn project(&self) -> &[String] {
        self.project.get_or_init(|| {
            let mut all: BTreeSet<String> = self.unit.listing.iter().cloned().collect();
            all.extend(self.changed().filter(|p| self.exists(p)));
            all.into_iter().collect()
        })
    }

    /// Where the files beside one are looked for.
    pub(super) fn around(&self) -> Around<'_> {
        Around { root: self.exec.root, unit: self.unit, files: self.project() }
    }

    /// Whether the rule judges `rel`.
    pub(super) fn in_scope(&self, rel: &str) -> bool {
        let (facts, path) = (self.exec.engine.facts, self.repo(rel));
        self.rule.is_some_and(|ru| self.exec.coverage.judged_by(ru, facts, self.exec.root, &path))
    }

    /// Whether a file-pattern list judged in the unit holds `rel` (04.7, 04.57).
    pub(super) fn holds(&self, files: &FilePatterns, rel: &str) -> bool {
        self.exec.engine.facts.holds(files, &self.unit.dir, ScopePath::of(&self.repo(rel)))
    }

    fn git(&self) -> forge_core::world::git::GitRepo {
        self.exec.world.git.repo(self.exec.root)
    }
}

/// What a path holds, `None` when no file is there.
fn bytes(content: Content) -> Option<Vec<u8>> {
    content.held().map(|held| held.bytes().to_vec())
}

/// One file of a tree, each of its texts read once.
pub(super) struct FileOf<'t> {
    pub(super) tree: &'t Tree<'t>,
    pub(super) path: String,
    now: OnceCell<Option<Vec<u8>>>,
    was: OnceCell<Option<Vec<u8>>>,
}

impl<'t> FileOf<'t> {
    pub(super) fn new(tree: &'t Tree<'t>, path: String) -> FileOf<'t> {
        FileOf { tree, path, now: OnceCell::new(), was: OnceCell::new() }
    }

    fn bytes_now(&self) -> Option<&[u8]> {
        self.now.get_or_init(|| self.tree.now(&self.path)).as_deref()
    }

    fn bytes_then(&self) -> Option<&[u8]> {
        self.was.get_or_init(|| self.tree.was(&self.path)).as_deref()
    }

    /// Its text now.
    pub(super) fn now(&self) -> Option<Cow<'_, str>> {
        self.bytes_now().map(String::from_utf8_lossy)
    }

    /// Its text at the base.
    pub(super) fn was(&self) -> Option<Cow<'_, str>> {
        self.bytes_then().map(String::from_utf8_lossy)
    }

    /// Its size at the base.
    pub(super) fn size_then(&self) -> Option<usize> {
        self.bytes_then().map(<[u8]>::len)
    }

    /// What the change made of it, its texts compared by `same` when they are not the same bytes; `None`: nothing.
    pub(super) fn made(&self, same: impl FnOnce(&str, &str) -> bool) -> Option<Change> {
        match (self.tree.existed(&self.path), self.tree.exists(&self.path)) {
            (false, true) => Some(Change::Created),
            (true, false) => Some(Change::Deleted),
            (false, false) => None,
            (true, true) => {
                let modified = self.tree.is_changed(&self.path)
                    && self.bytes_now() != self.bytes_then()
                    && !same(&self.was().unwrap_or_default(), &self.now().unwrap_or_default());
                modified.then_some(Change::Modified)
            }
        }
    }
}

/// What a check found of a file, its paths unit-relative.
#[derive(Default)]
pub(super) struct Hit {
    pub(super) file: String,
    /// Where the finding is, a directory with its `/`; `None`: about the change as a whole.
    pub(super) at: Option<String>,
    pub(super) line: Option<u32>,
    /// The directory of the nearest file.
    pub(super) dir: Option<String>,
    pub(super) value: Option<String>,
    pub(super) beside: Option<String>,
    pub(super) missing: String,
    pub(super) what: Option<Change>,
}

/// Asks what `check` does of the files.
pub(crate) fn run(exec: &Exec<'_>, job: &Job<'_>, check: &FilesCheck) -> Done {
    if exec.whole() && check.compares_with_base() {
        return Done::of(RuleRun::NotApplicable);
    }
    let tree = Tree::new(exec, job.rule, &job.unit);
    let otherwise: &[Change] = match check.asks {
        Asks::Forbidden(_) => &[],
        Asks::Needs(_) | Asks::Beside(_) => &[Change::Created, Change::Modified],
    };
    let set = Set::of_the_scope(&tree, &check.of, otherwise);
    let (any, hits) = match &check.asks {
        Asks::Forbidden(beside) => forbidden::forbidden(&tree, check, &set, beside.as_deref()),
        Asks::Needs(needs) => needs::needs(&tree, set.asked(None), needs),
        Asks::Beside(beside) => beside::beside(&tree, &set, beside),
    };
    if !any && job.files.is_empty() {
        return Done::of(RuleRun::NotDue);
    }
    let of = |finding| Candidate { finding, origin: exec.self_origin() };
    let found: Vec<Candidate> = findings(&tree, check, hits).into_iter().map(of).collect();
    Done::of(RuleRun::Ran(if found.is_empty() { Ran::Clean } else { Ran::Found(found) }))
}

/// The findings `hits` are, as often as the message is said (04.60): a place once.
fn findings(tree: &Tree<'_>, check: &FilesCheck, hits: Vec<Hit>) -> Vec<Finding> {
    let mut seen = BTreeSet::new();
    match Per::of(check.says.as_ref()) {
        Per::Change if hits.is_empty() => Vec::new(),
        Per::Change => vec![finding(tree, check, &hits, &Hit { at: None, ..Hit::default() })],
        Per::Group => {
            let first = hits.iter().filter(|hit| seen.insert((hit.dir.clone(), None, None)));
            first
                .map(|hit| {
                    finding(
                        tree,
                        check,
                        &hits,
                        &Hit { at: None, dir: hit.dir.clone(), value: hit.value.clone(), ..Hit::default() },
                    )
                })
                .collect()
        }
        Per::File => {
            let first = hits
                .iter()
                .filter(|hit| hit.at.is_none() || seen.insert((hit.at.clone(), hit.line, hit.beside.clone())));
            first.map(|hit| finding(tree, check, &hits, hit)).collect()
        }
    }
}

/// The finding of `hit`, one of `all`.
fn finding(tree: &Tree<'_>, check: &FilesCheck, all: &[Hit], hit: &Hit) -> Finding {
    let dir = |hit: &Hit| match tree.repo(hit.dir.as_deref().unwrap_or_default()) {
        root if root.is_empty() => ".".to_owned(),
        dir => dir,
    };
    let message = check.says.as_ref().map_or_else(
        || tree.of.description.clone(),
        |says| {
            says.fill(|hole| match hole {
                Said::Found(Found::File) => tree.repo(&hit.file).into(),
                Said::Found(Found::Files) => few(all.iter().map(|hit| tree.repo(&hit.file)).collect()).into(),
                Said::Found(Found::Dir) => dir(hit).into(),
                Said::Found(Found::Groups) => {
                    all.iter().map(dir).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>().join(", ").into()
                }
                Said::Found(Found::Value) => hit.value.as_deref().unwrap_or("unset").into(),
                Said::Found(Found::Beside) => hit.beside.as_ref().map(|p| tree.repo(p)).unwrap_or_default().into(),
                Said::Found(Found::Missing) => hit.missing.as_str().into(),
                Said::Found(Found::What) => hit.what.map_or("", <&'static str>::from).into(),
                Said::Manager(m) => {
                    let name = tree.unit.facts.get(m.fact.as_str()).map_or("", String::as_str);
                    let manager = tree.exec.catalog.ecosystems().managers.get(name);
                    manager.and_then(|manager| manager.command(m.command)).unwrap_or(name).into()
                }
            })
        },
    );
    let finding = Finding::new(tree.of.id.clone(), super::rule_severity(tree.of), message);
    match (&hit.at, hit.line) {
        (Some(p), Some(line)) => finding.at(Location::line(tree.repo(p), line)),
        (Some(p), None) => finding.at(Location::file(tree.repo(p))),
        (None, _) => finding,
    }
}

/// A list for the agent (04.60): three items, then how many more, on one line.
fn few(items: Vec<String>) -> String {
    let mut s = items.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
    if items.len() > 3 {
        s.push_str(&format!(" and {} more", items.len() - 3));
    }
    s
}
