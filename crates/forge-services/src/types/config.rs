//! What a unit's type service runs with ([`TypesConfig`]), prepared from the tools whose `serve.types` the unit's
//! active rules ask (06.125, 06.120, 06.123), with each language's server chosen and configured by its code. Its
//! starters and the service prepare it the same way, so they agree on the fingerprint (06.121).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_core::glob::GlobList;
use forge_core::ids::ToolId;
use forge_core::version::Version;
use forge_packs::model::support::Tool;
use forge_sdk::Ports;
use forge_sdk::Registry;
use forge_sdk::kind::TypeService;
use forge_sdk::types::{ConfigureInput, Environment, TypeServiceCode};
use serde_json::{Value, json};

use crate::launch::{Package, Resolution, command_of, strings, text, unavailable};
use crate::server::Fingerprint;

/// Whether a language's server loads the project in the background once started (`preload`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preload {
    /// It does.
    Yes,
    /// It waits for the first question.
    No,
}

/// The server a language runs, as resolved: its command line and what its code configured.
#[derive(Debug, Clone, PartialEq)]
pub struct Launched {
    /// The command line (the launch candidate that resolved, then the entry's `args`).
    pub command: Vec<String>,
    /// The server entry, as the tool file gives it.
    pub section: Value,
    /// The settings its code configured.
    pub settings: Value,
    /// What its code could not set up: notes for the person.
    pub failures: Vec<String>,
}

/// One language of a unit's type service.
#[derive(Debug, Clone)]
pub struct Language {
    /// The tool whose `serve.types` it is.
    pub tool: ToolId,
    /// How notes name it (`serve.types.label`).
    pub label: String,
    /// Its `type-service` code.
    pub code: TypeServiceCode,
    /// Its server, or why none can run (the note's text: 06.120, 06.123).
    pub launch: Result<Launched, String>,
    /// Whether it preloads.
    pub preload: Preload,
    /// The extensions a changed file must have to be re-sent to it (`watch`; empty: any).
    pub watch: Vec<String>,
}

/// A unit's type service configuration.
#[derive(Debug, Clone)]
pub struct TypesConfig {
    /// The repository, absolute.
    pub root: PathBuf,
    /// The unit, repository-relative.
    pub unit: String,
    /// Its languages, by `serve.types.language`.
    pub languages: BTreeMap<String, Language>,
    /// Files of the roles marked `type_environment` (03.51): a change to one restarts the servers (06.128).
    pub environment: GlobList,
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
    /// The tools whose `serve.types` the unit's active rules ask.
    pub tools: Vec<&'a Tool>,
    /// The pack-code registry (each tool's `serve.types.code`).
    pub registry: &'a Registry,
    /// Tools and packages.
    pub resolution: Resolution<'a, 'w>,
    /// The project's environment of an ecosystem, when it has one.
    pub environment: &'a dyn Fn(&str) -> Option<Environment>,
    /// The packages the active rules' questions name (`needs`).
    pub asked: &'a BTreeSet<String>,
    /// The files of the `type_environment` roles.
    pub environment_files: GlobList,
    /// The unit's files, repository-relative.
    pub files: Vec<String>,
    /// The ports pack code may use.
    pub ports: Ports<'a>,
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

/// The first server entry whose `version` range holds for the package's major version (06.125); without a
/// package, the first entry without a range.
fn entry(servers: &[Value], major: Option<u64>) -> Option<&Value> {
    servers.iter().find(|s| {
        let range = s.get("version");
        let min = range.and_then(|r| r.get("min")).and_then(Value::as_u64);
        let max = range.and_then(|r| r.get("max")).and_then(Value::as_u64);
        match major {
            Some(m) => min.is_none_or(|x| m >= x) && max.is_none_or(|x| m <= x),
            None => min.is_none() && max.is_none(),
        }
    })
}

/// Prepares one tool's language; also returns what its fingerprint covers.
fn language(tool: &Tool, code: TypeServiceCode, input: &mut TypesInput<'_, '_>) -> (Language, Value) {
    let types = tool.serve.as_ref().and_then(|s| s.get("types")).cloned().unwrap_or(Value::Null);
    let runtimes: Vec<ToolId> = strings(types.get("runtimes")).iter().filter_map(|r| ToolId::parse(r).ok()).collect();
    let declared = types.get("package");
    let package = declared.map_or_else(Package::default, |p| {
        let (eco, name) = (text(p, "ecosystem"), text(p, "name"));
        Package {
            installed: (input.resolution.installed)(&eco, &name),
            dir: (input.resolution.package_dir)(&eco, &name),
        }
    });
    let servers = types.get("servers").and_then(Value::as_array).cloned().unwrap_or_default();
    let launch = (|| {
        if let (Some(p), None) = (declared, &package.installed) {
            return Err(text(p, "absent"));
        }
        let entry = entry(&servers, package.installed.as_ref().map(Version::major))
            .ok_or_else(|| declared.map(|p| text(p, "missing")).unwrap_or_default())?;
        let candidates = Resolution::candidates(&tool.id, entry.get("run"))?;
        let launchable = input
            .resolution
            .choose(&candidates, &package, &runtimes)
            .map_err(|no| unavailable(no, &text(entry, "missing"), package.installed.as_ref()))?;
        let (command, version) = command_of(&launchable, &strings(entry.get("args")));
        let ecosystem = declared.map(|p| text(p, "ecosystem")).unwrap_or_default();
        let environment = (input.environment)(&ecosystem);
        let configured = (code.configure)(
            &ConfigureInput {
                root: input.root,
                section: entry,
                command: &command,
                environment: environment.as_ref(),
                asked: input.asked,
            },
            &input.ports,
        );
        let launched =
            Launched { command, section: entry.clone(), settings: configured.settings, failures: configured.failures };
        Ok((launched, version))
    })();
    let covered = match &launch {
        Ok((l, version)) => json!({"tool": tool.id.as_str(), "serve": types, "command": l.command,
            "version": version, "settings": l.settings}),
        Err(why) => json!({"tool": tool.id.as_str(), "serve": types, "unavailable": why}),
    };
    let language = Language {
        tool: tool.id.clone(),
        label: text(&types, "label"),
        code,
        launch: launch.map(|(l, _)| l),
        preload: if types.get("preload").and_then(Value::as_bool) == Some(true) { Preload::Yes } else { Preload::No },
        watch: strings(types.get("watch")),
    };
    (language, covered)
}

/// Prepares a unit's type service.
pub fn prepare(mut input: TypesInput<'_, '_>) -> Result<TypesConfig, PrepareError> {
    let mut languages = BTreeMap::new();
    let mut covered = serde_json::Map::new();
    for tool in std::mem::take(&mut input.tools) {
        let Some(code_ref) = &tool.type_service else {
            continue;
        };
        let code = input
            .registry
            .get::<TypeService>(code_ref)
            .map_err(|e| PrepareError::Code { tool: tool.id.clone(), why: e.to_string() })?;
        let name = tool.serve.as_ref().and_then(|s| s.get("types")).map(|t| text(t, "language")).unwrap_or_default();
        let (language, fp) = language(tool, code, &mut input);
        covered.insert(name.clone(), fp);
        languages.insert(name, language);
    }
    let fingerprint = Fingerprint::of(&json!({"unit": input.unit, "languages": covered}));
    Ok(TypesConfig {
        root: input.root.to_path_buf(),
        unit: input.unit.to_owned(),
        languages,
        environment: input.environment_files,
        files: input.files,
        fingerprint,
    })
}
