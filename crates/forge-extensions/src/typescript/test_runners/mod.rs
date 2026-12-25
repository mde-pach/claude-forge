//! The setup action `test-runners` (pack `typescript`): for each JavaScript test runner the project uses, a setup
//! file loaded before each test file and a random order, in the config the runner reads, where it is data (JSON,
//! TOML) or one of the few shapes of code understood (the keys go first in the config's one object). Each edit
//! only adds: a value the project set is never changed, and a file whose shape is not one of these is left alone.
//! The setup file is written from the setup's template where a config is made to load it and it is not there.
//!
//! A runner counts where one of its configs exists or its rule is active in the unit.

use std::collections::BTreeMap;

use forge_core::keypath::Segments;
use forge_core::pattern::Pattern;
use forge_core::template::{Hole, Template, one_of};
use forge_sdk::PackageOf;
use forge_sdk::setup::{DevPackage, FileEdit, SetupResponse};
use forge_sdk::version::{DepVersion, npm_lowest};
use serde::Deserialize;

use crate::support::{ExtError, Setup};

mod edit;

use edit::{Load, Order, RunnerEdit, with_runner_setup};

/// The action's value; the setup file's package is one the setup waits for until the project declares it (05.82).
#[derive(Debug, Clone, Deserialize)]
struct RunnersValue {
    runners: Vec<Runner>,
    network: Network,
    /// What a test then fails for, said when the random order is turned on (05.70).
    shuffle_why: String,
}

/// The setup file's package; not where the project declares one of `unless`.
#[derive(Debug, Clone, Deserialize)]
struct Network {
    package: PackageOf,
    #[serde(default)]
    unless: Vec<PackageOf>,
    /// What a test then fails for, said when a config loads the setup file (05.70).
    why: String,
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
    since: Option<Since>,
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
    object: Option<Pattern>,
    #[serde(default)]
    created: Option<Template<CreatedHole>>,
    #[serde(default)]
    table: Option<Segments>,
    #[serde(default)]
    under: BTreeMap<String, String>,
    #[serde(default)]
    skip: Vec<String>,
}

/// The setup file, written from the setup's `template` and named in the config as `as`.
#[derive(Debug, Clone, Deserialize)]
struct SetupFile {
    file: String,
    template: String,
    #[serde(rename = "as")]
    named: String,
}

/// The runner's package at the versions that read the setup file, and at those that read the random order.
#[derive(Debug, Clone, Deserialize)]
struct Since {
    setup: PackageOf,
    shuffle: PackageOf,
}

/// What the text of a created config holds.
#[derive(Debug, Clone, Copy, strum::EnumString, strum::VariantNames)]
#[strum(serialize_all = "snake_case")]
enum CreatedHole {
    /// `{members}`: a line of each member added.
    Members,
}

impl Hole for CreatedHole {
    fn parse(name: &str) -> Result<CreatedHole, String> {
        one_of(name)
    }
}

pub(crate) fn code(setup: &Setup<'_>) -> Result<SetupResponse, ExtError> {
    let value: RunnersValue = setup.value()?;
    let net = &value.network;
    let network_wanted = !net.unless.iter().any(|p| setup.req.declares(p));
    let mut planned: Vec<Planned<'_>> = Vec::new();
    for r in &value.runners {
        planned.extend(plan(setup, r, network_wanted)?);
    }
    if planned.is_empty() {
        return Ok(SetupResponse::NothingToDo);
    }
    let loads = planned.iter().any(|p| p.edit.load == Load::Setup);
    let packages: Vec<DevPackage> =
        (loads && !setup.req.declares(&net.package)).then(|| (&net.package).into()).into_iter().collect();
    let shuffles = planned.iter().any(|p| p.edit.order == Order::Shuffle);
    let whys = [(loads, &net.why), (shuffles, &value.shuffle_why)];
    let whys = whys.into_iter().filter(|(added, _)| *added).map(|(_, why)| why.clone()).collect();
    let write = |path: &str, content: &str| FileEdit::Write { path: path.to_owned(), content: content.to_owned() };
    let mut edits: Vec<FileEdit> = planned.iter().map(|p| write(&p.file, &p.edit.text)).collect();
    // runners share a setup file: one is written once
    let loaded: BTreeMap<&str, &str> = planned
        .iter()
        .filter(|p| p.edit.load == Load::Setup)
        .map(|p| (p.setup.file.as_str(), p.setup.template.as_str()))
        .collect();
    for (file, template) in loaded.into_iter().filter(|(file, _)| !setup.unit().is_file(file)) {
        edits.push(write(file, setup.req.template(template)?));
    }
    Ok(SetupResponse::Proposed { edits, packages, whys })
}

/// A runner's config edit: its config, the edit, and the setup file it may load.
struct Planned<'r> {
    file: String,
    edit: RunnerEdit,
    setup: &'r SetupFile,
}

/// The edit of a runner's config, where the runner counts (a config of its exists, or its rule is active) and the
/// config exists or is created; `None` when it gets none.
fn plan<'r>(setup: &Setup<'_>, r: &'r Runner, network: bool) -> Result<Option<Planned<'r>>, ExtError> {
    let own = first_existing(setup, &r.configs)?;
    if own.is_none() && !setup.req.active_rules.iter().any(|a| a.as_str() == r.rule) {
        return Ok(None);
    }
    let file = own.unwrap_or_else(|| r.otherwise.clone());
    let before = setup.read(&file)?;
    if before.is_none() && !r.create {
        return Ok(None);
    }
    let reads = |of: fn(&Since) -> &PackageOf| r.since.as_ref().is_none_or(|since| runs(setup, of(since)));
    let (setup_ok, shuffle_ok) = (reads(|since| &since.setup), reads(|since| &since.shuffle));
    let load = (network && setup_ok).then_some(r.setup.named.as_str());
    let order = if shuffle_ok { Order::Shuffle } else { Order::Kept };
    let edit = with_runner_setup(&file, before.as_deref(), &r.edit, load, order);
    Ok(edit.map(|edit| Planned { file, edit, setup: &r.setup }))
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

/// Whether the project runs `package` at one of its versions: the installed one, else the lowest its declaration admits.
fn runs(setup: &Setup<'_>, package: &PackageOf) -> bool {
    let of = |versions: &BTreeMap<String, BTreeMap<String, String>>| {
        versions.get(package.ecosystem.as_str())?.get(&package.name).cloned()
    };
    let have = match (of(&setup.req.installed), of(&setup.req.dependencies)) {
        (Some(installed), _) => DepVersion::read(&installed),
        (None, Some(declared)) => npm_lowest(&declared),
        (None, None) => DepVersion::Unreadable,
    };
    package.range.as_ref().is_none_or(|range| have.satisfies(range))
}
