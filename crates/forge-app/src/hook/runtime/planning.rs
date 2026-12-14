//! The session plan, built lazily: the catalog, `forge.yaml` and the personal file, the project facts and the plan
//! are each made at most once per process, and only when a decision asks for them. The hook cache answers the
//! common case without any of them (09.20).

use std::cell::OnceCell;
use std::path::Path;

use forge_core::world::World;
use forge_core::world::git::Listed;
use forge_guard::{CommandModels, Guard, Permissions};
use forge_model::ports::WorkTree;
use forge_model::{Decisions, EveryToolConfigured, MemoryFile, Plan, ProjectFacts, RepoFiles};
use forge_packs::{Catalog, Inputs, PersonalConfig, ProjectConfig};
use forge_tools::ToolSpecs;

use forge_apply::place::USER_RECORD;

use crate::Context;
use crate::hook::cache::{Inputs as CacheInputs, PlanCache, SessionPlan, ToolAnswer};
use crate::hook::error::HookError;
use crate::hook::scope::{Level, Scope};
use crate::project::{PERSONAL_FILE, PROJECT_FILE};

/// Values made once per process. Kept as text when they failed, so every asker gets the same failure.
#[derive(Default)]
pub(crate) struct Cells<'a> {
    catalog: OnceCell<Result<Catalog, String>>,
    configs: OnceCell<Result<(ProjectConfig, PersonalConfig), String>>,
    facts: OnceCell<Result<ProjectFacts<'a>, String>>,
    decisions: OnceCell<Result<Decisions<'a>, String>>,
    plan: OnceCell<Result<Plan<'a, 'a>, String>>,
    session: OnceCell<Result<SessionPlan, String>>,
    /// The repository's files as git lists them, once per process.
    listing: OnceCell<Result<Vec<String>, String>>,
    /// The tool table's answers the plan was built with (09.20).
    asked: std::sync::Mutex<Vec<ToolAnswer>>,
    guard: OnceCell<Result<Guard, String>>,
    models: OnceCell<Result<CommandModels, String>>,
}

/// The lazy planning of one hook process.
pub(crate) struct Planning<'a> {
    pub(crate) ctx: Context<'a>,
    pub(crate) world: &'a World,
    pub(crate) scope: &'a Scope,
    cells: &'a Cells<'a>,
}

