//! Git, through [`Proc`]: the real git binary resolved once, and the repository operations the spec needs.
//!
//! Every call runs `git -c core.quotePath=false -c maintenance.auto=false` with `GIT_OPTIONAL_LOCKS=0` (Forge never
//! takes the index lock for a read) and stdin null; NUL-separated output is parsed here, nowhere else.

mod contents;
mod trees;

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use serde::{Deserialize, Serialize};

use crate::fs::is_executable;
use crate::platform::Os;
use crate::state::StateFile;
use crate::world::env::Env;
use crate::world::home::Home;
use crate::world::proc::{ExitStatus, Invocation, Proc, ProcError};

pub use contents::ContentId;
pub use trees::{PrivateTrees, WrittenTree};

/// A git operation failed.
#[derive(Debug, thiserror::Error)]
pub enum GitError {
    /// No `git` on the PATH (spec 12).
    #[error("git is not installed")]
    NotInstalled,
    /// The directory is not inside a git repository.
    #[error("not inside a git repository: {}", .0.display())]
    NotARepository(PathBuf),
    /// git ran and failed.
    #[error("git {args} failed ({status:?}): {stderr}")]
    Failed {
        /// The arguments, joined for reading.
        args: String,
        /// How it ended.
        status: ExitStatus,
        /// What it said.
        stderr: String,
    },
    /// git could not be run.
    #[error(transparent)]
    Proc(#[from] ProcError),
    /// A file Forge gives git to work on could not be written.
    #[error(transparent)]
    Write(#[from] crate::fs::WriteError),
}

#[derive(Debug)]
struct Inner {
    proc: Proc,
    path_git: Option<PathBuf>,
    fact: StateFile<Option<PathBuf>>,
    exe: OnceLock<Option<PathBuf>>,
}

/// The git CLI. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Git(Arc<Inner>);

impl Git {
    /// Git as found on `env`'s PATH; the real binary behind macOS's `/usr/bin/git` shim is remembered in the state
    /// root's `facts/git-exe`.
    pub fn new(proc: &Proc, env: &Env, home: &Home) -> Git {
        Git(Arc::new(Inner {
            proc: proc.clone(),
            path_git: env.find_executable("git"),
            fact: StateFile::new(home, home.git_exe()),
            exe: OnceLock::new(),
        }))
    }

    /// The git executable. On macOS `/usr/bin/git` is a shim that looks up the developer tools at every call
    /// (about 20 ms); the binary it runs is found once (`git --exec-path`) and used instead.
    pub fn executable(&self) -> Result<&Path, GitError> {
        self.0.exe.get_or_init(|| self.resolve()).as_deref().ok_or(GitError::NotInstalled)
    }

    fn resolve(&self) -> Option<PathBuf> {
        let git = self.0.path_git.clone()?;
        if !(Os::current() == Some(Os::Darwin) && git == Path::new("/usr/bin/git")) {
            return Some(git);
        }
        if let Some(p) = self.0.fact.read().filter(|p| is_executable(p)) {
            return Some(p);
        }
        let real =
            self.0.proc.run(&Invocation::new(&git).arg("--exec-path")).ok().filter(|o| o.status.success()).and_then(
                |o| {
                    // <prefix>/libexec/git-core → <prefix>/bin/git
                    let dir = PathBuf::from(o.stdout_text().trim());
                    let bin = dir.parent()?.parent()?.join("bin/git");
                    is_executable(&bin).then_some(bin)
                },
            );
        match real {
            Some(r) => {
                // A cache: failing to write it only costs the lookup next time.
                let _ = self.0.fact.write(&Some(r.clone()));
                Some(r)
            }
            None => Some(git),
        }
    }

    fn invocation(&self, dir: &Path, args: &[&str]) -> Result<Invocation, GitError> {
        Ok(Invocation::new(self.executable()?)
            .args(["-c", "core.quotePath=false", "-c", "maintenance.auto=false"])
            .args(args)
            .cwd(dir)
            .env("GIT_OPTIONAL_LOCKS", "0"))
    }

    fn output(&self, inv: &Invocation, args: &[&str]) -> Result<Vec<u8>, GitError> {
        let out = self.0.proc.run(inv)?;
        if out.status.success() {
            Ok(out.stdout)
        } else {
            Err(GitError::Failed { args: args.join(" "), status: out.status, stderr: out.stderr_text() })
        }
    }

    /// The root of the repository holding `dir` (`git rev-parse --show-toplevel`).
    pub fn toplevel(&self, dir: &Path) -> Result<PathBuf, GitError> {
        let args = ["rev-parse", "--show-toplevel"];
        match self.output(&self.invocation(dir, &args)?, &args) {
            Ok(out) => Ok(PathBuf::from(String::from_utf8_lossy(&out).trim_end_matches('\n'))),
            Err(GitError::Failed { .. }) => Err(GitError::NotARepository(dir.to_path_buf())),
            Err(e) => Err(e),
        }
    }

    /// The repository rooted at `root` (not checked: use [`Git::toplevel`] to find one).
    pub fn repo(&self, root: impl Into<PathBuf>) -> GitRepo {
        GitRepo { git: self.clone(), root: root.into() }
    }
}

/// Which files `ls-files` lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listed {
    /// Tracked files.
    Tracked,
    /// Untracked files that are not ignored; an inner repository git does not track is listed as `<dir>/`.
    Untracked,
}

/// What a working tree holds that git does not ignore.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RepositoryFiles {
    /// The repository files (03.14): the files there, tracked or untracked. A tracked file deleted from the working
    /// tree is not one.
    pub files: Vec<String>,
    /// The directories of the inner repositories (08.5): the submodules, and the untracked repositories.
    pub inner: Vec<String>,
    /// The `files` the index holds as symbolic links.
    pub links: Vec<String>,
    /// The `files` the index does not hold as the working tree does: the untracked and the changed ones. What each is,
    /// the disk says when asked: a commit's check sets what is not staged aside.
    pub unstaged: Vec<String>,
}

