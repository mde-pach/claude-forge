//! The process environment, read once at start (spec 11 "Environment") into an immutable snapshot.
//!
//! Every variable Forge reacts to has a typed accessor here; nothing else in Forge reads the environment. Pack data
//! that names variables (an ecosystem's active-environment variable) reads them through [`Env::get`].

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::fs::is_executable;
use crate::platform::Os;

/// Where Forge's own releases are downloaded from when `FORGE_DOWNLOAD_URL` is not set (spec 12).
pub const DEFAULT_DOWNLOAD_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/download");

/// The value that switches a feature off ([`Switch`]).
const OFF: &str = "off";

/// A variable holds a value its accessor does not accept.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{name}={value:?} is not valid: expected {expected}")]
pub struct EnvError {
    /// The variable.
    pub name: &'static str,
    /// Its value.
    pub value: String,
    /// What it may be.
    pub expected: &'static str,
}

/// Who started this Forge process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caller {
    /// The agent's own command (`CLAUDECODE` set and non-empty): most commands refuse (spec 11).
    Agent,
    /// A person, a hook or CI.
    Person,
}

/// A feature a variable can switch off (`FORGE_CAPABILITIES`, `FORGE_SERVERS` set to `off`; downloads, by
/// `FORGE_NO_DOWNLOAD` set to a non-empty value).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    /// Not switched off.
    On,
    /// Switched off by the variable.
    Off,
}

/// A variable that forces a choice Forge otherwise makes itself (`FORGE_ASK_REVIEW`, `FORGE_EDIT_TYPECHECK`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Forced {
    /// Not set (or empty): Forge decides.
    Auto,
    /// `always`.
    Always,
    /// `never`.
    Never,
}

#[derive(Debug)]
struct Snapshot {
    vars: BTreeMap<OsString, OsString>,
    cwd: Option<PathBuf>,
    exe: Option<PathBuf>,
}

/// The environment and working directory of this process, as they were at start. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Env(Arc<Snapshot>);

impl Env {
    /// Reads the process environment and working directory, once. Only the composition root calls this.
    #[expect(clippy::disallowed_methods, reason = "the one place the process environment is read")]
    pub fn from_process() -> Env {
        let vars = std::env::vars_os().collect();
        let cwd = std::env::current_dir().ok();
        let exe = std::env::current_exe().ok();
        Env(Arc::new(Snapshot { vars, cwd, exe }))
    }

    /// An environment from explicit values (for a child Forge process built by Forge itself, or a fixture).
    pub fn from_vars(vars: impl IntoIterator<Item = (OsString, OsString)>, cwd: Option<PathBuf>) -> Env {
        Env(Arc::new(Snapshot { vars: vars.into_iter().collect(), cwd, exe: None }))
    }

    /// This process's executable at start (resolution 62); `None` when it was unreadable, or for an environment
    /// built from explicit values.
    pub fn current_exe(&self) -> Option<&Path> {
        self.0.exe.as_deref()
    }

    /// A variable's raw value, set or not (empty included).
    pub fn get_os(&self, name: &str) -> Option<&OsStr> {
        self.0.vars.get(OsStr::new(name)).map(OsString::as_os_str)
    }

