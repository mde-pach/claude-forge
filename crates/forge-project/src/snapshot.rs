//! The session plan's snapshot (09.18–09.20): what the hooks' decisions read of a Project's stages, one owned value,
//! saved with what it was built from. A hook reads the saved one while every answer it was built from is the same,
//! else the stages build it again ([`Stages::snapshot`]). Each field is taken from the stage a command reads.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use forge_core::fs::modified;
use forge_core::hash::Sha256Hex;
use forge_core::ids::{CapabilityId, RuleId, ToolId};
use forge_core::state::StateFile;
use forge_model::ports::WorkTree;
use forge_model::{Audience, ConditionInputs, FactValue, Plan, RepoFiles, Trace, UnitId, Where};
use forge_packs::Catalog;
use forge_packs::ids::RoleName;
use forge_packs::model::code::Builtin;
use forge_packs::model::items::{Action, Enforcement, PolicyBody};
use forge_packs::model::support::{RoleMarker, Tool};
use forge_packs::source::PROJECT_DIRS;
use serde::{Deserialize, Serialize};

use crate::error::ProjectError;
use crate::inputs::{PERSONAL_FILE, PROJECT_FILE};
use crate::project::Project;
use crate::stages::{Stages, ToolAnswer};

/// Where an item is in effect: every unit, or these units' directories.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Placed {
    Everywhere,
    Units(Vec<String>),
}

impl Placed {
    fn of(w: &Where, plan: &Plan<'_, '_>) -> Placed {
        match w {
            Where::Everywhere => Placed::Everywhere,
            Where::Units(_) => Placed::Units(w.dirs(plan.facts().units())),
        }
    }
}

/// A policy or a rule in effect, and where.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct InEffect {
    id: RuleId,
    at: Placed,
}

/// A tool on the agent's PATH: Forge's launcher under each of its executables' names (06.101, 06.102).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Exposed {
    /// The tool.
    pub tool: ToolId,
    /// The names the agent calls it by.
    pub names: Vec<String>,
}

/// A refusal of a server's tools (09.49).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Refused {
    tools: Vec<String>,
    says: String,
}

/// A tool's server as the hooks see it (`serve.mcp`): its tools by kind, its refusals, the input keys naming paths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Server {
    tool: ToolId,
    server: String,
    read: Vec<String>,
    edit: Vec<String>,
    refused: Vec<Refused>,
    paths: Vec<String>,
}

/// How a server's tool counts (09 "Tool kind").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerTool<'a> {
    /// It reads.
    Read,
    /// It edits.
    Edit,
    /// The facet of this tool refuses it, with this reason.
    Refused(&'a ToolId, &'a str),
    /// Anything else.
    Other,
}

/// A pack with norms: whether it is active and its norms that hold now (05.11–05.13).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackNorms {
    /// The pack's id.
    pub pack: String,
    /// Whether it is active.
    pub active: bool,
    /// Its norms that hold, as the norms files give them (`Plan::holding_norms`).
    pub holding: Vec<String>,
}

/// Whether a saved snapshot still holds.
enum Freshness {
    /// Every answer is the same.
    Same,
    /// Every answer is the same, a directory changed: its listing gave these times.
    Listed(BTreeMap<String, Duration>),
    /// An answer changed.
    Changed,
}

/// What the snapshot was built from, besides the bytes its fingerprint covers (09.20).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Built {
    /// The fingerprint.
    key: String,
    /// The files of roles marked `packaging`, covered by their bytes.
    packaging: Vec<String>,
    /// The tool table's answers the plan asked.
    tools: Vec<ToolAnswer>,
    /// What the plan read of the repository's files, with what it found.
    trace: Trace,
    /// The globs of the conditions and of the roles the policies in effect name, and the repository files they
    /// matched.
    globs: Vec<String>,
    matched: Vec<String>,
    /// Each directory holding a repository file, and the root (`""`), with its modification time: a file added or
    /// removed changes its directory's, so the listing is asked again only then.
    dirs: BTreeMap<String, Duration>,
}