/// What a name-only diff compares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Diff {
    /// The staged change against `HEAD` (`diff --cached`).
    Staged,
    /// The working tree against a revision.
    WorktreeAgainst(String),
}

/// Whether git tracks a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tracking {
    /// Tracked.
    Tracked,
    /// Untracked (not ignored).
    Untracked,
}

/// What `git status` says: HEAD, the branch and the uncommitted paths. A submodule is a repository of its own, never
/// an uncommitted path (08.5); an untracked repository is one, `<dir>/`, whatever happens inside it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    /// HEAD's commit; `None` before the first commit.
    pub head: Option<String>,
    /// The branch; `None` on a detached HEAD.
    pub branch: Option<String>,
    /// Each path changed against HEAD or untracked (files, one by one).
    pub paths: BTreeMap<String, Tracking>,
}

/// One repository, by its root.
#[derive(Debug, Clone)]
pub struct GitRepo {
    git: Git,
    root: PathBuf,
}

/// The mode git gives a submodule's commit.
const GITLINK: &str = "160000";

/// The mode git gives a symbolic link.
const SYMLINK: &str = "120000";

/// How many paths one git process is given as arguments.
const PATHS_A_CALL: usize = 200;

fn split_nul(bytes: &[u8]) -> impl Iterator<Item = String> + '_ {
    bytes.split(|b| *b == 0).filter(|s| !s.is_empty()).map(|s| String::from_utf8_lossy(s).into_owned())
}

impl GitRepo {
    /// The repository's root.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Runs `git <args>` in the root; its stdout on success.
    pub fn run(&self, args: &[&str]) -> Result<Vec<u8>, GitError> {
        self.git.output(&self.git.invocation(&self.root, args)?, args)
    }

    /// Runs `git <args>` in the root with `input` on stdin; its stdout on success.
    pub fn run_with_input(&self, args: &[&str], input: Vec<u8>) -> Result<Vec<u8>, GitError> {
        self.git.output(&self.git.invocation(&self.root, args)?.stdin(input), args)
    }

    /// git answered `what` with something it never says.
    fn unexpected(&self, what: &str, why: &str) -> GitError {
        GitError::Failed { args: what.to_owned(), status: ExitStatus::Exited(0), stderr: why.to_owned() }
    }

    /// Repository-relative paths `ls-files` lists, limited to `pathspecs` when any; each path once, in git's order, by
    /// one git process.
    pub fn ls_files(&self, listed: Listed, pathspecs: &[&str]) -> Result<Vec<String>, GitError> {
        let mut args = vec!["ls-files", "-z"];
        args.extend_from_slice(match listed {
            Listed::Tracked => &["--cached"][..],
            Listed::Untracked => &["--others", "--exclude-standard"][..],
        });
        args.push("--");
        args.extend_from_slice(pathspecs);
        let out = self.run(&args)?;
        let mut seen = HashSet::new();
        Ok(split_nul(&out).filter(|p| seen.insert(p.clone())).collect())
    }

