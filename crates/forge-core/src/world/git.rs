//! Git, through [`Proc`]: the real git binary resolved once, and the repository operations the spec needs.
//!
//! Every call runs `git -c core.quotePath=false -c maintenance.auto=false` with `GIT_OPTIONAL_LOCKS=0` (Forge never
//! takes the index lock for a read) and stdin null; NUL-separated output is parsed here, nowhere else.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use crate::fs::{is_executable, write_atomic};
use crate::world::env::Env;
use crate::world::home::Home;
use crate::world::proc::{ExitStatus, Invocation, Proc, ProcError};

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
}

#[derive(Debug)]
struct Inner {
    proc: Proc,
    path_git: Option<PathBuf>,
    fact: PathBuf,
    exe: OnceLock<Option<PathBuf>>,
    timeout: Option<Duration>,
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
            fact: home.facts_dir().join("git-exe"),
            exe: OnceLock::new(),
            timeout: None,
        }))
    }

    /// The same git with every call killed after `limit` (a hook's budget).
    pub fn with_timeout(&self, limit: Duration) -> Git {
        Git(Arc::new(Inner {
            proc: self.0.proc.clone(),
            path_git: self.0.path_git.clone(),
            fact: self.0.fact.clone(),
            exe: self.0.exe.clone(),
            timeout: Some(limit),
        }))
    }

    /// The git executable. On macOS `/usr/bin/git` is a shim that looks up the developer tools at every call
    /// (about 20 ms); the binary it runs is found once (`git --exec-path`) and used instead.
    pub fn executable(&self) -> Result<&Path, GitError> {
        self.0.exe.get_or_init(|| self.resolve()).as_deref().ok_or(GitError::NotInstalled)
    }

    fn resolve(&self) -> Option<PathBuf> {
        let git = self.0.path_git.clone()?;
        if !(cfg!(target_os = "macos") && git == Path::new("/usr/bin/git")) {
            return Some(git);
        }
        if let Ok(p) = std::fs::read_to_string(&self.0.fact)
            && is_executable(Path::new(p.trim()))
        {
            return Some(PathBuf::from(p.trim()));
        }
        let real = self
            .0
            .proc
            .run(&Invocation::new(&git).arg("--exec-path"))
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| {
                // <prefix>/libexec/git-core → <prefix>/bin/git
                let dir = PathBuf::from(o.stdout_text().trim());
                let bin = dir.parent()?.parent()?.join("bin/git");
                is_executable(&bin).then_some(bin)
            });
        match real {
            Some(r) => {
                // A cache: failing to write it only costs the lookup next time.
                let _ = write_atomic(&self.0.fact, r.as_os_str().as_encoded_bytes());
                Some(r)
            }
            None => Some(git),
        }
    }

    fn invocation(&self, dir: &Path, args: &[&str]) -> Result<Invocation, GitError> {
        let mut inv = Invocation::new(self.executable()?)
            .args(["-c", "core.quotePath=false", "-c", "maintenance.auto=false"])
            .args(args)
            .cwd(dir)
            .env("GIT_OPTIONAL_LOCKS", "0");
        if let Some(t) = self.0.timeout {
            inv = inv.timeout(t);
        }
        Ok(inv)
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
    /// Untracked files that are not ignored.
    Untracked,
    /// The repository files (03.14): the files present in the working tree, tracked or untracked, not ignored. A
    /// tracked file deleted from the working tree is not one.
    TrackedAndUntracked,
}

/// What a name-only diff compares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Diff {
    /// The staged change against `HEAD` (`diff --cached`).
    Staged,
    /// The working tree against a revision.
    WorktreeAgainst(String),
    /// One revision against another.
    Between(String, String),
}

