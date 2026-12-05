//! The hook cache (09.18–09.20, R45): what the hooks read of the session plan, kept under the state root with the
//! fingerprint of its inputs. A hook reads it without planning while every input is unchanged: the record, the
//! whole of `forge.yaml`, the personal file, the project packs and items (`.forge/`, Forge's own outputs aside),
//! and the files of roles marked `packaging`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_apply::place::SHARED_RECORD;
use forge_core::hash::Sha256Hex;
use forge_model::Effect as InEffect;
use forge_model::{ConditionInputs, FactValue, Plan, UnitId, Where};
use forge_packs::Catalog;
use forge_core::ids::ToolId;
use forge_packs::model::items::{Action, Enforcement, EngineFunction};
use forge_packs::model::support::{RoleMarker, SourceSpec};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::HookError;
use crate::store::{read_json, write_json};

/// `.forge/` directories that are Forge's outputs, not inputs of the plan.
const OUTPUT_DIRS: &[&str] = &["tools", "personal"];
/// `forge.yaml`.
pub(crate) const PROJECT_CONFIG: &str = "forge.yaml";
/// The personal file.
pub(crate) const PERSONAL_FILE: &str = ".forge/personal/forge.yaml";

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
            Placed::Units(dirs) => dirs
                .iter()
                .any(|d| d.is_empty() || path == d || path.starts_with(&format!("{d}/"))),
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
    /// The tools put on the agent's PATH (09.26).
    pub exposed: Vec<String>,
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
    /// The repository files its fingerprint covers: the packaging files and those its conditions matched.
    fn files(&self) -> BTreeSet<&String> {
        self.packaging.iter().chain(&self.condition_files).collect()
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
                p.placement.at().map(|w| ActivePolicy {
                    id: p.policy.id.to_string(),
                    at: Placed::of(w, plan),
                })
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
        let binding = |r: &&forge_model::PlannedRule<'_>| {
            r.binding.audience() != forge_model::Audience::Nobody
        };
        let mut type_units: Vec<String> = plan
            .rules()
            .filter(binding)
            .flat_map(|r| r.units.iter())
            .filter(|u| u.asks_types())
            .map(|u| facts.units().get(u.unit).dir().to_owned())
            .collect();
        type_units.sort();
        type_units.dedup();
        let test_edits = plan
            .rules()
            .filter(binding)
            .filter(|r| r.rule.enforce.iter().any(runs_test_edits))
            .filter_map(|r| {
                r.placement.at().map(|w| ActivePolicy {
                    id: r.rule.id.to_string(),
                    at: Placed::of(w, plan),
                })
            })
            .collect();
        let judge = plan.judge();
        let called: BTreeSet<&ToolId> = plan
            .rules()
            .filter(binding)
            .flat_map(|r| r.units.iter())
            .flat_map(|u| u.enforcements.iter())
            .filter(|e| !matches!(e.effect, InEffect::NotInEffect(_)))
            .flat_map(|e| called_tools(e.enforcement))
            .collect();
        // 06.101: a pinned tool an active rule calls, or whose `expose.when` holds at the root; a project tool
        // never (06.102). The catalog lists tools in id order.
        let exposed = catalog
            .tools()
            .filter(|t| t.sources.iter().any(|s| matches!(s, SourceSpec::Pinned)))
            .filter(|t| {
                called.contains(&t.id)
                    || t.provision
                        .as_ref()
                        .and_then(|p| p.expose.as_ref())
                        .is_some_and(|c| judge.eval(c, UnitId::ROOT).holds())
            })
            .map(|t| t.id.to_string())
            .collect();
        let servers = catalog
            .tools()
            .filter_map(|t| {
                t.serve
                    .as_ref()
                    .and_then(|s| server_of(t.id.to_string(), s.value()))
            })
            .collect();
        let packaging = facts
            .files()
            .paths()
            .iter()
            .filter(|p| facts.is_marked(RoleMarker::Packaging, p))
            .cloned()
            .collect();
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

/// The tools an enforcement calls an operation of (06.101): a `tool` enforcement's tool, a `run` action's tool and a
/// shell action's tools.
fn called_tools(e: &Enforcement) -> Vec<&ToolId> {
    match e {
        Enforcement::Tool(t) => vec![&t.tool],
        Enforcement::Run(run) => std::iter::once(&run.whole)
            .chain(run.files.iter())
            .chain(run.format_stdin.iter())
            .flat_map(|a| match a {
                Action::Tool { tool, .. } => vec![tool],
                Action::Shell { tools, .. } => tools.iter().collect(),
                Action::Function { .. } | Action::Extension { .. } => Vec::new(),
            })
            .collect(),
        Enforcement::AstGrep(_)
        | Enforcement::Grep(_)
        | Enforcement::Keys(_)
        | Enforcement::Files(_) => Vec::new(),
    }
}

