//! The repository at the turn's start (spec 09 "Turn snapshot"): the one model of it, taken when a turn opens (09.35),
//! stored by the session as it is, and read by every run and hook that asks what a path was then (08.11). The
//! uncommitted state a working tree is in, and its tree hash, are here too: a stop compares it with the turn's.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use forge_core::hash::Sha256Hex;
use forge_core::world::git::{GitRepo, Status, Tracking};
use serde::{Deserialize, Serialize};

use crate::error::CheckError;

/// The hex digits of a tree hash that name the directory of its copies.
const COPIES_NAME_LEN: usize = 16;

/// The directory of other working trees of the repository: never this one's state (09.35).
const OTHER_WORKTREES: &str = ".claude/worktrees";

/// The state of a working tree: HEAD and each uncommitted path as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TreeState {
    /// HEAD; `None` before the first commit.
    pub head: Option<String>,
    /// Each uncommitted path (09.35), git's own files, ignored files, submodules and other working trees left out.
    pub uncommitted: BTreeMap<String, Uncommitted>,
}

/// One uncommitted path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uncommitted {
    /// Whether git tracks it.
    pub tracking: Tracking,
    /// Its content's blob id; `None` when it is not there.
    pub blob: Option<String>,
}

impl TreeState {
    /// The working tree of `git` as it is now (one `git status`, one `git hash-object`).
    pub fn read(git: &GitRepo) -> Result<TreeState, CheckError> {
        let Status { head, mut paths, .. } = git.status()?;
        paths.retain(|p, _| !forge_core::relpath::under(OTHER_WORKTREES, p));
        let names: Vec<String> = paths.keys().cloned().collect();
        let mut blobs: BTreeMap<String, String> = git.hash_objects(&names)?.into_iter().collect();
        let uncommitted = paths
            .into_iter()
            .map(|(path, tracking)| {
                let blob = blobs.remove(&path);
                (path, Uncommitted { tracking, blob })
            })
            .collect();
        Ok(TreeState { head, uncommitted })
    }

    /// The tree hash (09 Definitions): equal when HEAD and the content of every uncommitted path are.
    pub fn hash(&self) -> String {
        let mut text = format!("{}\0", self.head.as_deref().unwrap_or_default());
        for (path, u) in &self.uncommitted {
            text.push_str(&format!("{path}\0{}\0", u.blob.as_deref().unwrap_or_default()));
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
    /// There, past the copy budget (09.35): only what its content's blob was is known.
    NotCopied {
        /// The blob id.
        blob: String,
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
    /// There, with this content.
    Content(Vec<u8>),
    /// There, with a content nothing kept: only its blob id is known (09.35).
    Unknown {
        /// The blob id.
        blob: String,
    },
}

impl TurnStart {
    /// Takes it from the working tree of `git` (09.35): each uncommitted file of at most `copy_bytes` bytes is copied
    /// into a directory of its own under `bases`.
    pub fn take(git: &GitRepo, bases: &Path, copy_bytes: u64) -> Result<TurnStart, CheckError> {
        let state = TreeState::read(git)?;
        let tree = state.hash();
        let copies = bases.join(tree.get(..COPIES_NAME_LEN).unwrap_or(&tree));
        let unwritten = |e: forge_core::fs::WriteError| {
            CheckError::io(
                format!("copying the files uncommitted at the turn's start to {}", e.path.display()),
                e.source,
            )
        };
        forge_core::fs::private_dir(&copies).map_err(unwritten)?;
        let mut uncommitted = BTreeMap::new();
        for (path, Uncommitted { tracking, blob }) in state.uncommitted {
            let file = git.root().join(&path);
            let was = match blob {
                None => AtStart::Deleted,
                Some(_) if std::fs::metadata(&file).is_ok_and(|m| m.len() <= copy_bytes) => {
                    forge_core::fs::copy_private(&file, &copies.join(&path)).map_err(unwritten)?;
                    AtStart::Copied
                }
                Some(blob) => AtStart::NotCopied { blob },
            };
            uncommitted.insert(path, Entry { tracking, was });
        }
        Ok(TurnStart { head: state.head, tree, copies, uncommitted })
    }

    /// The repository as HEAD has it, nothing uncommitted: the start of a turn on a clean tree, and what a session
    /// without a turn compares with.
    pub fn at_head(git: &GitRepo) -> Result<TurnStart, CheckError> {
        let state = TreeState { head: git.head()?, uncommitted: BTreeMap::new() };
        let tree = state.hash();
        Ok(TurnStart { head: state.head, tree, copies: PathBuf::new(), uncommitted: BTreeMap::new() })
    }

    /// HEAD then; `None` before the first commit.
    pub fn head(&self) -> Option<&str> {
        self.head.as_deref()
    }

    /// The tree hash then ([`TreeState::hash`]).
    pub fn tree(&self) -> &str {
        &self.tree
    }

    /// Where its copies are: they are its reader's to drop once nothing reads it.
    pub fn copies(&self) -> &Path {
        &self.copies
    }

    /// Each path uncommitted then, with whether git tracked it.
    pub fn uncommitted(&self) -> impl Iterator<Item = (&str, Tracking)> {
        self.uncommitted.iter().map(|(p, e)| (p.as_str(), e.tracking))
    }

    /// Whether `path` was uncommitted then.
    pub fn was_uncommitted(&self, path: &str) -> bool {
        self.uncommitted.contains_key(path)
    }

    /// What each of `paths` was then (08.11): as it was copied when it was uncommitted, else as HEAD had it.
    pub fn before(&self, git: &GitRepo, paths: &[String]) -> Result<BTreeMap<String, Before>, CheckError> {
        let committed: Vec<String> = paths.iter().filter(|p| !self.was_uncommitted(p)).cloned().collect();
        let mut before = at_rev(git, self.head(), &committed)?;
        for path in paths {
            let Some(entry) = self.uncommitted.get(path) else {
                continue;
            };
            let was = match &entry.was {
                AtStart::Deleted => Before::Absent,
                AtStart::NotCopied { blob } => Before::Unknown { blob: blob.clone() },
                AtStart::Copied => {
                    let copy = self.copies.join(path);
                    let bytes = std::fs::read(&copy);
                    Before::Content(bytes.map_err(|e| CheckError::io(format!("reading {}", copy.display()), e))?)
                }
            };
            before.insert(path.clone(), was);
        }
        Ok(before)
    }
}

/// What each of `paths` is at the commit `rev` (`None`: before the first commit, nothing is there).
pub(crate) fn at_rev(
    git: &GitRepo,
    rev: Option<&str>,
    paths: &[String],
) -> Result<BTreeMap<String, Before>, CheckError> {
    let mut before: BTreeMap<String, Before> = paths.iter().map(|p| (p.clone(), Before::Absent)).collect();
    if let Some(rev) = rev.filter(|_| !paths.is_empty()) {
        before.extend(git.show_many(rev, paths)?.into_iter().map(|(p, bytes)| (p, Before::Content(bytes))));
    }
    Ok(before)
}
