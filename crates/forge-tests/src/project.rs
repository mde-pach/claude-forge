//! `Project`: one test's repository and its sandbox (HOME, state root, temp dir), and everything a test does to it.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use tempfile::TempDir;

use crate::files::write_exe;
use crate::pack::{Pack, write};
use crate::paths;
use crate::report::of_kind;
use crate::run::{Forge, Run};
use crate::session::Session;
use crate::yaml::Doc;

/// The fixed identity and date of every commit a test makes, so hashes are the same on every run.
const GIT_IDENTITY: &[(&str, &str)] = &[
    ("GIT_AUTHOR_NAME", "Forge Test"),
    ("GIT_AUTHOR_EMAIL", "test@forge.invalid"),
    ("GIT_COMMITTER_NAME", "Forge Test"),
    ("GIT_COMMITTER_EMAIL", "test@forge.invalid"),
    ("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z"),
    ("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z"),
];

/// One test's world: a temporary root holding
///
/// | Path | What | Variable |
/// |---|---|---|
/// | `repo/` | the project (a git repository unless [`Project::without_git`]) | working directory |
/// | `home/` | the person's home; the user level is `home/.claude/` | `HOME` |
/// | `state/` | Forge's state root is `state/forge/` (spec 12.43) | `XDG_STATE_HOME` |
/// | `config/`, `home/.local/share/` | | `XDG_CONFIG_HOME`, `XDG_DATA_HOME` |
/// | `tmp/` | the temp dir | `TMPDIR` |
/// | `bin/` | `claude-forge` and `forge`, links to the binary under test, first on `PATH` | `PATH` |
/// | `claude-env` | the session's environment file | `CLAUDE_ENV_FILE` (sessions) |
///
/// The cache root is shared by every test ([`paths::shared_cache`]), unless [`Project::private_cache`]. The root is
/// deleted when the `Project` drops, once the servers Forge started in it are stopped; set `FORGE_TEST_KEEP=1` to keep
/// it (its path is printed).
pub struct Project {
    /// Deleted on drop.
    _temp: Option<TempDir>,
    base: PathBuf,
    root: PathBuf,
    private_cache: Cell<bool>,
    env: RefCell<Vec<(String, String)>>,
}

impl Default for Project {
    fn default() -> Self {
        Self::new()
    }
}

impl Project {
    /// A new git repository (`main`, no commit yet) in a fresh sandbox.
    pub fn new() -> Self {
        let p = Self::without_git();
        p.git(["init", "-q", "-b", "main"]);
        p
    }

    /// A fresh sandbox whose project directory is not a git repository.
    pub fn without_git() -> Self {
        let bin = paths::require_forge_bin();
        let keep = std::env::var("FORGE_TEST_KEEP").is_ok_and(|v| !v.is_empty());
        let base = if keep { paths::kept_root() } else { paths::run_root() };
        let temp = tempfile::Builder::new()
            .prefix("")
            .tempdir_in(&base)
            .unwrap_or_else(|e| panic!("cannot make a temp dir in {}: {e}", base.display()));
        // The physical path: Forge keys a repository's state by it (spec 12.46), and macOS's /tmp is a link.
        let physical = temp.path().canonicalize().unwrap_or_else(|_| temp.path().to_path_buf());
        for dir in ["repo", "home/.local/share", "state", "config", "tmp", "bin", "cache"] {
            fs::create_dir_all(physical.join(dir)).unwrap_or_else(|e| panic!("cannot create {dir}: {e}"));
        }
        link(&bin, &physical.join("bin/claude-forge"));
        link(&bin, &physical.join("bin/forge"));
        fake_claude(&physical.join("bin/claude"));
        crate::http::write_mirror_config(&physical.join("config/forge"), crate::http::mirror_url());
        let temp = if keep {
            eprintln!("forge-tests: keeping {}", physical.display());
            let _ = temp.keep();
            None
        } else {
            Some(temp)
        };
        Project {
            _temp: temp,
            root: physical.join("repo"),
            base: physical,
            private_cache: Cell::new(false),
            env: RefCell::new(Vec::new()),
        }
    }

    // ----- where things are -----

    /// The project's root (physical path).
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `rel` below the project root.
    pub fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    /// The sandbox's HOME.
    pub fn home(&self) -> PathBuf {
        self.base.join("home")
    }

