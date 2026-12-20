//! An ecosystem's installed packages and environment (spec 03 Formats, `ecosystems.<id>.installed` and
//! `.environment`): the file format and the model are one type.

use forge_core::version::Version;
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

/// What an installed manifest says of a package (06.15).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestSays {
    /// It is another package's (or does not parse, so names none).
    Other,
    /// It is the package's, at this version.
    Version(Version),
    /// It is the package's, its version unreadable.
    Unreadable,
}

impl Installed {
    /// What an installed manifest's text says of the package `name` (06.15): another package's, or the package's
    /// with its version (`1.2` → `1.2.0`) or with one that cannot be read.
    pub fn read(&self, text: &str, name: &str) -> ManifestSays {
        let Ok(doc) = self.format.parse(text) else { return ManifestSays::Other };
        let at = |key: &str| doc.get(key).and_then(serde_json::Value::as_str);
        if at(&self.name) != Some(name) {
            return ManifestSays::Other;
        }
        at(&self.version).and_then(Version::read).map_or(ManifestSays::Unreadable, ManifestSays::Version)
    }
}

/// The project's installed environment of an ecosystem (`environment`, spec 03.66–03.69).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Environment {
    /// The ecosystem's own lookup: tried where no manager's entry applies, or one says `otherwise: default`.
    #[serde(default)]
    pub find: Vec<Way>,
    /// A path its own lookup finds is the unit's environment only where the unit's project, or one of the
    /// packages it declares, is installed in it (03.67); the next way is tried otherwise.
    #[serde(default)]
    pub holds_project: bool,
    /// Its executables' directory, under its root (`.bin`, `bin`).
    pub bin: String,
    /// The `probe` code that turns the path a way found into the root and its values (resolved on the ecosystem).
    pub probe: Option<String>,
    /// How a base tree copy takes it (08.44).
    pub base: Base,
    /// How it is activated in the agent's shell (03.71); never, without.
    #[serde(default)]
    pub activate: Option<Activate>,
}

/// An environment's activation (03.71): its root's `bin` first on `PATH` and `var` naming the root, for a root
/// holding the file `holds`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Activate {
    /// The variable naming the activated root (`VIRTUAL_ENV`).
    pub var: String,
    /// The file a root holds when it can be activated (`pyvenv.cfg`).
    pub holds: String,
}

impl Environment {
    /// The directory its first `dir` way names by a name, not a pattern (`node_modules`): where a unit above
    /// holds packages hoisted from the unit.
    pub fn default_dir(&self) -> Option<&str> {
        self.find.iter().find_map(|w| match w {
            Way::Dir { path, .. } if !forge_core::glob::has_wildcard(path) => Some(path.as_str()),
            _ => None,
        })
    }
}

/// What installs a rule test project's packages (04.83).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Install {
    /// The command, its first word a tool Forge pins.
    #[schemars(length(min = 1))]
    pub run: Vec<String>,
    /// The directory it makes the environment in, relative to the project (`.venv`, `node_modules`).
    pub into: String,
}

/// One way of finding an environment (spec 03.67).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Way {
    /// The directory a variable names.
    Var {
        /// The variable.
        name: String,
    },
    /// A directory in the unit or the nearest unit above it.
    Dir {
        /// Its path, relative to the unit.
        path: String,
        /// A file or folder it must hold; a pattern, any entry it matches (hidden ones only written with their `.`).
        holds: Option<String>,
    },
    /// The path written on a file's first line.
    File {
        /// The file, relative to the unit.
        path: String,
    },
    /// The path a command prints, kept across runs with its inputs (03.68).
    Ask {
        /// The command.
        #[schemars(length(min = 1))]
        run: Vec<String>,
        /// What its answer depends on.
        #[serde(default)]
        inputs: AskInputs,
    },
}

/// What an environment entry does when none of its ways finds one (spec 03.66).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Otherwise {
    /// No environment.
    #[default]
    None,
    /// The ecosystem's own lookup.
    Default,
}

/// What an `ask` answer depends on (spec 03.68).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AskInputs {
    /// Files of the unit and the units above it.
    #[serde(default)]
    pub files: Vec<String>,
    /// Files of the machine (`~`, `{config_dir}`).
    #[serde(default)]
    pub machine: Vec<String>,
    /// Variables (`NAME*`: every variable it starts).
    #[serde(default)]
    pub vars: Vec<String>,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_installed_manifest_is_another_packages_or_the_packages_with_or_without_a_version() {
        let installed = Installed {
            manifest: "package.json".into(),
            format: DataFormat::Json,
            name: "name".into(),
            version: "version".into(),
        };
        let says = |text: &str| installed.read(text, "typescript");
        assert_eq!(says(r#"{"name": "app", "version": "1.0.0"}"#), ManifestSays::Other);
        assert_eq!(says("not json"), ManifestSays::Other);
        assert_eq!(
            says(r#"{"name": "typescript", "version": "5.4"}"#),
            ManifestSays::Version(Version::read("5.4.0").expect("a version"))
        );
        assert_eq!(says(r#"{"name": "typescript", "version": "next"}"#), ManifestSays::Unreadable);
        assert_eq!(says(r#"{"name": "typescript"}"#), ManifestSays::Unreadable);
    }
}
