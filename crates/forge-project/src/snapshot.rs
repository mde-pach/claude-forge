//! The session plan's snapshot (09.18–09.20): what the hooks' decisions read of a Project's stages, one owned value,
//! saved with the questions it was built from and their answers. A hook reads the saved one while the same questions
//! have the same answers, else the stages build it again ([`Stages::snapshot`]). Each field is taken from the stage a
//! command reads.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_core::ids::{AgentNames, RuleId, ToolId};
use forge_core::state::{StateError, StateFile};
use forge_model::{Answers, Audience, FactValue, PathRules, Places, Plan, RepoFiles, SavedScope, UnitId, Where};
use forge_packs::hook::KnownServer;
use forge_packs::ids::RoleName;
use forge_packs::model::code::Builtin;
use forge_packs::model::guard::Judges;
use forge_packs::model::items::{Action, Enforcement};
use forge_packs::model::package::PackageOf;
use forge_packs::model::support::{RoleMarker, Source, Tool};
use forge_packs::model::values::FilePatterns;
use forge_packs::{Catalog, HookPacks, Saved};
use serde::{Deserialize, Serialize};

use crate::error::ProjectError;
use crate::project::Project;
use crate::stages::Stages;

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

/// How a root personal layer reaches its tool in the agent's session (09.27).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayerGiven {
    /// The tool reads this variable.
    Variable(String),
    /// The tool is given this option.
    Option(String),
}

/// Where a tool's root personal layer is, when the person has one (06.66, 09.27).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonalLayer {
    /// The tool.
    pub tool: ToolId,
    /// How the layer reaches it.
    pub given: LayerGiven,
    /// The layer's file, repository-relative: the tool has none while it does not exist.
    pub file: String,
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

/// A rule in effect for someone whose enforcement in effect runs `test-edits` (09.50).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestEditRule {
    /// The rule.
    pub id: RuleId,
    /// Its review question.
    pub review: Option<String>,
    /// The files it judges, unit by unit.
    scopes: Vec<SavedScope>,
}

/// What the snapshot was built from (09.20).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Built {
    /// The fingerprint of what the project writes of its configuration ([`Project::fingerprint`]).
    fingerprint: String,
    /// The hash of the listing the answers were last taken of: the same listing answers every question over it alike.
    listing: String,
    /// Every question asked of the repository's files while it was built, with its answer.
    answers: Answers,
}

impl Built {
    fn key(&self) -> String {
        format!("{} {}", self.fingerprint, self.answers.key())
    }
}

/// What a saved snapshot is known by, read without the rest of it.
#[derive(Debug, Serialize, Deserialize)]
struct Keyed {
    built: Built,
}

/// A snapshot as a hook has it.
#[derive(Debug)]
pub struct Session {
    /// The snapshot.
    pub snapshot: Snapshot,
    /// Why it could not be saved: the next hook builds it again.
    pub unsaved: Option<StateError>,
}

/// What the hooks' decisions read of a Project: one value, built only from its stages (plan decision 7). With it, a
/// decision reads no pack (06.10).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    /// The units, the vendored directories and the roles: where any path belongs.
    pub paths: PathRules,
    /// What the guard and the decisions read of the packs: the policies' and the capabilities' part, those in effect.
    pub packs: HookPacks,
    /// The names the agent uses for the capabilities and catalogues in effect (05.57, 05.100).
    pub names: AgentNames,
    /// Where each policy in effect for someone is.
    policies: Vec<InEffect>,
    /// The rules in effect for someone whose enforcement in effect runs `test-edits` (09.50).
    test_edits: Vec<TestEditRule>,
    /// The units where an active rule needs the type service (09.29, `Plan::type_units`).
    pub type_units: Vec<String>,
    /// The repository facts at the root, by fact name.
    facts: BTreeMap<String, String>,
    /// The roles the file patterns of the policies in effect name that hold no file (04.123).
    empty_roles: BTreeSet<RoleName>,
    /// The tools whose launchers are put on the agent's PATH (06.101, 09.26).
    pub exposed: Vec<Exposed>,
    /// The root personal layers a session is told of (09.27).
    pub personal_layers: Vec<PersonalLayer>,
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
        self.paths.unit_dir(path)
    }

    /// The key of what it was built from: the same while every answer is, so what is kept under it holds as it does.
    pub fn key(&self) -> String {
        self.built.key()
    }

    /// Whether `at` holds the unit of `path`.
    fn covers(&self, at: &Placed, path: &str) -> bool {
        match at {
            Placed::Everywhere => true,
            Placed::Units(dirs) => dirs.iter().any(|d| d == self.unit_of(path)),
        }
    }

    /// The policies in effect in the unit holding `path`, with what they judge calls by (09.41).
    pub fn policies_at(&self, path: &str) -> impl Iterator<Item = (&RuleId, &Saved<Judges>)> {
        let here = self.policies.iter().filter(move |p| self.covers(&p.at, path));
        here.filter_map(|p| self.packs.policies.get_key_value(&p.id))
    }

    /// The first rule running `test-edits` that judges the test file `path` (09.50); `None` for any other file.
    pub fn test_edit_rule(&self, path: &str) -> Option<&TestEditRule> {
        let judges = |r: &&TestEditRule| r.scopes.iter().any(|s| s.contains(&self.paths, path));
        self.test_edits.iter().find(judges).filter(|_| self.paths.is_marked(RoleMarker::Tests, path))
    }

    /// Whether a role a policy in effect names holds no file here.
    pub fn role_is_empty(&self, role: &RoleName) -> bool {
        self.empty_roles.contains(role)
    }

    /// A repository fact at the root.
    pub fn fact(&self, name: &str) -> Option<&str> {
        self.facts.get(name).map(String::as_str)
    }

    /// The server `name`, when the packs know it, whoever set it up (09 "Tool kind").
    pub fn server(&self, name: &str) -> Option<&KnownServer> {
        self.packs.servers.iter().find(|s| s.tool.as_str() == name)
    }
}

