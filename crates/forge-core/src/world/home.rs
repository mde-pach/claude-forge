//! Forge's per-user directories (spec 12 "The cache and state roots"): the cache root of re-downloadable files and
//! the state root of per-repository and per-session state, laid out exactly as spec 12's Formats tables say.
//!
//! Every name from outside that becomes a path component arrives as a validated id ([`ToolId`], [`ReleaseVersion`],
//! [`SessionId`], [`PathComponent`], [`RepoId`]), so no path built here can leave its directory (spec 12).

use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::hash::hex;
use crate::ids::{PathComponent, ReleaseVersion, RuleId, SessionId, ToolId};
use crate::relpath::normalize_lexically;
use crate::world::env::Env;

/// No cache root can be found (spec 12): fatal for a command (exit 2), silent for a hook.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("cannot find a home directory: set HOME or FORGE_HOME to an absolute path")]
pub struct HomeError;

/// A repository's id in the state and cache roots: the first 16 hex digits of the sha256 of its physical path (spec 12).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RepoId(String);

impl RepoId {
    /// The id of the repository whose root is `root`, resolving symbolic links first.
    pub fn of_root(root: &Path) -> io::Result<RepoId> {
        Ok(RepoId::of_physical_path(&root.canonicalize()?))
    }

    /// The id a directory name of the state root is, when it is one (16 lowercase hex digits).
    pub fn parse(name: &str) -> Option<RepoId> {
        (name.len() == 16 && name.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
            .then(|| RepoId(name.to_owned()))
    }

    /// The id of an already-resolved physical path.
    pub fn of_physical_path(path: &Path) -> RepoId {
        let digest = Sha256::digest(path.as_os_str().as_encoded_bytes());
        RepoId(hex(&digest[..8]))
    }

    /// The 16 hex digits.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for RepoId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Whether Forge may write into a tool cache layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerAccess {
    /// `FORGE_TOOL_CACHE`: looked up first, never written (spec 12).
    ReadOnly,
    /// The cache root's own: where downloads land.
    Writable,
}

/// One place tool and Forge releases are looked up: `<root>/tools/` and `<root>/bin/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCacheLayer {
    root: PathBuf,
    access: LayerAccess,
}

impl ToolCacheLayer {
    /// The layer's root directory.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Whether Forge may write here.
    pub fn access(&self) -> LayerAccess {
        self.access
    }

    /// `tools/<tool>/<version>/`: one tool release, complete or absent (spec 06).
    pub fn tool_dir(&self, tool: &ToolId, version: &ReleaseVersion) -> PathBuf {
        self.root.join("tools").join(tool.as_str()).join(version.as_str())
    }

    /// `bin/forge-<version>`: a Forge release the launcher runs (spec 12).
    pub fn forge_binary(&self, version: &ReleaseVersion) -> PathBuf {
        self.root.join("bin").join(format!("forge-{version}"))
    }
}

/// The cache and state roots, resolved once from the environment, and the debug log their unreadable state files are
/// told to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Home {
    cache: PathBuf,
    state: PathBuf,
    config: Option<PathBuf>,
    read_only_tools: Option<PathBuf>,
    debug: Option<PathBuf>,
}

impl Home {
    /// Resolves the roots (spec 12): cache `$FORGE_HOME`, else `$XDG_CACHE_HOME/forge`, else `~/.cache/forge`;
    /// state `$FORGE_HOME/state`, else `$XDG_STATE_HOME/forge`, else `~/.local/state/forge`. Relative or empty values
    /// are ignored (spec 12). `FORGE_TOOL_CACHE` adds a read-only tool cache layer (spec 12).
    pub fn from_env(env: &Env) -> Result<Home, HomeError> {
        let read_only_tools = env.tool_cache().map(|p| normalize_lexically(&p));
        let debug = env.debug_log();
        let home = env.home_dir();
        // No config root means Forge's shipped defaults (spec 12): never an error.
        let config =
            env.xdg_config_home().map(|x| x.join("forge")).or_else(|| home.as_ref().map(|h| h.join(".config/forge")));
        if let Some(fh) = env.forge_home() {
            let state = fh.join("state");
            return Ok(Home::with_roots([fh, state], config, read_only_tools, debug));
        }
        let cache = match env.xdg_cache_home() {
            Some(x) => x.join("forge"),
            None => home.as_ref().ok_or(HomeError)?.join(".cache/forge"),
        };
        let state = match env.xdg_state_home() {
            Some(x) => x.join("forge"),
            None => home.as_ref().ok_or(HomeError)?.join(".local/state/forge"),
        };
        Ok(Home::with_roots([cache, state], config, read_only_tools, debug))
    }

