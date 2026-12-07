//! An ecosystem's installed packages and environment (spec 03 Formats, `ecosystems.<id>.installed` and
//! `.environment`): the file format and the model are one type.

use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::Deserialize;

use crate::model::values::DataFormat;

/// How an installed package's manifest names it and gives its version (`installed`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Installed {
    /// The manifest's file name in the package's directory.
    pub manifest: String,
    /// How it parses.
    pub format: DataFormat,
    /// The key holding the package's name.
    pub name: String,
    /// The key holding its version.
    pub version: String,
}

impl Installed {
    /// The version an installed manifest's text gives, when the manifest names the package `name` (06.15).
    pub fn version(&self, text: &str, name: &str) -> Option<String> {
        let doc = self.format.parse(text).ok()?;
        let at = |key: &str| doc.get(key).and_then(serde_json::Value::as_str);
        (at(&self.name) == Some(name)).then(|| at(&self.version)).flatten().map(str::to_owned)
    }
}

/// The project's installed environment of an ecosystem (`environment`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Environment {
    /// Its directory, in a unit (`node_modules`, `.venv`).
    pub dir: String,
    /// Its executables' directory, in it (`.bin`, `bin`).
    pub bin: String,
    /// A file that makes a directory one (`pyvenv.cfg`).
    pub marker: Option<String>,
    /// The interpreter it runs its packages with.
    pub runtime: Option<Runtime>,
    /// How a base tree copy takes it (08.44).
    pub base: Base,
}

impl Environment {
    /// Its directory in the directory `dir` of the checkout at `root`.
    pub fn prefix(&self, root: &Path, dir: &str) -> PathBuf {
        root.join(dir).join(&self.dir)
    }

    /// Its executables' directory in the directory `dir` of the checkout at `root`.
    pub fn bins(&self, root: &Path, dir: &str) -> PathBuf {
        self.prefix(root, dir).join(&self.bin)
    }

    /// Whether `prefix` is one: a directory, holding its marker when it has one.
    pub fn is_at(&self, prefix: &Path) -> bool {
        prefix.is_dir() && self.marker.as_ref().is_none_or(|m| prefix.join(m).is_file())
    }
}

/// An environment's interpreter (`runtime`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Runtime {
    /// The interpreter's name in the environment's `bin`.
    pub exe: String,
    /// The version assumed when no package directory gives one.
    pub version: String,
    /// The package directory under the environment (`lib/python{version}/site-packages`).
    pub packages: String,
}

/// How a base tree copy takes an environment (`as`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum BaseAs {
    /// Linked whole, then readied by its `prepare` code.
    Link,
    /// Rebuilt from links to its packages.
    Packages,
}

/// An environment's `base`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Base {
    /// How it is taken.
    #[serde(rename = "as")]
    pub as_: BaseAs,
    /// The `prepare` code that readies a linked one (resolved on the ecosystem as `prepare`).
    pub prepare: Option<String>,
}
