//! What the guard reads of the project and the machine, given by the caller. The deciders are pure functions of
//! the parsed line, the command models and these answers; the caller decides where the answers come from (the
//! file system, a session's cache, a test's fixture).

use std::path::{Path, PathBuf};

use forge_core::ids::RoleName;
use forge_packs::ids::FactName;

/// The tracked paths that had uncommitted changes when the turn opened, untracked paths aside (spec 04.115).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnChanges {
    /// No turn snapshot, or it cannot be read.
    Unknown,
    /// These repository-relative paths.
    Known(Vec<String>),
}

/// The lookups the deciders and call matchers make. Implemented by the caller.
pub trait Surroundings {
    /// The value of a fact at the repository root (`python.pm` → `uv`), when it has one.
    fn fact(&self, name: &FactName) -> Option<String>;

    /// Whether `path` exists (a symbolic link counts); by default, on the file system.
    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    /// Whether `path` is an executable file (an execute bit set); by default, on the file system.
    fn is_executable(&self, path: &Path) -> bool {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }

    /// The paths with uncommitted changes from before the turn.
    fn turn_changes(&self) -> TurnChanges;

    /// Whether the repository-relative `path` has `role` here.
    fn has_role(&self, path: &str, role: &RoleName) -> bool;

    /// Whether `role` holds no file here (a call matcher made only of such roles matches nothing, 04.123).
    fn role_is_empty(&self, role: &RoleName) -> bool;
}

/// Where a call is judged.
#[derive(Clone, Copy)]
pub struct Context<'a> {
    /// The repository root (absolute); outside a repository, the directory the session runs in.
    pub root: &'a Path,
    /// The directory the call is made from (absolute).
    pub cwd: &'a Path,
    /// The home directory, when known (`~`, `$HOME`).
    pub home: Option<&'a Path>,
    /// The lookups.
    pub world: &'a dyn Surroundings,
}

impl Context<'_> {
    /// Whether `p` (absolute, normalised) is the root or below it.
    pub(crate) fn in_repo(&self, p: &Path) -> bool {
        p.starts_with(self.root)
    }

    /// `p` relative to the root, for messages.
    pub(crate) fn shown(&self, p: &Path) -> String {
        match p.strip_prefix(self.root) {
            Ok(r) if r.as_os_str().is_empty() => "the repository root".into(),
            Ok(r) => r.display().to_string(),
            Err(_) => p.display().to_string(),
        }
    }

    /// `path` as written, from `cwd`: absolute, `~/` expanded, normalised.
    pub(crate) fn absolute(&self, path: &str) -> PathBuf {
        forge_core::relpath::resolve(path, Some(self.cwd), self.home)
            .unwrap_or_else(|| forge_core::relpath::normalize_lexically(&self.cwd.join(path)))
    }
}
