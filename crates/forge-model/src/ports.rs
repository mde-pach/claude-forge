//! What forge-model reads from outside, as ports the caller builds once (at the edge, with the World) and passes in:
//!
//! - [`ReadFile`]: the bytes of a repository file. Every plan-time read of file content goes through it, once per
//!   file per command ([`crate::RepoFiles`] keeps what it read).
//! - [`Machine`]: what run atoms read from this machine (environment variables, files git ignores). Only run-time
//!   evaluation is given one; plan-time evaluation has none to read.
//! - [`EcosystemCode`]: the pack extensions that read manifests, locks and package names (`form`, `lock-reader`,
//!   `names`). They live above this layer; the pack host calls the function each [`CodeRef`] names.
//! - [`ToolConfigs`]: the tool table's answer to whether a tool is configured for a unit. The tool table
//!   (forge-tools) lives above this layer; the plan asks it when it decides which `tool` enforcements are in effect.
//!
//! [`WorkTree`] and [`ThisMachine`] are the real implementations over a checkout's directory and this machine.

use forge_core::fs::Identity;
use forge_core::ids::EcosystemId;
use forge_core::version::Version;
use forge_core::world::env::Env;
use forge_core::world::git::GitRepo;
use forge_packs::CodeRef;
use forge_packs::model::code::{Declared, Locked, kind};
use serde_json::Value;

/// Reads repository files (spec 03: the files git lists, plus untracked files it does not ignore).
pub trait ReadFile: Send + Sync {
    /// The bytes of the file at `path` (repository-relative, `/`-separated); `None` when it does not exist or
    /// cannot be read.
    fn read(&self, path: &str) -> Option<Vec<u8>>;

    /// Whether there is a file at `path`.
    fn exists(&self, path: &str) -> bool {
        self.read(path).is_some()
    }

    /// What the file system says of the file at `path` without reading it (03.65); `None` when it does not exist or
    /// the reader has no such answer, and then nothing observed of it is kept.
    fn identity(&self, _path: &str) -> Option<Identity> {
        None
    }

    /// Whether `path` (repository-relative, or absolute) is a symbolic link now.
    fn is_link(&self, _path: &str) -> bool {
        false
    }

    /// Whether git ignores `path`, a file being there or not (03.14): never a tracked one.
    fn ignores(&self, _path: &str) -> bool {
        false
    }
}

/// The files of a checkout, read from its directory.
#[derive(Debug, Clone)]
pub struct WorkTree {
    repo: GitRepo,
}

impl WorkTree {
    /// The checkout of `repo`.
    pub fn new(repo: GitRepo) -> WorkTree {
        WorkTree { repo }
    }
}

impl ReadFile for WorkTree {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(self.repo.root().join(path)).ok()
    }

    fn exists(&self, path: &str) -> bool {
        self.repo.root().join(path).is_file()
    }

    fn identity(&self, path: &str) -> Option<Identity> {
        Identity::of(&self.repo.root().join(path))
    }

    fn is_link(&self, path: &str) -> bool {
        self.repo.root().join(path).is_symlink()
    }

    fn ignores(&self, path: &str) -> bool {
        self.repo.not_ignored(vec![path.to_owned()]).is_empty()
    }
}

/// Whether a tool is configured for a unit (06.20, 04.47): forge-tools' answer, asked through this port.
pub trait ToolConfigs {
    /// Whether `tool` counts as configured for the unit at `unit_dir` (repository-relative, `""` at the root).
    fn configured(&self, tool: &forge_core::ids::ToolId, unit_dir: &str) -> bool;
    /// Whether the project configures `tool` for the unit at `unit_dir`: a config location of it is found there or
    /// in a directory above (06.56), Forge's own layer aside.
    fn project_configures(&self, tool: &forge_core::ids::ToolId, unit_dir: &str) -> bool;
}

/// A plan built without the tool table (examples, the user level): every tool counts as configured.
#[derive(Debug, Clone, Copy, Default)]
pub struct EveryToolConfigured;

impl ToolConfigs for EveryToolConfigured {
    fn configured(&self, _: &forge_core::ids::ToolId, _: &str) -> bool {
        true
    }

    fn project_configures(&self, _: &forge_core::ids::ToolId, _: &str) -> bool {
        true
    }
}

/// What this machine has of a package (the `installed` atom).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstalledHere {
    /// Not known yet, while the environments are found.
    Unknown,
    /// Not installed, or at a version that cannot be read.
    Absent,
    /// Installed, at a version.
    At(Version),
}

/// What run atoms read on this machine (spec 03: `env`, `git_ignored` files).
pub trait Machine {
    /// The value of an environment variable, as the process was started with it.
    fn env(&self, var: &str) -> Option<String>;

    /// The bytes of a file of the checkout, whether git ignores it or not (`git_ignored`); `path` is
    /// repository-relative.
    fn read_local(&self, path: &str) -> Option<Vec<u8>>;

    /// Whether the unit at `unit` (repository-relative) has an environment of `ecosystem` here (03.66, the
    /// `environment` atom); `None` where this machine's environments are not known yet (while they are found).
    fn environment(&self, _unit: &str, _ecosystem: &str) -> Option<bool> {
        None
    }

    /// What the environment of the unit at `unit` has of the package `name` of `ecosystem` (the `installed` atom).
    fn installed(&self, _unit: &str, _ecosystem: &EcosystemId, _name: &str) -> InstalledHere {
        InstalledHere::Unknown
    }
}

/// This machine: its environment snapshot and the checkout's directory.
#[derive(Debug, Clone, Copy)]
pub struct ThisMachine<'a> {
    env: &'a Env,
    root: &'a std::path::Path,
}

impl<'a> ThisMachine<'a> {
    /// The machine as `env` saw it, with the checkout at `root`.
    pub fn new(env: &'a Env, root: &'a std::path::Path) -> ThisMachine<'a> {
        ThisMachine { env, root }
    }
}

impl Machine for ThisMachine<'_> {
    fn env(&self, var: &str) -> Option<String> {
        self.env.get(var).map(str::to_owned)
    }

    fn read_local(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(self.root.join(path)).ok()
    }
}

/// Pack code that failed on its input: the manifest or lock is not what it reads.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct CodeFailure {
    /// Why.
    pub message: String,
}

/// The ecosystem code (spec 02 code kinds `form`, `lock-reader`, `names`), implemented by the pack host
/// (forge-project).
pub trait EcosystemCode: Sync {
    /// Reads with a `form` the value at one key of a parsed manifest (a text manifest: its text, whole).
    fn read_form(&self, form: &CodeRef<kind::Form>, entry: &Value) -> Result<Vec<Declared>, CodeFailure>;

    /// Reads a lock file's resolved versions with a `lock-reader`.
    fn read_lock(&self, reader: &CodeRef<kind::LockReader>, text: &str) -> Result<Vec<Locked>, CodeFailure>;

    /// Normalises a package name with an ecosystem's `names` code, for comparison (03.27).
    fn normalise(&self, names: &CodeRef<kind::Names>, name: &str) -> String;
}
