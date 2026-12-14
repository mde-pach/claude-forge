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
//! - [`RepoMemory`]: where what Forge observed of the files is kept between commands (03.64, 03.65).
//!
//! [`WorkTree`], [`ThisMachine`] and [`MemoryFile`] are the real implementations over a checkout's directory and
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

    /// What the file system says of the file at `path` without reading it (03.65); `None` when it does not exist or
    /// the reader has no such answer, and then nothing observed of it is kept.
    fn identity(&self, _path: &str) -> Option<crate::Identity> {
        None
    }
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

    fn identity(&self, path: &str) -> Option<crate::Identity> {
        let m = std::fs::metadata(self.root.join(path)).ok().filter(std::fs::Metadata::is_file)?;
        let ns = |t: std::io::Result<std::time::SystemTime>| {
            t.ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX))
        };
        #[cfg(unix)]
        let (changed_ns, inode, mode) = {
            use std::os::unix::fs::MetadataExt;
            let changed =
                u64::try_from(m.ctime()).unwrap_or(0) * 1_000_000_000 + u64::try_from(m.ctime_nsec()).unwrap_or(0);
            (changed, m.ino(), m.mode())
        };
        #[cfg(not(unix))]
        let (changed_ns, inode, mode) = (ns(m.created()), 0, 0);
        Some(crate::Identity { len: m.len(), modified_ns: ns(m.modified()), changed_ns, inode, mode })
    }
}

/// Where what Forge observed of the repository's files is kept between commands (03.64, 03.65): the bytes of the
/// last memory, written whole.
pub trait RepoMemory: Send + Sync {
    /// What was kept last, if anything, with when it was written (nanoseconds since the epoch, by the clock that
    /// stamps the repository's files).
    fn recall(&self) -> Option<(Vec<u8>, u64)>;
    /// Keeps `bytes` in place of what was kept. Keeping is best effort: a failure costs the next command a read,
    /// never a wrong answer.
    fn keep(&self, bytes: &[u8]);
}

/// The memory kept in a file of Forge's state.
#[derive(Debug, Clone)]
pub struct MemoryFile {
    path: PathBuf,
}

impl MemoryFile {
    /// The memory kept at `path`.
    pub fn new(path: impl Into<PathBuf>) -> MemoryFile {
        MemoryFile { path: path.into() }
    }
}

impl RepoMemory for MemoryFile {
    fn recall(&self) -> Option<(Vec<u8>, u64)> {
        let bytes = std::fs::read(&self.path).ok()?;
        let modified = std::fs::metadata(&self.path).and_then(|m| m.modified()).ok()?;
        let ns = modified.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
        Some((bytes, u64::try_from(ns).unwrap_or(u64::MAX)))
    }

    fn keep(&self, bytes: &[u8]) {
        // Written aside then renamed: a concurrent command reads the old memory or the new one, never half of one.
        let Some(dir) = self.path.parent() else { return };
        let aside = dir.join(format!(".memory.{}", std::process::id()));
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

/// What run atoms read on this machine (spec 03: `env`, `local_file`).
pub trait Machine {
    /// The value of an environment variable, as the process was started with it.
    fn env(&self, var: &str) -> Option<String>;

    /// The bytes of a file of the checkout, whether git ignores it or not (`local_file`); `path` is
    /// repository-relative.
    fn read_local(&self, path: &str) -> Option<Vec<u8>>;

    /// Whether the unit at `unit` (repository-relative) has an environment of `ecosystem` here (03.66, the
    /// `environment` atom); `None` where this machine's environments are not known yet (while they are found).
    fn environment(&self, _unit: &str, _ecosystem: &str) -> Option<bool> {
        None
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
    /// The range it declares, when it declares one (06.158).
    pub range: Option<forge_core::version::VersionRange>,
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