    /// The repository's files and its inner repositories, in git's order, by one git process.
    pub fn repository_files(&self) -> Result<RepositoryFiles, GitError> {
        // `-t` puts each path's state before it (a file deleted from the working tree is also listed, as `R`, one that
        // differs from the index as `C`), and `--stage` a tracked one's mode: `H <mode> <oid> <stage>\t<path>`,
        // `? <path>` for an untracked one
        let mut args = vec!["ls-files", "-z", "-t", "--stage", "--cached", "--others", "--deleted", "--modified"];
        args.push("--exclude-standard");
        let out = self.run(&args)?;
        let mut found = RepositoryFiles::default();
        let mut deleted = HashSet::new();
        let mut seen = HashSet::new();
        for record in split_nul(&out) {
            let Some((state, rest)) = record.split_once(' ') else {
                continue;
            };
            let (mode, path) = match rest.split_once('\t') {
                Some((staged, path)) if state != "?" => (staged.split(' ').next().unwrap_or_default(), path),
                _ => ("", rest),
            };
            if state == "R" {
                deleted.insert(path.to_owned());
                continue;
            }
            if state != "H" {
                found.unstaged.push(path.to_owned());
            }
            if !seen.insert(path.to_owned()) {
                // a conflict lists a path once per side, a changed file once more
            } else if mode == GITLINK || state == "?" && path.ends_with('/') {
                found.inner.push(path.trim_end_matches('/').to_owned());
            } else {
                if mode == SYMLINK {
                    found.links.push(path.to_owned());
                }
                found.files.push(path.to_owned());
            }
        }
        found.files.retain(|p| !deleted.contains(p));
        Ok(found)
    }

    /// The paths git ignores, a directory it ignores whole as one path.
    pub fn ignored_entries(&self) -> Result<Vec<String>, GitError> {
        let out = self.run(&["ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--directory"])?;
        Ok(split_nul(&out).map(|p| p.trim_end_matches('/').to_owned()).collect())
    }

    /// Those of `paths` git ignores: a tracked one is not, but with `tracked`, where its patterns match it. Outside a
    /// repository, none.
    pub fn ignored(&self, paths: &[String], tracked: bool) -> HashSet<String> {
        if paths.is_empty() {
            return HashSet::new();
        }
        let asked = paths.iter().flat_map(|p| [p.as_bytes(), b"\0"]).flatten().copied().collect();
        let mut args = vec!["check-ignore", "-z", "--stdin"];
        args.extend(tracked.then_some("--no-index"));
        // it fails when none of them is ignored
        self.run_with_input(&args, asked).map(|out| split_nul(&out).collect()).unwrap_or_default()
    }

    /// The `paths` git does not ignore. Outside a repository, all of them.
    pub fn not_ignored(&self, mut paths: Vec<String>) -> Vec<String> {
        let ignored = self.ignored(&paths, false);
        paths.retain(|p| !ignored.contains(p));
        paths
    }

    /// The repository's name, the same in every clone that has its remote and in every worktree: the last part of its
    /// remote's address (`origin`, else the first remote), else the name of its main working tree's directory.
    pub fn name(&self) -> Option<String> {
        let say = |args: &[&str]| Some(String::from_utf8_lossy(&self.run(args).ok()?).trim().to_owned());
        let first = || say(&["remote"])?.lines().next().map(str::to_owned);
        let url = say(&["remote", "get-url", "origin"]).or_else(|| say(&["remote", "get-url", &first()?]));
        let remote = url.and_then(|url| {
            let last = url.trim_end_matches('/').rsplit(['/', ':']).next()?.trim_end_matches(".git").to_owned();
            (!last.is_empty()).then_some(last)
        });
        remote.or_else(|| {
            let git_dir = PathBuf::from(say(&["rev-parse", "--path-format=absolute", "--git-common-dir"])?);
            let of = if git_dir.file_name()? == ".git" { git_dir.parent()? } else { &git_dir };
            Some(of.file_name()?.to_string_lossy().trim_end_matches(".git").to_owned())
        })
    }

    /// Where git keeps each of `names` for this working tree (`rev-parse --git-path`), absolute, by one git process.
    pub fn git_paths<const N: usize>(&self, names: [&str; N]) -> Result<[PathBuf; N], GitError> {
        let mut args = vec!["rev-parse"];
        args.extend(names.iter().flat_map(|n| ["--git-path", n]));
        let out = self.run(&args)?;
        let paths: Vec<PathBuf> = String::from_utf8_lossy(&out).lines().map(|l| self.root.join(l)).collect();
        paths.try_into().map_err(|_| self.unexpected("rev-parse --git-path", "it did not give one path per name"))
    }

    /// Where git keeps `name` for this working tree, absolute.
    pub fn git_path(&self, name: &str) -> Result<PathBuf, GitError> {
        self.git_paths([name]).map(|[path]| path)
    }