/// Whether an enforcement runs an engine function a rule's `review` rests on (`test-edits`, 04.20).
fn runs_test_edits(e: &Enforcement) -> bool {
    e.actions().any(
        |a| matches!(a, Action::Function { function, .. } if matches!(function.builtin(), Builtin::Function { review: true, .. })),
    )
}

/// Where each tool that takes a personal layer has its root one.
fn personal_layers(catalog: &Catalog, root: &Path) -> Vec<PersonalLayer> {
    let of = |t: &Tool| {
        let personal = &t.config.as_ref()?.personal;
        let given = match (&personal.env, &personal.arg) {
            (Some(variable), _) => LayerGiven::Variable(variable.clone()),
            (None, Some(option)) => LayerGiven::Option(option.clone()),
            (None, None) => return None,
        };
        Some(PersonalLayer { tool: t.id.clone(), given, file: forge_tools::config::personal_layer_path(t, root, "")? })
    };
    catalog.tools().filter_map(of).collect()
}

/// The tools put on the agent's PATH (06.101): only a tool the project uses itself. One without a pin when a rule
/// in effect calls it; a pinned one where a unit declares its package or its `on_path_when` holds at the root,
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
    // 06.101: a launcher that runs only Forge's copy would hide the project's own, unless its environment, activated in
    // the shell, comes before it (03.71)
    let keeps_its_own = |t: &Tool, p: &PackageOf| {
        let environment =
            facts.catalog().ecosystems().ecosystems.get(&p.ecosystem).and_then(|e| e.environment.as_ref());
        t.sources.contains(&Source::Project) || environment.is_some_and(|e| e.activate.is_some())
    };
    let depends = |p: &PackageOf| facts.units().all().iter().any(|u| facts.depends_on(u.id(), &p.ecosystem, &p.name));
    let declared = |t: &Tool| t.package.as_ref().is_some_and(|p| keeps_its_own(t, p) && depends(p));
    catalog
        .tools()
        .filter(|t| match t.is_pinned() {
            false => called.contains(&t.id),
            true => {
                declared(t)
                    || t.pin
                        .as_ref()
                        .and_then(|p| p.on_path_when.as_ref())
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

impl Project<'_> {
    fn snapshot_file(&self) -> StateFile<Option<Snapshot>> {
        let home = &self.world.home;
        StateFile::new(home, home.snapshot_file(self.repository().map(|r| &r.id)))
    }

    /// The key of the saved snapshot ([`Snapshot::key`]), whatever its freshness; empty when there is none: what
    /// `forge exec` keeps its launches for (06.102) and `forge activate` its environments (09.115).
    pub fn snapshot_key(&self) -> String {
        let home = &self.world.home;
        let file: StateFile<Option<Keyed>> = StateFile::new(home, home.snapshot_file(self.repository().map(|r| &r.id)));
        file.read().map(|s| s.built.key()).unwrap_or_default()
    }
}

impl Stages<'_, '_> {
    /// The snapshot of these stages for the hooks of the level whose records are `records` (09.18–09.20): the saved one
    /// when every question it was built from has the same answer, else built from the stages and saved. A snapshot
    /// that cannot be saved is still read; the next hook builds it again.
    ///
    /// The fingerprint is taken first and covers the bytes the stages parse, and each answer is recorded as the stages
    /// got it: a change made during the build is one the next hook finds.
    pub fn snapshot(&self, records: &[PathBuf]) -> Result<Session, ProjectError> {
        let file = self.project().snapshot_file();
        let fingerprint = self.project().fingerprint(records)?;
        if let Some(saved) = file.read().filter(|s| s.built.fingerprint == fingerprint) {
            let files = self.repo_files()?;
            if files.still(&saved.built.answers, &saved.paths, &saved.built.listing) {
                return Ok(self.reread(&file, &files, saved));
            }
        }
        let snapshot = self.build_snapshot(fingerprint)?;
        Ok(Session { unsaved: file.write(&Some(snapshot.clone())).err(), snapshot })
    }

    /// `saved`, which still holds; saved again when the same answers are now those of another listing, so the next hook
    /// compares the listing alone.
    fn reread(&self, file: &StateFile<Option<Snapshot>>, files: &RepoFiles, mut saved: Snapshot) -> Session {
        let listing = files.listing();
        if saved.built.listing == listing {
            return Session { snapshot: saved, unsaved: None };
        }
        saved.built.listing = listing;
        Session { unsaved: file.write(&Some(saved.clone())).err(), snapshot: saved }
    }

    fn build_snapshot(&self, fingerprint: String) -> Result<Snapshot, ProjectError> {
        let plan = self.plan()?;
        let catalog = self.catalog()?;
        let facts = plan.facts();
        let binds = |b: &forge_model::Binding| b.audience() != Audience::Nobody;
        let in_effect: Vec<&forge_model::PlannedPolicy<'_>> =
            plan.policies().filter(|p| binds(&p.binding) && p.is_active()).collect();
        let policies: Vec<InEffect> = in_effect
            .iter()
            .filter_map(|p| Some(InEffect { id: p.policy.id.clone(), at: Placed::of(p.placement.at()?, plan) }))
            .collect();
        let capabilities: Vec<_> = plan.capabilities_in_effect().map(|c| &c.offer.id).collect();
        // the roles the counted calls' file patterns name (04.123)
        let named: BTreeSet<&RoleName> = in_effect
            .iter()
            .filter_map(|p| p.policy.judges.repeated.as_ref())
            .flat_map(|r| r.files().flat_map(FilePatterns::roles))
            .collect();
        // a rule's units are where it is in effect for someone (`PlannedRule::units`)
        let test_edits = plan
            .rules()
            .map(|r| TestEditRule {
                id: r.rule.id.clone(),
                review: r.rule.review.clone(),
                scopes: (r.units.iter())
                    .filter(|u| u.enforcements.iter().any(|e| e.in_effect() && runs_test_edits(e.enforcement)))
                    .map(|u| u.scope.saved())
                    .collect(),
            })
            .filter(|r| !r.scopes.is_empty())
            .collect();
        let root_facts = facts
            .facts_of(UnitId::ROOT)
            .into_iter()
            .filter_map(|(name, v)| match v {
                FactValue::Known { value, .. } => Some((name.to_string(), value)),
                FactValue::Unknown => None,
            })
            .collect();
        // a change to a `packaging` file rebuilds the snapshot (03.51): which they are and their bytes are asked
        for role in facts.roles().marked(RoleMarker::Packaging) {
            for path in facts.role_files(role.name()) {
                facts.files().text(path);
            }
        }
        let mut snapshot = Snapshot {
            paths: facts.path_rules(),
            packs: catalog.hook_packs(&policies.iter().map(|p| &p.id).collect(), &capabilities),
            names: plan.agent_names(),
            policies,
            test_edits,
            type_units: plan.type_units(|_| true),
            facts: root_facts,
            empty_roles: named.into_iter().filter(|r| facts.role_is_empty(r)).cloned().collect(),
            exposed: exposed(plan, catalog),
            personal_layers: self.project().root().map(|r| personal_layers(catalog, r)).unwrap_or_default(),
            norms: pack_norms(plan, catalog),
            notes: self.project().unknown_ids()?.iter().map(ToString::to_string).collect(),
            built: Built { fingerprint, listing: facts.files().listing(), answers: Answers::default() },
        };
        // last: every field above asked its questions
        snapshot.built.answers = facts.answers();
        Ok(snapshot)
    }
}
