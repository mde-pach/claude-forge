//! The steps apply, diff, status, explain and remove share after the plan: this machine's facts for the desired
//! state, the tool table of the active enforcements, the change set, and the setups' runner.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use forge_apply::desired::{
    ActiveFormatter, HooksDir, Inputs, Reviewer, SandboxValues, Server, SettingsTarget,
    TriggerEvent,
};
use forge_apply::setup::SetupRunner;
use forge_apply::{Actual, Built, ChangeSet, Record, build, diff};
use forge_capabilities::{ToolHere, ToolsHere, Triggers};
use forge_core::ids::ToolId;
use forge_core::output::{Note, NoteKind, NoteSubject};
use forge_core::platform::{Os as PlatformOs, Platform};
use forge_core::world::World;
use forge_model::{FactValue, Plan, UnitId};
use forge_packs::CodeRef;
use forge_packs::ids::OpName;
use forge_packs::model::code::kind;
use forge_packs::model::items::{Action, Enforcement, Level, Os};
use forge_sdk::setup::{DevPackage, SetupRequest, SetupResponse};
use forge_sdk::tools::NoTools;
use forge_sdk::{Ports, Registry};
use forge_tools::UnitView;
use forge_tools::format::{Covering, Format};
use forge_tools::ops::{OpCall, OpInputs, OpOutcome, bind};
use forge_tools::{ToolResolver, ToolSpecs, ToolTable, Unavailable};
use serde_json::Value;

use crate::context::Context;
use crate::exit::AppError;
use crate::project::{Loaded, claude_dir};
use crate::wiring::{FactsUnits, declared_data};

/// The development-package operation of a package manager's tool file (05.82).
const ADD_DEV: &str = "add-dev";

/// What this machine adds to a level's desired state: servers, triggers, the person's plugins and home, the
/// reviewer's settings, git's hooks directory, the OS.
pub(crate) struct MachineSide {
    servers: Vec<Server>,
    triggers: Vec<TriggerEvent>,
    plugins: BTreeSet<String>,
    home: Option<PathBuf>,
    reviewer: Reviewer,
    hooks_dir: HooksDir,
    os: Os,
}

/// The default reviewer model and effort (10.37).
const REVIEW_MODEL: &str = "inherit";
const REVIEW_EFFORT: &str = "medium";

impl MachineSide {
    /// Reads this machine's side of `plan`'s desired state.
    pub(crate) fn read(
        ctx: &Context<'_>,
        loaded: &Loaded<'_>,
        plan: &Plan<'_, '_>,
        servers: Vec<Server>,
    ) -> Result<MachineSide, AppError> {
        let world = ctx.world;
        let triggers = Triggers::embedded()
            .map_err(|e| AppError::Other(e.to_string()))?
            .entries()
            .into_iter()
            .map(|t| TriggerEvent {
                event: t.event,
                tools: t.tools,
            })
            .collect();
        let hooks_dir = match &loaded.root {
            Some(root) => hooks_dir(world, root),
            None => HooksDir::Outside,
        };
        let os = this_os();
        Ok(MachineSide {
            servers: if plan.level() == Level::Project {
                servers
            } else {
                Vec::new()
            },
            triggers,
            plugins: user_plugins(&claude_dir(world)?),
            home: world.env.home_dir(),
            reviewer: Reviewer {
                model: world.env.review_model().unwrap_or(REVIEW_MODEL).to_owned(),
                effort: world
                    .env
                    .review_effort()
                    .unwrap_or(REVIEW_EFFORT)
                    .to_owned(),
            },
            hooks_dir,
            os,
        })
    }

    /// forge-apply's inputs.
    pub(crate) fn inputs<'a>(
        &'a self,
        specs: &'a ToolSpecs,
        settings: SettingsTarget,
        sandbox: &'a dyn SandboxValues,
        versions: &'a BTreeMap<ToolId, forge_core::version::Version>,
    ) -> Inputs<'a> {
        Inputs {
            tools: specs,
            versions,
            settings,
            servers: &self.servers,
            triggers: &self.triggers,
            os: self.os,
            sandbox,
            user_plugins: &self.plugins,
            home: self.home.as_deref(),
            reviewer: self.reviewer.clone(),
            hooks_dir: self.hooks_dir.clone(),
        }
    }
}

/// This machine's OS, as policies name it.
fn this_os() -> Os {
    match Platform::current().map(|p| p.os) {
        Some(PlatformOs::Darwin) => Os::Macos,
        _ => Os::Linux,
    }
}

