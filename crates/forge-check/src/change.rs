//! What a run judges (08.7–08.18): the request that starts it, the change against its base (or the whole project),
//! each changed file's base copy and added lines. One function per request computes it; nothing else re-derives
//! which files changed or what they were compared with.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_core::world::git::{Diff, GitRepo, Listed};
use forge_sdk::action::LineRange;
pub use forge_sdk::action::{Base, Change};

use crate::error::CheckError;
use crate::policy::{Area, Trigger};

/// What a path was when the turn opened, as the turn snapshot holds it (chapter 09 owns the snapshot; its reader
/// gives this value).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AtTurnStart {
    /// Deleted (or not there) while HEAD had it.
    Deleted,
    /// Uncommitted, with this copy of its content.
    Copy(PathBuf),
}

/// The turn snapshot, as a run reads it (09 Definitions): HEAD when the turn opened and each path uncommitted then.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TurnStart {
    /// HEAD when the turn opened; `None` before the first commit.
    pub head: Option<String>,
    /// Each path uncommitted at the turn's start (repository-relative), with what it was.
    pub uncommitted: BTreeMap<String, AtTurnStart>,
}

impl TurnStart {
    /// The content of each path when the turn opened (08.11): its copy when it was uncommitted, else HEAD's then; a
    /// path absent then is left out.
    pub fn contents(&self, git: &GitRepo, paths: &[String]) -> Result<BTreeMap<String, Vec<u8>>, CheckError> {
        let committed: Vec<String> = paths.iter().filter(|p| !self.uncommitted.contains_key(*p)).cloned().collect();
        let mut out = match self.head.as_deref() {
            Some(rev) if !committed.is_empty() => git.show_many(rev, &committed)?.into_iter().collect(),
            _ => BTreeMap::new(),
        };
        for p in paths {
            if let Some(AtTurnStart::Copy(copy)) = self.uncommitted.get(p) {
                let bytes =
                    std::fs::read(copy).map_err(|e| CheckError::io(format!("reading {}", copy.display()), e))?;
                out.insert(p.clone(), bytes);
            }
        }
        Ok(out)
    }
}

/// One file a file tool changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edited {
    /// Repository-relative in the repository; absolute outside it.
    pub path: String,
    /// Its previous copy (chapter 09's mirror), for a file outside the repository; `None`: none.
    pub previous: Option<PathBuf>,
}

/// What a run is asked to judge: its trigger and the inputs that trigger needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// A file tool changed files.
    AfterEdit {
        /// Where the files are.
        area: Area,
        /// The files.
        files: Vec<Edited>,
        /// The turn snapshot, when a turn is open.
        turn: Option<TurnStart>,
    },
    /// The agent stops.
    TurnEnd {
        /// The turn snapshot; `None`: every uncommitted change (09.77).
        turn: Option<TurnStart>,
    },
    /// The commit check: the staged index.
    Commit,
    /// CI on a branch against a reference.
    PullRequest {
        /// The reference.
        reference: String,
    },
    /// The whole project.
    FullReport,
}

impl Request {
    /// Its trigger.
    pub fn trigger(&self) -> Trigger {
        match self {
            Request::AfterEdit { area, .. } => Trigger::AfterEdit { area: *area },
            Request::TurnEnd { .. } => Trigger::TurnEnd,
            Request::Commit => Trigger::Commit,
            Request::PullRequest { .. } => Trigger::PullRequest,
            Request::FullReport => Trigger::FullReport,
        }
    }
}

/// A range of added lines, both ends included, from 1.
pub type Lines = LineRange;

/// Keeps `bytes` as the base copy of `path`.
fn keep_base(change: &mut Change, path: &str, bytes: &[u8]) -> Result<(), CheckError> {
    let copy = change.base_copies.join(path.trim_start_matches('/'));
    if let Some(dir) = copy.parent() {
        std::fs::create_dir_all(dir).map_err(|e| CheckError::io("creating the base copies", e))?;
    }
    std::fs::write(&copy, bytes).map_err(|e| CheckError::io(format!("writing {}", copy.display()), e))?;
    change.in_base.insert(path.to_owned());
    Ok(())
}