fn kept<T>(cell: &OnceCell<Result<T, String>>, make: impl FnOnce() -> Result<T, HookError>) -> Result<&T, HookError> {
    cell.get_or_init(|| make().map_err(|e| e.to_string())).as_ref().map_err(|e| HookError::Plan(e.clone()))
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, HookError> {
    crate::project::read_optional(path).map_err(|e| HookError::state(path, e))
}

impl<'a> Planning<'a> {
    /// The planning of `scope`'s level.
    pub(crate) fn new(ctx: Context<'a>, scope: &'a Scope, cells: &'a Cells<'a>) -> Planning<'a> {
        Planning { ctx, world: ctx.world, scope, cells }
    }

    fn project_root(&self) -> Option<&'a Path> {
        match self.scope.level {
            Level::Project => self.scope.project.as_ref().map(|p| p.root.as_path()),
            Level::User => None,
        }
    }

    /// The catalog: the bundled packs and, at project level, the project's `.forge/`.
    pub(crate) fn catalog(&self) -> Result<&'a Catalog, HookError> {
        kept(&self.cells.catalog, || {
            let inputs = match self.project_root() {
                Some(root) => Inputs::with_project(root).map_err(|e| HookError::state(root.join(".forge"), e))?,
                None => Inputs::bundled_only(),
            }
            .trusting_bundled();
            Catalog::load(&inputs, &self.ctx.inventory()).map_err(|issues| {
                HookError::Packs(issues.errors().take(3).map(ToString::to_string).collect::<Vec<_>>().join("; "))
            })
        })
    }

    /// `forge.yaml` and the personal file (defaults when absent).
    pub(crate) fn configs(&self) -> Result<&'a (ProjectConfig, PersonalConfig), HookError> {
        kept(&self.cells.configs, || {
            let catalog = self.catalog()?;
            let Some(root) = self.project_root() else {
                return Ok((ProjectConfig::default(), PersonalConfig::default()));
            };
            let config = match read_optional(&root.join(PROJECT_FILE))? {
                Some(b) => {
                    ProjectConfig::parse(catalog, PROJECT_FILE, &b).map_err(|i| HookError::Config(i.to_string()))?
                }
                None => ProjectConfig::default(),
            };
            let personal = match read_optional(&root.join(PERSONAL_FILE))? {
                Some(b) => {
                    PersonalConfig::parse(catalog, PERSONAL_FILE, &b).map_err(|i| HookError::Config(i.to_string()))?
                }
                None => PersonalConfig::default(),
            };
            Ok((config, personal))
        })
    }

    /// The decisions.
    pub(crate) fn decisions(&self) -> Result<&'a Decisions<'a>, HookError> {
        kept(&self.cells.decisions, || match self.project_root() {
            Some(_) => {
                let (config, personal) = self.configs()?;
                Decisions::new(config, personal).map_err(|e| HookError::Config(e.to_string()))
            }
            None => Ok(Decisions::none()),
        })
    }

    /// The project facts (the user level's, outside a project or at user level).
    pub(crate) fn facts(&self) -> Result<&'a ProjectFacts<'a>, HookError> {
        kept(&self.cells.facts, || {
            let catalog = self.catalog()?;
            let Some(root) = self.project_root() else {
                return Ok(ProjectFacts::user_level(catalog, self.ctx.registry));
            };
            let (config, _) = self.configs()?;
            Ok(ProjectFacts::gather(catalog, config, self.ctx.registry, self.repo_files(root)?)?)
        })
    }

    /// The repository's files as git lists them, with what Forge observed of them kept between commands (03.65).
    fn repo_files(&self, root: &Path) -> Result<RepoFiles, HookError> {
        let paths =
            kept(&self.cells.listing, || Ok(self.world.git.repo(root).ls_files(Listed::TrackedAndUntracked, &[])?))?;
        let files = RepoFiles::new(paths.clone(), Box::new(WorkTree::new(root)));
        Ok(match &self.scope.project {
            Some(p) => files.with_memory(Box::new(MemoryFile::new(self.world.home.memory_file(&p.repo)))),
            None => files,
        })
    }

    /// The plan.
    pub(crate) fn plan(&self) -> Result<&'a Plan<'a, 'a>, HookError> {
        kept(&self.cells.plan, || {
            let (facts, decisions, level) = (self.facts()?, self.decisions()?, self.scope.level);
            match self.project_root() {
                None => Ok(Plan::build(facts, decisions, level, &EveryToolConfigured)),
                Some(root) => {
                    let catalog = self.catalog()?;
                    let specs = ToolSpecs::from_catalog(catalog);
                    let tools = ToolsConfigured { specs: &specs, root, asked: Some(&self.cells.asked) };
                    Ok(Plan::build(facts, decisions, level, &tools))
                }
            }
        })
    }

    /// The session plan: from the hook cache when its inputs are unchanged, else planned and cached (09.20).
    pub(crate) fn session(&self) -> Result<&'a SessionPlan, HookError> {
        kept(&self.cells.session, || {
            let home = &self.world.home;
            let (cache, record) = match (self.scope.level, &self.scope.project) {
                (Level::Project, Some(p)) => {
                    (PlanCache::in_dir(&home.plan_cache_dir(Some(&p.repo)), "project"), home.machine_record(&p.repo))
                }
                (Level::Project, None) => return Err(HookError::NoPlan),
                (Level::User, _) => {
                    let Some(config) = self.world.env.claude_config_dir() else {
                        return Err(HookError::NoPlan);
                    };
                    (PlanCache::in_dir(&home.plan_cache_dir(None), "user"), config.join(USER_RECORD))
                }
            };
            let inputs = match (self.scope.level, &self.scope.project) {
                (Level::Project, Some(p)) => CacheInputs::Project { root: &p.root, machine_record: &record },
                _ => CacheInputs::User { record: &record },
            };
            // The repository files as the plan reads them (03.52 leaves Forge's own trees out).
            let listed = || match self.project_root() {
                Some(root) => self.repo_files(root).ok(),
                None => Some(RepoFiles::new(Vec::new(), Box::new(WorkTree::new(".")))),
            };
            // The tool table answers as it did (09.20).
            let tools_same = |answers: &[ToolAnswer]| match self.project_root() {
                None => true,
                Some(root) => self.catalog().is_ok_and(|catalog| {
                    let specs = ToolSpecs::from_catalog(catalog);
                    let tools = ToolsConfigured { specs: &specs, root, asked: None };
                    answers.iter().all(|a| {
                        forge_core::ids::ToolId::parse(&a.tool)
                            .is_ok_and(|t| forge_model::ToolConfigs::configured(&tools, &t, &a.unit) == a.configured)
                    })
                }),
            };
            if let Some(fresh) = cache.fresh(&inputs, listed, tools_same) {
                return Ok(fresh);
            }
            let mut plan = SessionPlan::of(self.plan()?, self.catalog()?);
            plan.tool_configs = self.cells.asked.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
            if self.project_root().is_some() {
                let (config, personal) = self.configs()?;
                let line = |file: &str, n: &forge_packs::model::project::ConfigNote| {
                    format!("{file}: {}: {}", n.pointer, n.message)
                };
                plan.config_notes = config
                    .notes
                    .iter()
                    .map(|n| line(PROJECT_FILE, n))
                    .chain(personal.notes.iter().map(|n| line(PERSONAL_FILE, n)))
                    .collect();
            }
            cache.store(&inputs, plan)
        })
    }

    /// The session plan, when this process has read it.
    pub(crate) fn read_session(&self) -> Option<&'a SessionPlan> {
        self.cells.session.get().and_then(|r| r.as_ref().ok())
    }

    /// The command models.
    pub(crate) fn models(&self) -> Result<&'a CommandModels, HookError> {
        kept(&self.cells.models, || Ok(CommandModels::from_catalog(self.catalog()?)?))
    }

    /// The guard over this level's active policies placed where the call is made (09.41).
    pub(crate) fn guard(&self) -> Result<&'a Guard, HookError> {
        kept(&self.cells.guard, || {
            let session = self.session()?;
            let catalog = self.catalog()?;
            let here = forge_core::relpath::relative_to(self.scope.root(), &self.scope.cwd).unwrap_or_default();
            let policies = session
                .policies
                .iter()
                .filter(|p| p.at.covers(&here))
                .filter_map(|p| forge_core::ids::RuleId::parse(&p.id).ok())
                .filter_map(|id| catalog.policy(&id));
            Ok(Guard::new(self.models()?.clone(), policies, Permissions::Hooked)?)
        })
    }
}

