//! The setup action `test-runners` (pack `typescript`): for each JavaScript test runner the project uses, a setup
//! file loaded before each test file and a random order, in the config the runner reads, where it is data (JSON,
//! TOML) or one of the few shapes of code understood (the keys go first in the config's one object). Each edit
//! only adds: a value the project set is never changed, and a file whose shape is not one of these is left alone.
//!
//! A runner counts where one of its configs exists or its rule is active in the unit. What the request does not
//! give, and how this code does without it:
//! - the setup's templates (the setup file's text): a setup file that does not exist yet is not created, and the
//!   configs then get only the random order.

use std::collections::BTreeMap;

use forge_core::keypath::Segments;
use forge_core::version::VersionRange;
use forge_sdk::setup::{DevPackage, FileEdit, SetupResponse};
use forge_sdk::version::DepVersion;
use serde::Deserialize;
use serde_json::Value;

use crate::support::text::and_list;
use crate::support::{ExtError, Setup};

mod edit;

use edit::{Load, Order, RunnerEdit, with_runner_setup};

/// The action's value; the setup file's package is one the setup waits for until the project declares it (05.82).
#[derive(Debug, Clone, Deserialize)]
struct RunnersValue {
    /// The ecosystem the runners and the setup file's package are packages of (`npm`).
    ecosystem: String,
    runners: Vec<Runner>,
    network: Network,
    /// `add {added} to {file}`.
    what: String,
    /// `create {file} with {added}`.
    what_created: String,
}

/// The setup file's package; not where the project declares one of `unless`.
#[derive(Debug, Clone, Deserialize)]
struct Network {
    package: Package,
    #[serde(default)]
    unless: Vec<String>,
}

/// A package: its name, and what the package manager is given (`nock@^14`).
#[derive(Debug, Clone, Deserialize)]
struct Package {
    name: String,
    spec: String,
}

/// A runner: its config (the first of `configs` that exists, else `otherwise`, created when `create`), edited as
/// `edit` says.
#[derive(Debug, Clone, Deserialize)]
struct Runner {
    edit: Edits,
    rule: String,
    #[serde(default)]
    configs: Vec<String>,
    otherwise: String,
    #[serde(default)]
    create: bool,
    setup: SetupFile,
    #[serde(default)]
    version: Option<RunnerVersion>,
    texts: Texts,
}

/// Where a runner's settings go in its config, by the config's kind: JSON (the object `under` names for the file,
/// else the root), TOML (`table`), else code (the keys go first in the one object the expression `object` opens; a
/// created config is `created`, `{members}` on a line of its own). `setup` is the list key that loads the setup
/// file, `shuffle` the key (a dotted path in code) turned on for a random order; a config with a `skip` key gets
/// nothing.
#[derive(Debug, Clone, Deserialize)]
struct Edits {
    setup: Segments,
    shuffle: Segments,
    #[serde(default)]
    object: Option<String>,
    #[serde(default)]
    created: Option<String>,
    #[serde(default)]
    table: Option<Segments>,
    #[serde(default)]
    under: BTreeMap<String, String>,
    #[serde(default)]
    skip: Vec<String>,
}

/// The setup file, named in the config as `as`.
#[derive(Debug, Clone, Deserialize)]
struct SetupFile {
    file: String,
    #[serde(rename = "as")]
    named: String,
}

/// The runner's package and the versions that first read the setup file and the random order.
#[derive(Debug, Clone, Deserialize)]
struct RunnerVersion {
    package: String,
    setup: String,
    shuffle: String,
}

/// What the settings are called, `{setup}` naming the file; `prefix` before both where the config is the manifest.
#[derive(Debug, Clone, Deserialize)]
struct Texts {
    setup: String,
    shuffle: String,
    #[serde(default)]
    prefix: BTreeMap<String, String>,
}

pub(crate) fn code(setup: &Setup<'_>) -> Result<SetupResponse, ExtError> {
    let value: RunnersValue = setup.value()?;
    let eco = value.ecosystem.as_str();
    let net = &value.network;
    let network_wanted = !net.unless.iter().any(|d| setup.depends_on(eco, d));
    let mut planned: Vec<Planned<'_>> = Vec::new();
    for r in &value.runners {
        planned.extend(plan(setup, r, eco, network_wanted)?);
    }
    if planned.is_empty() {
        return Ok(SetupResponse::NothingToDo);
    }
    let loads = planned.iter().any(|p| p.edit.load == Load::Setup);
    let packages: Vec<DevPackage> = (loads && !setup.depends_on(eco, &net.package.name))
        .then(|| {
            let p = &net.package;
            let version = p.spec.strip_prefix(&format!("{}@", p.name)).unwrap_or("").to_owned();
            DevPackage { name: p.name.clone(), version }
        })
        .into_iter()
        .collect();
    let added = packages.iter().map(|p| format!("add {}", p.name));
    let what = added.chain(planned.iter().map(|p| p.what(&value))).collect::<Vec<_>>().join("; ");
    let edits = planned.into_iter().map(|p| FileEdit::Write { path: p.file, content: p.edit.text }).collect();
    Ok(SetupResponse::Proposed { what, edits, packages })
}