    fn with_roots(
        [cache, state]: [PathBuf; 2],
        config: Option<PathBuf>,
        read_only_tools: Option<PathBuf>,
        debug: Option<PathBuf>,
    ) -> Home {
        Home {
            cache: normalize_lexically(&cache),
            state: normalize_lexically(&state),
            config: config.map(|c| normalize_lexically(&c)),
            read_only_tools,
            debug,
        }
    }

    /// The debug log (`FORGE_DEBUG`, 11.39), when there is one.
    pub fn debug_log(&self) -> Option<&Path> {
        self.debug.as_deref()
    }

    /// The config root: files the person edits (spec 12). `None` when there is no home and no `XDG_CONFIG_HOME`.
    pub fn config_root(&self) -> Option<&Path> {
        self.config.as_deref()
    }

    /// The cache root: deleting it loses nothing but time (spec 12).
    pub fn cache_root(&self) -> &Path {
        &self.cache
    }

    /// The state root: notes, session state and the machine record.
    pub fn state_root(&self) -> &Path {
        &self.state
    }

    /// Whether `path`, lexically or physically, is under the agent's PATH dirs or the launchers (09.44).
    pub fn in_path_dirs(&self, path: &Path) -> bool {
        let roots = [self.path_root(), self.launch_root()];
        let lexical = normalize_lexically(path);
        if roots.iter().any(|r| lexical.starts_with(r)) {
            return true;
        }
        let physical = placed(&lexical);
        roots.iter().any(|r| physical.starts_with(physically(r)))
    }

    /// Whether `path` (absolute) is inside the cache or the state root, lexically or once symbolic links are resolved.
    pub fn contains(&self, path: &Path) -> bool {
        let roots = [&self.cache, &self.state];
        let lexical = normalize_lexically(path);
        if roots.iter().any(|r| lexical.starts_with(r)) {
            return true;
        }
        let physical = physically(&lexical);
        roots.iter().any(|r| physical.starts_with(physically(r)))
    }

    // ---- the cache root (12 Formats, "Cache root")

    /// The tool cache layers in lookup order: `FORGE_TOOL_CACHE` (read-only) first, then the cache root (spec 12).
    pub fn tool_cache_layers(&self) -> Vec<ToolCacheLayer> {
        let mut layers = Vec::with_capacity(2);
        if let Some(ro) = &self.read_only_tools {
            layers.push(ToolCacheLayer { root: ro.clone(), access: LayerAccess::ReadOnly });
        }
        layers.push(self.writable_tool_cache());
        layers
    }

    /// The cache root's own tool cache layer: where releases are installed.
    pub fn writable_tool_cache(&self) -> ToolCacheLayer {
        ToolCacheLayer { root: self.cache.clone(), access: LayerAccess::Writable }
    }

    /// `tools/.shared/<tool>/`: an installer tool's shared cache and runtimes.
    pub fn tool_shared_dir(&self, tool: &ToolId) -> PathBuf {
        self.cache.join("tools").join(".shared").join(tool.as_str())
    }

    /// `path/`: the directory of PATH directories; it holds nothing else (spec 06).
    pub fn path_root(&self) -> PathBuf {
        self.cache.join("path")
    }

    /// `path/<tool>/`: one tool's PATH directory.
    pub fn path_dir(&self, tool: &ToolId) -> PathBuf {
        self.path_root().join(tool.as_str())
    }

