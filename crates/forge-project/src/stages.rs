//! A Project's stages, in the scope [`crate::Project::with`] opens: the decisions, the repository's files, the
//! project facts and the plan, each built at most once and only when asked; and the Project's tool table.

use std::cell::OnceCell;
use std::marker::PhantomData;

use forge_check::{Downloads, TriggerPolicy};
use forge_core::ids::ToolId;
use forge_core::world::env::Switch;
use forge_core::world::git::RepositoryFiles;
use forge_model::ports::WorkTree;
use forge_model::{Decisions, EveryToolConfigured, MemoryFile, Plan, ProjectFacts, RepoFiles, ToolConfigs};
use forge_packs::Catalog;
use forge_packs::model::items::Level;
use forge_tools::config::ProjectFiles;
use forge_tools::{TableParts, ToolSpecs, ToolTable};

use crate::error::ProjectError;
use crate::inputs::Listing;
use crate::project::Project;

/// The cells of one scope.
#[derive(Default)]
pub(crate) struct Cells<'s> {
    listing: OnceCell<Result<RepositoryFiles, ProjectError>>,
    decisions: OnceCell<Result<Decisions<'s>, ProjectError>>,
    facts: OnceCell<Result<ProjectFacts<'s>, ProjectError>>,
    plan: OnceCell<Result<Plan<'s, 's>, ProjectError>>,
    tools: OnceCell<Result<ToolTable<'s>, ProjectError>>,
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

/// Whether each tool is configured (06.20, 06.56), asked of the repository's files: each file looked for or read is a
/// recorded question, as the facts' are (09.20).
struct ToolsConfigured<'a, 'c> {
    catalog: &'c Catalog,
    files: Recorded<'a>,
}

/// The repository's files, every question recorded.
struct Recorded<'a>(&'a RepoFiles);

impl ProjectFiles for Recorded<'_> {
    fn is_file(&self, path: &str) -> bool {
        self.0.on_disk(path)
    }

    fn text(&self, path: &str) -> Option<String> {
        self.0.text(path).map(|t| t.to_string())
    }
}

impl ToolConfigs for ToolsConfigured<'_, '_> {
    /// A tool Forge does not know counts as configured, so the plan places it and the run reports it.
    fn configured(&self, tool: &ToolId, unit_dir: &str) -> bool {
        self.catalog.tool(tool).is_none_or(|t| forge_tools::config::configured(t, &self.files, unit_dir))
    }

    fn project_configures(&self, tool: &ToolId, unit_dir: &str) -> bool {
        self.catalog.tool(tool).is_some_and(|t| forge_tools::config::project_configures(t, &self.files, unit_dir))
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
    pub(crate) fn repo_files(&self) -> Result<RepoFiles, ProjectError> {
        let inputs = &self.project.inputs;
        let Some(root) = inputs.root() else {
            return Ok(RepoFiles::new(Vec::new(), Box::new(WorkTree::new("."))));
        };
        let world = self.project.world;
        let listed = kept(&self.cells.listing, || match &inputs.listing {
            Listing::Git => world.git.repo(root).repository_files().map_err(|e| ProjectError::Listing(e.to_string())),
            Listing::Written(files) => Ok(RepositoryFiles { files: files.clone(), inner: Vec::new() }),
        })?;
        let files =
            RepoFiles::new(listed.files.clone(), Box::new(WorkTree::new(root))).with_inner(listed.inner.clone());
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
                    let tools = ToolsConfigured { catalog: self.catalog()?, files: Recorded(facts.files()) };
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
}