/// What the hooks' decisions read of a Project: one value, built only from its stages (plan decision 7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    /// The units' directories (the root as `""`).
    units: Vec<String>,
    /// The policies in effect for someone.
    policies: Vec<InEffect>,
    /// The rules in effect for someone whose enforcement in effect runs `test-edits` (09.50).
    test_edits: Vec<InEffect>,
    /// The units where an active rule needs the type service (09.29, `Plan::type_units`).
    pub type_units: Vec<String>,
    /// The repository facts at the root, by fact name.
    facts: BTreeMap<String, String>,
    /// The capabilities in effect (05.15, `Plan::capabilities_in_effect`).
    pub capabilities: Vec<CapabilityId>,
    /// The roles the file patterns of the policies in effect name that hold no file (04.123).
    empty_roles: BTreeSet<RoleName>,
    /// The tools whose launchers are put on the agent's PATH (06.101, 09.26).
    pub exposed: Vec<Exposed>,
    servers: Vec<Server>,
    /// Every pack with norms (05.11–05.13).
    pub norms: Vec<PackNorms>,
    /// The `config` notes a load gives: the entries of `forge.yaml` and the personal file that name nothing loaded
    /// (07.13).
    pub notes: Vec<String>,
    built: Built,
}

impl Snapshot {
    /// The directory of the unit holding `path` (repository-relative): the deepest unit holding it, as the facts say.
    pub fn unit_of(&self, path: &str) -> &str {
        forge_core::relpath::deepest(&self.units, path).map_or("", String::as_str)
    }

    /// Whether `at` holds the unit of `path`.
    fn covers(&self, at: &Placed, path: &str) -> bool {
        match at {
            Placed::Everywhere => true,
            Placed::Units(dirs) => dirs.iter().any(|d| d == self.unit_of(path)),
        }
    }

    /// The policies in effect in the unit holding `path` (09.41).
    pub fn policies_at(&self, path: &str) -> impl Iterator<Item = &RuleId> {
        self.policies.iter().filter(move |p| self.covers(&p.at, path)).map(|p| &p.id)
    }

    /// The rules running `test-edits` in effect in the unit holding `path` (09.50).
    pub fn test_edit_rules_at(&self, path: &str) -> impl Iterator<Item = &RuleId> {
        self.test_edits.iter().filter(move |p| self.covers(&p.at, path)).map(|p| &p.id)
    }

    /// Whether a role a policy in effect names holds no file here.
    pub fn role_is_empty(&self, role: &RoleName) -> bool {
        self.empty_roles.contains(role)
    }

    /// A repository fact at the root.
    pub fn fact(&self, name: &str) -> Option<&str> {
        self.facts.get(name).map(String::as_str)
    }

    /// How a server's tool counts.
    pub fn server_tool(&self, server: &str, tool: &str) -> ServerTool<'_> {
        let Some(s) = self.servers.iter().find(|s| s.server == server) else {
            return ServerTool::Other;
        };
        if let Some(r) = s.refused.iter().find(|r| r.tools.iter().any(|t| t == tool)) {
            ServerTool::Refused(&s.tool, &r.says)
        } else if s.edit.iter().any(|t| t == tool) {
            ServerTool::Edit
        } else if s.read.iter().any(|t| t == tool) {
            ServerTool::Read
        } else {
            ServerTool::Other
        }
    }

    /// The paths a server's tool input names: its fields under the server's `paths` keys, the empty ones left out
    /// (04.97).
    pub fn server_paths<'f>(&self, server: &str, fields: &'f [(String, String)]) -> Vec<&'f str> {
        let keys = self.servers.iter().find(|s| s.server == server).map(|s| s.paths.as_slice()).unwrap_or_default();
        keys.iter()
            .filter_map(|k| fields.iter().find(|(f, _)| f == k))
            .map(|(_, v)| v.as_str())
            .filter(|v| !v.is_empty())
            .collect()
    }
}

