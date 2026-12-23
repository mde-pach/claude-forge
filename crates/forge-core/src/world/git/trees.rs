//! The working tree written as a git tree without writing the repository (09.52): a copy of its index and an object
//! directory of Forge's own, the repository's objects read as alternates.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::{GitError, GitRepo, split_nul};
use crate::fs::{copy_private, private_dir};
use crate::world::proc::ExitStatus;

/// How long reading a difference between two trees takes at most.
const DIFF_LIMIT: Duration = Duration::from_secs(30);

/// Trees of one repository's working tree, kept in a directory of their own.
#[derive(Debug)]
pub struct PrivateTrees<'a> {
    repo: &'a GitRepo,
    dir: PathBuf,
}

/// A working tree written as a git tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenTree {
    /// The tree's id.
    pub tree: String,
    /// What git said of the files it could not take, when there are any: the tree has them as the index had them.
    pub left_out: Option<String>,
}

impl<'a> PrivateTrees<'a> {
    /// The trees of `repo` kept in `dir`.
    pub fn new(repo: &'a GitRepo, dir: PathBuf) -> PrivateTrees<'a> {
        PrivateTrees { repo, dir }
    }

    /// The repository's object directory and its index.
    fn places(&self) -> Result<(PathBuf, PathBuf), GitError> {
        let out = self.repo.run(&["rev-parse", "--git-path", "objects", "--git-path", "index"])?;
        let text = String::from_utf8_lossy(&out);
        let mut lines = text.lines().map(|l| self.repo.root().join(l));
        match (lines.next(), lines.next()) {
            (Some(objects), Some(index)) => Ok((objects, index)),
            _ => Err(self.repo.unexpected("rev-parse --git-path", "it gave no paths")),
        }
    }

    fn run(&self, args: &[&str], index: &Path, objects: &Path, limit: Duration) -> Result<Vec<u8>, GitError> {
        let inv = self
            .repo
            .git
            .invocation(self.repo.root(), args)?
            .env("GIT_OBJECT_DIRECTORY", self.dir.join("objects"))
            .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", objects)
            .env("GIT_INDEX_FILE", index)
            .timeout(limit);
        self.repo.git.output(&inv, args)
    }

    /// The working tree as it is, `without` one directory, within `limit`, by the index `key`. `fresh` starts from a
    /// copy of the repository's index; otherwise the one the key has is used (only what changed is hashed again).
    pub fn write(&self, key: &str, fresh: bool, without: &str, limit: Duration) -> Result<WrittenTree, GitError> {
        private_dir(&self.dir.join("objects"))?;
        let (objects, index) = self.places()?;
        let mine = self.dir.join(format!("{key}.index"));
        if fresh || !mine.is_file() {
            if index.is_file() {
                copy_private(&index, &mine)?;
            } else {
                let _ = std::fs::remove_file(&mine);
            }
        }
        let started = Instant::now();
        let without = format!(":(exclude){without}");
        let add = self.run(&["add", "-A", "--ignore-errors", "--", ".", &without], &mine, &objects, limit);
        let left_out = match add {
            Ok(_) => None,
            // the files it could not read are left as the index had them, every other one is taken
            Err(GitError::Failed { status: ExitStatus::Exited(1), stderr, .. }) => {
                let errors: Vec<&str> = stderr.lines().filter_map(|l| l.strip_prefix("error: ")).collect();
                Some(if errors.is_empty() { stderr.trim().to_owned() } else { errors.join("; ") })
            }
            Err(e) => return Err(e),
        };
        let tree = self.run(&["write-tree"], &mine, &objects, limit.saturating_sub(started.elapsed()))?;
        Ok(WrittenTree { tree: String::from_utf8_lossy(&tree).trim().to_owned(), left_out })
    }

    /// The files of the tree `after` that `before` lacks or has otherwise.
    pub fn changed(&self, before: &str, after: &str) -> Result<Vec<String>, GitError> {
        let (objects, index) = self.places()?;
        let args = ["diff-tree", "-r", "-z", "--no-renames", "--name-only", "--diff-filter=d", before, after];
        Ok(split_nul(&self.run(&args, &index, &objects, DIFF_LIMIT)?).collect())
    }
}