/// The tool table's answer to whether a tool is configured for a unit (06.20, 04.47), as the plan asks it. A
/// tool forge-tools does not accept counts as configured.
struct ToolsConfigured<'s> {
    specs: &'s ToolSpecs,
    root: &'s Path,
    /// Where the answers are recorded, for the session plan's check (09.20).
    asked: Option<&'s std::sync::Mutex<Vec<ToolAnswer>>>,
}

impl forge_model::ToolConfigs for ToolsConfigured<'_> {
    fn configured(&self, tool: &forge_core::ids::ToolId, unit_dir: &str) -> bool {
        let configured = self.specs.get(tool).is_none_or(|s| forge_tools::config::configured(s, self.root, unit_dir));
        if let Some(asked) = self.asked {
            let answer = ToolAnswer { tool: tool.to_string(), unit: unit_dir.to_owned(), configured };
            let mut asked = asked.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if !asked.contains(&answer) {
                asked.push(answer);
            }
        }
        configured
    }

    fn project_configures(&self, tool: &forge_core::ids::ToolId, unit_dir: &str) -> bool {
        // what setups ask (05.68): a session proposes none, so nothing is recorded for its plan's check
        self.specs.get(tool).is_some_and(|s| forge_tools::config::project_configures(s, self.root, unit_dir))
    }
}