/// Whether an enforcement runs an engine function a rule's `review` rests on (`test-edits`, 04.20).
fn runs_test_edits(e: &Enforcement) -> bool {
    e.actions().any(
        |a| matches!(a, Action::Function { function, .. } if function.builtin() == Builtin::Function { review: true }),
    )
}

/// The server part of a tool's `serve` facet (spec 06 Formats, `serve.mcp`).
fn server_of(tool: &Tool) -> Option<Server> {
    let mcp = tool.serve.as_ref()?.mcp.as_ref()?;
    let tools = mcp.tools.clone().unwrap_or_default();
    let refused = tools.refused.into_iter().map(|r| Refused { tools: r.tools, says: r.says }).collect();
    Some(Server {
        tool: tool.id.clone(),
        server: mcp.server.clone(),
        read: tools.read,
        edit: tools.edit,
        refused,
        paths: mcp.paths.clone(),
    })
}

/// The tools put on the agent's PATH (06.101): only a tool the project uses itself. One without a pin when a rule
/// in effect calls it; a pinned one where a unit declares its package or its pin's `expose.when` holds at the root,
/// never where only Forge's rules run it. The catalog lists tools in id order.
fn exposed<'c>(plan: &Plan<'_, 'c>, catalog: &'c Catalog) -> Vec<Exposed> {
    let facts = plan.facts();
    let called: BTreeSet<&ToolId> = plan
        .rules()
        .flat_map(|r| r.units.iter())
        .flat_map(|u| u.enforcements.iter())
        .filter(|e| e.in_effect())
        .flat_map(|e| e.enforcement.tools())
        .collect();
    let judge = plan.judge();
    let declared = |t: &Tool| {
        facts
            .units()
            .all()
            .iter()
            .any(|u| t.packages.iter().any(|(eco, pkg)| facts.depends_on(u.id(), eco.as_str(), pkg)))
    };
    catalog
        .tools()
        .filter(|t| match t.is_pinned() {
            false => called.contains(&t.id),
            true => {
                declared(t)
                    || t.provision
                        .as_ref()
                        .and_then(|p| p.expose.as_ref())
                        .is_some_and(|c| judge.eval(c, UnitId::ROOT).holds())
            }
        })
        .map(|t| Exposed { tool: t.id.clone(), names: forge_tools::resolve::executables(t) })
        .collect()
}

/// Every pack with norms, with what holds of them in `plan`.
fn pack_norms(plan: &Plan<'_, '_>, catalog: &Catalog) -> Vec<PackNorms> {
    let holding = plan.holding_norms();
    catalog
        .packs()
        .filter(|p| !p.norms.is_empty())
        .map(|pack| PackNorms {
            pack: pack.id.to_string(),
            active: plan.activation().at(&pack.id).is_some(),
            holding: holding.iter().filter(|(n, _)| n.pack.id == pack.id).map(|(_, t)| t.clone()).collect(),
        })
        .collect()
}

/// The modification time of each directory holding one of `paths` (repository-relative) under `root`, and of the
/// root.
fn dir_times(root: &Path, paths: &[String]) -> BTreeMap<String, Duration> {
    let mut dirs: BTreeSet<&str> = BTreeSet::from([""]);
    for p in paths {
        dirs.extend(p.match_indices('/').map(|(i, _)| &p[..i]));
    }
    dirs.into_iter().filter_map(|d| Some((d.to_owned(), modified(&root.join(d))?))).collect()
}

fn add_file(text: &mut String, shown: &str, path: &Path) {
    let digest =
        std::fs::read(path).map_or_else(|_| "absent".to_owned(), |b| Sha256Hex::of_bytes(&b).as_str().to_owned());
    text.push_str(&format!("{shown}\t{digest}\n"));
}

fn add_tree(text: &mut String, root: &Path, dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        let shown = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().into_owned();
        if p.is_dir() {
            add_tree(text, root, &p);
        } else {
            add_file(text, &shown, &p);
        }
    }
}