    /// The user level's directory (`~/.claude`).
    pub fn user_claude_dir(&self) -> PathBuf {
        self.home().join(".claude")
    }

    /// Forge's state root (`$XDG_STATE_HOME/forge`, spec 12.43).
    pub fn state_root(&self) -> PathBuf {
        self.base.join("state/forge")
    }

    /// Forge's cache root (`$XDG_CACHE_HOME/forge`, spec 12.42): the shared one, or this test's own.
    pub fn cache_root(&self) -> PathBuf {
        self.xdg_cache().join("forge")
    }

    /// The temp dir Forge runs with (`TMPDIR`).
    pub fn tmp(&self) -> PathBuf {
        self.base.join("tmp")
    }

    /// The session's environment file (`CLAUDE_ENV_FILE`).
    pub fn env_file(&self) -> PathBuf {
        self.base.join("claude-env")
    }

    /// The directory holding `claude-forge` and `forge`.
    pub fn sandbox_bin(&self) -> PathBuf {
        self.base.join("bin")
    }

    /// The sandbox's root (parent of the project, the home, the state root).
    pub fn sandbox(&self) -> &Path {
        &self.base
    }

    /// `$XDG_CACHE_HOME`: one set with [`Project::env`], else this test's own or the shared one.
    fn xdg_cache(&self) -> PathBuf {
        let set = self.env.borrow().iter().rev().find(|(k, _)| k == "XDG_CACHE_HOME").map(|(_, v)| PathBuf::from(v));
        set.unwrap_or_else(|| if self.private_cache.get() { self.base.join("cache") } else { paths::shared_cache() })
    }

    // ----- environment -----

    /// Gives this test its own empty cache root; the shared cache becomes its read-only `FORGE_TOOL_CACHE`, so tools
    /// are still not downloaded again. For tests of the cache itself (spec 12).
    pub fn private_cache(&self) -> &Self {
        self.private_cache.set(true);
        self
    }

    /// Sets a variable for every later run of Forge and git in this project.
    pub fn env(&self, key: &str, value: &str) -> &Self {
        self.env.borrow_mut().push((key.to_string(), value.to_string()));
        self
    }

