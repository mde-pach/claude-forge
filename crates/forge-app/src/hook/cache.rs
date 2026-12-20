//! The hook cache (09.18–09.20): what the hooks read of the session plan, kept under the state root with what it was
//! built from. A hook reads it without planning while every answer it was built from is the same: the record,
//! `forge.yaml`, the personal file, the project packs and items (`.forge/`, Forge's own outputs aside) and the files
//! of roles marked `packaging` by their bytes (the fingerprint); the repository files by what the plan read of them
//! (its trace: each file read and each pattern's answer); the files its conditions' globs match; and the tool table's
//! answers.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_apply::place::SHARED_RECORD;
use forge_core::hash::Sha256Hex;
use forge_core::ids::ToolId;
use forge_model::{ConditionInputs, FactValue, Plan, RepoFiles, Trace, UnitId, Where};
use forge_packs::Catalog;
use forge_packs::model::code::Builtin;
use forge_packs::model::items::{Action, Enforcement};
use forge_packs::model::support::{RoleMarker, SourceSpec};
use serde::{Deserialize, Serialize};

use crate::hook::error::HookError;
use crate::project::{PERSONAL_FILE, PROJECT_FILE};

/// `.forge/` directories that are Forge's outputs, not inputs of the plan.
const OUTPUT_DIRS: &[&str] = &["tools", "personal"];

/// Where an item is active.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Placed {
    /// Every unit.
    Everywhere,
    /// These units' directories.
    Units(Vec<String>),
}

impl Placed {
    fn of(w: &Where, plan: &Plan<'_, '_>) -> Placed {
        match w {
            Where::Everywhere => Placed::Everywhere,
            Where::Units(_) => Placed::Units(w.dirs(plan.facts().units())),
        }
    }

    /// Whether a path (repository-relative) is in one of its units.
    pub(crate) fn covers(&self, path: &str) -> bool {
        match self {
            Placed::Everywhere => true,
            Placed::Units(dirs) => dirs.iter().any(|d| forge_core::relpath::under(d, path)),
        }
    }
}

/// An active policy, or an active rule the hooks decide for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ActivePolicy {
    /// Its id.
    pub id: String,
    /// Where.
    pub at: Placed,
}

/// A refusal of a server's tools (09.49).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Refusal {
    /// The tools.
    pub tools: Vec<String>,
    /// Why.
    pub says: String,
}

/// A tool's server, as the hooks see it: its tools by kind and its refusals (`serve.mcp.tools`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Server {
    /// The tool that serves it.
    pub tool: String,
    /// The server's name (`mcp__<server>__<tool>`).
    pub server: String,
    /// Its read tools.
    pub read: Vec<String>,
    /// Its edit tools.
    pub edit: Vec<String>,
    /// Its refused tools.
    pub refused: Vec<Refusal>,
    /// The input keys its tools name paths with (`paths`, 04.97).
    pub paths: Vec<String>,
}

/// A tool on the agent's PATH: Forge's launcher under each of its executables' names (06.101, 06.102).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Exposed {
    /// The tool.
    pub tool: String,
    /// The names the agent calls it by.
    pub names: Vec<String>,
}

/// How a server's tool counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ServerTool<'a> {
    /// It reads.
    Read,
    /// It edits.
    Edit,
    /// The facet refuses it, with this reason.
    Refused(&'a str),
    /// Anything else.
    Other,
}

/// The tool table's answer to whether a tool is configured for a unit, as the plan asked it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ToolAnswer {
    /// The tool.
    pub tool: String,
    /// The unit's directory.
    pub unit: String,
    /// The answer.
    pub configured: bool,
}