impl Project<'_> {
    fn snapshot_file(&self) -> StateFile<Option<Snapshot>> {
        let home = &self.world.home;
        StateFile::new(home, home.snapshot_file(self.repository().map(|r| &r.id)))
    }

    /// The fingerprint of the saved snapshot, whatever its freshness; empty when there is none: what `forge exec`
    /// keeps its launches for (06.102).
    pub fn snapshot_key(&self) -> String {
        self.snapshot_file().read().map(|s| s.built.key).unwrap_or_default()
    }
}

impl Stages<'_, '_> {
    /// The snapshot of these stages for the hooks of the level whose records are `records` (09.18–09.20): the saved one
    /// when every answer it was built from is the same, else built from the stages and saved. A snapshot that
    /// cannot be saved is still read; the next hook builds it again.
    pub fn snapshot(&self, records: &[PathBuf]) -> Result<Snapshot, ProjectError> {
        let file = self.project().snapshot_file();
        if let Some(mut saved) = file.read() {
            match self.freshness(records, &saved) {
                Freshness::Same => return Ok(saved),
                Freshness::Listed(dirs) => {
                    // the same answers in changed directories: kept, with their times now
                    saved.built.dirs = dirs;
                    let _ = file.write(&Some(saved.clone()));
                    return Ok(saved);
                }
                Freshness::Changed => {}
            }
        }
        let snapshot = self.build_snapshot(records)?;
        let _ = file.write(&Some(snapshot.clone()));
        Ok(snapshot)
    }

    /// The fingerprint of what a snapshot was built from (09.20): this Forge's version, the records, `forge.yaml`, the
    /// personal file and the project's packs and items (the `.forge/` directories the loader reads) by their bytes, the
    /// `packaging` files by theirs, and the tool table's answer to each question in `tools` now.
    fn fingerprint(&self, records: &[PathBuf], packaging: &[String], tools: &[ToolAnswer]) -> String {
        let mut text = format!("forge {}\n", forge_core::FORGE_VERSION);
        for r in records {
            add_file(&mut text, &r.to_string_lossy(), r);
        }
        if let Some(root) = self.project().root() {
            add_file(&mut text, PROJECT_FILE, &root.join(PROJECT_FILE));
            add_file(&mut text, PERSONAL_FILE, &root.join(PERSONAL_FILE));
            // the directories of `.forge/` the packs load from, as the loader reads them
            for dir in PROJECT_DIRS {
                add_tree(&mut text, root, &root.join(".forge").join(dir));
            }
            for p in packaging {
                add_file(&mut text, p, &root.join(p));
            }
        }
        if !tools.is_empty() {
            let table = self.tools().ok();
            for a in tools {
                let now = table.map(|t| t.configured(&a.tool, &a.unit));
                text.push_str(&format!("tool {} {} {now:?}\n", a.tool, a.unit));
            }
        }
        Sha256Hex::of_bytes(text.as_bytes()).as_str().to_owned()
    }

    /// Whether every answer `saved` was built from is the same now (09.20): its fingerprint, what the plan read of
    /// the repository's files, and the files its conditions' globs match, the repository listed only when a
    /// directory changed.
    fn freshness(&self, records: &[PathBuf], saved: &Snapshot) -> Freshness {
        let built = &saved.built;
        if built.key != self.fingerprint(records, &built.packaging, &built.tools) {
            return Freshness::Changed;
        }
        let Some(root) = self.project().root() else {
            return Freshness::Same;
        };
        // a reader of the traced paths, without listing the repository; without the memory, which keeps only the files
        // a listing holds
        if !RepoFiles::new(Vec::new(), Box::new(WorkTree::new(root))).still(&built.trace) {
            return Freshness::Changed;
        }
        if built.dirs.iter().all(|(d, t)| modified(&root.join(d)).as_ref() == Some(t)) {
            return Freshness::Same;
        }
        let (Some(globs), Ok(files)) = (ConditionInputs::from_globs(built.globs.iter().cloned()), self.repo_files())
        else {
            return Freshness::Changed;
        };
        if globs.matching(files.paths().iter().map(String::as_str)).iter().eq(built.matched.iter()) {
            Freshness::Listed(dir_times(root, files.paths()))
        } else {
            Freshness::Changed
        }
    }