    /// A variable's value when set, non-empty and valid UTF-8; for variables pack data names.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.get_os(name).and_then(OsStr::to_str).filter(|v| !v.is_empty())
    }

    /// Every variable, for building a child process's environment.
    pub fn vars(&self) -> impl Iterator<Item = (&OsStr, &OsStr)> {
        self.0.vars.iter().map(|(k, v)| (k.as_os_str(), v.as_os_str()))
    }

    /// The working directory at start; `None` when it was unreadable (deleted).
    pub fn cwd(&self) -> Option<&Path> {
        self.0.cwd.as_deref()
    }

    fn path_var(&self, name: &str) -> Option<PathBuf> {
        self.get_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
    }

    /// A variable holding an absolute path; empty or relative values are ignored (spec 12).
    pub fn absolute_path(&self, name: &str) -> Option<PathBuf> {
        self.path_var(name).filter(|p| p.is_absolute())
    }

    /// `PATH`'s directories, in order (empty entries dropped).
    pub fn path_dirs(&self) -> Vec<PathBuf> {
        self.get_os("PATH")
            .map(|p| std::env::split_paths(p).filter(|d| !d.as_os_str().is_empty()).collect())
            .unwrap_or_default()
    }

    /// The first executable file named `name` in `PATH`.
    pub fn find_executable(&self, name: &str) -> Option<PathBuf> {
        self.executables(name).next()
    }

    /// The first executable file named `name` in `PATH` outside the directory `outside`.
    pub fn find_executable_outside(&self, name: &str, outside: &Path) -> Option<PathBuf> {
        self.executables(name).find(|p| !p.starts_with(outside))
    }

    /// The executable files named `name` in `PATH`, in its order.
    fn executables(&self, name: &str) -> impl Iterator<Item = PathBuf> {
        self.path_dirs().into_iter().map(move |d| d.join(name)).filter(|p| is_executable(p))
    }

    /// `CLAUDECODE`: whether the agent started this process.
    pub fn caller(&self) -> Caller {
        if self.get("CLAUDECODE").is_some() { Caller::Agent } else { Caller::Person }
    }

    /// `CLAUDE_CODE_ENTRYPOINT`: how Claude Code was started (whether the session is attended is the session's
    /// decision, from this value).
    pub fn claude_code_entrypoint(&self) -> Option<&str> {
        self.get("CLAUDE_CODE_ENTRYPOINT")
    }

    /// `CLAUDE_CODE_TMPDIR` then `TMPDIR`, when absolute: the scratch directories searched for files a command wrote.
    pub fn temp_dirs(&self) -> Vec<PathBuf> {
        ["CLAUDE_CODE_TMPDIR", "TMPDIR"].into_iter().filter_map(|n| self.absolute_path(n)).collect()
    }

    /// `TMPDIR` when absolute, else `/tmp`: where a socket path too long for its own directory goes.
    pub fn tmpdir(&self) -> PathBuf {
        self.absolute_path("TMPDIR").unwrap_or_else(|| PathBuf::from("/tmp"))
    }

    /// `TERM_PROGRAM`: the terminal, for the notification's escape sequence.
    pub fn term_program(&self) -> Option<&str> {
        self.get("TERM_PROGRAM")
    }

    /// `CLAUDE_PROJECT_DIR`, a relative one from the working directory: the repository a hook or the launcher works in;
    /// `None` means the working directory.
    pub fn claude_project_dir(&self) -> Option<PathBuf> {
        let dir = self.path_var("CLAUDE_PROJECT_DIR")?;
        if dir.is_absolute() { Some(dir) } else { self.cwd().map(|cwd| cwd.join(dir)) }
    }

    /// `HOME`, when absolute.
    pub fn home_dir(&self) -> Option<PathBuf> {
        self.absolute_path("HOME")
    }

    /// The per-user configuration directory: macOS's `~/Library/Application Support`; elsewhere `XDG_CONFIG_HOME`,
    /// else `~/.config`.
    pub fn user_config_dir(&self) -> Option<PathBuf> {
        if Os::current() == Some(Os::Darwin) {
            return self.home_dir().map(|h| h.join("Library/Application Support"));
        }
        self.xdg_config_home().or_else(|| self.home_dir().map(|h| h.join(".config")))
    }

    /// The user level's directory: `CLAUDE_CONFIG_DIR`, else `~/.claude`; `None` without either.
    pub fn claude_config_dir(&self) -> Option<PathBuf> {
        self.absolute_path("CLAUDE_CONFIG_DIR").or_else(|| self.home_dir().map(|h| h.join(".claude")))
    }

    /// `CLAUDE_ENV_FILE`: the session's environment file, given to SessionStart.
    pub fn claude_env_file(&self) -> Option<PathBuf> {
        self.path_var("CLAUDE_ENV_FILE")
    }

    /// `FORGE_HOME`, when absolute.
    pub fn forge_home(&self) -> Option<PathBuf> {
        self.absolute_path("FORGE_HOME")
    }

    /// `XDG_CACHE_HOME`, when absolute.
    pub fn xdg_cache_home(&self) -> Option<PathBuf> {
        self.absolute_path("XDG_CACHE_HOME")
    }

    /// `XDG_CONFIG_HOME`, when absolute.
    pub fn xdg_config_home(&self) -> Option<PathBuf> {
        self.absolute_path("XDG_CONFIG_HOME")
    }

    /// `XDG_STATE_HOME`, when absolute.
    pub fn xdg_state_home(&self) -> Option<PathBuf> {
        self.absolute_path("XDG_STATE_HOME")
    }

    /// `FORGE_DEBUG`: the debug log (11.39), when absolute.
    pub fn debug_log(&self) -> Option<PathBuf> {
        self.absolute_path("FORGE_DEBUG")
    }

    /// `FORGE_TOOL_CACHE`: a read-only tool cache looked up before the cache root's (spec 12), when absolute.
    pub fn tool_cache(&self) -> Option<PathBuf> {
        self.absolute_path("FORGE_TOOL_CACHE")
    }

    /// `FORGE_NO_DOWNLOAD`: whether Forge may download.
    pub fn downloads(&self) -> Switch {
        if self.get("FORGE_NO_DOWNLOAD").is_some() { Switch::Off } else { Switch::On }
    }

    /// `FORGE_DOWNLOAD_URL`, else [`DEFAULT_DOWNLOAD_URL`], without a trailing `/`.
    pub fn download_url(&self) -> &str {
        self.get("FORGE_DOWNLOAD_URL").unwrap_or(DEFAULT_DOWNLOAD_URL).trim_end_matches('/')
    }

    /// Where the latest release's assets are: `latest/download` beside [`Env::download_url`], as GitHub serves it
    /// (spec 12.36).
    pub fn latest_download_url(&self) -> String {
        let base = self.download_url();
        let host = base.find("://").map_or(0, |i| i + 3);
        let releases = base[host..].rfind('/').map_or(base, |i| &base[..host + i]);
        format!("{releases}/latest/download")
    }

    /// `FORGE_LAUNCHED_VERSION`: the version the launcher ran this binary as.
    pub fn launched_version(&self) -> Option<&str> {
        self.get("FORGE_LAUNCHED_VERSION")
    }

    fn switch(&self, name: &str) -> Switch {
        if self.get(name) == Some(OFF) { Switch::Off } else { Switch::On }
    }

    /// `FORGE_CAPABILITIES=off`: no capability is selected.
    pub fn capabilities(&self) -> Switch {
        self.switch("FORGE_CAPABILITIES")
    }

    /// `FORGE_SERVERS=off`: no server of any kind is started.
    pub fn servers(&self) -> Switch {
        self.switch("FORGE_SERVERS")
    }

    /// `FORGE_REVIEW_MODEL`: the reviewer's model.
    pub fn review_model(&self) -> Option<&str> {
        self.get("FORGE_REVIEW_MODEL")
    }

    /// `FORGE_REVIEW_EFFORT`: the reviewer's effort.
    pub fn review_effort(&self) -> Option<&str> {
        self.get("FORGE_REVIEW_EFFORT")
    }

    fn forced(&self, name: &'static str) -> Result<Forced, EnvError> {
        match self.get(name) {
            None => Ok(Forced::Auto),
            Some("always") => Ok(Forced::Always),
            Some("never") => Ok(Forced::Never),
            Some(other) => Err(EnvError { name, value: other.to_owned(), expected: "always or never" }),
        }
    }

    /// `FORGE_ASK_REVIEW`: where an ask is routed.
    pub fn ask_review(&self) -> Result<Forced, EnvError> {
        self.forced("FORGE_ASK_REVIEW")
    }

    /// `FORGE_EDIT_TYPECHECK`: the type check after an edit.
    pub fn edit_typecheck(&self) -> Result<Forced, EnvError> {
        self.forced("FORGE_EDIT_TYPECHECK")
    }

    /// The variables holding a value they do not take, each as if it were not set (11.48).
    pub fn invalid(&self) -> Vec<EnvError> {
        let switch = |name| {
            let value = self.get(name).filter(|v| *v != OFF)?.to_owned();
            Some(EnvError { name, value, expected: OFF })
        };
        let forced = [self.ask_review().err(), self.edit_typecheck().err()];
        [switch("FORGE_SERVERS"), switch("FORGE_CAPABILITIES")].into_iter().chain(forced).flatten().collect()
    }

    /// The proxy for downloads: `HTTPS_PROXY`, else `ALL_PROXY` (either case).
    pub fn https_proxy(&self) -> Option<&str> {
        ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"].into_iter().find_map(|n| self.get(n))
    }

    /// `NO_PROXY` (either case): the comma-separated hosts reached without the proxy.
    pub fn no_proxy(&self) -> Vec<&str> {
        ["NO_PROXY", "no_proxy"]
            .into_iter()
            .find_map(|n| self.get(n))
            .map(|v| v.split(',').map(str::trim).filter(|h| !h.is_empty()).collect())
            .unwrap_or_default()
    }
}