/// What the hooks read of a session plan.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SessionPlan {
    /// The fingerprint of its inputs.
    pub key: String,
    /// The active policies.
    pub policies: Vec<ActivePolicy>,
    /// The repository facts at the root, by fact name.
    pub facts: BTreeMap<String, String>,
    /// The units whose active rules need the type service (09.29).
    pub type_units: Vec<String>,
    /// The active rules that run the engine function `test-edits`: the test-edit ask's (09.50).
    pub test_edits: Vec<ActivePolicy>,
    /// The tools whose launchers are put on the agent's PATH (06.101, 09.26).
    pub exposed: Vec<Exposed>,
    /// The tools' servers.
    pub servers: Vec<Server>,
    /// The files of roles marked `packaging`, an input of the fingerprint.
    pub packaging: Vec<String>,
    /// The globs the conditions of packs and items read (09.20): a file that matches them now and did not when
    /// the plan was built makes it stale.
    pub condition_globs: Vec<String>,
    /// The repository files those globs matched when the plan was built, inputs of the fingerprint.
    pub condition_files: Vec<String>,
    /// The entries of `forge.yaml` and the personal file that name nothing loaded (07.13), as `<file>: <pointer>:
    /// <message>`: recorded as `config` notes by each call that reads the plan.
    pub config_notes: Vec<String>,
    /// Every pack with norms: whether it is active and its norms that hold now (05.11–05.13).
    pub norms: Vec<PackNorms>,
    /// What the plan read of the repository's files, with what it found (09.20).
    pub trace: Trace,
    /// The tool table's answers the plan was built with (09.20).
    pub tool_configs: Vec<ToolAnswer>,
}

/// A pack's norms as the session plan has them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PackNorms {
    /// The pack's id.
    pub pack: String,
    /// Whether it is active.
    pub active: bool,
    /// Its norms that hold, trimmed, in the pack's order.
    pub holding: Vec<String>,
}

impl SessionPlan {
    /// The repository files its fingerprint covers by their bytes: the packaging files.
    fn files(&self) -> BTreeSet<&String> {
        self.packaging.iter().collect()
    }

