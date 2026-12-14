//! What a unit's type service runs with ([`TypesConfig`]), prepared from the tools whose `serve.types` the unit's
//! active rules ask (06.125, 06.120, 06.123), with each language's server chosen and its `configuration` rendered
//! (06.152). Its starters and the service prepare it the same way, so they agree on the fingerprint (06.121).

use std::collections::BTreeMap;

use forge_tools::serve::{Launchable, NoLaunch};
use std::path::{Path, PathBuf};

use forge_core::glob::Globs;
use forge_core::ids::ToolId;
use forge_core::version::Version;
use forge_packs::model::support::Tool;
use forge_packs::model::tool_serve::{ServerRoot, TypesServe, TypesServer};
use forge_sdk::Registry;
use forge_sdk::kind::TypeService;
use forge_sdk::types::TypeServiceCode;
use serde_json::{Value, json};

use crate::launch::{Package, Resolution, command_of, path_of, unavailable};
use crate::server::Fingerprint;

/// The server a language runs, as resolved: its command line and its rendered configuration.
#[derive(Debug, Clone, PartialEq)]
pub struct Launched {
    /// The command line (the launch candidate that resolved, then the entry's `args`).
    pub command: Vec<String>,
    /// The server entry.
    pub server: TypesServer,
    /// Its `configuration`, rendered (06.152).
    pub settings: Value,
    /// Its `initialization`, rendered (06.152).
    pub initialization: Value,
    /// The tool's unresolved-import line (06.82), which says a module cannot be imported (06.164).
    pub unresolved: Option<String>,
}

/// One language of a unit's type service.
#[derive(Debug, Clone)]
pub struct Language {
    /// The tool whose `serve.types` it is.
    pub tool: ToolId,
    /// How notes name it (`serve.types.label`).
    pub label: String,
    /// Its `type-service` code; `None`: the server only answers its served operations (06.155).
    pub code: Option<TypeServiceCode>,
    /// Its server, or why none can run (the note's text: 06.120, 06.123).
    pub launch: Result<Launched, String>,
    /// Whether its server loads the project in the background once started (`preload`); else it waits for the
    /// first question.
    pub preload: bool,
    /// The extensions a changed file must have to be re-sent to it (`watch`; empty: any).
    pub watch: Vec<String>,
    /// Whether it starts only when an LSP client is relayed to it (06.133): no rule of the unit asks it.
    pub lazy: bool,
    /// The folder its server opens, repository-relative: the unit's (its [`TypesConfig::folder`]), or the
    /// repository's for a server entry with `root: repository` (06.124).
    pub folder: String,
    /// Its instance: units whose language has the same key share one server (06.124).
    pub key: Fingerprint,
}

/// A unit's type service configuration.
#[derive(Debug, Clone)]
pub struct TypesConfig {
    /// The repository, absolute.
    pub root: PathBuf,
    /// The unit, repository-relative.
    pub unit: String,
    /// The folder its servers open, repository-relative: its project root's directory when it runs in that
    /// project's environment, else its own (06.124).
    pub folder: String,
    /// Its servers, by slot: a language's (`serve.types.language`), or a server without code's tool (06.155).
    pub languages: BTreeMap<String, Language>,
    /// The slot each LSP language (`serve.lsp.languages`) is relayed to (06.133).
    pub relays: BTreeMap<String, String>,
    /// Files of the roles marked `type_environment` (03.51): a change to one restarts the servers (06.128).
    pub environment: Globs,
    /// The unit's files, repository-relative: what its servers' code is handed (not part of the fingerprint).
    pub files: Vec<String>,
    /// What it runs with (06.121).
    pub fingerprint: Fingerprint,
}

/// What preparing a unit's service needs.
pub struct TypesInput<'a, 'w> {
    /// The repository, absolute.
    pub root: &'a Path,
    /// The unit, repository-relative.
    pub unit: &'a str,
    /// The folder its servers open, repository-relative (06.124).
    pub folder: String,
    /// The tools whose `serve.types` the unit's active rules ask.
    pub tools: Vec<&'a Tool>,
    /// The tools whose `serve.lsp` languages the project's MCP servers are given (06.141): their clients are
    /// relayed to the unit's service (06.133).
    pub relayed: Vec<&'a Tool>,
    /// The pack-code registry (each tool's `serve.types.code`).
    pub registry: &'a Registry,
    /// Tools and packages.
    pub resolution: Resolution<'a, 'w>,
    /// The files of the `type_environment` roles.
    pub environment_files: Globs,
    /// The unit's files, repository-relative.
    pub files: Vec<String>,
}

