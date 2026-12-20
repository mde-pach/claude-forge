//! A Project's stages, in the scope [`crate::Project::with`] opens: the decisions, the repository's files, the
//! project facts and the plan, each built at most once and only when asked; and the Project's tool table.

use std::cell::OnceCell;
use std::marker::PhantomData;
use std::sync::{Mutex, PoisonError};

use forge_check::{Downloads, TriggerPolicy};
use forge_core::ids::ToolId;
use forge_core::world::env::Switch;
use forge_core::world::git::Listed;
use forge_model::ports::WorkTree;
use forge_model::{Decisions, EveryToolConfigured, MemoryFile, Plan, ProjectFacts, RepoFiles, ToolConfigs};
use forge_packs::Catalog;
use forge_packs::model::items::Level;
use forge_tools::{TableParts, ToolSpecs, ToolTable};
use serde::{Deserialize, Serialize};

use crate::error::ProjectError;
use crate::inputs::Listing;
use crate::project::Project;

/// The tool table's answer to whether a tool is configured for a unit, as a plan asked it (09.20).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolAnswer {
    /// The tool.
    pub tool: String,
    /// The unit's directory.
    pub unit: String,
    /// The answer.
    pub configured: bool,
}

/// The cells of one scope.
#[derive(Default)]
pub(crate) struct Cells<'s> {
    listing: OnceCell<Result<Vec<String>, ProjectError>>,
    decisions: OnceCell<Result<Decisions<'s>, ProjectError>>,
    facts: OnceCell<Result<ProjectFacts<'s>, ProjectError>>,
    plan: OnceCell<Result<Plan<'s, 's>, ProjectError>>,
    tools: OnceCell<Result<ToolTable<'s>, ProjectError>>,
    asked: Mutex<Vec<ToolAnswer>>,
}

/// The stages of a Project, built at most once in the scope that holds them (`'s`). `'e` is what the caller's
/// closure may borrow from around it, which outlives the scope (as `std::thread::Scope`'s `'env`).
#[derive(Clone, Copy)]
pub struct Stages<'s, 'e> {
    project: &'s Project<'s>,
    cells: &'s Cells<'s>,
    env: PhantomData<&'s &'e ()>,
}

impl std::fmt::Debug for Stages<'_, '_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stages").field("project", self.project).finish_non_exhaustive()
    }
}

fn kept<T>(
    cell: &OnceCell<Result<T, ProjectError>>,
    make: impl FnOnce() -> Result<T, ProjectError>,
) -> Result<&T, ProjectError> {
    cell.get_or_init(make).as_ref().map_err(Clone::clone)
}

/// The tool table's answers, as the plan asks them, each recorded for the hook cache's check (09.20).
struct ToolsConfigured<'a, 'w> {
    table: &'a ToolTable<'w>,
    asked: &'a Mutex<Vec<ToolAnswer>>,
}

impl ToolConfigs for ToolsConfigured<'_, '_> {
    fn configured(&self, tool: &ToolId, unit_dir: &str) -> bool {
        let configured = self.table.configured(tool, unit_dir);
        let answer = ToolAnswer { tool: tool.to_string(), unit: unit_dir.to_owned(), configured };
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        if !asked.contains(&answer) {
            asked.push(answer);
        }
        configured
    }

    fn project_configures(&self, tool: &ToolId, unit_dir: &str) -> bool {
        // what setups ask (05.68): it does not change which rules the plan holds, so nothing is recorded
        self.table.project_configures(tool, unit_dir)
    }
}

impl<'s, 'e> Stages<'s, 'e> {
    pub(crate) fn new(project: &'s Project<'s>, cells: &'s Cells<'s>) -> Stages<'s, 'e> {
        Stages { project, cells, env: PhantomData }
    }

    /// The Project the stages are built from.
    pub fn project(&self) -> &'s Project<'s> {
        self.project
    }

