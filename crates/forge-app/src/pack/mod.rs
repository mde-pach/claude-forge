//! `forge pack validate | test | dump` (02.58–02.67, 11.38).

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

use forge_check::Trigger;
use forge_project::packs::model::items::{Capability, Executable, Rule};
use forge_project::packs::{Catalog, Issue, IssueLevel};
use forge_project::{PackHost, Project, Repository};
use forge_tools::ToolTable;
use forge_tools::audit::Expect;
use serde_json::{Value, json};

pub use self::test::test;
use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::project::HOT_PATH;
use crate::status::pretty;

/// The Project of a pack command (02.58, 02.62, 11.38) under `trigger` (08.69): the bundled packs, and the
/// repository's when inside one, the bundled files checked as the project's are.
fn pack_project<'c>(ctx: &Context<'c>, trigger: Trigger) -> Result<Project<'c>, AppError> {
    Ok(Project::pack_tool(ctx.world, ctx.registry, true, trigger)?)
}

fn issue_json(i: &Issue) -> Value {
    json!({"file": i.file, "pointer": i.pointer, "severity": <&str>::from(i.level), "message": i.message})
}

/// `forge pack validate [<dir>] [--json]`: every load issue and warning; exit 1 iff a load issue exists (02.58).
pub fn validate(ctx: &Context<'_>, dir: Option<&Path>, json: bool) -> Result<Exit, AppError> {
    let project = match dir {
        Some(dir) => Project::packs_dir(ctx.world, ctx.registry, dir),
        None => pack_project(ctx, HOT_PATH)?,
    };
    let issues = project.load_issues()?;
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

fn file_json(root: Option<&Path>, p: &forge_project::packs::model::Provenance) -> Value {
    let text = p.file.read(root).unwrap_or_default();
    let value = forge_core::yaml::parse_strict(&text).unwrap_or(Value::Null);
    json!({"file": p.file.shown(), "value": value})
}

/// A capability of the dump: as its file writes it, or, for a move (05.107), which no file writes, as Forge made it.
fn capability_json(root: Option<&Path>, c: &Capability) -> Value {
    let mut entry = file_json(root, &c.provenance);
    if c.moves.is_some() {
        let made = &c.offer;
        entry["value"] = json!({
            "description": made.description, "relevant": made.relevant, "deliver": made.deliver, "text": made.text,
        });
    }
    entry
}

/// `forge pack dump`: the loaded packs as one JSON object, each pack with its manifest and every item of every
/// kind (11.38).
pub fn dump(ctx: &Context<'_>) -> Result<Exit, AppError> {
    let project = pack_project(ctx, HOT_PATH)?;
    let catalog = project.catalog()?;
    let root = project.root();
    let mut packs = serde_json::Map::new();
    for pack in catalog.packs() {
        let mine = |owner: &forge_project::packs::model::Owner| owner.pack() == Some(&pack.id);
        let of = |items: Vec<(&str, &forge_project::packs::model::Provenance)>| -> Value {
            Value::Object(
                items
                    .into_iter()
                    .filter(|(_, p)| mine(&p.owner))
                    .map(|(id, p)| (id.to_owned(), file_json(root, p)))
                    .collect(),
            )
        };
        let capabilities: serde_json::Map<String, Value> = (catalog.capabilities())
            .filter(|c| mine(&c.provenance.owner))
            .map(|c| (c.offer.id.to_string(), capability_json(root, c)))
            .collect();
        let entry = json!({
            "manifest": file_json(root, &pack.provenance),
            "rules": of(catalog.rules().map(|r| (r.id.as_str(), &r.provenance)).collect()),
            "policies": of(catalog.policies().map(|r| (r.id.as_str(), &r.provenance)).collect()),
            "capabilities": capabilities,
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
    /// The type services started so far.
    started: Arc<Started>,
    /// The pack tool's tool table: every case's installs go through it.
    tools: &'a ToolTable<'a>,
    /// The pack tool's door into pack code.
    host: &'a PackHost<'a>,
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
    executable: Executable,
    installed: Vec<Installed>,
    /// The repository it runs in: its language, declared packages and installs; `None`: a fresh one of its own
    /// (the case has its own `forge.yaml` or packs).
    shared: Option<String>,
}

/// One case repository, as its cases share it: where it is, the files the last case left, the type services'
/// units, whether the repository exists.
struct Shared {
    repository: Repository,
    previous: BTreeMap<String, String>,
    typed: BTreeSet<String>,
    /// The repository's type service socket, as its Project's runtime places it.
    socket: Option<PathBuf>,
    ready: bool,
}