/// Why preparing failed outright.
#[derive(Debug, thiserror::Error)]
pub enum PrepareError {
    /// A tool's `serve.types` names code the registry does not have (a build defect).
    #[error("{tool}: {why}")]
    Code {
        /// The tool.
        tool: ToolId,
        /// Why.
        why: String,
    },
}

/// Prepares one tool's language (its `serve.types`); also returns what its fingerprint covers.
fn language(
    tool: &Tool,
    types: &TypesServe,
    code: Option<TypeServiceCode>,
    input: &mut TypesInput<'_, '_>,
) -> (Language, Value) {
    let declared = types.package.as_ref();
    let package = declared.map_or_else(Package::default, |p| Package {
        installed: (input.resolution.installed)(&p.ecosystem, &p.name),
        dir: (input.resolution.package_dir)(&p.ecosystem, &p.name),
    });
    let launch = (|| {
        if let (Some(p), None) = (declared, &package.installed) {
            return Err(p.absent.clone());
        }
        let entry = types
            .server_for(package.installed.as_ref().map(Version::major))
            .ok_or_else(|| declared.map(|p| p.missing.clone()).unwrap_or_default())?;
        // 06.123: nothing launches where the package is not installed here (its version the lock's): that is the cause
        let not_here = |no: NoLaunch| match (declared, &package.dir, no) {
            (Some(p), None, NoLaunch::Missing) => p.missing.clone(),
            (_, _, no) => unavailable(no, &entry.missing, package.installed.as_ref()),
        };
        let launchable = input.resolution.choose(&entry.run, &package, &types.runtimes).map_err(not_here)?;
        // the values its templates may name (06.150, 06.152): its unit's environment's, its provided ones, the files
        // its `paths` name, and Forge's layer of its configuration (06.45), named by the layer's text too, so a new
        // layer is a new server
        let (mut values, mut layer) = (BTreeMap::new(), Value::Null);
        for (name, path) in &entry.paths {
            let file = input
                .resolution
                .choose(&path.candidates, &package, &types.runtimes)
                .map_err(|no| unavailable(no, &path.missing, package.installed.as_ref()))?;
            values.insert(name.clone(), vec![path_of(&file)]);
        }
        if let Launchable::Tool { resolved, .. } = &launchable {
            values.clone_from(&resolved.values);
            if let Some(path) = &resolved.personal_layer {
                values.insert("personal_layer".to_owned(), vec![path.to_string_lossy().into_owned()]);
                layer = std::fs::read(path)
                    .map_or(Value::Null, |b| json!(Fingerprint::of(&json!(String::from_utf8_lossy(&b)))));
            }
        }
        let rendered = |m: Value| render(&m, &values).unwrap_or(Value::Null);
        let args: Vec<String> = entry
            .args
            .iter()
            .filter_map(|a| render(&Value::String(a.clone()), &values)?.as_str().map(str::to_owned))
            .collect();
        let (command, version) = command_of(&launchable, &args);
        let settings = rendered(Value::Object(entry.configuration.clone().into_iter().collect()));
        let initialization = rendered(Value::Object(entry.initialization.clone().into_iter().collect()));
        let unresolved = tool.diagnostics.unresolved.as_ref().map(|u| u.pattern.as_str().to_owned());
        Ok((Launched { command, server: entry.clone(), settings, initialization, unresolved }, (version, layer)))
    })();
    let file = tool.provenance.hash.to_string();
    let covered = match &launch {
        Ok((l, (version, layer))) => json!({"tool": tool.id.as_str(), "file": file, "command": l.command,
            "version": version, "settings": l.settings, "initialization": l.initialization, "layer": layer}),
        Err(why) => json!({"tool": tool.id.as_str(), "file": file, "unavailable": why}),
    };
    let language = Language {
        tool: tool.id.clone(),
        label: types.label.clone(),
        code,
        launch: launch.map(|(l, _)| l),
        preload: types.preload,
        watch: types.watch.clone(),
        lazy: false,
        folder: String::new(),
        key: Fingerprint::default(),
    };
    (language, covered)
}

