//! An ecosystem's installed environment (spec 03 Formats, `ecosystems.<id>.environment`) and the ways it is found
//! (`find`): the file format and the model are one type.

use std::collections::BTreeMap;

use forge_core::glob::Glob;
use forge_core::version::Version;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};

use crate::fields::OneOrMany;
use crate::model::reading::PackageRead;
use crate::model::support::{Asked, variable};
use crate::model::values::DataFormat;
use forge_core::holes;

/// The manifest an installed package carries in its directory (`environment.package_manifest`): a file whose `name` and
/// `version` keys are the package's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageManifest {
    /// Its file name.
    pub file: String,
    /// How it parses: the format of its name (03.59).
    pub format: DataFormat,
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

impl PackageManifest {
    /// The version an installed manifest's text gives; `None` when it cannot be read.
    pub fn version(&self, text: &str) -> Option<Version> {
        self.format.parse(text).ok()?.get("version").and_then(serde_json::Value::as_str).and_then(Version::read)
    }

    /// What an installed manifest's text says of the package `name` (06.15): another package's, or the package's
    /// with its version (`1.2` → `1.2.0`) or with one that cannot be read.
    pub fn read(&self, text: &str, name: &str) -> ManifestSays {
        let Ok(doc) = self.format.parse(text) else { return ManifestSays::Other };
        let at = |key: &str| doc.get(key).and_then(serde_json::Value::as_str);
        if at("name") != Some(name) {
            return ManifestSays::Other;
        }
        self.version(text).map_or(ManifestSays::Unreadable, ManifestSays::Version)
    }
}

/// Where a project's packages are installed (`environment`, spec 03.66–03.71).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Environment {
    /// The ways to find it, in order: where the unit's manager has no `environment` that applies, or says `default`. Where
    /// the ecosystem's code lists what an environment holds, a path counts only when the unit's project, or a package it
    /// declares, is installed in it (03.67).
    #[serde(default)]
    pub find: Vec<Way>,
    /// What makes a folder an environment, whatever way finds it: it holds one of these files or folders (`pyvenv.cfg`); a
    /// pattern, any entry it matches (hidden ones only written with their `.`). Left out, any folder is one.
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    pub holds: Vec<Glob>,
    /// The folder of a project that installing fills (`.venv`, `node_modules`).
    pub folder: Option<String>,
    /// The folder of its programs, which are the project's own (`.bin`, `bin`); left out, it has none.
    pub bin: Option<String>,
    /// What says the version of an installed package, which goes through `ranges` as a lock's does.
    pub(crate) package_manifest: Option<WrittenManifest>,
    /// An environment that holds this file is activated in the agent's shell: its programs come first and this variable
    /// names it (`pyvenv.cfg: $VIRTUAL_ENV`).
    #[serde(default, deserialize_with = "activation")]
    #[schemars(with = "Option<BTreeMap<String, String>>", extend("minProperties" = 1, "maxProperties" = 1))]
    pub activate: Option<Activation>,
}

/// What says the version of an installed package, as written.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
#[schemars(untagged)]
pub(crate) enum WrittenManifest {
    /// A file in the folder that has the package's name, with the keys `name` and `version` (`package.json`). Only the one
    /// of the package asked for is read.
    OfPackage(String),
    /// Any other layout. Every file named is read.
    Listed(Box<Listed>),
}

/// The files that say what is installed.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Listed {
    /// The files, from the environment's folder, as their `{path}` is: one for each package (`*/bpm.ini`), or one for all
    /// (`composer/installed.json`).
    #[schemars(with = "OneOrMany<String>")]
    pub(crate) files: OneOrMany<Glob>,
    /// How packages are read in them.
    pub(crate) read: OneOrMany<PackageRead<String>>,
}

/// How an environment is activated (03.71).
#[derive(Debug, Clone)]
pub struct Activation {
    /// The file one that can be holds.
    pub holds: String,
    /// The variable that names it.
    pub variable: String,
}

fn activation<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Activation>, D::Error> {
    let mut written = BTreeMap::<String, String>::deserialize(d)?.into_iter();
    let (Some((holds, variable)), None) = (written.next(), written.next()) else {
        return Err(serde::de::Error::custom("one file, with the variable that names an environment holding it"));
    };
    let variable = self::variable(&variable).map_err(serde::de::Error::custom)?;
    Ok(Some(Activation { holds, variable }))
}

holes! {
    /// What a word of an environment's `launch` names.
    pub LaunchHole {
        /// The tool's program.
        Program,
    }
}

/// One way of finding an environment (spec 03.67): `$NAME`, the folder a variable names; `default`, in a manager's, the
/// ecosystem's own ways; or one of these.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(try_from = "WrittenWay")]
#[schemars(with = "WrittenWay")]
pub enum Way {
    /// The folder a variable names.
    Var(String),
    /// A folder of the unit, or of the nearest unit above.
    Dir(DirWay),
    /// The path written on a file's first line.
    PathIn(PathInWay),
    /// The path a command prints, kept across runs (03.68).
    Asked(Asked),
    /// The ecosystem's own ways.
    Default,
}

/// A [`Way`] as it is written.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
enum WrittenWay {
    #[schemars(description = "")]
    Word(String),
    #[schemars(description = "")]
    Dir(DirWay),
    #[schemars(description = "")]
    PathIn(PathInWay),
    #[schemars(description = "")]
    Asked(Asked),
}

impl TryFrom<WrittenWay> for Way {
    type Error = String;

    fn try_from(written: WrittenWay) -> Result<Way, String> {
        Ok(match written {
            WrittenWay::Word(word) if word == "default" => Way::Default,
            WrittenWay::Word(word) => Way::Var(variable(&word).map_err(|_| {
                format!(
                    "{word} finds no environment: a variable ($VIRTUAL_ENV), default, or a mapping (dir, path_in, run)"
                )
            })?),
            WrittenWay::Dir(dir) => Way::Dir(dir),
            WrittenWay::PathIn(file) => Way::PathIn(file),
            WrittenWay::Asked(asked) => Way::Asked(asked),
        })
    }
}

/// A folder of the unit, or of the nearest unit above.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DirWay {
    /// Its path, relative to the unit; with `~/`, to the home directory; a pattern takes any folder it matches.
    #[schemars(with = "String")]
    pub dir: Glob,
}

/// The path written on the first line of a file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PathInWay {
    /// The file, relative to the unit.
    pub path_in: String,
}