    /// `launch/`: the root of the launchers' PATH directories (06.102).
    pub fn launch_root(&self) -> PathBuf {
        self.cache.join("launch")
    }

    /// `launch/<tool>/`: the directory of one tool's launchers, Forge's own command under each of its executables'
    /// names.
    pub fn launch_dir(&self, tool: &ToolId) -> PathBuf {
        self.launch_root().join(tool.as_str())
    }

    /// `types/<repo-id>.sock`: the socket of the repository's type service (spec 06). Whether the path is too long
    /// for a socket (and its `$TMPDIR` replacement) is the type service's decision.
    pub fn types_socket(&self, repo: &RepoId) -> PathBuf {
        self.cache.join("types").join(format!("{repo}.sock"))
    }

    /// `servers/<tool>/home/`: the home a tool's server keeps its own settings and state in.
    pub fn server_home(&self, tool: &ToolId) -> PathBuf {
        self.cache.join("servers").join(tool.as_str()).join("home")
    }

    /// `test-projects/<hash>/`: a project `forge pack test` installs, once per set of manifests.
    pub fn test_project_dir(&self, hash: &PathComponent) -> PathBuf {
        self.cache.join("test-projects").join(hash.as_str())
    }

    // ---- the state root (12 Formats, "State root")

    /// `<repo-id>/`: one repository's state.
    pub fn repo_state_dir(&self, repo: &RepoId) -> PathBuf {
        self.state.join(repo.as_str())
    }

