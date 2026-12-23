//! The repository at the turn's start (spec 09 "Turn snapshot"): the one model of it, taken when a turn opens (09.35),
//! stored by the session as it is, and read by every run and hook that asks what a path was then (08.11). What differs
//! from it is the turn's change (08.7), computed here for the runs and for the reviewer's prompt (09.88). The
//! uncommitted state a working tree is in, and its tree hash, are here too: a stop compares it with the turn's.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_core::fs::{Content, Held, HeldDir};
use forge_core::hash::Sha256Hex;
use forge_core::world::git::{ContentId, Diff, GitRepo, Listed, Status, Tracking};
use forge_model::Places;
use serde::{Deserialize, Serialize};

use crate::error::CheckError;

/// The hex digits of a tree hash that name the directory of its copies.
const COPIES_NAME_LEN: usize = 16;

/// The directory of other working trees of the repository: never this one's state (09.35, 09.52).
pub const OTHER_WORKTREES: &str = ".claude/worktrees";

/// The state of a working tree: HEAD and each uncommitted path as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TreeState {
    /// HEAD; `None` before the first commit.
    pub head: Option<String>,
    /// Each uncommitted path (09.35), git's own files, ignored files, submodules and other working trees left out; an
    /// untracked repository is one path, `<dir>/`, that holds no content.
    pub uncommitted: BTreeMap<String, Uncommitted>,
}

/// One uncommitted path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uncommitted {
    /// Whether git tracks it.
    pub tracking: Tracking,
    /// What it holds.
    pub content: ContentId,
}

impl TreeState {
    /// The working tree of `git` as it is now (one `git status`, one `git hash-object`).
    pub fn read(git: &GitRepo) -> Result<TreeState, CheckError> {
        let Status { head, mut paths, .. } = git.status()?;
        paths.retain(|p, _| !forge_core::relpath::under(OTHER_WORKTREES, p));
        let names: Vec<String> = paths.keys().cloned().collect();
        let ids = git.content_ids(&names)?.into_values();
        // both are sorted by path
        let uncommitted = paths
            .into_iter()
            .zip(ids)
            .map(|((path, tracking), content)| (path, Uncommitted { tracking, content }))
            .collect();
        Ok(TreeState { head, uncommitted })
    }

    /// The tree hash (09 Definitions): equal when HEAD and the content of every uncommitted path are.
    pub fn hash(&self) -> String {
        let mut text = format!("{}\0", self.head.as_deref().unwrap_or_default());
        for (path, u) in &self.uncommitted {
            text.push_str(&format!("{path}\0{}\0", u.content));
        }
        Sha256Hex::of_bytes(text.as_bytes()).as_str().to_owned()
    }
}

/// What an uncommitted path was when the turn opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "was", rename_all = "kebab-case")]
enum AtStart {
    /// Not there.
    Deleted,
    /// There, its content copied.
    Copied,
    /// There, past the copy budget (09.35) or unreadable: what it held is not known.
    NotCopied {
        /// What identifies it.
        content: ContentId,
    },
}

/// One path uncommitted at the turn's start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    tracking: Tracking,
    #[serde(flatten)]
    was: AtStart,
}

/// The repository when the turn opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnStart {
    head: Option<String>,
    tree: String,
    /// The directory of the copies, each at its path.
    copies: PathBuf,
    uncommitted: BTreeMap<String, Entry>,
}

/// What a path was at a base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Before {
    /// Not there.
    Absent,
    /// There, holding this.
    Content(Held),
    /// There, with a content nothing kept (09.35).
    Unknown {
        /// What identifies it.
        content: ContentId,
    },
}

/// A path at a base and now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Compared {
    /// What it was.
    pub(crate) before: Before,
    /// What it is.
    pub(crate) now: Content,
}