    /// The paths a server's tool input names: its fields under the server's `paths` keys, the empty ones left out.
    pub(crate) fn server_paths<'f>(&self, server: &str, fields: &'f [(String, String)]) -> Vec<&'f str> {
        let keys = self.servers.iter().find(|s| s.server == server).map(|s| s.paths.as_slice()).unwrap_or_default();
        keys.iter()
            .filter_map(|k| fields.iter().find(|(f, _)| f == k))
            .map(|(_, v)| v.as_str())
            .filter(|v| !v.is_empty())
            .collect()
    }

    /// How a server's tool counts.
    pub(crate) fn server_tool(&self, server: &str, tool: &str) -> ServerTool<'_> {
        let Some(s) = self.servers.iter().find(|s| s.server == server) else {
            return ServerTool::Other;
        };
        if let Some(r) = s.refused.iter().find(|r| r.tools.iter().any(|t| t == tool)) {
            return ServerTool::Refused(&r.says);
        }
        if s.edit.iter().any(|t| t == tool) {
            ServerTool::Edit
        } else if s.read.iter().any(|t| t == tool) {
            ServerTool::Read
        } else {
            ServerTool::Other
        }
    }

    /// Builds the summary of `plan` (its fingerprint is set by the caller).
    pub(crate) fn of<'c>(plan: &Plan<'_, 'c>, catalog: &'c Catalog) -> SessionPlan {
        let facts = plan.facts();
        let policies = plan
            .policies()
            .filter(|p| p.binding.audience() != forge_model::Audience::Nobody)
            .filter_map(|p| {
                p.placement.at().map(|w| ActivePolicy { id: p.policy.id.to_string(), at: Placed::of(w, plan) })
            })
            .collect();
        let root_facts = facts
            .facts_of(UnitId::ROOT)
            .into_iter()
            .filter_map(|(name, v)| match v {
                FactValue::Known { value, .. } => Some((name.to_string(), value)),
                FactValue::Unknown => None,
            })
            .collect();
        let binding = |r: &&forge_model::PlannedRule<'_>| r.binding.audience() != forge_model::Audience::Nobody;
        let type_units = plan.type_units(|_| true);
        let test_edits = plan
            .rules()
            .filter(binding)
            .filter(|r| r.rule.enforce.iter().any(runs_test_edits))
            .filter_map(|r| {
                r.placement.at().map(|w| ActivePolicy { id: r.rule.id.to_string(), at: Placed::of(w, plan) })
            })
            .collect();
        let judge = plan.judge();
        let called: BTreeSet<&ToolId> = plan
            .rules()
            .filter(binding)
            .flat_map(|r| r.units.iter())
            .flat_map(|u| u.enforcements.iter())
            .filter(|e| e.in_effect())
            .flat_map(|e| e.enforcement.tools())
            .collect();
        // 06.101: only a tool the project uses itself. One without a pin when an active rule calls it; a pinned one
        // where a unit declares its package or its pin's `expose.when` holds at the root, never where only Forge's
        // rules run it. The catalog lists tools in id order.
        let declared = |t: &forge_packs::model::support::Tool| {
            facts
                .units()
                .all()
                .iter()
                .any(|u| t.packages.iter().any(|(eco, pkg)| facts.depends_on(u.id(), eco.as_str(), pkg)))
        };
        let exposed = catalog
            .tools()
            .filter(|t| match t.sources.iter().any(|s| matches!(s, SourceSpec::Pinned)) {
                false => called.contains(&t.id),
                true => {
                    declared(t)
                        || t.provision
                            .as_ref()
                            .and_then(|p| p.expose.as_ref())
                            .is_some_and(|c| judge.eval(c, UnitId::ROOT).holds())
                }
            })
            .map(|t| Exposed { tool: t.id.to_string(), names: forge_tools::resolve::executables(t) })
            .collect();
        let servers = catalog
            .tools()
            .filter_map(|t| Some(server_of(t.id.to_string(), t.serve.as_ref()?.mcp.as_ref()?)))
            .collect();
        let packaging =
            facts.files().paths().iter().filter(|p| facts.is_marked(RoleMarker::Packaging, p)).cloned().collect();
        SessionPlan {
            key: String::new(),
            policies,
            facts: root_facts,
            type_units,
            test_edits,
            exposed,
            servers,
            packaging,
            config_notes: Vec::new(),
            norms: pack_norms(plan, catalog),
            trace: facts.files().observed(),
            tool_configs: Vec::new(),
            condition_globs: plan.condition_inputs().globs(),
            condition_files: plan.condition_inputs().matched().iter().cloned().collect(),
        }
    }
}

/// Every pack with norms, with what holds of them in `plan`.
fn pack_norms(plan: &Plan<'_, '_>, catalog: &Catalog) -> Vec<PackNorms> {
    catalog
        .packs()
        .filter(|p| !p.norms.is_empty())
        .map(|pack| PackNorms {
            pack: pack.id.to_string(),
            active: plan.activation().at(&pack.id).is_some(),
            holding: plan
                .norms()
                .iter()
                .filter(|n| n.pack.id == pack.id && n.placement.at().is_some())
                .map(|n| n.norm.text.trim().to_owned())
                .filter(|t| !t.is_empty())
                .collect(),
        })
        .collect()
}

/// Whether an enforcement runs an engine function a rule's `review` rests on (`test-edits`, 04.20).
pub(crate) fn runs_test_edits(e: &Enforcement) -> bool {
    e.actions().any(
        |a| matches!(a, Action::Function { function, .. } if function.builtin() == Builtin::Function { review: true }),
    )
}

/// The server part of a tool's `serve` section (spec 06 Formats, `serve.mcp`).
fn server_of(tool: String, mcp: &forge_packs::model::tool_serve::McpServe) -> Server {
    let tools = mcp.tools.clone().unwrap_or_default();
    let refused = tools.refused.into_iter().map(|r| Refusal { tools: r.tools, says: r.says }).collect();
    Server { tool, server: mcp.server.clone(), read: tools.read, edit: tools.edit, refused, paths: mcp.paths.clone() }
}