    /// The value the attribute `attr` has for each of `paths` where it is set or has a value.
    pub fn attribute(&self, attr: &str, paths: &[String]) -> Result<BTreeMap<String, String>, GitError> {
        let mut found = BTreeMap::new();
        for chunk in paths.chunks(PATHS_A_CALL) {
            let mut args = vec!["check-attr", "-z", attr, "--"];
            args.extend(chunk.iter().map(String::as_str));
            // `<path> <attribute> <value>`, each ended by a NUL
            let out = self.run(&args)?;
            let fields: Vec<_> = out.split(|b| *b == 0).map(String::from_utf8_lossy).collect();
            for record in fields.chunks_exact(3) {
                if !matches!(record[2].as_ref(), "unspecified" | "unset" | "") {
                    found.insert(record[0].clone().into_owned(), record[2].clone().into_owned());
                }
            }
        }
        Ok(found)
    }

    /// The paths a diff changes (renames as a deletion and an addition), submodules aside (08.5).
    pub fn diff_names(&self, diff: &Diff) -> Result<Vec<String>, GitError> {
        let mut args = vec!["diff", "--name-only", "-z", "--no-renames", "--ignore-submodules=all"];
        match diff {
            Diff::Staged => args.push("--cached"),
            Diff::WorktreeAgainst(rev) => args.push(rev),
        }
        args.push("--");
        Ok(split_nul(&self.run(&args)?).collect())
    }

    /// The working tree's state against HEAD, in one `git status`.
    pub fn status(&self) -> Result<Status, GitError> {
        let out = self.run(&[
            "status",
            "--porcelain=v2",
            "-z",
            "--branch",
            "--no-renames",
            "--untracked-files=all",
            "--ignore-submodules=all",
        ])?;
        let mut status = Status::default();
        for rec in split_nul(&out) {
            if let Some(rest) = rec.strip_prefix("# branch.oid ") {
                status.head = (rest != "(initial)").then(|| rest.to_owned());
            } else if let Some(rest) = rec.strip_prefix("# branch.head ") {
                status.branch = (rest != "(detached)").then(|| rest.to_owned());
            } else if let Some(path) = rec.strip_prefix("? ") {
                status.paths.insert(path.to_owned(), Tracking::Untracked);
            } else {
                // `1 <7 fields> <path>` a change, `u <9 fields> <path>` a conflict
                let path = match rec.split_once(' ') {
                    Some(("1", rest)) => rest.splitn(8, ' ').nth(7),
                    Some(("u", rest)) => rest.splitn(10, ' ').nth(9),
                    _ => None,
                };
                status.paths.extend(path.map(|p| (p.to_owned(), Tracking::Tracked)));
            }
        }
        Ok(status)
    }

    /// The object id `rev` names (`rev-parse --verify`), `None` when it names nothing.
    pub fn rev_parse(&self, rev: &str) -> Result<Option<String>, GitError> {
        let spec = format!("{rev}^{{object}}");
        match self.run(&["rev-parse", "-q", "--verify", &spec]) {
            Ok(out) => Ok(Some(String::from_utf8_lossy(&out).trim().to_owned()).filter(|s| !s.is_empty())),
            Err(GitError::Failed { .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// `HEAD`'s commit, `None` before the first commit.
    pub fn head(&self) -> Result<Option<String>, GitError> {
        self.rev_parse("HEAD")
    }

    /// The merge base of `a` and `b`, `None` when they share no history.
    pub fn merge_base(&self, a: &str, b: &str) -> Result<Option<String>, GitError> {
        match self.run(&["merge-base", a, b]) {
            Ok(out) => Ok(Some(String::from_utf8_lossy(&out).trim().to_owned()).filter(|s| !s.is_empty())),
            Err(GitError::Failed { status: ExitStatus::Exited(1), .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Whether HEAD is on `branch` (a remote one, `origin/<name>`, counts as `<name>`).
    pub fn on_branch(&self, branch: &str) -> bool {
        let Ok(out) = self.run(&["symbolic-ref", "-q", "--short", "HEAD"]) else {
            return false;
        };
        let current = String::from_utf8_lossy(&out).trim().to_owned();
        branch == current || branch.strip_prefix("origin/") == Some(current.as_str())
    }

    /// The branch a change is compared with in CI: what `origin/HEAD` points to, else the first of `main`,
    /// `master`, `origin/main`, `origin/master` that exists.
    pub fn default_branch(&self) -> Result<Option<String>, GitError> {
        if let Ok(out) = self.run(&["symbolic-ref", "-q", "--short", "refs/remotes/origin/HEAD"]) {
            let r = String::from_utf8_lossy(&out).trim().to_owned();
            if !r.is_empty() {
                return Ok(Some(r));
            }
        }
        for r in ["refs/heads/main", "refs/heads/master", "refs/remotes/origin/main", "refs/remotes/origin/master"] {
            if self.rev_parse(r)?.is_some() {
                let short = r.trim_start_matches("refs/heads/").trim_start_matches("refs/remotes/");
                return Ok(Some(short.to_owned()));
            }
        }
        Ok(None)
    }
}
