//! The contracts of an ecosystem's code (spec 03, `ecosystem.yaml`): `form` (one manifest entry → dependencies),
//! `lock-reader` (a lock → resolved versions), `names` (how package names compare), `modules` (what an installed
//! distribution provides) and `prepare` (a base-tree copy's environment). Project facts call them on their hot
//! paths, in process; which files, which keys and in which order are the ecosystem's data, never this code's.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::files::FileView;
use crate::ports::Ports;
use crate::version::DepVersion;

/// Where the entry a form reads was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAt {
    /// At a named key (`dependencies`): the entry itself.
    Exact,
    /// At a `*` key (`project.optional-dependencies.*`): a list, one element per matched key.
    Star,
}

/// What a form reads.
#[derive(Debug, Clone, Copy)]
pub struct FormInput<'a> {
    /// The manifest entry, as JSON.
    pub value: &'a Value,
    /// How its key matched.
    pub at: KeyAt,
}

/// A dependency a manifest declares.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Declared {
    /// The name as written; project facts normalise it with the ecosystem's `names`.
    pub name: String,
    /// The lowest version the declaration admits.
    pub version: DepVersion,
}

/// A package manager a manifest pins (spec 03.29).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin {
    /// The manager's name.
    pub name: String,
    /// The version as written (`9.1.0` of `pnpm@9.1.0+sha…`).
    pub written: String,
    /// The version as a dependency's: the lowest it admits.
    pub version: DepVersion,
}

/// What a form read of one entry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormRead {
    /// The dependencies, in order (the last of a name wins within a file, 03.24).
    pub deps: Vec<Declared>,
    /// The package manager the entry pins, for a `pin` form that found one.
    pub pin: Option<Pin>,
}

/// A `form`'s code.
pub type FormFn = fn(&FormInput<'_>) -> FormRead;

/// A package a lock resolves at top level.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Locked {
    /// The name as written.
    pub name: String,
    /// The version it resolves.
    pub version: DepVersion,
}

/// A lock that does not parse.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the lock does not parse: {0}")]
pub struct Unreadable(pub String);

/// A `lock-reader`'s code: a lock file's text → the packages it resolves, in order (the first of a name wins).
pub type LockReaderFn = fn(&str) -> Result<Vec<Locked>, Unreadable>;

/// How an ecosystem installs packages on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallLayout {
    /// Each package in a directory of its name.
    Flat,
    /// A scoped package in its scope's directory (`node_modules/@scope/name`).
    Scoped,
}

/// A `names` code: how an ecosystem's package names compare (spec 03.27).
#[derive(Debug, Clone, Copy)]
pub struct NamesCode {
    /// The name as it compares.
    pub normalise: fn(&str) -> String,
    /// The prefix a wildcard name stands for (`@scope/*` → `@scope/`), where names have scopes.
    pub wildcard: fn(&str) -> Option<&str>,
    /// How packages are installed.
    pub layout: InstallLayout,
}

impl NamesCode {
    /// Names compare as written: an ecosystem without `names`.
    pub const AS_WRITTEN: NamesCode =
        NamesCode { normalise: str::to_owned, wildcard: |_| None, layout: InstallLayout::Flat };

    /// The name as it compares.
    pub fn normalise(&self, name: &str) -> String {
        (self.normalise)(name)
    }

    /// The prefix a wildcard name stands for.
    pub fn wildcard<'a>(&self, name: &'a str) -> Option<&'a str> {
        (self.wildcard)(name)
    }
}

/// Distributions whose modules are not their name: the ecosystem's `import_names`.
pub type ImportNames = BTreeMap<String, Vec<String>>;

/// Installed distributions (normalised by the ecosystem's names) → the modules each provides.
pub type InstalledModules = BTreeMap<String, BTreeSet<String>>;

/// A `modules` code (spec 03, an ecosystem's `modules`).
#[derive(Debug, Clone, Copy)]
pub struct ModulesCode {
    /// The modules of the distributions installed in an environment's package directories, their names
    /// normalised by the ecosystem's names code.
    pub installed: fn(&[FileView], &NamesCode) -> InstalledModules,
    /// The modules a distribution provides by its name alone (not installed), the ecosystem's `import_names`
    /// first.
    pub guess: fn(&str, &ImportNames) -> Vec<String>,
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

/// A `prepare`'s code (an environment's `base.prepare`): the variables runs in the copy set.
pub type PrepareFn = fn(&PrepareInput<'_>, &Ports<'_>) -> Result<Vec<EnvVar>, NotIsolated>;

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

/// A `write-deps`'s code (an ecosystem's `write_deps`, resolution 156): the manifest declaring a rule test's
/// packages. The engine writes the files it returns; it never writes a manifest of its own.
pub type WriteDepsFn = fn(&WriteDepsInput<'_>) -> Result<Vec<WrittenFile>, Unwritable>;

// ---------------------------------------------------------------------------------------------------------------
// forge-model's ecosystem port (resolution 163): the project facts call the registry's `form`, `lock-reader` and
// `names` code through it, with no adapter in between.

fn declared(v: &DepVersion) -> forge_model::ports::Declared {
    match v {
        DepVersion::Known(v) => forge_model::ports::Declared::Exact(v.clone()),
        DepVersion::Unknown => forge_model::ports::Declared::Unreadable,
    }
}

impl forge_model::EcosystemCode for crate::Registry {
    fn read_form(
        &self,
        form: &forge_packs::CodeRef<forge_packs::model::code::kind::Form>,
        input: forge_model::ports::FormInput<'_>,
    ) -> Result<Vec<forge_model::ports::FormEntry>, forge_model::ports::CodeFailure> {
        use forge_model::ports::{FormEntry, FormInput as Read};
        let code = self.get(form).map_err(|e| forge_model::ports::CodeFailure { message: e.to_string() })?;
        let text;
        let value = match input {
            Read::Value(v) => v,
            Read::Text(t) => {
                text = Value::String(t.to_owned());
                &text
            }
        };
        let read = code(&FormInput { value, at: KeyAt::Exact });
        let mut out: Vec<FormEntry> = read
            .deps
            .iter()
            .map(|d| FormEntry::Dependency { name: d.name.clone(), version: declared(&d.version) })
            .collect();
        if let Some(pin) = read.pin {
            out.push(FormEntry::Pin { manager: pin.name, version: declared(&pin.version) });
        }
        Ok(out)
    }

    fn read_lock(
        &self,
        reader: &forge_packs::CodeRef<forge_packs::model::code::kind::LockReader>,
        text: &str,
    ) -> Result<Vec<forge_model::ports::Locked>, forge_model::ports::CodeFailure> {
        let failure = |message: String| forge_model::ports::CodeFailure { message };
        let code = self.get(reader).map_err(|e| failure(e.to_string()))?;
        let locked = code(text).map_err(|e| failure(e.to_string()))?;
        Ok(locked
            .into_iter()
            .filter_map(|l| match l.version {
                DepVersion::Known(v) => Some(forge_model::ports::Locked { name: l.name, version: v.to_string() }),
                DepVersion::Unknown => None,
            })
            .collect())
    }

    fn normalise(&self, names: &forge_packs::CodeRef<forge_packs::model::code::kind::Names>, name: &str) -> String {
        self.get(names).map_or_else(|_| name.to_owned(), |code| code.normalise(name))
    }
}