/// Takes `path` into the change after a fix rewrote it (08.34): a path the change did not hold had `before` at the
/// base (it was unchanged), so that is its base copy; a path it held keeps its base, its added lines recomputed. Its
/// candidates are the change's from now on.
pub(crate) fn take_in(change: &mut Change, root: &Path, path: &str, before: Option<&[u8]>) -> Result<(), CheckError> {
    if !change.is_changed(path) {
        if let Some(b) = before {
            keep_base(change, path, b)?;
        }
        change.changed.push(path.to_owned());
        change.changed.sort();
    }
    let base = match change.base_copy(path) {
        Some(copy) => Some(std::fs::read(&copy).map_err(|e| CheckError::io(format!("reading {}", copy.display()), e))?),
        None => None,
    };
    match std::fs::read(root.join(path)) {
        Ok(now) => {
            change.existing.insert(path.to_owned());
            change.added.insert(path.to_owned(), added_lines(base.as_deref(), &now));
        }
        Err(_) => {
            change.existing.remove(path);
            change.added.remove(path);
        }
    }
    Ok(())
}

/// A file's text (bytes read lossily), when it can be read.
pub(crate) fn text(path: &Path) -> Option<String> {
    std::fs::read(path).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// What a run judges.
#[derive(Debug, Clone)]
pub enum Coverage {
    /// The whole project: every file (08.10), no base.
    Whole(Vec<String>),
    /// A change against its base.
    Change(Change),
}

impl Coverage {
    /// The files a rule may be given: the changed files still there, or every file.
    pub fn files(&self) -> Vec<&str> {
        match self {
            Coverage::Whole(files) => files.iter().map(String::as_str).collect(),
            Coverage::Change(c) => c.existing.iter().map(String::as_str).collect(),
        }
    }

    /// The change, if this is one.
    pub fn change(&self) -> Option<&Change> {
        match self {
            Coverage::Whole(_) => None,
            Coverage::Change(c) => Some(c),
        }
    }

    /// Whether the change holds `path` (repository-relative); never in the whole project.
    pub fn is_changed(&self, path: &str) -> bool {
        self.change().is_some_and(|c| c.is_changed(path))
    }

    /// `path` as the base had it: a changed file's base copy (`None` when the base lacked it), any other file as
    /// it is now.
    pub(crate) fn text_at_base(&self, root: &Path, path: &str) -> Option<String> {
        match self.change() {
            Some(c) if c.is_changed(path) => c.base_copy(path).and_then(|p| text(&p)),
            _ => text(&root.join(path)),
        }
    }

    /// Whether the base had `path`: a changed path the base had, any other path that is there.
    pub(crate) fn existed(&self, root: &Path, path: &str) -> bool {
        match self.change() {
            Some(c) if c.is_changed(path) => c.in_base.contains(path),
            _ => root.join(path).is_file(),
        }
    }

    /// Whether the change created `path`: changed, not in the base, there now.
    pub(crate) fn created(&self, path: &str) -> bool {
        self.change().is_some_and(|c| c.is_changed(path) && !c.in_base.contains(path) && c.existing.contains(path))
    }
}

/// Where a run reads and keeps its files: the repository, git, and the run's scratch directory.
pub(crate) struct Ground<'a> {
    pub(crate) root: &'a Path,
    pub(crate) git: &'a GitRepo,
    pub(crate) scratch: &'a Path,
    pub(crate) excluded: &'a dyn Fn(&str) -> bool,
}

