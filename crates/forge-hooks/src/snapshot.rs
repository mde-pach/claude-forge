//! The working tree, read through git (spec 09 "Turn snapshot", "Tree hash", 09.35, 09.52–09.55): the uncommitted
//! state and its tree hash, the turn base with its copies, and Bash snapshots written with a copy of the index and
//! a separate object directory, so the repository's index and object store are never written.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use forge_core::hash::Sha256Hex;
use forge_core::world::git::GitRepo;
use forge_core::world::proc::{ExitStatus, Invocation, Proc};

use crate::budgets::Budgets;
use crate::error::HookError;
use crate::store::private_dir;
use crate::turn::{BaseEntry, BaseState, Tracking, TurnBase};

/// Paths a snapshot leaves out besides ignored files (09.35).
fn left_out(path: &str) -> bool {
    path.is_empty()
        || path.ends_with('/')
        || path.starts_with(".git/")
        || path.starts_with(".claude/worktrees/")
}

/// The uncommitted state: HEAD, the branch, and each uncommitted path's blob (`None`: deleted).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Status {
    /// HEAD; `None` before the first commit.
    pub head: Option<String>,
    /// The branch; `None` on a detached HEAD.
    pub branch: Option<String>,
    /// Each uncommitted path and its blob.
    pub dirty: BTreeMap<String, Option<String>>,
    /// The untracked ones among them.
    pub untracked: BTreeSet<String>,
}

impl Status {
    /// The tree hash (spec 09): equal when HEAD and every uncommitted file are the same.
    pub(crate) fn tree_hash(&self) -> String {
        let mut text = format!("{}\n", self.head.as_deref().unwrap_or(""));
        for (p, b) in &self.dirty {
            text.push_str(&format!("{p}\t{}\n", b.as_deref().unwrap_or("-")));
        }
        Sha256Hex::of_bytes(text.as_bytes()).as_str().to_owned()
    }
}

/// The paths, branch and HEAD of one `git status`.
fn scan(git: &GitRepo) -> Result<Status, HookError> {
    let out = git.run(&[
        "status",
        "--porcelain=v2",
        "-z",
        "--branch",
        "--no-renames",
        "--untracked-files=all",
        "--ignore-submodules=all",
    ])?;
    let mut st = Status::default();
    let mut paths = BTreeSet::new();
    for rec in out.split(|b| *b == 0) {
        let rec = String::from_utf8_lossy(rec);
        if let Some(rest) = rec.strip_prefix("# branch.oid ") {
            st.head = (rest != "(initial)").then(|| rest.to_owned());
        } else if let Some(rest) = rec.strip_prefix("# branch.head ") {
            st.branch = (rest != "(detached)").then(|| rest.to_owned());
        } else if let Some(p) = rec.strip_prefix("? ") {
            st.untracked.insert(p.to_owned());
            paths.insert(p.to_owned());
        } else if rec.starts_with("1 ") {
            paths.extend(rec.splitn(9, ' ').nth(8).map(str::to_owned));
        } else if rec.starts_with("u ") {
            paths.extend(rec.splitn(11, ' ').nth(10).map(str::to_owned));
        }
    }
    paths.retain(|p| !left_out(p) && !p.contains('\n'));
    st.untracked.retain(|p| paths.contains(p));
    st.dirty = paths.into_iter().map(|p| (p, None)).collect();
    Ok(st)
}

/// The uncommitted state with each present file's blob (one `git status`, one `git hash-object`).
pub(crate) fn status(git: &GitRepo) -> Result<Status, HookError> {
    let mut st = scan(git)?;
    let present: Vec<String> = st
        .dirty
        .keys()
        .filter(|p| git.root().join(p).is_file())
        .cloned()
        .collect();
    for (path, blob) in git.hash_objects(&present)? {
        st.dirty.insert(path, Some(blob));
    }
    Ok(st)
}

/// The paths of `git status` only (SessionStart).
pub(crate) fn paths_only(git: &GitRepo) -> Result<Status, HookError> {
    scan(git)
}

/// Writes the turn base for `st` under `bases/<id>/` (09.35): a copy of each uncommitted file up to the copy budget.
pub(crate) fn write_base(
    git: &GitRepo,
    st: &Status,
    bases: &Path,
    budgets: &Budgets,
) -> Result<TurnBase, HookError> {
    let id = st.tree_hash().chars().take(16).collect::<String>();
    let dir = bases.join(&id);
    let files = dir.join("files");
    private_dir(&files)?;
    let mut uncommitted = BTreeMap::new();
    for (path, blob) in &st.dirty {
        let tracking = if st.untracked.contains(path) {
            Tracking::Untracked
        } else {
            Tracking::Tracked
        };
        let state = match blob {
            None => BaseState::Deleted,
            Some(_) => {
                let src = git.root().join(path);
                if std::fs::metadata(&src).is_ok_and(|m| m.len() <= budgets.copy_bytes) {
                    let dst = files.join(path);
                    if let Some(parent) = dst.parent() {
                        private_dir(parent)?;
                    }
                    std::fs::copy(&src, &dst).map_err(|e| HookError::state(&dst, e))?;
                    BaseState::Copied
                } else {
                    BaseState::TooLarge
                }
            }
        };
        uncommitted.insert(path.clone(), BaseEntry { state, tracking });
    }
    Ok(TurnBase {
        id,
        head: st.head.clone(),
        tree: st.tree_hash(),
        uncommitted,
    })
}