/// Whether an enforcement runs the engine function `test-edits` (04.72).
pub(crate) fn runs_test_edits(e: &Enforcement) -> bool {
    let is = |a: &Action| {
        matches!(
            a,
            Action::Function {
                function: EngineFunction::TestEdits,
                ..
            }
        )
    };
    match e {
        Enforcement::Run(r) => is(&r.whole) || r.files.as_ref().is_some_and(is),
        Enforcement::AstGrep(_)
        | Enforcement::Grep(_)
        | Enforcement::Tool(_)
        | Enforcement::Keys(_)
        | Enforcement::Files(_) => false,
    }
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// The server part of a tool's `serve` section (spec 06 Formats, `serve.mcp`).
fn server_of(tool: String, serve: &Value) -> Option<Server> {
    let mcp = serve.get("mcp")?;
    let tools = mcp.get("tools");
    let refused = tools
        .and_then(|t| t.get("refused"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|r| Refusal {
            tools: strings(r.get("tools")),
            says: r
                .get("says")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        })
        .collect();
    Some(Server {
        tool,
        server: mcp.get("server")?.as_str()?.to_owned(),
        read: strings(tools.and_then(|t| t.get("read"))),
        edit: strings(tools.and_then(|t| t.get("edit"))),
        refused,
    })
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
    let digest = std::fs::read(path).map_or_else(
        |_| "absent".to_owned(),
        |b| Sha256Hex::of_bytes(&b).as_str().to_owned(),
    );
    text.push_str(&format!("{shown}\t{digest}\n"));
}

fn add_tree(text: &mut String, root: &Path, dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        let shown = p
            .strip_prefix(root)
            .unwrap_or(&p)
            .to_string_lossy()
            .into_owned();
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
        Inputs::Project {
            root,
            machine_record,
        } => {
            add_file(&mut text, SHARED_RECORD, &root.join(SHARED_RECORD));
            add_file(&mut text, "machine record", machine_record);
            add_file(&mut text, PROJECT_CONFIG, &root.join(PROJECT_CONFIG));
            add_file(&mut text, PERSONAL_FILE, &root.join(PERSONAL_FILE));
            let forge = root.join(".forge");
            if let Ok(rd) = std::fs::read_dir(&forge) {
                let mut dirs: Vec<PathBuf> = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name()
                            .is_none_or(|n| !OUTPUT_DIRS.iter().any(|o| n == *o))
                    })
                    .collect();
                dirs.sort();
                for d in dirs {
                    if d.is_dir() {
                        add_tree(&mut text, root, &d);
                    } else {
                        let shown = d
                            .strip_prefix(root)
                            .unwrap_or(&d)
                            .to_string_lossy()
                            .into_owned();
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
    file: PathBuf,
}

impl PlanCache {
    /// The cache in `dir` (`<state>/<repo-id>/plan/`, or the user level's).
    pub(crate) fn in_dir(dir: &Path, level: &str) -> PlanCache {
        PlanCache {
            file: dir.join(format!("{level}.json")),
        }
    }

    /// The cached plan when its inputs are unchanged: the same fingerprint, and no repository file (`listed`, read
    /// only then) newly matching its conditions' globs (09.18, 09.20).
    pub(crate) fn fresh(
        &self,
        inputs: &Inputs<'_>,
        listed: impl FnOnce() -> Option<Vec<String>>,
    ) -> Option<SessionPlan> {
        let cached: SessionPlan = read_json(&self.file).ok().flatten()?;
        if cached.key != fingerprint(inputs, &cached.files()) {
            return None;
        }
        if cached.condition_globs.is_empty() {
            return Some(cached);
        }
        let now = ConditionInputs::from_globs(cached.condition_globs.iter().cloned())
            .matching(listed()?.iter().map(String::as_str));
        (now.iter().eq(cached.condition_files.iter())).then_some(cached)
    }

    /// Stores `plan` with its fingerprint.
    pub(crate) fn store(
        &self,
        inputs: &Inputs<'_>,
        mut plan: SessionPlan,
    ) -> Result<SessionPlan, HookError> {
        plan.key = fingerprint(inputs, &plan.files());
        write_json(&self.file, &plan)?;
        Ok(plan)
    }
}
