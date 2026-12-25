//! An ecosystem's installed environment (spec 03 Formats, `ecosystems.<id>.environment`) and the ways it is found
//! (`find`): the file format and the model are one type.

use forge_core::glob::Glob;
use forge_core::template::Template;
use forge_core::version::Version;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::model::holes::holes;
use crate::model::values::DataFormat;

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

/// The project's installed environment of an ecosystem (`environment`, spec 03.66–03.71).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Environment {
    /// The ecosystem's own lookup, tried in order: where the unit's manager has no `environment` that applies, or
    /// says `default`. Where the ecosystem's code lists what an environment holds, a path counts only when the unit's
    /// project, or a package it declares, is installed in it (03.67).
    #[serde(default)]
    pub find: Vec<Way>,
    /// What makes a folder an environment of the ecosystem, whatever way finds it: it holds one of these files or
    /// folders (`pyvenv.cfg`); a pattern, any entry it matches (hidden ones only written with their `.`). Without it, any
    /// folder is one.
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    pub holds: Vec<Glob>,
    /// The folder of a project that installing its packages fills (`.venv`, `node_modules`).
    pub folder: Option<String>,
    /// Its executables' directory, under its root (`.bin`, `bin`).
    pub bin: String,
    /// The manifest each installed package carries in its directory, a file with the keys `name` and `version`
    /// (`package.json`): what gives an installed package's version (06.15).
    pub(crate) package_manifest: Option<String>,
    /// How it is activated in the agent's shell (03.71); never, without.
    #[serde(default)]
    pub activate: Option<Activate>,
}

/// An environment's activation (03.71): its root's `bin` first on `PATH` and `var` naming the root, for a root
/// holding the file `holds`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Activate {
    /// The variable naming the activated root (`$VIRTUAL_ENV`).
    #[schemars(with = "String")]
    pub var: Variable,
    /// The file a root holds when it can be activated (`pyvenv.cfg`).
    pub holds: String,
}

/// An environment variable, written `$NAME`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Variable(String);

impl Variable {
    /// Its name, without the `$`.
    pub fn name(&self) -> &str {
        &self.0
    }

    /// The variable `written` names; `None` when it is not one.
    fn read(written: &str) -> Option<Variable> {
        let name = written.strip_prefix('$')?;
        let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let named = name.starts_with(|c| word(c) && !c.is_ascii_digit()) && name.chars().all(word);
        named.then(|| Variable(name.to_owned()))
    }
}

impl TryFrom<String> for Variable {
    type Error = String;

    fn try_from(written: String) -> Result<Variable, String> {
        Variable::read(&written).ok_or_else(|| format!("{written} is no variable: $NAME, as $VIRTUAL_ENV"))
    }
}

holes! {
    /// What the path of a file of the machine names.
    MachineHole {
        /// The user's configuration directory.
        ConfigDir,
    }
    /// What a word of an environment's `launch` names.
    LaunchHole {
        /// The tool's program.
        Program,
    }
}

/// One way of finding an environment (spec 03.67): `$NAME`, the directory a variable names; `default`, in a manager's,
/// the ecosystem's own lookup; or one of these.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(try_from = "WrittenWay")]
#[schemars(with = "WrittenWay")]
pub enum Way {
    /// The directory a variable names.
    Var(Variable),
    /// A directory in the unit or the nearest unit above it.
    Dir(DirWay),
    /// The path written on a file's first line.
    PathIn(PathInWay),
    /// The path a command prints, kept across runs (03.68).
    Ask(AskWay),
    /// The ecosystem's own lookup.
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
    Ask(AskWay),
}

impl TryFrom<WrittenWay> for Way {
    type Error = String;

    fn try_from(written: WrittenWay) -> Result<Way, String> {
        Ok(match written {
            WrittenWay::Word(word) if word == "default" => Way::Default,
            WrittenWay::Word(word) => Way::Var(Variable::read(&word).ok_or_else(|| {
                format!(
                    "{word} finds no environment: a variable ($VIRTUAL_ENV), default, or a mapping (dir, path_in, ask)"
                )
            })?),
            WrittenWay::Dir(dir) => Way::Dir(dir),
            WrittenWay::PathIn(file) => Way::PathIn(file),
            WrittenWay::Ask(ask) => Way::Ask(ask),
        })
    }
}

/// A directory in the unit or the nearest unit above it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DirWay {
    /// Its path, relative to the unit; a pattern takes any directory it matches.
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

/// The path a command prints, kept across runs until what it depends on changes (03.68).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AskWay {
    /// The command.
    #[schemars(length(min = 1))]
    pub ask: Vec<String>,
    /// What the answer depends on, kept until one of them changes: a file of the unit or of a unit above it
    /// (`poetry.toml`), a file of the machine (`~/…`, `{config_dir}/…`), a variable (`$VIRTUAL_ENV`), or every variable
    /// with a prefix (`$POETRY_*`).
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    pub kept_by: Vec<KeptBy>,
}

/// What an `ask` answer is kept by (spec 03.68).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub enum KeptBy {
    /// A file of the unit and the units above it.
    File(String),
    /// A file of the machine.
    Machine(Template<MachineHole>),
    /// A variable.
    Var(Variable),
    /// Every variable whose name starts so.
    Vars(Variable),
}

impl TryFrom<String> for KeptBy {
    type Error = String;

    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    fn try_from(written: String) -> Result<KeptBy, String> {
        if written.starts_with('$') {
            return match written.strip_suffix('*') {
                Some(prefix) => Variable::try_from(prefix.to_owned()).map(KeptBy::Vars),
                None => Variable::try_from(written).map(KeptBy::Var),
            };
        }
        if written.starts_with(['~', '/', '{']) {
            return Template::parse(&written).map(KeptBy::Machine).map_err(|e| e.to_string());
        }
        Ok(KeptBy::File(written))
    }
}