impl Ground<'_> {
    fn judged(&self, path: &str) -> bool {
        !forge_model::is_forges_own(path) && !(self.excluded)(path)
    }

    fn current(&self, path: &str) -> Option<Vec<u8>> {
        let p = if Path::new(path).is_absolute() { PathBuf::from(path) } else { self.root.join(path) };
        std::fs::read(p).ok()
    }

    fn untracked(&self) -> Result<Vec<String>, CheckError> {
        Ok(self.git.ls_files(Listed::Untracked, &[])?)
    }

    /// The coverage of `request` (08.7–08.12).
    pub(crate) fn coverage(&self, request: &Request) -> Result<Coverage, CheckError> {
        match request {
            Request::FullReport => {
                let files = self.git.ls_files(Listed::TrackedAndUntracked, &[])?;
                Ok(Coverage::Whole(
                    files.into_iter().filter(|p| self.judged(p) && self.root.join(p).is_file()).collect(),
                ))
            }
            Request::AfterEdit { area: Area::Repo, files, turn, .. } => {
                let paths: Vec<String> = files.iter().map(|f| f.path.clone()).filter(|p| self.judged(p)).collect();
                match turn {
                    // 08.6 after-edit `base`: the turn's start, else HEAD, else none.
                    Some(t) => {
                        let contents = self.at_turn(t, &paths)?;
                        self.change(Base::Turn, paths, contents).map(Coverage::Change)
                    }
                    None => self.against_head(paths).map(Coverage::Change),
                }
            }
            Request::AfterEdit { files, .. } => {
                let mut contents = BTreeMap::new();
                for f in files {
                    if let Some(p) = &f.previous
                        && let Ok(bytes) = std::fs::read(p)
                    {
                        contents.insert(f.path.clone(), bytes);
                    }
                }
                let paths = files.iter().map(|f| f.path.clone()).collect();
                self.change(Base::Previous, paths, contents).map(Coverage::Change)
            }
            Request::TurnEnd { turn: Some(turn) } => self.turn_change(turn).map(Coverage::Change),
            Request::TurnEnd { turn: None } => {
                let paths = self.git.status_paths()?;
                self.against_head(paths.into_iter().filter(|p| self.judged(p)).collect()).map(Coverage::Change)
            }
            Request::Commit => {
                let paths = match self.git.head()? {
                    Some(_) => self.git.diff_names(&Diff::Staged)?,
                    None => self.git.ls_files(Listed::Tracked, &[])?,
                };
                self.against_head(paths.into_iter().filter(|p| self.judged(p)).collect()).map(Coverage::Change)
            }
            Request::PullRequest { reference } => {
                let Some(rev) = self.git.merge_base(reference, "HEAD")? else {
                    return Err(CheckError::NoMergeBase { reference: reference.clone() });
                };
                let base = Base::MergeBase { reference: reference.clone(), rev: rev.clone() };
                self.since(base, &rev, &[]).map(Coverage::Change)
            }
        }
    }

    /// The change since `rev` (committed, uncommitted, untracked), plus `also` (08.9, 08.15).
    pub(crate) fn since(&self, base: Base, rev: &str, also: &[String]) -> Result<Change, CheckError> {
        let mut paths: BTreeSet<String> =
            self.git.diff_names(&Diff::WorktreeAgainst(rev.to_owned()))?.into_iter().collect();
        paths.extend(self.untracked()?);
        paths.extend(also.iter().cloned());
        let paths: Vec<String> = paths.into_iter().filter(|p| self.judged(p)).collect();
        let contents = self.at_rev(Some(rev), &paths)?;
        self.change(base, paths, contents)
    }

    /// What a `base: branch` enforcement judges in a run whose policy compares it with branch-start (08.15, 08.16):
    /// every file differing from branch-start, plus the run's own changed files, with their copies at branch-start.
    /// Without a default branch or a merge base with it, why it judges the run's own change instead (08.18).
    pub(crate) fn branch_change(&self, run: &Change) -> Result<Result<Change, String>, CheckError> {
        let Some(default) = self.git.default_branch()? else {
            return Ok(Err("there is no default branch".to_owned()));
        };
        let start =
            if self.git.on_branch(&default) { self.git.head()? } else { self.git.merge_base(&default, "HEAD")? };
        let Some(rev) = start else {
            return Ok(Err(format!("no merge base with {default}")));
        };
        self.since(Base::BranchStart { rev: rev.clone() }, &rev, &run.changed).map(Ok)
    }

    /// The change of `paths` against HEAD (none before the first commit).
    fn against_head(&self, paths: Vec<String>) -> Result<Change, CheckError> {
        let head = self.git.head()?;
        let contents = self.at_rev(head.as_deref(), &paths)?;
        self.change(head.map_or(Base::None, |rev| Base::Head { rev }), paths, contents)
    }

    fn at_rev(&self, rev: Option<&str>, paths: &[String]) -> Result<BTreeMap<String, Vec<u8>>, CheckError> {
        match rev {
            Some(rev) if !paths.is_empty() => Ok(self.git.show_many(rev, paths)?.into_iter().collect()),
            _ => Ok(BTreeMap::new()),
        }
    }

    fn at_turn(&self, turn: &TurnStart, paths: &[String]) -> Result<BTreeMap<String, Vec<u8>>, CheckError> {
        turn.contents(self.git, paths)
    }

    /// Every path whose content differs from the turn snapshot (08.7).
    fn turn_change(&self, turn: &TurnStart) -> Result<Change, CheckError> {
        let mut paths: BTreeSet<String> = match &turn.head {
            Some(h) => self.git.diff_names(&Diff::WorktreeAgainst(h.clone()))?.into_iter().collect(),
            None => self.git.ls_files(Listed::Tracked, &[])?.into_iter().collect(),
        };
        paths.extend(self.untracked()?);
        paths.extend(turn.uncommitted.keys().cloned());
        let paths: Vec<String> = paths.into_iter().filter(|p| self.judged(p)).collect();
        let contents = self.at_turn(turn, &paths)?;
        let differ: Vec<String> =
            paths.into_iter().filter(|p| contents.get(p).map(Vec::as_slice) != self.current(p).as_deref()).collect();
        self.change(Base::Turn, differ, contents)
    }

    /// A change of `paths` against `contents` (the base's, by path; a path it lacks is absent from the base): base
    /// copies written under the run's scratch directory, added lines computed.
    fn change(
        &self,
        base: Base,
        paths: Vec<String>,
        contents: BTreeMap<String, Vec<u8>>,
    ) -> Result<Change, CheckError> {
        let base_copies = self.scratch.join(match base {
            Base::BranchStart { .. } => "branch-base",
            _ => "base",
        });
        std::fs::create_dir_all(&base_copies).map_err(|e| CheckError::io("creating the base copies", e))?;
        let mut change = Change {
            base,
            changed: Vec::new(),
            existing: BTreeSet::new(),
            in_base: BTreeSet::new(),
            added: BTreeMap::new(),
            base_copies,
        };
        let mut sorted = paths;
        sorted.sort();
        sorted.dedup();
        for p in sorted {
            let before = contents.get(&p);
            if let Some(b) = before {
                keep_base(&mut change, &p, b)?;
            }
            if let Some(now) = self.current(&p) {
                change.existing.insert(p.clone());
                change.added.insert(p.clone(), added_lines(before.map(Vec::as_slice), &now));
            }
            change.changed.push(p);
        }
        Ok(change)
    }
}