/// A runner's config edit: the runner, its config, the config's text before (`None`: it is created), the edit.
struct Planned<'v> {
    runner: &'v Runner,
    file: String,
    before: Option<String>,
    edit: RunnerEdit,
}

impl Planned<'_> {
    /// What it adds, in words.
    fn what(&self, value: &RunnersValue) -> String {
        let r = self.runner;
        let prefix = r.texts.prefix.get(&self.file).map_or("", String::as_str);
        let setup = (self.edit.load == Load::Setup)
            .then(|| forge_core::template::fill(&r.texts.setup, &[("setup", &r.setup.named)]));
        let shuffle = (self.edit.order == Order::Shuffle).then(|| r.texts.shuffle.clone());
        let parts: Vec<String> = setup.into_iter().chain(shuffle).map(|p| format!("{prefix}{p}")).collect();
        let template = if self.before.is_none() { &value.what_created } else { &value.what };
        forge_core::template::fill(template, &[("added", &and_list(&parts)), ("file", &self.file)])
    }
}

/// The edit of a runner's config, where the runner counts (a config of its exists, or its rule is active) and the
/// config exists or is created; `None` when it gets none.
fn plan<'v>(setup: &Setup<'_>, r: &'v Runner, eco: &str, network: bool) -> Result<Option<Planned<'v>>, ExtError> {
    let own = first_existing(setup, &r.configs)?;
    if own.is_none() && !setup.req.active_rules.iter().any(|a| a.as_str() == r.rule) {
        return Ok(None);
    }
    let file = own.unwrap_or_else(|| r.otherwise.clone());
    let before = setup.read(&file)?;
    if before.is_none() && !r.create {
        return Ok(None);
    }
    let (setup_ok, shuffle_ok) = match &r.version {
        Some(v) => {
            let have = version(setup, eco, &v.package)?;
            (in_range(&have, &v.setup)?, in_range(&have, &v.shuffle)?)
        }
        None => (true, true),
    };
    // the setup file is loaded only where it exists: its text is the setup's template, not in the request
    let loads = network && setup_ok && setup.unit().is_file(&r.setup.file);
    let load = loads.then_some(r.setup.named.as_str());
    let order = if shuffle_ok { Order::Shuffle } else { Order::Kept };
    let edit = with_runner_setup(&file, before.as_deref(), &r.edit, load, order);
    Ok(edit.map(|edit| Planned { runner: r, file, before, edit }))
}

/// The first of `configs` that is a file of the unit.
fn first_existing(setup: &Setup<'_>, configs: &[String]) -> Result<Option<String>, ExtError> {
    for c in configs {
        if setup.read(c)?.is_some() {
            return Ok(Some(c.clone()));
        }
    }
    Ok(None)
}

/// The version of a package the project runs: its install's (`node_modules/<name>/package.json`), else the lowest
/// its declaration admits.
fn version(setup: &Setup<'_>, eco: &str, name: &str) -> Result<DepVersion, ExtError> {
    let installed = setup
        .read(&format!("node_modules/{name}/package.json"))?
        .and_then(|t| forge_core::jsonc::parse(&t).ok())
        .and_then(|v| v.get("version").and_then(Value::as_str).map(DepVersion::coerce));
    if let Some(v) = installed {
        return Ok(v);
    }
    Ok(setup
        .dependencies(eco)
        .find(|(n, _)| *n == name)
        .map_or(DepVersion::Unknown, |(_, v)| DepVersion::npm_lowest(v)))
}

/// Whether `have` is in the range `range` (the value's own).
fn in_range(have: &DepVersion, range: &str) -> Result<bool, ExtError> {
    let r = VersionRange::parse(range)
        .map_err(|e| ExtError::Unusable { what: format!("the version range {range}"), why: e.to_string() })?;
    Ok(have.satisfies(&r))
}