/// The files a turn changed (08.7), by what it did to them; a file that cannot be read now nor could then is in none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnFiles {
    /// Not there at its start.
    pub created: Vec<String>,
    /// There at its start, otherwise.
    pub changed: Vec<String>,
    /// No longer there.
    pub deleted: Vec<String>,
}

impl TurnStart {
    /// Takes it from the working tree of `git` (09.35): each uncommitted file of at most `copy_bytes` bytes is copied
    /// into a directory of its own under `bases`, held until the turn that has it is recorded (09.36).
    pub fn take(git: &GitRepo, bases: &Path, copy_bytes: u64) -> Result<(TurnStart, HeldDir), CheckError> {
        let state = TreeState::read(git)?;
        let tree = state.hash();
        let copies = bases.join(tree.get(..COPIES_NAME_LEN).unwrap_or(&tree));
        let failed = |place: &Path, e| {
            CheckError::io(format!("copying the files uncommitted at the turn's start to {}", place.display()), e)
        };
        let unwritten = |e: forge_core::fs::WriteError| failed(&e.path, e.source);
        let held = loop {
            forge_core::fs::private_dir(&copies).map_err(unwritten)?;
            // another opening may drop it before it is held
            if let Some(held) = HeldDir::of(&copies).map_err(|e| failed(&copies, e))? {
                break held;
            }
        };
        let mut uncommitted = BTreeMap::new();
        for (path, Uncommitted { tracking, content }) in state.uncommitted {
            let file = git.root().join(&path);
            let was = if content == ContentId::Absent {
                AtStart::Deleted
            } else if std::fs::symlink_metadata(&file).is_ok_and(|m| m.len() > copy_bytes) {
                AtStart::NotCopied { content }
            } else {
                match Content::read(&file) {
                    Content::Absent => AtStart::Deleted,
                    Content::Unreadable => AtStart::NotCopied { content: ContentId::Unreadable },
                    Content::Held(held) => {
                        held.write(&copies.join(&path)).map_err(unwritten)?;
                        AtStart::Copied
                    }
                }
            };
            uncommitted.insert(path, Entry { tracking, was });
        }
        Ok((TurnStart { head: state.head, tree, copies, uncommitted }, held))
    }

    /// Holds its copies for a run to read them (09.36); `None` when they are not there any more.
    pub fn hold(&self) -> Result<Option<HeldDir>, CheckError> {
        HeldDir::of(&self.copies)
            .map_err(|e| CheckError::io(format!("holding the copies in {}", self.copies.display()), e))
    }

    /// The repository as HEAD has it, nothing uncommitted: the start of a turn on a clean tree.
    pub fn at_head(git: &GitRepo) -> Result<TurnStart, CheckError> {
        let state = TreeState { head: git.head()?, uncommitted: BTreeMap::new() };
        let tree = state.hash();
        Ok(TurnStart { head: state.head, tree, copies: PathBuf::new(), uncommitted: BTreeMap::new() })
    }