    /// The packs.
    pub fn catalog(&self) -> Result<&'s Catalog, ProjectError> {
        self.project.catalog()
    }

    /// The decisions of `forge.yaml` and the personal file (none at user level, 07.5).
    #[expect(clippy::disallowed_methods, reason = "the Project is the one place the decisions are made")]
    pub fn decisions(&self) -> Result<&'s Decisions<'s>, ProjectError> {
        kept(&self.cells.decisions, || match self.project.level() {
            Level::User => Ok(Decisions::none()),
            Level::Project => Ok(Decisions::new(self.project.config()?, self.project.personal()?)),
        })
    }

    /// The repository's files as the stages read them, with what Forge observed of them kept between commands
    /// (03.65); none without a root.
    pub fn repo_files(&self) -> Result<RepoFiles, ProjectError> {
        let inputs = &self.project.inputs;
        let Some(root) = inputs.root() else {
            return Ok(RepoFiles::new(Vec::new(), Box::new(WorkTree::new("."))));
        };
        let world = self.project.world;
        let paths = kept(&self.cells.listing, || match &inputs.listing {
            Listing::Git => world
                .git
                .repo(root)
                .ls_files(Listed::TrackedAndUntracked, &[])
                .map_err(|e| ProjectError::Listing(e.to_string())),
            Listing::Written(files) => Ok(files.clone()),
        })?;
        let files = RepoFiles::new(paths.clone(), Box::new(WorkTree::new(root)));
        Ok(match (&inputs.listing, &inputs.repository) {
            (Listing::Git, Some(repo)) => {
                files.with_memory(Box::new(MemoryFile::new(&world.home, world.home.memory_file(&repo.id))))
            }
            _ => files,
        })
    }

    /// The project facts (the user level's without a root).
    #[expect(clippy::disallowed_methods, reason = "the Project is the one place the facts are gathered")]
    pub fn facts(&self) -> Result<&'s ProjectFacts<'s>, ProjectError> {
        kept(&self.cells.facts, || {
            let catalog = self.catalog()?;
            let code = self.project.code.registry;
            if self.project.root().is_none() {
                return Ok(ProjectFacts::user_level(catalog, code));
            }
            ProjectFacts::gather(catalog, self.project.config()?, code, self.repo_files()?)
                .map_err(|e| ProjectError::Facts(e.to_string()))
        })
    }

    /// The plan over the facts and the decisions, at the Project's level.
    #[expect(clippy::disallowed_methods, reason = "the Project is the one place the plan is built")]
    pub fn plan(&self) -> Result<&'s Plan<'s, 's>, ProjectError> {
        kept(&self.cells.plan, || {
            let (facts, decisions, level) = (self.facts()?, self.decisions()?, self.project.level());
            Ok(match self.project.root() {
                None => Plan::build(facts, decisions, level, &EveryToolConfigured),
                Some(_) => {
                    let tools = ToolsConfigured { table: self.tools()?, asked: &self.cells.asked };
                    Plan::build(facts, decisions, level, &tools)
                }
            })
        })
    }

    /// The tool table, built once in the scope (06.11; ARCHITECTURE invariant 9): every user of a tool in it (a run,
    /// apply's analysis and setups, audits, servers, the hook, pack code) asks this one. Its downloads are the run
    /// policy's of the trigger the Project was opened under (06.96, 08.69), and `forbidden` whatever the trigger with
    /// `FORGE_NO_DOWNLOAD` set.
    #[expect(clippy::disallowed_methods, reason = "the Project is the one place the tool table is built")]
    pub fn tools(&self) -> Result<&'s ToolTable<'s>, ProjectError> {
        kept(&self.cells.tools, || {
            let world = self.project.world;
            let specs = ToolSpecs::from_catalog(self.catalog()?);
            let base = self.project.base();
            let servers = crate::runtime::running(world, self.project.repository())
                .map(|r| Box::new(r) as Box<dyn forge_tools::served::Servers>);
            let downloads = match world.env.downloads() {
                Switch::Off => Downloads::Forbidden,
                Switch::On => self.project.trigger().policy().downloads,
            };
            let (home, http, proc) = (&world.home, &world.http, &world.proc);
            let path = world.env.path_dirs();
            Ok(ToolTable::new(TableParts { home, http, proc, specs, base, path, servers, downloads }))
        })
    }

    /// The tool table's answers the plan was built with (09.20).
    pub fn tool_answers(&self) -> Vec<ToolAnswer> {
        self.cells.asked.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Whether the tool table still answers as it did when a plan was built from these inputs (09.20).
    pub fn tools_same(&self, answers: &[ToolAnswer]) -> bool {
        self.tools().is_ok_and(|table| {
            answers.iter().all(|a| ToolId::parse(&a.tool).is_ok_and(|t| table.configured(&t, &a.unit) == a.configured))
        })
    }
}
