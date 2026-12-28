//! The contracts of an ecosystem's code (spec 03, `ecosystem.yaml`): `form` (a value of a manifest or a lock → its
//! packages), `names` (how package names compare), `versions` (what a version or a range allows), `modules` (what an
//! environment holds), `probe` (what an environment says of itself) and `prepare` (a base-tree copy's environment). An
//! ecosystem's `code` names all but the first, one name for every kind it has. Project facts call them on their hot
//! paths, in process; which files, which keys and in which order are the ecosystem's data, never this code's.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub use forge_packs::model::code::{Allowed, Written};
pub use forge_packs::model::support::EnvironmentValue;
use serde_json::Value;

use crate::files::FileView;
use crate::ports::Ports;
use crate::version::Version;

/// A `form`'s code: a value of a manifest or a lock as JSON (what one key of a `read` entry reaches; without one, the
/// file's text) → the packages it holds, as written, in order.
pub type FormFn = fn(&Value) -> Vec<Written>;

/// A `versions`' code: a version or a range as its ecosystem writes it → what it allows (spec 03.25).
pub type VersionsFn = fn(&str) -> Allowed;

/// A `names`' code: a package's name as its ecosystem compares it (spec 03.27).
pub type NamesFn = fn(&str) -> String;

/// A `modules`' code (spec 03.54): what an environment's package directories hold.
pub type ModulesFn = fn(&[FileView]) -> Holding;

/// What an environment's package directories hold (03.67).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Holding {
    /// The distributions installed.
    pub packages: Vec<Installed>,
    /// The local folders distributions were installed from, absolute.
    pub folders: Vec<std::path::PathBuf>,
}

/// A distribution an environment holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    /// Its name as written.
    pub name: String,
    /// The version it is installed at; `None` when it cannot be read.
    pub version: Option<Version>,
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

/// What a probe says of an environment (spec 03.69).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Probed {
    /// The environment's root.
    pub root: PathBuf,
    /// Its values, each a list of items.
    pub values: std::collections::BTreeMap<EnvironmentValue, Vec<String>>,
}

/// How an ecosystem's `code` reads an environment: the environment at the absolute path a way found (a directory, or
/// an executable), `None` when the path is none.
pub type ProbeFn = fn(&Path, &Ports<'_>) -> Option<Probed>;
