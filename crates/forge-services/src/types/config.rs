//! What a unit's type service runs with ([`TypesConfig`]), prepared from the tools whose `serve.types` the unit's
//! active rules ask (06.125, 06.120, 06.123), with each language's server chosen and configured by its code. Its
//! starters and the service prepare it the same way, so they agree on the fingerprint (06.121).

use std::collections::{BTreeMap, BTreeSet};

use forge_tools::serve::Launchable;
use std::path::{Path, PathBuf};

use forge_core::glob::Globs;
use forge_core::ids::ToolId;
use forge_core::version::Version;
use forge_packs::model::support::Tool;
use forge_packs::model::tool_serve::{TypesServe, TypesServer};
use forge_sdk::Ports;
use forge_sdk::Registry;
use forge_sdk::kind::TypeService;
use forge_sdk::types::{ConfigureInput, Environment, TypeServiceCode};
use serde_json::{Value, json};

use crate::launch::{Package, Resolution, command_of, unavailable};
use crate::server::Fingerprint;

/// The server a language runs, as resolved: its command line and what its code configured.
#[derive(Debug, Clone, PartialEq)]
pub struct Launched {
    /// The command line (the launch candidate that resolved, then the entry's `args`).
    pub command: Vec<String>,
    /// The server entry.
    pub server: TypesServer,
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
    /// Whether its server loads the project in the background once started (`preload`); else it waits for the
    /// first question.
    pub preload: bool,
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
    pub environment_files: Globs,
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

/// Prepares one tool's language (its `serve.types`); also returns what its fingerprint covers.
fn language(
    tool: &Tool,
    types: &TypesServe,
    code: TypeServiceCode,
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
        let launchable = input
            .resolution
            .choose(&entry.run, &package, &types.runtimes)
            .map_err(|no| unavailable(no, &entry.missing, package.installed.as_ref()))?;
        let (command, version) = command_of(&launchable, &entry.args);
        // the environment of the language's package's ecosystem, else of the tool's own package's (ty: pypi)
        let ecosystem =
            declared.map(|p| p.ecosystem.as_str()).or_else(|| tool.packages.keys().next().map(|e| e.as_str()));
        let environment = (input.environment)(ecosystem.unwrap_or(""));
        let provided: BTreeMap<String, Vec<String>> = match &launchable {
            Launchable::Tool { resolved, .. } => resolved
                .values
                .iter()
                .filter(|(k, _)| tool.provided.contains_key(*k))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            _ => BTreeMap::new(),
        };
        let configured = (code.configure)(
            &ConfigureInput {
                root: input.root,
                server: entry,
                command: &command,
                environment: environment.as_ref(),
                provided: &provided,
                asked: input.asked,
            },
            &input.ports,
        );
        let launched =
            Launched { command, server: entry.clone(), settings: configured.settings, failures: configured.failures };
        Ok((launched, version))
    })();
    let file = tool.provenance.hash.to_string();
    let covered = match &launch {
        Ok((l, version)) => json!({"tool": tool.id.as_str(), "file": file, "command": l.command,
            "version": version, "settings": l.settings}),
        Err(why) => json!({"tool": tool.id.as_str(), "file": file, "unavailable": why}),
    };
    let language = Language {
        tool: tool.id.clone(),
        label: types.label.clone(),
        code,
        launch: launch.map(|(l, _)| l),
        preload: types.preload,
        watch: types.watch.clone(),
    };
    (language, covered)
}

/// Prepares a unit's type service.
pub fn prepare(mut input: TypesInput<'_, '_>) -> Result<TypesConfig, PrepareError> {
    let mut languages = BTreeMap::new();
    let mut covered = serde_json::Map::new();
    for tool in std::mem::take(&mut input.tools) {
        let (Some(code_ref), Some(types)) = (&tool.type_service, tool.serve.as_ref().and_then(|s| s.types.as_ref()))
        else {
            continue;
        };
        let code = input
            .registry
            .get::<TypeService>(code_ref)
            .map_err(|e| PrepareError::Code { tool: tool.id.clone(), why: e.to_string() })?;
        let (language, fp) = language(tool, types, code, &mut input);
        covered.insert(types.language.clone(), fp);
        languages.insert(types.language.clone(), language);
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
