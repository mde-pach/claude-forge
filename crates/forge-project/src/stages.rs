//! A Project's stages, in the scope [`crate::Project::with`] opens: the decisions, the repository's files, the
//! project facts and the plan, each built at most once and only when asked; and the Project's tool table.

use std::cell::OnceCell;
use std::marker::PhantomData;

use forge_check::{Downloads, TriggerPolicy};
use forge_core::ids::ToolId;
use forge_core::version::Version;
use forge_core::world::env::Switch;
use forge_core::world::git::RepositoryFiles;
use forge_model::ports::WorkTree;
use forge_model::{Decisions, EveryToolConfigured, MemoryFile, Plan, ProjectFacts, RepoFiles, ToolConfigs};
use forge_packs::Catalog;
use forge_packs::ids::{EcosystemId, PackId};
use forge_packs::model::items::Level;
use forge_packs::model::support::Tool;
use forge_packs::model::tool_serve::{McpLanguage, McpServe, PackageVersion};
use forge_tools::config::ProjectFiles;
use forge_tools::{TableParts, ToolSpecs, ToolTable};

use crate::error::ProjectError;
use crate::inputs::{Ground, Repository};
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

/// An MCP server the project has (10.32), with the ids of its languages that hold here, in its order (06.141).
#[derive(Debug, Clone)]
pub struct ProjectServer<'c> {
    /// The tool serving it.
    pub tool: &'c Tool,
    /// Its `serve.mcp`.
    pub serves: &'c McpServe,
    /// The languages, at least one.
    pub languages: Vec<String>,
}

impl ProjectServer<'_> {
    /// The tools it runs on (06.99): its own, and those Forge provides its languages through.
    pub fn runs_on(&self) -> Vec<ToolId> {
        let provided = self.serves.languages.iter().filter(|l| self.languages.contains(&l.id));
        let tools = provided.flat_map(|l| l.provider.forge().unwrap_or_default());
        std::iter::once(self.tool.id.clone()).chain(tools.cloned()).collect()
    }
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
        let world = self.project.world;
        Ok(match &self.project.inputs.ground {
            Ground::Bundled => RepoFiles::new(Vec::new(), Box::new(WorkTree::new(world.git.repo(".")))),
            Ground::Written(repo, files) => {
                RepoFiles::new(files.clone(), Box::new(WorkTree::new(world.git.repo(&repo.root))))
            }
            Ground::Git(Repository { root, id }) => {
                let listed = kept(&self.cells.listing, || {
                    world.git.repo(root).repository_files().map_err(|e| ProjectError::Listing(e.to_string()))
                })?;
                RepoFiles::new(listed.files.clone(), Box::new(WorkTree::new(world.git.repo(root))))
                    .with_inner(listed.inner.clone())
                    .with_links(listed.links.clone(), listed.unstaged.clone())
                    .with_memory(Box::new(MemoryFile::new(&world.home, world.home.memory_file(id))))
            }
        })
    }

    /// The project facts (the user level's without a root).
    #[expect(clippy::disallowed_methods, reason = "the Project is the one place the facts are gathered")]
    pub fn facts(&self) -> Result<&'s ProjectFacts<'s>, ProjectError> {
        kept(&self.cells.facts, || {
            let catalog = self.catalog()?;
            let code = &self.project.host;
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

    /// The MCP servers this project has (10.32): those of the tools of active packs with a language that holds, whose
    /// pack is active or one of whose `files` is at the root, and whose `version` holds on the package `installed`
    /// gives the version of, by ecosystem and name (06.141). The user level has none (10.70).
    pub fn servers(
        &self,
        installed: &dyn Fn(&EcosystemId, &str) -> Option<Version>,
    ) -> Result<Vec<ProjectServer<'s>>, ProjectError> {
        if self.project.level() == Level::User {
            return Ok(Vec::new());
        }
        let plan = self.plan()?;
        let active = plan.activation().active();
        let root = plan.facts().units().root();
        let at_root: Vec<&String> = root.files().iter().filter(|f| !f.contains('/')).collect();
        let holds = |l: &McpLanguage| {
            let by_pack =
                l.pack.as_deref().and_then(|p| PackId::parse(p).ok()).is_some_and(|p| active.contains_key(&p));
            let by_file = || l.files.iter().any(|g| at_root.iter().any(|f| g.is_match(f)));
            let version = |v: &PackageVersion| v.holds(installed(&v.ecosystem, &v.package).as_ref());
            (by_pack || by_file()) && l.version.as_ref().is_none_or(version)
        };
        let server = |tool: &'s Tool| {
            let serves = tool.serve.as_ref()?.mcp.as_ref()?;
            let mut languages: Vec<String> = Vec::new();
            for l in &serves.languages {
                if !languages.contains(&l.id) && holds(l) {
                    languages.push(l.id.clone());
                }
            }
            (!languages.is_empty()).then_some(ProjectServer { tool, serves, languages })
        };
        let in_packs =
            self.catalog()?.tools().filter(|t| t.provenance.owner.pack().is_none_or(|p| active.contains_key(p)));
        Ok(in_packs.filter_map(server).collect())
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
            let repo = self.project.repository().map(|r| r.id.clone());
            let servers = crate::runtime::running(world, self.project.repository())
                .map(|r| Box::new(r) as Box<dyn forge_tools::served::Servers>);
            let downloads = match world.env.downloads() {
                Switch::Off => Downloads::Forbidden,
                Switch::On => self.project.trigger().policy().downloads,
            };
            let (home, http, proc) = (&world.home, &world.http, &world.proc);
            let path = world.env.path_dirs();
            Ok(ToolTable::new(TableParts { home, http, proc, specs, base, repo, path, servers, downloads }))
        })
    }
}
