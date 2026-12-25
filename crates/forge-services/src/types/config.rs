//! What a unit's type service runs with ([`TypesConfig`]), prepared from the tools whose `language_server` the unit's
//! active rules ask (06.125, 06.120, 06.123), with each language's server chosen and its `configuration` rendered
//! (06.152). Only its starters prepare it: they hand it to the service in `load` (06.124), which never reads the
//! project, so the fingerprint it runs with is the one its starter prepared (06.121).

use std::borrow::Cow;
use std::collections::BTreeMap;

use forge_tools::serve::{Chosen, Places, Program};
use std::path::{Path, PathBuf};

use forge_core::glob::{Dialect, Globs};
use forge_core::ids::ToolId;
use forge_core::json_template::{Given, JsonTemplate};
use forge_packs::model::support::Tool;
use forge_packs::model::tool_ops::ValueHole;
use forge_packs::model::tool_serve::{LanguageServer, Opens};
use forge_packs::model::values::Pattern;
use forge_sdk::types::ServerEntry;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Value, json};

use crate::server::Fingerprint;

/// The server a language runs, as resolved: its command line and its rendered configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Launched {
    /// The command line: its program, then the entry's `args`.
    pub command: Vec<String>,
    /// The name of its `type-service` code, compiled into this Forge (checked at load, 06.143); `None`: the server
    /// only answers its served operations (06.155).
    pub code: Option<String>,
    /// The variables its tool is launched with (`env`, 06.44).
    pub env: BTreeMap<String, String>,
    /// What the server entry says that the running server reads.
    pub server: ServerEntry,
    /// Its `configuration`, rendered (06.152).
    pub settings: Value,
    /// Its `initialization_options`, rendered (06.152).
    pub initialization: Value,
    /// What the tool's message says of a module that is not installed (06.82, 06.164).
    pub uninstalled: Option<Pattern>,
}

/// One language of a unit's type service.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Language {
    /// The tool whose `language_server` it is.
    pub tool: ToolId,
    /// How notes name it (its `label`).
    pub label: String,
    /// Its server, or why none can run (the note's text: 06.120, 06.123).
    pub launch: Result<Launched, String>,
    /// Whether it starts only when an LSP client is relayed to it (06.133): no rule asks it.
    pub lazy: bool,
    /// The folder its server opens, repository-relative: the unit's (its [`TypesConfig::folder`]), or the
    /// repository's for a server that opens it (`opens: repository`, 06.124).
    pub folder: String,
    /// Its instance: units whose language has the same key share one server (06.124).
    pub key: Fingerprint,
}

/// A unit's type service configuration: what its starter hands the service (06.124).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypesConfig {
    /// The repository, absolute.
    pub root: PathBuf,
    /// The unit, repository-relative.
    pub unit: String,
    /// The folder its servers open, repository-relative: its project root's directory when it runs in that
    /// project's environment, else its own (06.124).
    pub folder: String,
    /// Its servers, by slot: a language's (`language_server.language`), or a server without code's tool (06.155).
    pub languages: BTreeMap<String, Language>,
    /// Files of the roles marked `type_environment` (03.51): a change to one restarts the servers (06.128).
    #[serde(serialize_with = "patterns", deserialize_with = "file_globs")]
    pub environment: Globs,
    /// The unit's files, repository-relative: what its servers' code is handed (not part of the fingerprint).
    pub files: Vec<String>,
    /// What it runs with (06.121).
    pub fingerprint: Fingerprint,
}

/// Globs as their written patterns.
fn patterns<S: Serializer>(globs: &Globs, s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(globs.patterns())
}

/// Repository file globs (spec 03's dialect, the roles') from their written patterns.
fn file_globs<'de, D: Deserializer<'de>>(d: D) -> Result<Globs, D::Error> {
    let patterns = Vec::<String>::deserialize(d)?;
    Globs::new(&patterns, Dialect::FILES).map_err(serde::de::Error::custom)
}

/// What preparing a unit's service needs.
pub struct TypesInput<'a, 'w> {
    /// The repository, absolute.
    pub root: &'a Path,
    /// The unit, repository-relative.
    pub unit: &'a str,
    /// The folder its servers open, repository-relative (06.124).
    pub folder: String,
    /// The tools whose `language_server` it runs: those the unit's active rules ask, or a relayed client's (06.133).
    pub tools: Vec<&'a Tool>,
    /// Whether its servers wait for a client to be relayed to them (06.133): no rule asks them.
    pub lazy: bool,
    /// Where its servers' programs are.
    pub places: Places<'a, 'w>,
    /// The files of the `type_environment` roles.
    pub environment_files: Globs,
    /// The unit's files, repository-relative.
    pub files: Vec<String>,
}

