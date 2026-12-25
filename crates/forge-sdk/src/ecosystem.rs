//! The contracts of an ecosystem's code (spec 03, `ecosystem.yaml`): `form` (one manifest entry → dependencies),
//! `lock-reader` (a lock → resolved versions), `names` (how package names compare), `modules` (what an environment
//! holds), `probe` (what an environment says of itself), `prepare` (a base-tree copy's environment) and `write-deps` (a
//! rule test's manifest). An ecosystem's `code` names the last five, one name for every kind it has. Project facts call
//! them on their hot paths, in process; which files, which keys and in which order are the ecosystem's data, never this
//! code's.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub use forge_packs::model::code::{Declared, Locked};
use serde_json::Value;

use crate::files::FileView;
use crate::ports::Ports;

/// A `form`'s code: a manifest entry as JSON (one element of a `*` key's matches at a time; a text manifest: its text)
/// → the dependencies it declares, in order (the last of a name wins within a file, 03.24).
pub type FormFn = fn(&Value) -> Vec<Declared>;

/// A lock that does not parse.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the lock does not parse: {0}")]
pub struct Unreadable(pub String);

/// A `lock-reader`'s code: a lock file's text → the packages it resolves, in order (the first of a name wins).
pub type LockReaderFn = fn(&str) -> Result<Vec<Locked>, Unreadable>;

/// A `names`' code: a package's name as its ecosystem compares it (spec 03.27).
pub type NamesFn = fn(&str) -> String;

/// A `modules`' code (spec 03.54): what an environment's package directories hold.
pub type ModulesFn = fn(&[FileView]) -> Holding;

/// What an environment's package directories hold (03.67).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Holding {
    /// The distributions installed, by their names as written.
    pub names: Vec<String>,
    /// The local folders distributions were installed from, absolute.
    pub folders: Vec<std::path::PathBuf>,
}

/// What a prepare is called with: a copy of the repository with environments of its ecosystem linked.
#[derive(Debug, Clone, Copy)]
pub struct PrepareInput<'a> {
    /// The repository, absolute.
    pub root: &'a Path,
    /// The copy, absolute.
    pub copy: &'a Path,
    /// The environments the copy links, repository-relative (and copy-relative).
    pub environments: &'a [String],
}

/// An environment variable a run in the copy sets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvVar {
    /// Its name.
    pub name: String,
    /// Its value.
    pub value: OsString,
}

/// Why a copy cannot be made isolated: its runs would read the working tree.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct NotIsolated(pub String);

/// A `prepare`'s code (spec 08.44): the variables runs in the copy set.
pub type PrepareFn = fn(&PrepareInput<'_>, &Ports<'_>) -> Result<Vec<EnvVar>, NotIsolated>;

/// What a probe is given: the path an environment way found (a directory, or an executable), absolute.
#[derive(Debug, Clone, Copy)]
pub struct ProbeInput<'a> {
    /// The path.
    pub path: &'a Path,
}

/// What a probe says of an environment (spec 03.69).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Probed {
    /// The environment's root.
    pub root: PathBuf,
    /// Its values by name (`interpreter`, `packages`, `version`), each a list of items.
    pub values: std::collections::BTreeMap<String, Vec<String>>,
}

/// How an ecosystem's `code` reads an environment: the environment at a path, `None` when the path is none.
pub type ProbeFn = fn(&ProbeInput<'_>, &Ports<'_>) -> Option<Probed>;

/// A package a rule test's project declares (a `tests.deps` entry of this ecosystem, 04.83).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestPackage {
    /// The package's name.
    pub name: String,
    /// Its version, exact.
    pub version: String,
}

/// What a `write-deps` code is called with: the packages, and the case's own files (repository-relative path →
/// text, `head` then `files`), so a manifest the case writes is extended, not replaced.
#[derive(Debug, Clone, Copy)]
pub struct WriteDepsInput<'a> {
    /// The packages to declare, in the case's order.
    pub deps: &'a [TestPackage],
    /// The case's files.
    pub files: &'a BTreeMap<String, String>,
}

/// A file a `write-deps` code writes into the test project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenFile {
    /// Repository-relative path.
    pub path: String,
    /// Its whole text.
    pub text: String,
}

/// A case's manifest that the packages cannot be added to (it does not parse, or its dependency entry has
/// another shape).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("cannot declare the test's packages: {0}")]
pub struct Unwritable(pub String);

/// A `write-deps`'s code (spec 04.83): the manifest declaring a rule test's
/// packages. The engine writes the files it returns; it never writes a manifest of its own.
pub type WriteDepsFn = fn(&WriteDepsInput<'_>) -> Result<Vec<WrittenFile>, Unwritable>;