/// A `configuration` value with the values its strings name (06.152): a string naming one (`{name}`,
/// `{environment.<value>}`) with that value's items, and in a list, an item that is only `{name}` with each of its
/// items. A string naming a value that has none is left out, as is the key holding it.
fn render(v: &Value, values: &BTreeMap<String, Vec<String>>) -> Option<Value> {
    match v {
        Value::String(s) => {
            let missing = std::cell::Cell::new(false);
            let text = forge_core::template::render(s, |name| match values.get(name) {
                Some(items) if !items.is_empty() => Some(items.join(" ")),
                _ => {
                    missing.set(true);
                    None
                }
            });
            (!missing.get()).then_some(Value::String(text))
        }
        Value::Array(items) => Some(Value::Array(
            items
                .iter()
                .flat_map(|i| match i.as_str().and_then(lone_placeholder) {
                    Some(name) => values.get(name).into_iter().flatten().map(|x| Value::String(x.clone())).collect(),
                    None => render(i, values).into_iter().collect::<Vec<_>>(),
                })
                .collect(),
        )),
        Value::Object(map) => {
            Some(Value::Object(map.iter().filter_map(|(k, v)| Some((k.clone(), render(v, values)?))).collect()))
        }
        other => Some(other.clone()),
    }
}

/// The name of a string that is only one placeholder (`{name}`).
fn lone_placeholder(s: &str) -> Option<&str> {
    s.strip_prefix('{').and_then(|s| s.strip_suffix('}')).filter(|n| !n.contains(['{', '}']))
}

/// Prepares a unit's type service.
pub fn prepare(mut input: TypesInput<'_, '_>) -> Result<TypesConfig, PrepareError> {
    let (mut languages, mut relays) = (BTreeMap::new(), BTreeMap::new());
    let mut covered = serde_json::Map::new();
    let asked = std::mem::take(&mut input.tools);
    let relayed = std::mem::take(&mut input.relayed);
    let lazy: Vec<&Tool> = relayed.iter().copied().filter(|t| !asked.iter().any(|a| a.id == t.id)).collect();
    for tool in &relayed {
        let (Some(slot), Some(lsp)) = (tool.server_slot(), tool.serve.as_ref().and_then(|s| s.lsp.as_ref())) else {
            continue;
        };
        relays.extend(lsp.languages.iter().map(|l| (l.clone(), slot.clone())));
    }
    for (tool, lazy) in asked.into_iter().map(|t| (t, false)).chain(lazy.into_iter().map(|t| (t, true))) {
        let Some(types) = tool.serve.as_ref().and_then(|s| s.types.as_ref()) else {
            continue;
        };
        let code = match &tool.type_service {
            Some(code_ref) => Some(
                input
                    .registry
                    .get::<TypeService>(code_ref)
                    .map_err(|e| PrepareError::Code { tool: tool.id.clone(), why: e.to_string() })?,
            ),
            None => None,
        };
        let (mut language, fp) = language(tool, types, code, &mut input);
        language.lazy = lazy;
        let slot = tool.server_slot().unwrap_or_else(|| types.language.clone());
        let repository = language.launch.as_ref().is_ok_and(|l| l.server.root == ServerRoot::Repository);
        language.folder = if repository { String::new() } else { input.folder.clone() };
        language.key = Fingerprint::of(&json!({"slot": slot, "server": fp, "folder": language.folder}));
        covered.insert(slot.clone(), json!({"server": fp, "lazy": lazy, "folder": language.folder}));
        languages.insert(slot, language);
    }
    // not the unit: what its servers run with and where (06.121)
    let fingerprint = Fingerprint::of(&json!({"languages": covered, "relays": relays, "folder": input.folder}));
    Ok(TypesConfig {
        root: input.root.to_path_buf(),
        unit: input.unit.to_owned(),
        folder: input.folder,
        languages,
        relays,
        environment: input.environment_files,
        files: input.files,
        fingerprint,
    })
}

impl TypesConfig {
    /// What the instance of its language in `slot` runs with: that language alone, opening its own folder, with the
    /// LSP languages relayed to it (06.124, 06.133).
    pub fn instance(&self, slot: &str) -> Option<TypesConfig> {
        let language = self.languages.get(slot)?.clone();
        Some(TypesConfig {
            root: self.root.clone(),
            unit: self.unit.clone(),
            folder: language.folder.clone(),
            fingerprint: language.key.clone(),
            relays: self.relays.iter().filter(|(_, s)| *s == slot).map(|(l, s)| (l.clone(), s.clone())).collect(),
            languages: BTreeMap::from([(slot.to_owned(), language)]),
            environment: Globs::default(),
            files: self.files.clone(),
        })
    }
}