/// Prepares one tool's language server; also returns what its fingerprint covers, and whether it opens the
/// repository's folder (`opens: repository`, 06.124).
fn language(tool: &Tool, serves: &LanguageServer, input: &TypesInput<'_, '_>) -> (Language, Value, bool) {
    let chosen = input.places.server(&tool.id, serves);
    let file = tool.provenance.hash.to_string();
    let repository = chosen.as_ref().is_ok_and(|c| c.server.opens == Opens::Repository);
    let (launch, covered) = match &chosen {
        Ok(chosen) => {
            let (l, layer) = launched(tool, chosen, &input.places);
            let versions: Vec<String> = chosen.program.versions().iter().map(ToString::to_string).collect();
            let covered = json!({"tool": tool.id.as_str(), "file": file, "command": l.command, "env": l.env,
                "version": versions, "settings": l.settings, "initialization": l.initialization, "layer": layer});
            (Ok(l), covered)
        }
        Err(why) => {
            let why = why.to_string();
            let covered = json!({"tool": tool.id.as_str(), "file": file, "unavailable": why});
            (Err(why), covered)
        }
    };
    let (label, lazy) = (serves.label.clone(), input.lazy);
    let (folder, key) = (String::new(), Fingerprint::default());
    (Language { tool: tool.id.clone(), label, launch, lazy, folder, key }, covered, repository)
}

/// The server `chosen`, its texts filled with the values they may name (06.150, 06.152): its unit's environment's, its
/// provided ones, its `files`, and Forge's layer of its configuration (06.45); and the layer's text, so a new layer is a
/// new server.
fn launched(tool: &Tool, chosen: &Chosen<'_>, places: &Places<'_, '_>) -> (Launched, Value) {
    let Chosen { server, program, files } = chosen;
    let mut values: BTreeMap<String, Vec<String>> =
        files.iter().map(|(name, path)| (name.clone(), vec![path.to_string_lossy().into_owned()])).collect();
    let mut layer = Value::Null;
    if let Program::Tool(resolved) = program {
        values.extend(resolved.values.clone());
        if let Some(path) = &resolved.personal_layer {
            values.insert("personal_layer".to_owned(), vec![path.to_string_lossy().into_owned()]);
            layer = std::fs::read(path)
                .map_or(Value::Null, |b| json!(Fingerprint::of(&json!(String::from_utf8_lossy(&b)))));
        }
    }
    // a string naming a value that has none is left out, as is the key holding it (06.152)
    let items = |h: &ValueHole| values.get(h.as_str()).map(Vec::as_slice).unwrap_or_default();
    let given = |h: &ValueHole| Given::Each(items(h).iter().map(|i| json!(i)).collect());
    let rendered = |section: &BTreeMap<String, JsonTemplate<ValueHole>>| -> Value {
        Value::Object(section.iter().filter_map(|(k, t)| Some((k.clone(), t.fill(&given)?))).collect())
    };
    let word = |h: &ValueHole| Some(items(h).join(" ")).filter(|_| !items(h).is_empty()).map(Cow::Owned).ok_or(());
    let mut command = program.command();
    command.extend(server.args.iter().filter_map(|a| a.try_fill(word).ok()));
    let launched = Launched {
        command,
        code: server.code.clone(),
        env: places.env(program),
        settings: rendered(&server.configuration),
        initialization: rendered(&server.initialization_options),
        uninstalled: tool.uninstalled().cloned(),
        server: ServerEntry::of(server),
    };
    (launched, layer)
}

/// Prepares a unit's type service.
pub fn prepare(mut input: TypesInput<'_, '_>) -> TypesConfig {
    let mut languages = BTreeMap::new();
    let mut covered = serde_json::Map::new();
    for tool in std::mem::take(&mut input.tools) {
        let Some((slot, serves)) = tool.type_server() else { continue };
        let (mut language, fp, repository) = language(tool, serves, &input);
        language.folder = if repository { String::new() } else { input.folder.clone() };
        language.key = Fingerprint::of(&json!({"slot": slot, "server": fp, "folder": language.folder}));
        covered.insert(slot.to_owned(), json!({"server": fp, "folder": language.folder}));
        languages.insert(slot.to_owned(), language);
    }
    // not the unit: what its servers run with and where (06.121)
    let fingerprint = Fingerprint::of(&json!({"languages": covered, "folder": input.folder}));
    TypesConfig {
        root: input.root.to_path_buf(),
        unit: input.unit.to_owned(),
        folder: input.folder,
        languages,
        environment: input.environment_files,
        files: input.files,
        fingerprint,
    }
}

impl TypesConfig {
    /// What the instance of its language in `slot` runs with: that language alone, opening its own folder (06.124).
    pub fn instance(&self, slot: &str) -> Option<TypesConfig> {
        let language = self.languages.get(slot)?.clone();
        Some(TypesConfig {
            root: self.root.clone(),
            unit: self.unit.clone(),
            folder: language.folder.clone(),
            fingerprint: language.key.clone(),
            languages: BTreeMap::from([(slot.to_owned(), language)]),
            environment: Globs::default(),
            files: self.files.clone(),
        })
    }
}