/// 04.93: the notes of the active policies for this machine's OS, said by apply and status.
pub(crate) fn os_notes(plan: &Plan<'_, '_>) -> Vec<Note> {
    let os = this_os();
    plan.policies()
        .filter(|p| p.placement.at().is_some())
        .flat_map(|p| {
            p.policy.os_notes.iter().filter(|n| n.os == os).map(|n| {
                Note::new(NoteKind::Machine, n.says.clone())
                    .about(NoteSubject::Rule(p.policy.id.clone()))
            })
        })
        .collect()
}

/// Where git runs hooks: `git rev-parse --git-path hooks`, inside the repository or not (10.43).
fn hooks_dir(world: &World, root: &Path) -> HooksDir {
    let Ok(out) = world
        .git
        .repo(root)
        .run(&["rev-parse", "--git-path", "hooks"])
    else {
        return HooksDir::Outside;
    };
    let text = String::from_utf8_lossy(&out).trim().to_owned();
    let path = if Path::new(&text).is_absolute() {
        PathBuf::from(&text)
    } else {
        root.join(&text)
    };
    match path.strip_prefix(root) {
        Ok(rel) => HooksDir::Inside(rel.to_string_lossy().replace('\\', "/")),
        Err(_) => HooksDir::Outside,
    }
}

/// The plugins the person's user settings enable (`enabledPlugins`, 10.35).
fn user_plugins(claude: &Path) -> BTreeSet<String> {
    let Ok(text) = std::fs::read_to_string(claude.join("settings.json")) else {
        return BTreeSet::new();
    };
    let Ok(tree) = forge_core::jsonc::parse_tree(&text) else {
        return BTreeSet::new();
    };
    match tree.to_value().get("enabledPlugins") {
        Some(Value::Object(m)) => m
            .iter()
            .filter(|(_, v)| v.as_bool() == Some(true))
            .map(|(k, _)| k.clone())
            .collect(),
        _ => BTreeSet::new(),
    }
}

/// A level's desired state, the record and the change set of one diff (10.45: the only source of drift).
pub(crate) struct Prepared {
    /// The desired state and its warnings.
    pub(crate) built: Built,
    /// The change set.
    pub(crate) changes: ChangeSet,
}

/// Diffs `plan`'s desired state against the disk and the record.
pub(crate) fn prepare(
    plan: &Plan<'_, '_>,
    loaded: &Loaded<'_>,
    inputs: &Inputs<'_>,
    format: &dyn Format,
) -> Result<Prepared, AppError> {
    let actual = Actual::new(loaded.bases.clone());
    let built = build(plan, &actual, inputs).map_err(|e| AppError::Desired(e.to_string()))?;
    let (record, _) = Record::read(&loaded.bases)?;
    let changes = diff(&built.desired, &actual, &record, format)
        .map_err(|e| AppError::Desired(e.to_string()))?;
    // 05.90: an include setup decided `off` is not open; its include is never proposed nor written.
    let changes = changes.retain(|c| match &c.consent {
        forge_apply::Consent::Proposal(forge_apply::Proposal::Include(setup)) => !matches!(
            loaded
                .config
                .decisions
                .get(&forge_packs::ids::Decidable::Setup(setup.clone())),
            Some(forge_packs::model::project::Decision::Off(_))
        ),
        _ => true,
    });
    Ok(Prepared { built, changes })
}

// ---------------------------------------------------------------------------------------------------------------
// Tools of the plan

/// The tools an enforcement runs.
pub(crate) fn enforcement_tools(e: &Enforcement) -> Vec<&ToolId> {
    match e {
        Enforcement::Tool(t) => vec![&t.tool],
        Enforcement::Run(r) => [Some(&r.whole), r.files.as_ref(), r.format_stdin.as_ref()]
            .into_iter()
            .flatten()
            .flat_map(action_tools)
            .collect(),
        _ => Vec::new(),
    }
}

fn action_tools(a: &Action) -> Vec<&ToolId> {
    match a {
        Action::Tool { tool, .. } => vec![tool],
        Action::Shell { tools, .. } => tools.iter().collect(),
        Action::Function { .. } | Action::Extension { .. } => Vec::new(),
    }
}

/// The project's active formatters (10.13), each resolved in its unit; none at user level.
pub(crate) fn coverings<'a>(
    plan: &'a Plan<'_, '_>,
    actives: &'a [ActiveFormatter<'a, 'a>],
    table: &mut ToolTable,
    resolver: &ToolResolver<'_>,
    units: &FactsUnits,
) -> Vec<Covering<'a>> {
    let facts = plan.facts();
    actives
        .iter()
        .filter_map(|f| {
            let dir = facts.units().get(f.unit).dir().to_owned();
            let unit = units.at(&dir);
            let root = unit.root().to_path_buf();
            let tool = table
                .resolve(resolver, unit, &f.tool)
                .as_ref()
                .ok()?
                .clone();
            Some(Covering {
                tool,
                dir: if dir.is_empty() {
                    root.to_path_buf()
                } else {
                    root.join(&dir)
                },
                unit: dir,
                covers: Box::new(move |p: &str| f.covers(p)),
            })
        })
        .collect()
}