    fn build_snapshot(&self, records: &[PathBuf]) -> Result<Snapshot, ProjectError> {
        let plan = self.plan()?;
        let catalog = self.catalog()?;
        let facts = plan.facts();
        let binds = |b: &forge_model::Binding| b.audience() != Audience::Nobody;
        let in_effect: Vec<&forge_model::PlannedPolicy<'_>> =
            plan.policies().filter(|p| binds(&p.binding) && p.is_active()).collect();
        let policies = in_effect
            .iter()
            .filter_map(|p| Some(InEffect { id: p.policy.id.clone(), at: Placed::of(p.placement.at()?, plan) }))
            .collect();
        // the roles a behaviour's file patterns name (04.123): whether each holds a file, and its globs as inputs
        let named: BTreeSet<&RoleName> = in_effect
            .iter()
            .filter_map(|p| match &p.policy.body {
                PolicyBody::Behaviour(b) => Some(b),
                PolicyBody::Controls { .. } => None,
            })
            .flat_map(|b| b.files().flat_map(|(_, f)| f.roles()))
            .collect();
        let role_globs = named
            .iter()
            .filter_map(|r| facts.roles().get(r))
            .flat_map(|r| r.patterns().iter().map(|p| p.glob.as_str().to_owned()));
        let globs: Vec<String> = plan.condition_inputs().globs().into_iter().chain(role_globs).collect();
        let matched = ConditionInputs::from_globs(globs.iter().cloned())
            .map(|g| g.matching(facts.files().paths().iter().map(String::as_str)).into_iter().collect())
            .unwrap_or_default();
        // a rule's units are where it is in effect for someone (`PlannedRule::units`)
        let test_edits = plan
            .rules()
            .map(|r| {
                let mut dirs: Vec<String> = r
                    .units
                    .iter()
                    .filter(|u| u.enforcements.iter().any(|e| e.in_effect() && runs_test_edits(e.enforcement)))
                    .map(|u| facts.units().get(u.unit).dir().to_owned())
                    .collect();
                dirs.sort();
                InEffect { id: r.rule.id.clone(), at: Placed::Units(dirs) }
            })
            .filter(|r| !matches!(&r.at, Placed::Units(d) if d.is_empty()))
            .collect();
        let root_facts = facts
            .facts_of(UnitId::ROOT)
            .into_iter()
            .filter_map(|(name, v)| match v {
                FactValue::Known { value, .. } => Some((name.to_string(), value)),
                FactValue::Unknown => None,
            })
            .collect();
        let files = facts.files();
        let packaging: Vec<String> =
            files.paths().iter().filter(|p| facts.is_marked(RoleMarker::Packaging, p)).cloned().collect();
        let tools = self.tool_answers();
        let dirs = self.project().root().map(|r| dir_times(r, files.paths())).unwrap_or_default();
        let built = Built {
            key: self.fingerprint(records, &packaging, &tools),
            packaging,
            tools,
            trace: files.observed(),
            globs,
            matched,
            dirs,
        };
        Ok(Snapshot {
            units: facts.units().all().iter().map(|u| u.dir().to_owned()).collect(),
            policies,
            test_edits,
            type_units: plan.type_units(|_| true),
            facts: root_facts,
            capabilities: plan.capabilities_in_effect().map(|c| c.id.clone()).collect(),
            empty_roles: named.into_iter().filter(|r| facts.role_is_empty(r)).cloned().collect(),
            exposed: exposed(plan, catalog),
            servers: catalog.tools().filter_map(server_of).collect(),
            norms: pack_norms(plan, catalog),
            notes: self.project().unknown_ids()?.iter().map(ToString::to_string).collect(),
            built,
        })
    }
}