    /// The environment every process of this test starts from (the test process's own is not inherited).
    pub fn base_env(&self) -> Vec<(String, String)> {
        let path = format!("{}:{}", self.sandbox_bin().display(), paths::base_path());
        let mut env: Vec<(String, String)> = vec![
            ("PATH".into(), path),
            ("HOME".into(), self.home().display().to_string()),
            ("XDG_CACHE_HOME".into(), self.xdg_cache().display().to_string()),
            ("XDG_STATE_HOME".into(), self.base.join("state").display().to_string()),
            ("XDG_CONFIG_HOME".into(), self.base.join("config").display().to_string()),
            ("XDG_DATA_HOME".into(), self.home().join(".local/share").display().to_string()),
            ("TMPDIR".into(), self.tmp().display().to_string()),
            ("SHELL".into(), "/bin/sh".into()),
            ("NO_COLOR".into(), "1".into()),
            ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
        ];
        env.extend(GIT_IDENTITY.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())));
        env.extend(crate::http::package_mirrors());
        let tool_cache = match (paths::readonly_tool_cache(), self.private_cache.get()) {
            (Some(dir), _) => Some(dir),
            (None, true) => Some(paths::shared_cache_root()),
            (None, false) => None,
        };
        if let Some(dir) = tool_cache {
            env.push(("FORGE_TOOL_CACHE".into(), dir.display().to_string()));
        }
        env.extend(paths::passed_through());
        for (key, value) in self.env.borrow().iter() {
            env.retain(|(k, _)| k != key);
            env.push((key.clone(), value.clone()));
        }
        env
    }

    /// Puts `dir` first on the `PATH` of every later run in this project.
    pub fn prepend_path(&self, dir: &Path) -> &Self {
        let path = self.base_env().into_iter().find(|(k, _)| k == "PATH").map(|(_, v)| v).unwrap_or_default();
        self.env("PATH", &format!("{}:{path}", dir.display()))
    }

    // ----- files -----

    /// Writes `content` to `rel` (directories created).
    pub fn file(&self, rel: &str, content: &str) -> &Self {
        write(&self.path(rel), content);
        self
    }

    /// Writes a YAML document to `rel`.
    pub fn yaml(&self, rel: &str, doc: impl Into<Doc>) -> &Self {
        self.file(rel, doc.into().text())
    }

    /// Deletes the file or directory `rel`.
    pub fn remove(&self, rel: &str) -> &Self {
        let path = self.path(rel);
        let result = if path.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
        result.unwrap_or_else(|e| panic!("cannot remove {}: {e}", path.display()));
        self
    }

    /// The content of `rel`.
    #[track_caller]
    pub fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.path(rel)).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
    }

    /// The content of `rel`, empty when it does not exist: for a file Forge writes only when it has something in it.
    pub fn read_or_empty(&self, rel: &str) -> String {
        if self.exists(rel) { self.read(rel) } else { String::new() }
    }

    /// Whether `rel` exists.
    pub fn exists(&self, rel: &str) -> bool {
        self.path(rel).exists()
    }

    /// `forge.yaml` (chapter 07).
    pub fn forge_yaml(&self, doc: impl Into<Doc>) -> &Self {
        self.yaml("forge.yaml", doc)
    }

    /// The personal file, `.forge/personal/forge.yaml` (chapter 07).
    pub fn personal_yaml(&self, doc: impl Into<Doc>) -> &Self {
        self.yaml(".forge/personal/forge.yaml", doc)
    }

    /// A project pack, under `.forge/packs/<id>/`.
    pub fn pack(&self, pack: &Pack) -> &Self {
        pack.write_into(&self.path(".forge/packs"));
        self
    }

    /// A pack under any packs directory `rel` (for `forge pack validate <dir>`).
    pub fn pack_in(&self, rel: &str, pack: &Pack) -> &Self {
        pack.write_into(&self.path(rel));
        self
    }

    /// Project items: `items`' item files written into `.forge/`, which has a pack's layout (no `pack.yaml`).
    fn items(&self, items: Pack) -> &Self {
        items.write_items(&self.path(".forge"));
        self
    }

    /// A project rule, `.forge/rules/<rel>.yaml` (`rel` is `name` or `<pack id>/<name>`).
    pub fn rule(&self, rel: &str, doc: impl Into<Doc>) -> &Self {
        self.items(Pack::new("").rule(rel, doc))
    }

    /// A project policy, `.forge/policies/<rel>.yaml`.
    pub fn policy(&self, rel: &str, doc: impl Into<Doc>) -> &Self {
        self.items(Pack::new("").policy(rel, doc))
    }

    /// A project capability, `.forge/capabilities/<rel>.yaml`.
    pub fn capability(&self, rel: &str, doc: impl Into<Doc>) -> &Self {
        self.items(Pack::new("").capability(rel, doc))
    }

    /// A project setup, `.forge/setups/<rel>/setup.yaml`.
    pub fn setup(&self, rel: &str, doc: impl Into<Doc>) -> &Self {
        self.items(Pack::new("").setup(rel, doc))
    }

    /// A project role, `.forge/roles/<name>.yaml`.
    pub fn role(&self, name: &str, doc: impl Into<Doc>) -> &Self {
        self.items(Pack::new("").role(name, doc))
    }

    /// A project command model, `.forge/commands/<name>.yaml`.
    pub fn command(&self, name: &str, doc: impl Into<Doc>) -> &Self {
        self.items(Pack::new("").command(name, doc))
    }

    /// Project data, `.forge/data/<name>.yaml`.
    pub fn data(&self, name: &str, doc: impl Into<Doc>) -> &Self {
        self.items(Pack::new("").data(name, doc))
    }

    // ----- file assertions -----

    /// Asserts `rel` exists and contains `text`.
    #[track_caller]
    pub fn assert_file_has(&self, rel: &str, text: &str) -> &Self {
        let content = self.read(rel);
        assert!(content.contains(text), "{rel} lacks {text:?}:\n{content}");
        self
    }

    /// Asserts `rel` exists and does not contain `text`.
    #[track_caller]
    pub fn assert_file_lacks(&self, rel: &str, text: &str) -> &Self {
        let content = self.read(rel);
        assert!(!content.contains(text), "{rel} has {text:?}:\n{content}");
        self
    }

    /// Asserts `rel` holds exactly `text`.
    #[track_caller]
    pub fn assert_file_eq(&self, rel: &str, text: &str) -> &Self {
        let content = self.read(rel);
        assert_eq!(content, text, "content of {rel}");
        self
    }

    /// Asserts `rel` exists.
    #[track_caller]
    pub fn assert_exists(&self, rel: &str) -> &Self {
        assert!(self.exists(rel), "{rel} does not exist");
        self
    }

    /// Asserts `rel` does not exist.
    #[track_caller]
    pub fn assert_absent(&self, rel: &str) -> &Self {
        assert!(!self.exists(rel), "{rel} exists:\n{}", fs::read_to_string(self.path(rel)).unwrap_or_default());
        self
    }

    // ----- git -----

    /// Runs git in the project with the sandbox's environment; panics when it fails; returns stdout. It starts no
    /// maintenance in the background, whose files would come and go in the repository while the test looks at it.
    #[track_caller]
    pub fn git<I, S>(&self, args: I) -> String
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let run = self
            .program("git")
            .args(["-c", "maintenance.auto=false"])
            .args(args.into_iter().map(|a| a.as_ref().to_owned()))
            .run();
        run.success();
        run.stdout
    }

    /// Stages `paths` (`git add --`).
    pub fn stage(&self, paths: &[&str]) -> &Self {
        let mut args = vec!["add", "--"];
        args.extend_from_slice(paths);
        self.git(args);
        self
    }

    /// Stages everything (`git add -A`).
    pub fn stage_all(&self) -> &Self {
        self.git(["add", "-A"]);
        self
    }

    /// Stages everything and commits it (an empty commit when nothing changed).
    pub fn commit(&self, message: &str) -> &Self {
        self.stage_all();
        self.git(["commit", "-q", "--allow-empty", "--no-verify", "-m", message]);
        self
    }

    /// Commits what is staged only.
    pub fn commit_staged(&self, message: &str) -> &Self {
        self.git(["commit", "-q", "--allow-empty", "--no-verify", "-m", message]);
        self
    }

    /// Creates and switches to branch `name`.
    pub fn branch(&self, name: &str) -> &Self {
        self.git(["switch", "-q", "-c", name]);
        self
    }

    /// Runs `f` with `.git/index` unreadable (a failure inside Forge, 11.9), and puts the index back after, even when
    /// `f` panics.
    pub fn with_broken_index<T>(&self, f: impl FnOnce() -> T) -> T {
        struct Restore(PathBuf, Vec<u8>);
        impl Drop for Restore {
            fn drop(&mut self) {
                let _ = fs::write(&self.0, &self.1);
            }
        }
        let index = self.path(".git/index");
        let saved = fs::read(&index).unwrap_or_else(|e| panic!("cannot read {}: {e}", index.display()));
        let _restore = Restore(index.clone(), saved);
        fs::write(&index, b"broken").unwrap_or_else(|e| panic!("cannot write {}: {e}", index.display()));
        f()
    }

    /// HEAD's full hash.
    pub fn head(&self) -> String {
        self.git(["rev-parse", "HEAD"]).trim().to_string()
    }

    // ----- Forge -----

    /// Runs `claude-forge <args>` in the project root and returns what it did.
    pub fn forge<I, S>(&self, args: I) -> Run
    where
        I: IntoIterator<Item = S>,
        S: Into<std::ffi::OsString>,
    {
        self.forge_cmd().args(args).run()
    }

    /// A `claude-forge` command to configure (env, stdin, cwd, name) before `.run()`.
    pub fn forge_cmd(&self) -> Forge<'_> {
        self.program(self.sandbox_bin().join("claude-forge"))
    }

    /// Any program (looked up on the sandbox's `PATH` when it is a bare name) run in the project with the
    /// sandbox's environment, configured as [`Project::forge_cmd`] is.
    pub fn program(&self, program: impl Into<PathBuf>) -> Forge<'_> {
        Forge::new(self, program.into())
    }

    /// `forge apply --yes`, which must write everything: the record the hooks judge with (09.21). Only a setup may fail,
    /// for a program (a package manager) this sandbox does not hold (05.75).
    #[track_caller]
    pub fn apply(&self) -> &Self {
        let run = self.forge(["apply", "--yes"]);
        let left = |line: &&str| line.contains("(skipped: ") && line.contains(" is not installed (looked in ");
        if run.code != 1 || !run.stderr.lines().any(|line| left(&line)) || !run.stderr.contains("forge: applied ") {
            run.success();
        }
        self
    }

    /// Commits everything, applies ([`Project::apply`]) and commits what apply wrote, so the working tree is clean.
    #[track_caller]
    pub fn commit_applied(&self) -> &Self {
        self.commit("init").apply().commit("apply")
    }

    /// `forge apply --user --yes`, which must succeed.
    #[track_caller]
    pub fn apply_user(&self) -> &Self {
        self.forge(["apply", "--user", "--yes"]).success();
        self
    }

    /// `forge check --json` (the full report), which must run (exit 0 or 1).
    #[track_caller]
    pub fn check(&self) -> Run {
        report(self.forge(["check", "--json"]))
    }

    /// [`Project::check`] with the variable `key` set to `value` for that run.
    #[track_caller]
    pub fn check_with(&self, key: &str, value: &str) -> Run {
        report(self.forge_cmd().args(["check", "--json"]).env(key, value).run())
    }

    /// `forge check --all --json`.
    pub fn check_all(&self) -> Run {
        self.forge(["check", "--all", "--json"])
    }

    /// `forge check --changed --json` (the commit check on what is staged).
    pub fn check_changed(&self) -> Run {
        self.forge(["check", "--changed", "--json"])
    }

    /// Commits `path` holding `before`, stages it holding `after`, and runs [`Project::check_changed`].
    #[track_caller]
    pub fn check_edit(&self, path: &str, before: &str, after: &str) -> Run {
        self.file(path, before).commit("init").file(path, after).stage(&[path]).check_changed()
    }

    /// `forge pack test <ids> --json`: one JSON object per case (02.67).
    pub fn pack_test(&self, ids: &[&str]) -> Run {
        self.forge(["pack", "test"].iter().chain(ids).chain(&["--json"]))
    }

    /// `claude-forge use <args>` as the agent runs it (05.58), from `dir` below the root (`"."`: the root).
    pub fn agent_use(&self, dir: &str, args: &[&str]) -> Run {
        self.forge_cmd().from_agent().cwd(dir).arg("use").args(args).run()
    }

    /// `forge status --json` (spec 11.20), which must exit 0.
    #[track_caller]
    pub fn status_json(&self) -> Value {
        let run = self.forge(["status", "--json"]);
        run.success();
        run.json()
    }

    /// The notes recorded so far (hooks record them, spec 11.9), read through `forge status --json`, then cleared by
    /// `forge status` as text (a JSON report keeps them).
    #[track_caller]
    pub fn take_notes(&self) -> Vec<Value> {
        let notes = crate::run::array_at(&self.status_json(), "notes");
        self.forge(["status"]).success();
        notes
    }

    /// Asserts a note of `kind` was recorded (and clears the notes).
    #[track_caller]
    pub fn assert_note(&self, kind: &str) -> &Self {
        let notes = self.take_notes();
        assert!(!of_kind(&notes, kind).is_empty(), "no note of kind {kind} in {notes:#?}");
        self
    }

    /// A Claude Code session in this project, to drive the hooks (chapter 09).
    pub fn session(&self) -> Session<'_> {
        Session::new(self)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        crate::serve::stop_left(&self.base, &[self.cache_root()]);
    }
}

/// `run`, a check that must have run (exit 0 or 1).
#[track_caller]
fn report(run: Run) -> Run {
    assert!(matches!(run.code, 0 | 1), "the check did not run\n{run:?}");
    run
}

fn link(target: &Path, at: &Path) {
    std::os::unix::fs::symlink(target, at)
        .unwrap_or_else(|e| panic!("cannot link {} to {}: {e}", at.display(), target.display()));
}

/// Claude Code as far as `forge apply` asks it (12.6): a version newer than any it needs.
fn fake_claude(at: &Path) {
    write_exe(at, "#!/bin/sh\necho '999.0.0 (Claude Code)'\n");
}
