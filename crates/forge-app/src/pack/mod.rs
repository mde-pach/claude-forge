//! `forge pack validate | test | dump` (02.58–02.67, 11.38) and the published schemas.

mod catalogue;
mod files;
mod install;
mod judge;
mod policy;
mod project;
mod rules;
mod test;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use forge_core::world::World;
use forge_packs::model::items::Rule;
use forge_packs::{Catalog, Inputs, Issue, IssueLevel};
use forge_tools::ToolSpecs;
use forge_tools::audit::Expect;
use serde_json::{Value, json};

pub use self::test::test;
use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::project::{inputs_with_dir, repository};
use crate::status::pretty;

/// The packs a pack command loads: the bundled ones, and the repository's when inside one.
fn inputs(world: &World, dir: Option<&Path>) -> Result<(Inputs, Option<PathBuf>), AppError> {
    if let Some(d) = dir {
        return Ok((inputs_with_dir(d)?, None));
    }
    match repository(world) {
        Ok(root) => Ok((Inputs::with_project(&root).map_err(|e| AppError::io(root.join(".forge"), e))?, Some(root))),
        Err(AppError::NotInRepository | AppError::NoGit) => Ok((Inputs::bundled_only(), None)),
        Err(e) => Err(e),
    }
}

fn issue_json(i: &Issue) -> Value {
    json!({"file": i.file, "pointer": i.pointer, "severity": <&str>::from(i.level), "message": i.message})
}

/// `forge pack validate [<dir>] [--json]`: every load issue and warning; exit 1 iff a load issue exists (02.58).
pub fn validate(ctx: &Context<'_>, dir: Option<&Path>, json: bool) -> Result<Exit, AppError> {
    let (inputs, _) = inputs(ctx.world, dir)?;
    let issues: Vec<Issue> = match Catalog::load(&inputs, &ctx.inventory()) {
        Ok(c) => c.warnings().iter().cloned().collect(),
        Err(issues) => issues.into_vec(),
    };
    let failed = issues.iter().any(|i| i.level == IssueLevel::Error);
    let mut out = String::new();
    for i in &issues {
        if json {
            out.push_str(&issue_json(i).to_string());
        } else {
            out.push_str(&format!("{}: {i}", <&str>::from(i.level)));
        }
        out.push('\n');
    }
    ctx.out.print(&out)?;
    Ok(Exit::no_when(failed))
}

/// `forge pack schemas`: the published JSON Schemas, as `(path, schema)` (02 Formats).
pub fn schemas() -> Vec<(String, Value)> {
    forge_packs::schemas()
}

fn file_json(root: Option<&Path>, p: &forge_packs::model::Provenance) -> Value {
    let text = p.file.read(root).unwrap_or_default();
    let value = forge_core::yaml::parse_strict(&text).unwrap_or(Value::Null);
    json!({"file": p.file.shown(), "value": value})
}

/// `forge pack dump`: the loaded packs as one JSON object, each pack with its manifest and every item of every
/// kind (11.38).
pub fn dump(ctx: &Context<'_>) -> Result<Exit, AppError> {
    let (inputs, root) = inputs(ctx.world, None)?;
    let catalog = Catalog::load(&inputs, &ctx.inventory()).map_err(|i| AppError::Packs(i.into_vec()))?;
    let root = root.as_deref();
    let mut packs = serde_json::Map::new();
    for pack in catalog.packs() {
        let mine = |owner: &forge_packs::model::Owner| owner.pack() == Some(&pack.id);
        let of = |items: Vec<(&str, &forge_packs::model::Provenance)>| -> Value {
            Value::Object(
                items
                    .into_iter()
                    .filter(|(_, p)| mine(&p.owner))
                    .map(|(id, p)| (id.to_owned(), file_json(root, p)))
                    .collect(),
            )
        };
        let entry = json!({
            "manifest": file_json(root, &pack.provenance),
            "rules": of(catalog.rules().map(|r| (r.id.as_str(), &r.provenance)).collect()),
            "policies": of(catalog.policies().map(|r| (r.id.as_str(), &r.provenance)).collect()),
            "capabilities": of(catalog.capabilities().map(|r| (r.id.as_str(), &r.provenance)).collect()),
            "catalogues": of(catalog.catalogues().map(|r| (r.id.as_str(), &r.provenance)).collect()),
            "setups": of(catalog.setups().map(|r| (r.id.as_str(), &r.provenance)).collect()),
            "roles": of(catalog.roles().map(|r| (r.name.as_str(), &r.provenance)).collect()),
            "tools": of(catalog.tools().map(|r| (r.id.as_str(), &r.provenance)).collect()),
            "commands": of(catalog.commands().map(|r| (r.id.as_str(), &r.provenance)).collect()),
        });
        packs.insert(pack.id.to_string(), entry);
    }
    ctx.out.print(&format!("{}\n", pretty(&json!({ "packs": packs }))))?;
    Ok(Exit::Done)
}

/// One case's result (02.67).
struct CaseLine {
    item: String,
    case: usize,
    expect: Expect,
    passed: bool,
    detail: String,
    /// How long the case ran (0 for a case that did not get to run).
    ms: u64,
}

/// The rule cases of one `forge pack test` (04.83, 04.84).
struct RuleCases<'a> {
    ctx: &'a Context<'a>,
    catalog: &'a Catalog,
    scratch: &'a Path,
    /// One lock per test project being installed: two cases with the same packages install them once.
    installs: Mutex<BTreeMap<String, Arc<Mutex<()>>>>,
    /// The type services started so far.
    started: Arc<Started>,
    /// The catalog's tool specs, made once for every case's installs.
    specs: ToolSpecs,
}

/// The type services one `forge pack test` started, by socket. Each is stopped when its repository's cases end; what
/// is left when the test ends, fails, panics or is interrupted is stopped by [`Started::close`] (dropping this closes
/// it too): a pack test leaves no service running.
#[derive(Default)]
struct Started {
    /// Read-held while services start; write-held to close it, so that closing waits for the starts in progress
    /// and no start begins after it (`true`: closed).
    gate: std::sync::RwLock<bool>,
    sockets: Mutex<BTreeSet<PathBuf>>,
}

/// An installed environment of a case's packages: its directory name in a project, and where it is.
struct Installed {
    dir: String,
    at: PathBuf,
}

/// A rule case made ready to run: its committed head, its change, its installed environments, and the repository it
/// shares with the cases of its language and declared packages.
struct Prepared<'r> {
    rule: &'r Rule,
    expect: Expect,
    index: usize,
    head: BTreeMap<String, String>,
    files: BTreeMap<String, String>,
    installed: Vec<Installed>,
    /// The repository it runs in: its language, declared packages and installs; `None`: a fresh one of its own
    /// (the case has its own `forge.yaml` or packs).
    shared: Option<String>,
}

/// One case repository, as its cases share it: where it is, the files the last case left, the type services'
/// units, whether the repository exists.
struct Shared<'d> {
    dir: &'d Path,
    previous: BTreeMap<String, String>,
    typed: BTreeSet<String>,
    ready: bool,
}