/// The lines in both sets of ranges (08.13: added against the base copy and against its formatted copy).
pub(crate) fn intersect(a: &[Lines], b: &[Lines]) -> Vec<Lines> {
    let mut out = Vec::new();
    for LineRange(a0, a1) in a {
        for LineRange(b0, b1) in b {
            let (lo, hi) = ((*a0).max(*b0), (*a1).min(*b1));
            if lo <= hi {
                out.push(LineRange(lo, hi));
            }
        }
    }
    out.sort_unstable_by_key(|r| (r.0, r.1));
    out
}

/// The lines of `now` added against `before` (08.12): git's Myers diff with its line heuristics; every line when the
/// base lacks the file.
pub(crate) fn added_lines(before: Option<&[u8]>, now: &[u8]) -> Vec<Lines> {
    let now = String::from_utf8_lossy(now);
    let count = u32::try_from(now.lines().count()).unwrap_or(u32::MAX);
    let Some(before) = before else {
        return if count == 0 { Vec::new() } else { vec![LineRange(1, count)] };
    };
    let before = String::from_utf8_lossy(before);
    let mut out: Vec<Lines> = Vec::new();
    for (_, after) in forge_core::lines::hunks(&before, &now) {
        if after.start < after.end {
            out.push(LineRange(after.start + 1, after.end));
        }
    }
    out
}