    /// The start of `turn`, or HEAD without a turn: what a change is compared with (08.6).
    pub fn or_head<'t>(turn: Option<&'t TurnStart>, git: &GitRepo) -> Result<Cow<'t, TurnStart>, CheckError> {
        Ok(match turn {
            Some(turn) => Cow::Borrowed(turn),
            None => Cow::Owned(TurnStart::at_head(git)?),
        })
    }

    /// HEAD then; `None` before the first commit.
    pub fn head(&self) -> Option<&str> {
        self.head.as_deref()
    }

    /// The tree hash then ([`TreeState::hash`]).
    pub fn tree(&self) -> &str {
        &self.tree
    }

    /// The directory of its copies.
    pub fn copies(&self) -> &Path {
        &self.copies
    }

    /// Each path uncommitted then, with whether git tracked it.
    pub fn uncommitted(&self) -> impl Iterator<Item = (&str, Tracking)> {
        self.uncommitted.iter().map(|(p, e)| (p.as_str(), e.tracking))
    }

    /// What each of `paths` was then (08.11): as it was copied when it was uncommitted, else as HEAD had it.
    pub fn before(&self, git: &GitRepo, paths: &[String]) -> Result<BTreeMap<String, Before>, CheckError> {
        let committed: Vec<String> = paths.iter().filter(|p| !self.uncommitted.contains_key(*p)).cloned().collect();
        let mut before = at_rev(git, self.head(), &committed)?;
        for path in paths {
            let Some(entry) = self.uncommitted.get(path) else {
                continue;
            };
            let was = match &entry.was {
                AtStart::Deleted => Before::Absent,
                AtStart::NotCopied { content } => Before::Unknown { content: content.clone() },
                AtStart::Copied => {
                    let copy = self.copies.join(path);
                    let Some(held) = Content::read(&copy).held() else {
                        let gone = std::io::Error::other("the copy is not there, or cannot be read");
                        return Err(CheckError::io(format!("reading {}", copy.display()), gone));
                    };
                    Before::Content(held)
                }
            };
            before.insert(path.clone(), was);
        }
        Ok(before)
    }

    /// Every path judged by `places` that is not now what it was then (08.7).
    pub(crate) fn change(&self, git: &GitRepo, places: &dyn Places) -> Result<BTreeMap<String, Compared>, CheckError> {
        let mut paths: BTreeSet<String> = match self.head() {
            Some(h) => git.diff_names(&Diff::WorktreeAgainst(h.to_owned()))?.into_iter().collect(),
            None => git.ls_files(Listed::Tracked, &[])?.into_iter().collect(),
        };
        paths.extend(git.ls_files(Listed::Untracked, &[])?);
        paths.extend(self.uncommitted.keys().cloned());
        let paths: Vec<String> = paths.into_iter().filter(|p| places.is_judged(p)).collect();
        let before = self.before(git, &paths)?;
        let unknown: Vec<String> =
            before.iter().filter(|(_, b)| matches!(b, Before::Unknown { .. })).map(|(p, _)| p.clone()).collect();
        let ids = git.content_ids(&unknown)?;
        let mut change = BTreeMap::new();
        for (path, before) in before {
            let same_id = matches!(&before, Before::Unknown { content } if ids.get(&path) == Some(content));
            let now = Content::read(&git.root().join(&path));
            let same = match (&before, &now) {
                // whether it changed cannot be told
                (_, Content::Unreadable) => false,
                (Before::Absent, now) => *now == Content::Absent,
                (Before::Content(then), Content::Held(now)) => then == now,
                (Before::Content(_), Content::Absent) => false,
                (Before::Unknown { .. }, _) => same_id,
            };
            if !same {
                change.insert(path, Compared { before, now });
            }
        }
        Ok(change)
    }

    /// The files changed since (08.7), of those `places` judges.
    pub fn files(&self, git: &GitRepo, places: &dyn Places) -> Result<TurnFiles, CheckError> {
        let mut files = TurnFiles::default();
        for (path, Compared { before, now }) in self.change(git, places)? {
            match (before, now) {
                (Before::Unknown { content: ContentId::Unreadable }, Content::Unreadable) => {}
                (Before::Absent, _) => files.created.push(path),
                (_, Content::Absent) => files.deleted.push(path),
                _ => files.changed.push(path),
            }
        }
        Ok(files)
    }
}

/// What each of `paths` is at the commit `rev`, as git checks it out (`None`: before the first commit, nothing is there).
pub(crate) fn at_rev(
    git: &GitRepo,
    rev: Option<&str>,
    paths: &[String],
) -> Result<BTreeMap<String, Before>, CheckError> {
    let mut before: BTreeMap<String, Before> = paths.iter().map(|p| (p.clone(), Before::Absent)).collect();
    if let Some(rev) = rev.filter(|_| !paths.is_empty()) {
        before.extend(git.checked_out(rev, paths)?.into_iter().map(|(p, held)| (p, Before::Content(held))));
    }
    Ok(before)
}
