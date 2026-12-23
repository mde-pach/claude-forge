//! Bash snapshots (09.52–09.55): the working tree written as a git tree with a copy of the index and a separate object
//! directory, so the repository's index and object store are never written.

use std::path::{Path, PathBuf};
use std::time::Duration;

use forge_core::world::git::GitRepo;
use forge_core::world::proc::{ExitStatus, Invocation, Proc};

use crate::hook::error::HookError;

/// Bash snapshots of one session (09.52): a private index copy per call and a private object directory, with the
/// repository's objects read as alternates.
#[derive(Debug)]
pub(crate) struct BashTrees<'a> {
    /// The repository.
    pub git: &'a GitRepo,
    /// The process runner.
    pub proc: &'a Proc,
    /// The git executable.
    pub exe: PathBuf,
    /// The session's `bash/` directory.
    pub dir: PathBuf,
}

impl BashTrees<'_> {
    fn git_paths(&self) -> Result<(PathBuf, PathBuf), HookError> {
        let out = self.git.run(&["rev-parse", "--git-path", "objects", "--git-path", "index"])?;
        let text = String::from_utf8_lossy(&out);
        let mut lines = text.lines().map(|l| self.git.root().join(l));
        match (lines.next(), lines.next()) {
            (Some(o), Some(i)) => Ok((o, i)),
            _ => Err(HookError::state(self.git.root(), std::io::Error::other("git rev-parse gave no paths"))),
        }
    }

    fn invocation(&self, args: &[&str], index: Option<&Path>, objects: &Path, limit: Duration) -> Invocation {
        let mut inv = Invocation::new(&self.exe)
            .args(["-c", "core.quotePath=false", "-c", "maintenance.auto=false"])
            .args(args)
            .cwd(self.git.root())
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_OBJECT_DIRECTORY", self.dir.join("objects"))
            .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", objects)
            .timeout(limit);
        if let Some(i) = index {
            inv = inv.env("GIT_INDEX_FILE", i);
        }
        inv
    }

    /// The working tree as a git tree id, within `limit`. `fresh` starts from a copy of the repository's index;
    /// otherwise the call's own index copy is reused (only what changed is hashed again).
    pub(crate) fn tree(&self, key: &str, fresh: bool, limit: Duration) -> Result<String, HookError> {
        forge_core::fs::private_dir(&self.dir.join("objects"))?;
        let (objects, index) = self.git_paths()?;
        let mine = self.dir.join(format!("{key}.index"));
        if fresh || !mine.is_file() {
            if index.is_file() {
                forge_core::fs::copy_private(&index, &mine)?;
            } else {
                let _ = std::fs::remove_file(&mine);
            }
        }
        let started = std::time::Instant::now();
        let add = ["add", "-A", "--ignore-errors", "--", ".", ":(exclude).claude/worktrees"];
        let out = self.proc.run(&self.invocation(&add, Some(&mine), &objects, limit))?;
        if out.status == ExitStatus::TimedOut {
            return Err(HookError::SnapshotBudget(limit));
        }
        let left = limit.saturating_sub(started.elapsed());
        let out = self.proc.run(&self.invocation(&["write-tree"], Some(&mine), &objects, left))?;
        if out.status == ExitStatus::TimedOut {
            return Err(HookError::SnapshotBudget(limit));
        }
        let tree = out.stdout_text().trim().to_owned();
        if tree.is_empty() || !out.status.success() {
            return Err(HookError::state(&mine, std::io::Error::other(out.stderr_text())));
        }
        Ok(tree)
    }

    /// The files added or modified between two trees.
    pub(crate) fn changed(&self, before: &str, after: &str) -> Result<Vec<String>, HookError> {
        let (objects, _) = self.git_paths()?;
        let args = ["diff-tree", "-r", "-z", "--no-renames", "--name-status", before, after];
        let out = self.proc.run(&self.invocation(&args, None, &objects, Duration::from_secs(30)))?;
        let parts: Vec<String> =
            out.stdout.split(|b| *b == 0).map(|s| String::from_utf8_lossy(s).into_owned()).collect();
        Ok(parts
            .chunks(2)
            .filter_map(|pair| match pair {
                [status, path] if !path.is_empty() && (status == "A" || status == "M") => Some(path.clone()),
                _ => None,
            })
            .collect())
    }
}