/// The repository facts SessionStart gives (09.23–09.24).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RepoSummary {
    /// The branch line's name: the branch, `(detached at <7 hex>)` or `(no commits yet)`.
    pub branch: String,
    /// The changed paths.
    pub changed: Vec<String>,
    /// The last commits: short hash and subject.
    pub commits: Vec<String>,
}

/// What SessionStart says about the repository.
pub(crate) fn summary(git: &GitRepo, budgets: &Budgets) -> Result<RepoSummary, HookError> {
    let st = paths_only(git)?;
    // An unborn branch has a name but no commit: it is `(no commits yet)` whatever the branch (09.24).
    let branch = match (&st.head, &st.branch) {
        (None, _) => "(no commits yet)".to_owned(),
        (Some(_), Some(b)) => b.clone(),
        (Some(h), None) => format!("(detached at {})", h.chars().take(7).collect::<String>()),
    };
    let commits = match &st.head {
        None => Vec::new(),
        Some(_) => {
            let n = format!("-{}", budgets.start_commits);
            let log = git.run(&["log", &n, "--format=%h %s"])?;
            String::from_utf8_lossy(&log)
                .lines()
                .filter(|l| !l.is_empty())
                .map(|l| l.chars().take(budgets.commit_chars).collect())
                .collect()
        }
    };
    Ok(RepoSummary {
        branch,
        changed: st.dirty.into_keys().collect(),
        commits,
    })
}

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
        let out = self
            .git
            .run(&["rev-parse", "--git-path", "objects", "--git-path", "index"])?;
        let text = String::from_utf8_lossy(&out);
        let mut lines = text.lines().map(|l| self.git.root().join(l));
        match (lines.next(), lines.next()) {
            (Some(o), Some(i)) => Ok((o, i)),
            _ => Err(HookError::state(
                self.git.root(),
                std::io::Error::other("git rev-parse gave no paths"),
            )),
        }
    }

    fn invocation(
        &self,
        args: &[&str],
        index: Option<&Path>,
        objects: &Path,
        limit: Duration,
    ) -> Invocation {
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
    pub(crate) fn tree(
        &self,
        key: &str,
        fresh: bool,
        limit: Duration,
    ) -> Result<String, HookError> {
        private_dir(&self.dir.join("objects"))?;
        let (objects, index) = self.git_paths()?;
        let mine = self.dir.join(format!("{key}.index"));
        if fresh || !mine.is_file() {
            if index.is_file() {
                std::fs::copy(&index, &mine).map_err(|e| HookError::state(&mine, e))?;
            } else {
                let _ = std::fs::remove_file(&mine);
            }
        }
        let started = std::time::Instant::now();
        let add = [
            "add",
            "-A",
            "--ignore-errors",
            "--",
            ".",
            ":(exclude).claude/worktrees",
        ];
        let out = self
            .proc
            .run(&self.invocation(&add, Some(&mine), &objects, limit))?;
        if out.status == ExitStatus::TimedOut {
            return Err(HookError::SnapshotBudget(limit));
        }
        let left = limit.saturating_sub(started.elapsed());
        let out = self
            .proc
            .run(&self.invocation(&["write-tree"], Some(&mine), &objects, left))?;
        if out.status == ExitStatus::TimedOut {
            return Err(HookError::SnapshotBudget(limit));
        }
        let tree = out.stdout_text().trim().to_owned();
        if tree.is_empty() || !out.status.success() {
            return Err(HookError::state(
                &mine,
                std::io::Error::other(out.stderr_text()),
            ));
        }
        Ok(tree)
    }

    /// The files added or modified between two trees.
    pub(crate) fn changed(&self, before: &str, after: &str) -> Result<Vec<String>, HookError> {
        let (objects, _) = self.git_paths()?;
        let args = [
            "diff-tree",
            "-r",
            "-z",
            "--no-renames",
            "--name-status",
            before,
            after,
        ];
        let out =
            self.proc
                .run(&self.invocation(&args, None, &objects, Duration::from_secs(30)))?;
        let parts: Vec<String> = out
            .stdout
            .split(|b| *b == 0)
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect();
        Ok(parts
            .chunks(2)
            .filter_map(|pair| match pair {
                [status, path] if !path.is_empty() && (status == "A" || status == "M") => {
                    Some(path.clone())
                }
                _ => None,
            })
            .collect())
    }
}