/// The inputs of a session plan, by level.
#[derive(Debug, Clone)]
pub(crate) enum Inputs<'a> {
    /// A project: its root and the machine record.
    Project {
        /// The root.
        root: &'a Path,
        /// The machine record.
        machine_record: &'a Path,
    },
    /// The user level: its record.
    User {
        /// The user record.
        record: &'a Path,
    },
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

/// The fingerprint of a session plan's inputs, with `files` the packaging files and the files its conditions
/// matched when it was built.
pub(crate) fn fingerprint(inputs: &Inputs<'_>, files: &BTreeSet<&String>) -> String {
    let mut text = format!("forge {}\n", forge_core::FORGE_VERSION);
    match inputs {
        Inputs::Project { root, machine_record } => {
            add_file(&mut text, SHARED_RECORD, &root.join(SHARED_RECORD));
            add_file(&mut text, "machine record", machine_record);
            add_file(&mut text, PROJECT_FILE, &root.join(PROJECT_FILE));
            add_file(&mut text, PERSONAL_FILE, &root.join(PERSONAL_FILE));
            let forge = root.join(".forge");
            if let Ok(rd) = std::fs::read_dir(&forge) {
                let mut dirs: Vec<PathBuf> = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.file_name().is_none_or(|n| !OUTPUT_DIRS.iter().any(|o| n == *o)))
                    .collect();
                dirs.sort();
                for d in dirs {
                    if d.is_dir() {
                        add_tree(&mut text, root, &d);
                    } else {
                        let shown = d.strip_prefix(root).unwrap_or(&d).to_string_lossy().into_owned();
                        add_file(&mut text, &shown, &d);
                    }
                }
            }
            for p in files {
                add_file(&mut text, p, &root.join(p));
            }
        }
        Inputs::User { record } => add_file(&mut text, "user record", record),
    }
    Sha256Hex::of_bytes(text.as_bytes()).as_str().to_owned()
}

/// The cache file of a level.
#[derive(Debug, Clone)]
pub(crate) struct PlanCache {
    file: forge_core::state::StateFile<Option<SessionPlan>>,
}

impl PlanCache {
    /// The cache of the repository `repo`'s level, or of the user level (`None`).
    pub(crate) fn of(
        home: &forge_core::world::home::Home,
        repo: Option<&forge_core::world::home::RepoId>,
    ) -> PlanCache {
        PlanCache { file: forge_core::state::StateFile::new(home, home.session_plan(repo)) }
    }

    /// The key of the cached plan (09.18), whatever its freshness; empty when there is none.
    pub(crate) fn key(&self) -> String {
        self.file.read().map(|p| p.key).unwrap_or_default()
    }

    /// The cached plan when every answer it was built from is the same (09.18, 09.20): the fingerprint; the files
    /// its conditions' globs match among those `listed` (read only then); what it read of them (its trace, files
    /// whose identity changed read again); and the tool table's answers (`tools_same`).
    pub(crate) fn fresh(
        &self,
        inputs: &Inputs<'_>,
        listed: impl FnOnce() -> Option<RepoFiles>,
        tools_same: impl FnOnce(&[ToolAnswer]) -> bool,
    ) -> Option<SessionPlan> {
        let cached = self.file.read()?;
        if cached.key != fingerprint(inputs, &cached.files()) {
            return None;
        }
        let files = listed()?;
        let now = ConditionInputs::from_globs(cached.condition_globs.iter().cloned())?
            .matching(files.paths().iter().map(String::as_str));
        let same = now.iter().eq(cached.condition_files.iter()) && files.still(&cached.trace);
        drop(files);
        (same && tools_same(&cached.tool_configs)).then_some(cached)
    }

    /// Stores `plan` with its fingerprint.
    pub(crate) fn store(&self, inputs: &Inputs<'_>, mut plan: SessionPlan) -> Result<SessionPlan, HookError> {
        plan.key = fingerprint(inputs, &plan.files());
        self.file.write(&Some(plan.clone()))?;
        Ok(plan)
    }
}