/// The resolution of every tool an active rule's enforcement runs, in its unit, and of every tool an active
/// capability needs, at the root.
pub(crate) fn tool_table(
    plan: &Plan<'_, '_>,
    resolver: &ToolResolver<'_>,
    units: &FactsUnits,
) -> ToolTable {
    let mut table = ToolTable::new();
    let facts = plan.facts();
    for rule in plan.rules() {
        for ru in &rule.units {
            let dir = facts.units().get(ru.unit).dir();
            for e in &ru.enforcements {
                for tool in enforcement_tools(e.enforcement) {
                    table.resolve(resolver, units.at(dir), tool);
                }
            }
        }
    }
    for cap in plan.capabilities().filter(|c| c.placement.at().is_some()) {
        for tool in &cap.capability.needs_tools {
            table.resolve(resolver, units.at(""), tool);
        }
    }
    table
}

/// The available gate's answers (05.17), read from a tool table resolved without downloading.
pub(crate) struct TableHere<'a, 'f, 'c> {
    /// The tools, resolved.
    pub(crate) table: &'a ToolTable,
    /// The plan, whose active packs define the tools that count.
    pub(crate) plan: &'a Plan<'f, 'c>,
}

impl ToolsHere for TableHere<'_, '_, '_> {
    fn tool(&self, tool: &ToolId) -> ToolHere {
        // 05.18: a tool counts only when a pack that is active here (or the project layer) defines it.
        let defined = self.plan.facts().catalog().tool(tool).is_some_and(|t| {
            match t.provenance.owner.pack() {
                Some(pack) => self.plan.activation().at(pack).is_some(),
                None => true,
            }
        });
        if !defined {
            return ToolHere::NotOfActivePack;
        }
        match self.table.get(tool, "") {
            Some(Ok(_)) => ToolHere::Resolves,
            Some(Err(Unavailable::NoTool { .. })) | None => ToolHere::NotOfActivePack,
            Some(Err(_)) => ToolHere::NotInstalled,
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Setups

/// What setups run, through forge-tools and forge-sdk with the World.
pub(crate) struct AppSetupRunner<'a, 'f, 'c> {
    pub(crate) plan: &'a Plan<'f, 'c>,
    pub(crate) loaded: &'a Loaded<'a>,
    pub(crate) resolver: &'a ToolResolver<'a>,
    pub(crate) units: &'a FactsUnits,
    pub(crate) world: &'a World,
    pub(crate) registry: &'a Registry,
    pub(crate) table: Mutex<ToolTable>,
}

impl AppSetupRunner<'_, '_, '_> {
    fn unit(&self, dir: &str) -> UnitId {
        let units = self.plan.facts().units();
        units.of_dir(dir).unwrap_or_else(|| units.root().id())
    }

    /// The tool of the unit's package manager that has `add-dev`, by the ecosystems' manager facts.
    fn manager(&self, dir: &str) -> Option<ToolId> {
        let facts = self.plan.facts();
        let unit = self.unit(dir);
        let add_dev = OpName::parse(ADD_DEV).ok()?;
        facts
            .catalog()
            .ecosystems()
            .ecosystems
            .values()
            .find_map(|e| {
                let fact = e.manager.as_ref()?;
                let FactValue::Known { value, .. } = facts.repo_fact(fact, unit) else {
                    return None;
                };
                let tool = ToolId::parse(&value).ok()?;
                self.resolver
                    .specs()
                    .get(&tool)
                    .filter(|s| s.ops.contains_key(&add_dev))
                    .map(|_| tool)
            })
    }

    fn run_op(
        &self,
        dir: &str,
        tool: &ToolId,
        op: &OpName,
        args: Vec<String>,
    ) -> Result<(), String> {
        let call = OpCall {
            tool: tool.clone(),
            op: op.clone(),
            args,
        };
        let mut table = self
            .table
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let bound = bind(&mut table, self.resolver, self.units.at(dir), &call)
            .map_err(|r| r.to_string())?;
        drop(table);
        let root = self.loaded.base();
        let inputs = OpInputs {
            cwd: Some(root.join(dir)),
            ..OpInputs::default()
        };
        match bound.run(&self.resolver.runner(), &inputs) {
            OpOutcome::Ran(out) if out.status.success() => Ok(()),
            OpOutcome::Ran(out) => Err(out.both().lines().last().unwrap_or("it failed").to_owned()),
            OpOutcome::Usage(u) => Err(u.to_string()),
            OpOutcome::Failed(f) => Err(f.to_string()),
        }
    }
}

