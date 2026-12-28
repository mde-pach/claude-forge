//! What the running servers know of the repository's files (06.128): each look says what changed on disk since the last.
//! One `git status` says which files are not as HEAD has them; only those, and those that differ between two HEADs, are
//! looked at, so no look reads the repository; and the folders packages are installed in, which git ignores.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use forge_core::fs::Identity;
use forge_core::world::git::{Diff, GitError, GitRepo};
use forge_sdk::types::{Change, FileChange};

/// The repository as the last look found it.
pub(super) struct Disk {
    repo: GitRepo,
    head: Option<String>,
    /// Each file that was not as `head` has it; `None`: it was gone.
    uncommitted: Uncommitted,
    /// The folders packages are installed in; `None`: it was not there.
    packages: BTreeMap<PathBuf, Option<Identity>>,
}

type Uncommitted = BTreeMap<String, Option<Identity>>;

impl Disk {
    /// The files of `repo`, not looked at yet.
    pub(super) fn new(repo: GitRepo) -> Disk {
        Disk { repo, head: None, uncommitted: BTreeMap::new(), packages: BTreeMap::new() }
    }

    /// What was created, edited or deleted since the last look, whoever did it (an edit, a command, a checkout);
    /// `None` when it cannot be known: there was no commit to compare with, or it is gone with its history. After a
    /// failure, the next look says it.
    pub(super) fn look(&mut self) -> Result<Option<Vec<FileChange>>, GitError> {
        let status = self.repo.status()?;
        // an inner repository, `<dir>/`, is no file
        let paths = status.paths.into_keys().filter(|p| !p.ends_with('/'));
        let uncommitted: Uncommitted = paths.map(|p| (p.clone(), self.identity(&p))).collect();
        let changes = self.changes(status.head.as_deref(), &uncommitted);
        (self.head, self.uncommitted) = (status.head, uncommitted);
        Ok(changes)
    }

    /// Those of `folders` that a package came to, or went from, since the last look.
    pub(super) fn installed<'f>(&mut self, folders: impl Iterator<Item = &'f PathBuf>) -> BTreeSet<&'f PathBuf> {
        let changed = |folder: &&PathBuf| {
            let now = Identity::of(folder);
            self.packages.insert(folder.to_path_buf(), now).is_some_and(|last| last != now)
        };
        folders.filter(changed).collect()
    }

    fn changes(&self, head: Option<&str>, uncommitted: &Uncommitted) -> Option<Vec<FileChange>> {
        let mut paths: BTreeSet<String> = uncommitted.keys().chain(self.uncommitted.keys()).cloned().collect();
        if self.head.as_deref() != head {
            paths.extend(self.repo.diff_names(&Diff::WorktreeAgainst(self.head.clone()?)).ok()?);
        }
        // one that was as HEAD had it was there when HEAD has it
        let committed: Vec<String> = paths.iter().filter(|p| !self.uncommitted.contains_key(*p)).cloned().collect();
        let committed = match &self.head {
            Some(last) if !committed.is_empty() => self.repo.held_at(last, &committed).ok()?,
            _ => BTreeSet::new(),
        };
        let change = |path: String| {
            let now = uncommitted.get(&path).copied().unwrap_or_else(|| self.identity(&path));
            let last = self.uncommitted.get(&path);
            let change = match (last.map_or(committed.contains(&path), Option::is_some), now.is_some()) {
                (true, true) if last == Some(&now) => return None,
                (true, true) => Change::Edited,
                (false, true) => Change::Created,
                (true, false) => Change::Deleted,
                (false, false) => return None,
            };
            Some(FileChange { path: self.repo.root().join(path), change })
        };
        Some(paths.into_iter().filter_map(change).collect())
    }

    /// The identity of the file at `path`; `None` when there is none of that very name: a disk that ignores case finds
    /// a renamed one under its old name too.
    fn identity(&self, path: &str) -> Option<Identity> {
        let file = self.repo.root().join(path);
        let other_case = |real: PathBuf| {
            let lower = PathBuf::from(real.to_string_lossy().to_lowercase());
            !real.ends_with(path) && lower.ends_with(path.to_lowercase())
        };
        let renamed = !file.is_symlink() && file.canonicalize().is_ok_and(other_case);
        Identity::of_entry(&file).filter(|_| !renamed)
    }
}
