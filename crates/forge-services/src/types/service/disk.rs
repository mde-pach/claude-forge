//! What the running servers know of the repository's files (06.128): each look says what changed on disk since the last.
//! One `git status` says which files are not as HEAD has them; only those, and those that differ between two HEADs, are
//! looked at, so no look reads the repository.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::fs::Identity;
use forge_core::world::git::{Diff, GitError, GitRepo};
use forge_sdk::types::{Change, FileChange};

/// The repository as the last look found it.
pub(super) struct Disk {
    repo: GitRepo,
    head: Option<String>,
    /// Each file that was not as `head` has it; `None`: it was gone.
    uncommitted: BTreeMap<String, Option<Identity>>,
}

impl Disk {
    /// The files of `repo`, not looked at yet: the first look says those not committed.
    pub(super) fn new(repo: GitRepo) -> Disk {
        Disk { repo, head: None, uncommitted: BTreeMap::new() }
    }

    /// What was created, edited or deleted since the last look, whoever did it (an edit, a command, a checkout). After
    /// a failure, the next look says it.
    pub(super) fn look(&mut self) -> Result<Vec<FileChange>, GitError> {
        let status = self.repo.status()?;
        // an inner repository, `<dir>/`, is no file
        let mut paths: BTreeSet<String> = status.paths.into_keys().filter(|p| !p.ends_with('/')).collect();
        let identity = |p: &String| Identity::of_entry(&self.repo.root().join(p));
        let uncommitted: BTreeMap<_, _> = paths.iter().map(|p| (p.clone(), identity(p))).collect();
        paths.extend(self.uncommitted.keys().cloned());
        if let Some(last) = self.head.as_ref().filter(|_| self.head != status.head) {
            paths.extend(self.repo.diff_names(&Diff::WorktreeAgainst(last.clone()))?);
        }
        // one that was as HEAD had it was there when HEAD has it
        let committed: Vec<String> = paths.iter().filter(|p| !self.uncommitted.contains_key(*p)).cloned().collect();
        let committed = match &self.head {
            Some(last) if !committed.is_empty() => self.repo.held_at(last, &committed)?,
            _ => BTreeSet::new(),
        };
        let mut changes = Vec::new();
        for path in paths {
            let now = uncommitted.get(&path).copied().unwrap_or_else(|| identity(&path));
            let last = self.uncommitted.get(&path);
            let change = match (last.map_or(committed.contains(&path), Option::is_some), now.is_some()) {
                (true, true) if last == Some(&now) => continue,
                (true, true) => Change::Edited,
                (false, true) => Change::Created,
                (true, false) => Change::Deleted,
                (false, false) => continue,
            };
            changes.push(FileChange { path: self.repo.root().join(path), change });
        }
        (self.head, self.uncommitted) = (status.head, uncommitted);
        Ok(changes)
    }
}