/// One repository, by its root.
#[derive(Debug, Clone)]
pub struct GitRepo {
    git: Git,
    root: PathBuf,
}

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

    /// Repository-relative paths `ls-files` lists, limited to `pathspecs` when any; each path once, in git's order.
    pub fn ls_files(&self, listed: Listed, pathspecs: &[&str]) -> Result<Vec<String>, GitError> {
        let mut args = vec!["ls-files", "-z"];
        args.extend_from_slice(match listed {
            Listed::Tracked => &["--cached"][..],
            Listed::Untracked => &["--others", "--exclude-standard"][..],
            Listed::TrackedAndUntracked => &["--cached", "--others", "--exclude-standard"][..],
        });
        args.push("--");
        args.extend_from_slice(pathspecs);
        let out = self.run(&args)?;
        let mut seen = std::collections::HashSet::new();
        if listed == Listed::TrackedAndUntracked {
            let mut deleted_args = vec!["ls-files", "-z", "--deleted", "--"];
            deleted_args.extend_from_slice(pathspecs);
            seen.extend(split_nul(&self.run(&deleted_args)?));
        }
        Ok(split_nul(&out).filter(|p| seen.insert(p.clone())).collect())
    }

    /// The paths a diff changes (renames as a deletion and an addition).
    pub fn diff_names(&self, diff: &Diff) -> Result<Vec<String>, GitError> {
        let mut args = vec!["diff", "--name-only", "-z", "--no-renames"];
        match diff {
            Diff::Staged => args.push("--cached"),
            Diff::WorktreeAgainst(rev) => args.push(rev),
            Diff::Between(a, b) => {
                args.push(a);
                args.push(b);
            }
        }
        args.push("--");
        Ok(split_nul(&self.run(&args)?).collect())
    }

    /// The paths `git status` reports changed or untracked (untracked files listed one by one).
    pub fn status_paths(&self) -> Result<Vec<String>, GitError> {
        let out = self.run(&["status", "--porcelain", "-z", "--no-renames", "--untracked-files=all"])?;
        Ok(split_nul(&out).filter_map(|l| l.get(3..).map(str::to_owned)).collect())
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

    /// A file's content at `rev` (`git show <rev>:<path>`), `None` when the revision has no such file.
    pub fn show(&self, rev: &str, path: &str) -> Result<Option<Vec<u8>>, GitError> {
        let spec = format!("{rev}:{path}");
        match self.run(&["cat-file", "blob", &spec]) {
            Ok(out) => Ok(Some(out)),
            Err(GitError::Failed { .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Many files' contents at `rev` in one call (`cat-file --batch`); paths the revision lacks are left out.
    pub fn show_many(&self, rev: &str, paths: &[String]) -> Result<Vec<(String, Vec<u8>)>, GitError> {
        let input: String = paths.iter().map(|p| format!("{rev}:{p}\n")).collect();
        let out = self.run_with_input(&["cat-file", "--batch"], input.into_bytes())?;
        let mut files = Vec::new();
        let mut i = 0;
        for p in paths {
            let Some(nl) = out[i..].iter().position(|b| *b == b'\n') else {
                break;
            };
            let header = String::from_utf8_lossy(&out[i..i + nl]).into_owned();
            i += nl + 1;
            // `<oid> <type> <size>`, or `<spec> missing`.
            let parts: Vec<&str> = header.split(' ').collect();
            if let [_, kind, size] = parts[..] {
                let size: usize = size.parse().unwrap_or(0);
                let end = (i + size).min(out.len());
                if kind == "blob" {
                    files.push((p.clone(), out[i..end].to_vec()));
                }
                i = end + 1;
            }
        }
        Ok(files)
    }

    /// Each path's blob id in the working tree (`hash-object`), for paths that are files.
    pub fn hash_objects(&self, paths: &[String]) -> Result<Vec<(String, String)>, GitError> {
        let present: Vec<&String> = paths.iter().filter(|p| self.root.join(p).is_file()).collect();
        if present.is_empty() {
            return Ok(Vec::new());
        }
        let input: String = present.iter().map(|p| format!("{p}\n")).collect();
        let out = self.run_with_input(&["hash-object", "--stdin-paths"], input.into_bytes())?;
        let text = String::from_utf8_lossy(&out);
        Ok(present.into_iter().cloned().zip(text.lines().map(str::to_owned)).collect())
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