    /// The repositories with state on this machine: the state root's directories named by a repo id.
    pub fn repos(&self) -> Vec<RepoId> {
        let names = std::fs::read_dir(&self.state).into_iter().flatten().flatten();
        let mut repos: Vec<RepoId> = names
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| RepoId::parse(&e.file_name().to_string_lossy()))
            .collect();
        repos.sort();
        repos
    }

    /// `<repo-id>/` for a repository's level, `user/` for the user level (`None`).
    fn level_state_dir(&self, repo: Option<&RepoId>) -> PathBuf {
        repo.map_or_else(|| self.state.join("user"), |r| self.repo_state_dir(r))
    }

    /// `<repo-id>/record.toml`: the machine record.
    pub fn machine_record(&self, repo: &RepoId) -> PathBuf {
        self.repo_state_dir(repo).join("record.toml")
    }

    /// `<repo-id>/memory`: what Forge observed of the repository's files, kept between commands (03.64, 03.65).
    pub fn memory_file(&self, repo: &RepoId) -> PathBuf {
        self.repo_state_dir(repo).join("memory")
    }

    /// `notes/hooks.json` of a level's state: the notes its hooks record (09 Formats, "Notes file").
    pub fn notes_file(&self, repo: Option<&RepoId>) -> PathBuf {
        self.level_state_dir(repo).join("notes").join("hooks.json")
    }

    /// `snapshot.json` of a level's state: the session plan's snapshot, what the hooks read of it (09.20).
    pub fn snapshot_file(&self, repo: Option<&RepoId>) -> PathBuf {
        self.level_state_dir(repo).join("snapshot.json")
    }

    /// `sessions/<session>/` of a level's state: one session's state.
    pub fn session_dir(&self, repo: Option<&RepoId>, session: &SessionId) -> PathBuf {
        self.level_state_dir(repo).join("sessions").join(session.as_str())
    }

    /// `verdicts.log` of a level's state: the reviewer's verdicts, one line each.
    pub fn verdicts_log(&self, repo: Option<&RepoId>) -> PathBuf {
        self.level_state_dir(repo).join("verdicts.log")
    }

    /// `<repo-id>/runs/<run>/`: one run's scratch directory (08.63).
    pub fn run_dir(&self, repo: &RepoId, run: &PathComponent) -> PathBuf {
        self.repo_state_dir(repo).join("runs").join(run.as_str())
    }

    /// `<repo-id>/rules/<rule id>/`: one rule's state directory (04.131), each segment of the id a directory.
    pub fn rule_state_dir(&self, repo: &RepoId, rule: &RuleId) -> PathBuf {
        rule.as_str().split('/').fold(self.repo_state_dir(repo).join("rules"), |d, s| d.join(s))
    }

    /// `<repo-id>/launch.json`: the launches `forge exec` keeps for the session plan (06.102).
    pub fn launches(&self, repo: &RepoId) -> PathBuf {
        self.repo_state_dir(repo).join("launch.json")
    }

    /// `<repo-id>/activation.json`: the environments `forge activate` found, with what finding them read.
    pub fn activation(&self, repo: &RepoId) -> PathBuf {
        self.repo_state_dir(repo).join("activation.json")
    }

    /// `<repo-id>/capabilities.log`: the capability selector's decisions and the agent's loads.
    pub fn capability_log(&self, repo: &RepoId) -> PathBuf {
        self.repo_state_dir(repo).join("capabilities.log")
    }

    /// `<repo-id>/<server>.log`: the log of one of the repository's servers.
    pub fn server_log(&self, repo: &RepoId, server: &PathComponent) -> PathBuf {
        self.repo_state_dir(repo).join(format!("{server}.log"))
    }

    /// `<repo-id>/<server>.supervision.json`: one server's supervision record (06.114); its lock serialises the
    /// server's starters (06.115).
    pub fn supervision_record(&self, repo: &RepoId, server: &PathComponent) -> PathBuf {
        self.repo_state_dir(repo).join(format!("{server}.supervision.json"))
    }

    /// `<repo-id>/tools/failures.json`: the repository's failure memory of pin installs (06.94).
    pub fn tool_failures(&self, repo: &RepoId) -> PathBuf {
        self.repo_state_dir(repo).join("tools").join("failures.json")
    }

    /// `facts/tool-versions.json`: what each tool executable reports (06.12), shared by every repository.
    pub fn tool_versions(&self) -> PathBuf {
        self.state.join("facts").join("tool-versions.json")
    }

    /// `facts/git-exe`: the git executable found last, shared by every repository.
    pub fn git_exe(&self) -> PathBuf {
        self.state.join("facts").join("git-exe")
    }

    /// `user/selector/consent`: the disclosure the person consented to the capability selector with (05.37).
    pub fn selector_consent(&self) -> PathBuf {
        self.state.join("user").join("selector").join("consent")
    }

    /// `user/selector/key`: the capability selector's key (05.39).
    pub fn selector_key(&self) -> PathBuf {
        self.state.join("user").join("selector").join("key")
    }

    /// `<config>/selector.yaml`: the capability selector's configuration, when there is a config root.
    pub fn selector_configuration(&self) -> Option<PathBuf> {
        self.config_root().map(|c| c.join("selector.yaml"))
    }

    /// `<config>/downloads.yaml`: where release downloads go (the release mirror), when there is a config root.
    pub fn downloads_configuration(&self) -> Option<PathBuf> {
        self.config_root().map(|c| c.join("downloads.yaml"))
    }

    /// `install.toml`: the install marker its installer writes, naming the install method.
    pub fn install_marker(&self) -> PathBuf {
        self.state.join("install.toml")
    }
}

/// Where `path` (absolute, lexically normal) is: its directory with symbolic links resolved, its own name kept, so a
/// link is placed where it is and not where it points.
pub fn placed(path: &Path) -> PathBuf {
    match (path.parent(), path.file_name()) {
        (Some(dir), Some(name)) => physically(dir).join(name),
        _ => path.to_path_buf(),
    }
}

/// `path` (absolute, lexically normal) with symbolic links resolved: its deepest existing ancestor canonicalized,
/// the rest (which does not exist yet) appended as written.
fn physically(path: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut at = path;
    loop {
        if let Ok(real) = at.canonicalize() {
            return rest.iter().rev().fold(real, |p, c| p.join(c));
        }
        match (at.parent(), at.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name.to_owned());
                at = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}