impl SetupRunner for AppSetupRunner<'_, '_, '_> {
    fn missing_packages(&self, unit: &str, packages: &[DevPackage]) -> Vec<DevPackage> {
        if self.manager(unit).is_none() {
            return Vec::new();
        }
        let facts = self.plan.facts();
        let deps = facts.deps(self.unit(unit));
        packages
            .iter()
            .filter(|p| {
                !deps
                    .all()
                    .any(|(eco, d)| d.contains_key(&facts.normalise(eco, &p.name)))
            })
            .cloned()
            .collect()
    }

    fn tool_package(&self, unit: &str, tool: &ToolId) -> Option<DevPackage> {
        let manager = self.manager(unit)?;
        let spec = self.resolver.specs().get(tool)?;
        let ecosystems = self.plan.facts().catalog().ecosystems();
        let ecosystem = ecosystems.ecosystems.iter().find_map(|(id, e)| {
            let managed = e.manager.as_ref().is_some_and(|f| {
                matches!(self.plan.facts().repo_fact(f, self.unit(unit)), FactValue::Known { value, .. } if value == manager.as_str())
            });
            managed.then_some(id)
        })?;
        let name = spec.tool.packages.get(ecosystem)?.clone();
        let version = spec.oldest().map(|v| format!(">={v}")).unwrap_or_default();
        Some(DevPackage { name, version })
    }

    fn add_packages(&self, unit: &str, packages: &[DevPackage]) -> Result<(), String> {
        let manager = self
            .manager(unit)
            .ok_or("the unit's package manager cannot add packages")?;
        let op = OpName::parse(ADD_DEV).map_err(|e| e.to_string())?;
        let args = packages
            .iter()
            .map(|p| format!("{}{}", p.name, p.version))
            .collect();
        self.run_op(unit, &manager, &op, args)
    }

    fn operation(&self, unit: &str, tool: &ToolId, op: &OpName) -> Result<(), String> {
        self.run_op(unit, tool, op, Vec::new())
    }

    fn touches(&self, unit: &str) -> Vec<String> {
        let eco = self.plan.facts().catalog().ecosystems();
        let join = |f: &str| {
            if unit.is_empty() {
                f.to_owned()
            } else {
                format!("{unit}/{f}")
            }
        };
        let mut out: BTreeSet<String> = eco
            .dependencies
            .iter()
            .flat_map(|d| d.files.iter().map(|f| join(f)))
            .collect();
        out.extend(eco.locks.iter().map(|l| join(&l.lock)));
        out.into_iter().collect()
    }

    fn extension(
        &self,
        code: &CodeRef<kind::SetupAction>,
        unit: &str,
        value: &Value,
    ) -> SetupResponse {
        let f = match self.registry.get(code) {
            Ok(f) => f,
            Err(e) => return SetupResponse::Failed(e.to_string()),
        };
        let facts = self.plan.facts();
        let catalog = facts.catalog();
        let id = self.unit(unit);
        let entry = catalog.code_entry(code.kind(), code.name());
        let mut roles = BTreeMap::new();
        for role in entry.map(|e| e.roles.as_slice()).unwrap_or_default() {
            let Some(r) = facts.roles().get(role) else {
                continue;
            };
            let files: Vec<String> = facts
                .units()
                .get(id)
                .files()
                .iter()
                .filter(|p| r.matches(facts.files(), facts.units(), p))
                .cloned()
                .collect();
            roles.insert(role.as_str().to_owned(), files);
        }
        let facts_map = facts
            .facts_of(id)
            .into_iter()
            .filter_map(|(n, v)| match v {
                FactValue::Known { value, .. } => Some((n.as_str().to_owned(), value)),
                FactValue::Unknown => None,
            })
            .collect();
        let dependencies = facts
            .deps(id)
            .all()
            .map(|(eco, deps)| {
                (
                    eco.as_str().to_owned(),
                    deps.iter()
                        .map(|(n, d)| (n.clone(), d.version.to_string()))
                        .collect(),
                )
            })
            .collect();
        let settings = self
            .loaded
            .config
            .settings
            .get(code.pack())
            .cloned()
            .unwrap_or(Value::Null);
        let request = SetupRequest {
            root: self.loaded.base().to_path_buf(),
            unit: unit.to_owned(),
            value: value.clone(),
            roles,
            facts: facts_map,
            dependencies,
            data: declared_data(catalog, code.kind(), code.name()),
            tools: BTreeMap::new(),
            settings,
        };
        f(&request, &Ports::of(self.world, &NoTools))
    }
}
