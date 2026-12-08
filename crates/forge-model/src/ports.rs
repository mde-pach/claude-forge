//! What forge-model reads from outside, as ports the caller builds once (at the edge, with the World) and passes in:
//!
//! - [`ReadFile`]: the bytes of a repository file. Every plan-time read of file content goes through it, once per
//!   file per command ([`crate::RepoFiles`] keeps what it read).
//! - [`Machine`]: what run atoms read from this machine (environment variables, files git ignores). Only run-time
//!   evaluation is given one; plan-time evaluation has none to read.
//! - [`EcosystemCode`]: the pack extensions that read manifests, locks and package names (`form`, `lock-reader`,
//!   `names`). They live above this layer; the composition root maps each [`CodeRef`] to its function.
//! - [`ToolConfigs`]: the tool table's answer to whether a tool is configured for a unit. The tool table
//!   (forge-tools) lives above this layer; the plan asks it when it decides which `tool` enforcements are in effect.
//!
//! - [`RoleMemory`]: where the files' roles are kept between commands (03.48).
//!
//! [`WorkTree`], [`ThisMachine`] and [`RoleFile`] are the real implementations over a checkout's directory and
//! Forge's state.

use std::path::PathBuf;

use forge_core::version::{Version, VersionRange};
use forge_core::world::env::Env;
use forge_packs::CodeRef;
use forge_packs::model::code::kind;
use serde_json::Value;

/// Reads repository files (spec 03: the files git lists, plus untracked files it does not ignore).
pub trait ReadFile: Send + Sync {
    /// The bytes of the file at `path` (repository-relative, `/`-separated); `None` when it does not exist or
    /// cannot be read.
    fn read(&self, path: &str) -> Option<Vec<u8>>;
}

/// The files of a checkout, read from its directory.
#[derive(Debug, Clone)]
pub struct WorkTree {
    root: PathBuf,
}

impl WorkTree {
    /// The checkout whose root directory is `root`.
    pub fn new(root: impl Into<PathBuf>) -> WorkTree {
        WorkTree { root: root.into() }
    }
}

impl ReadFile for WorkTree {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(self.root.join(path)).ok()
    }
}

/// Where the files' roles are kept between commands (03.48): the bytes of the last index, written whole.
pub trait RoleMemory {
    /// What was kept last, if anything.
    fn recall(&self) -> Option<Vec<u8>>;
    /// Keeps `bytes` in place of what was kept. Keeping is best effort: a failure costs the next command a full
    /// match, never a wrong answer.
    fn keep(&self, bytes: &[u8]);
}

/// Nothing kept: every command matches every file (the user level, a catalogue's sample repository).
#[derive(Debug, Clone, Copy, Default)]
pub struct NoRoleMemory;

impl RoleMemory for NoRoleMemory {
    fn recall(&self) -> Option<Vec<u8>> {
        None
    }

    fn keep(&self, _: &[u8]) {}
}

/// Roles kept in a file of Forge's state.
#[derive(Debug, Clone)]
pub struct RoleFile {
    path: PathBuf,
}

impl RoleFile {
    /// The memory kept at `path`.
    pub fn new(path: impl Into<PathBuf>) -> RoleFile {
        RoleFile { path: path.into() }
    }
}

impl RoleMemory for RoleFile {
    fn recall(&self) -> Option<Vec<u8>> {
        std::fs::read(&self.path).ok()
    }

    fn keep(&self, bytes: &[u8]) {
        // Written aside then renamed: a concurrent command reads the old index or the new one, never half of one.
        let Some(dir) = self.path.parent() else { return };
        let aside = dir.join(format!(".roles.{}", std::process::id()));
        let written = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&aside, bytes));
        if written.and_then(|()| std::fs::rename(&aside, &self.path)).is_err() {
            let _ = std::fs::remove_file(&aside);
        }
    }
}

/// Whether a tool is configured for a unit (06.20, 04.47): forge-tools' answer, asked through this port.
pub trait ToolConfigs {
    /// Whether `tool` counts as configured for the unit at `unit_dir` (repository-relative, `""` at the root).
    fn configured(&self, tool: &forge_core::ids::ToolId, unit_dir: &str) -> bool;
}

/// A plan built without the tool table (examples, the user level): every tool counts as configured.
#[derive(Debug, Clone, Copy, Default)]
pub struct EveryToolConfigured;

impl ToolConfigs for EveryToolConfigured {
    fn configured(&self, _: &forge_core::ids::ToolId, _: &str) -> bool {
        true
    }
}

/// What run atoms read on this machine (spec 03: `env`, `local_file`).
pub trait Machine {
    /// The value of an environment variable, as the process was started with it.
    fn env(&self, var: &str) -> Option<String>;

    /// The bytes of a file of the checkout, whether git ignores it or not (`local_file`); `path` is
    /// repository-relative.
    fn read_local(&self, path: &str) -> Option<Vec<u8>>;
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

/// What a `form` is given to read: the value at one key of a parsed manifest, or a text manifest whole.
#[derive(Debug, Clone, Copy)]
pub enum FormInput<'a> {
    /// The value at the key (`project.dependencies`, an entry of `dependency-groups.*`).
    Value(&'a Value),
    /// The manifest's text (a requirements file).
    Text(&'a str),
}

/// The version a declaration gives, as the ecosystem's code reads its specifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Declared {
    /// A range; with no lock, the dependency's version is the lowest it allows (03.25).
    Range(VersionRange),
    /// One exact version.
    Exact(Version),
    /// A specifier that names no version (`workspace:*`, a URL, a path): it satisfies every range (03.26).
    Unreadable,
}

impl std::fmt::Display for Declared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Declared::Range(r) => r.fmt(f),
            Declared::Exact(v) => v.fmt(f),
            Declared::Unreadable => f.write_str("an unreadable version"),
        }
    }
}

/// A dependency a `form` read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormEntry {
    /// The package name as written.
    pub name: String,
    /// Its version.
    pub version: Declared,
}

/// One package a lock resolves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Locked {
    /// The package name as the lock writes it.
    pub name: String,
    /// The resolved version as the lock writes it.
    pub version: String,
}

/// Pack code that failed on its input: the manifest or lock is not what it reads.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct CodeFailure {
    /// Why.
    pub message: String,
}

/// The ecosystem code (spec 02 code kinds `form`, `lock-reader`, `names`), implemented by the composition root
/// over the pack-code registries.
pub trait EcosystemCode: Sync {
    /// Reads one manifest entry with a `form`.
    fn read_form(&self, form: &CodeRef<kind::Form>, input: FormInput<'_>) -> Result<Vec<FormEntry>, CodeFailure>;

    /// Reads a lock file's resolved versions with a `lock-reader`.
    fn read_lock(&self, reader: &CodeRef<kind::LockReader>, text: &str) -> Result<Vec<Locked>, CodeFailure>;

    /// Normalises a package name with an ecosystem's `names` code, for comparison (03.27).
    fn normalise(&self, names: &CodeRef<kind::Names>, name: &str) -> String;
}
