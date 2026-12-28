//! What a run judges (08.7–08.18): the request that starts it, the change against its base (or the whole project),
//! each changed file's base copy and added lines. One function per request computes it; nothing else re-derives
//! which files changed or what they were compared with.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_core::fs::{Content, Held};
use forge_core::world::git::{Diff, GitRepo, Listed};
use forge_model::{Places, ProjectFacts, RuleInUnit};
use forge_sdk::action::LineRange;
pub use forge_sdk::action::{Base, Change};

use crate::error::CheckError;
use crate::policy::{Area, Trigger};
use crate::turn::{Before, Compared, TurnStart, at_rev};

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

/// Keeps `held` as the base copy of `path`.
fn keep_base(change: &mut Change, path: &str, held: &Held) -> Result<(), CheckError> {
    held.write(&change.copy_place(path))
        .map_err(|e| CheckError::io(format!("writing {}", e.path.display()), e.source))?;
    change.in_base.insert(path.to_owned());
    Ok(())
}

/// Takes `path` into the change after a fix rewrote it (08.34): a path the change did not hold had `before` at the
/// base (it was unchanged), so that is its base copy; a path it held keeps its base, its added lines recomputed. Its
/// candidates are the change's from now on.
pub(crate) fn take_in(change: &mut Change, root: &Path, path: &str, before: Option<&[u8]>) -> Result<(), CheckError> {
    if !change.is_changed(path) {
        if let Some(b) = before {
            keep_base(change, path, &Held::File(b.to_vec()))?;
        }
        change.changed.insert(path.to_owned());
    }
    let base = change.base_copy(path).and_then(|copy| Content::read(&copy).held());
    match Content::read(&root.join(path)).held() {
        Some(now) => {
            change.existing.insert(path.to_owned());
            if !change.unknown.contains(path) {
                change.added.insert(path.to_owned(), added_lines(base.as_ref().map(Held::bytes), now.bytes()));
            }
        }
        None => {
            change.existing.remove(path);
            change.added.remove(path);
        }
    }
    Ok(())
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

    /// Whether a rule judges `path` in its unit; a file the change deleted, by the text it had.
    pub(crate) fn judged_by(&self, rule: &RuleInUnit<'_>, facts: &ProjectFacts<'_>, root: &Path, path: &str) -> bool {
        let deleted = |c: &&Change| c.is_changed(path) && !c.existing.contains(path);
        let had = |c: &Change| rule.scope.held_by(facts, path, || c.text_at_base(root, path));
        rule.judges(facts, path) && self.change().filter(deleted).is_none_or(had)
    }

    /// The text of `path` at the base ([`Change::text_at_base`]); in the whole project, its text now.
    pub(crate) fn text_at_base(&self, root: &Path, path: &str) -> Option<String> {
        match self.change() {
            Some(c) => c.text_at_base(root, path),
            None => forge_core::fs::read_lossy(&root.join(path)),
        }
    }

    /// Whether the change created `path`; never in the whole project.
    pub(crate) fn created(&self, path: &str) -> bool {
        self.change().is_some_and(|c| c.created(path))
    }
}

/// Where a run reads and keeps its files: the repository, git, and the run's scratch directory.
pub(crate) struct Ground<'a> {
    pub(crate) root: &'a Path,
    pub(crate) git: &'a GitRepo,
    pub(crate) scratch: &'a Path,
    /// Which files are judged (08.5).
    pub(crate) places: &'a dyn Places,
}

impl Ground<'_> {
    fn judged(&self, paths: impl IntoIterator<Item = String>) -> Vec<String> {
        paths.into_iter().filter(|p| self.places.is_judged(p)).collect()
    }

    /// The coverage of `request` (08.7–08.12).
    pub(crate) fn coverage(&self, request: &Request) -> Result<Coverage, CheckError> {
        match request {
            Request::FullReport => Ok(Coverage::Whole(self.judged(self.git.repository_files()?.files))),
            Request::AfterEdit { area: Area::Repo, files, turn, .. } => {
                let paths = self.judged(files.iter().map(|f| f.path.clone()));
                self.against(turn.as_ref(), &paths).map(Coverage::Change)
            }
            Request::AfterEdit { files, .. } => {
                let previous = |f: &Edited| f.previous.as_ref().and_then(|p| Content::read(p).held());
                let before = files
                    .iter()
                    .map(|f| (f.path.clone(), previous(f).map_or(Before::Absent, Before::Content)))
                    .collect();
                self.change(Base::Previous, self.compared(before)).map(Coverage::Change)
            }
            Request::TurnEnd { turn: Some(turn) } => {
                self.change(Base::Turn, turn.change(self.git, self.places)?).map(Coverage::Change)
            }
            Request::TurnEnd { turn: None } => {
                self.against(None, &self.judged(self.git.status()?.paths.into_keys())).map(Coverage::Change)
            }
            Request::Commit => {
                self.against(None, &self.judged(self.git.diff_names(&Diff::Staged)?)).map(Coverage::Change)
            }
            Request::PullRequest { reference } => {
                let Some(rev) = self.git.merge_base(reference, "HEAD")? else {
                    return Err(CheckError::NoMergeBase { reference: reference.clone() });
                };
                let base = Base::MergeBase { reference: reference.clone(), rev: rev.clone() };
                self.since(base, &rev, std::iter::empty()).map(Coverage::Change)
            }
        }
    }

    /// The change since `rev` (committed, uncommitted, untracked), plus `also` (08.9, 08.15).
    pub(crate) fn since<'s>(
        &self,
        base: Base,
        rev: &str,
        also: impl Iterator<Item = &'s String>,
    ) -> Result<Change, CheckError> {
        let mut paths: BTreeSet<String> =
            self.git.diff_names(&Diff::WorktreeAgainst(rev.to_owned()))?.into_iter().collect();
        paths.extend(self.git.ls_files(Listed::Untracked, &[])?);
        paths.extend(also.cloned());
        let paths = self.judged(paths);
        let before = at_rev(self.git, Some(rev), &paths)?;
        self.change(base, self.compared(before))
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
        self.since(Base::BranchStart { rev: rev.clone() }, &rev, run.changed.iter()).map(Ok)
    }

    /// The change of `paths` against the turn's start, or HEAD without a turn (none before the first commit): 08.6.
    fn against(&self, turn: Option<&TurnStart>, paths: &[String]) -> Result<Change, CheckError> {
        let start = TurnStart::or_head(turn, self.git)?;
        let base = match (turn, start.head()) {
            (Some(_), _) => Base::Turn,
            (None, Some(rev)) => Base::Head { rev: rev.to_owned() },
            (None, None) => Base::None,
        };
        self.change(base, self.compared(start.before(self.git, paths)?))
    }

    /// Each path of `before` with what it is now.
    fn compared(&self, before: BTreeMap<String, Before>) -> BTreeMap<String, Compared> {
        // an absolute path (outside the repository) stays as it is
        let compare = |(path, before)| {
            let now = Content::read(&self.root.join(&path));
            (path, Compared { before, now })
        };
        before.into_iter().map(compare).collect()
    }

    /// The change `files` are: base copies written under the run's scratch directory, added lines computed. What a
    /// path of unknown content had is unknown too (08.11): its base copy is its content now, and no line of it is
    /// added. A file that cannot be read now is no part of it, and is not a deleted one.
    fn change(&self, base: Base, files: BTreeMap<String, Compared>) -> Result<Change, CheckError> {
        let base_copies = self.scratch.join(match base {
            Base::BranchStart { .. } => "branch-base",
            _ => "base",
        });
        std::fs::create_dir_all(&base_copies).map_err(|e| CheckError::io("creating the base copies", e))?;
        let mut change = Change {
            base,
            changed: BTreeSet::new(),
            existing: BTreeSet::new(),
            in_base: BTreeSet::new(),
            unknown: BTreeSet::new(),
            added: BTreeMap::new(),
            base_copies,
        };
        for (path, Compared { before, now }) in files {
            let now = match now {
                Content::Unreadable => {
                    change.unknown.insert(path);
                    continue;
                }
                Content::Absent => None,
                Content::Held(held) => Some(held),
            };
            let added = match &before {
                Before::Absent => now.as_ref().map(|now| added_lines(None, now.bytes())),
                Before::Content(then) => {
                    keep_base(&mut change, &path, then)?;
                    now.as_ref().map(|now| added_lines(Some(then.bytes()), now.bytes()))
                }
                Before::Unknown { .. } => {
                    keep_base(&mut change, &path, now.as_ref().unwrap_or(&Held::File(Vec::new())))?;
                    change.unknown.insert(path.clone());
                    None
                }
            };
            change.added.extend(added.map(|lines| (path.clone(), lines)));
            if now.is_some() {
                change.existing.insert(path.clone());
            }
            change.changed.insert(path);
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
