//! A project's servers, prepared from its plan, in one place: what `forge serve` runs (06.124, 06.133, 06.138), the
//! type services `forge check` starts (06.126), and the MCP servers apply writes (10.32–10.36). Every server is started
//! through the Project's runtime, handed what it runs with: none reads the project while it runs.

use std::path::{Path, PathBuf};

use forge_apply::desired::Server;
use forge_check::UnitViews as _;
use forge_core::glob::{GlobEntry, Globs};
use forge_core::ids::PathComponent;
use forge_core::output::Note;
use forge_core::platform::Platform;
use forge_core::template::Template;
use forge_core::version::Version;
use forge_core::world::World;
use forge_core::yaml;
use forge_project::model::{By, Plan, ProjectFacts, UnitId};
use forge_project::packs::ids::EcosystemId;
use forge_project::packs::model::ecosystem::Ecosystem;
use forge_project::packs::model::support::{RoleMarker, Tool};
use forge_project::packs::model::tool_serve::{McpFileHole, McpServe};
use forge_project::{ProjectError, ProjectServer, Runtime, Stages};
use forge_services::launch::Resolution;
use forge_services::mcp::{self, McpConfig, McpInput};
use forge_services::types::client::{self, Held, Holder};
use forge_services::types::config::{self as types_config, TypesConfig, TypesInput};
use forge_services::{ServeTarget, ServiceError};
use forge_tools::unit::UnitView;
use forge_tools::{ToolSpecs, ToolTable};
use serde_json::json;

use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::project::{PROJECT, opened};
use crate::wiring::FactsUnits;

/// `forge serve <words>` (hidden): runs the server the words name until it ends, or (`start types`) starts the type
/// service. A server is handed what it runs with: the type service by its starters (06.124), an MCP server once, as
/// it starts (06.138).
pub fn serve(ctx: &Context<'_>, words: &[String]) -> Result<Exit, AppError> {
    let target = ServeTarget::parse(words)?;
    let at = (PROJECT, crate::project::WAITED);
    let notes = |n: Note| ctx.out.note(&n);
    match target {
        ServeTarget::Types => {
            let project = crate::project::project(ctx, at.0, at.1)?;
            crate::project::repository(&project)?;
            project.runtime(ctx.exe).serve_types()?;
        }
        // 09.29: what SessionStart and Stop launch detached; the session registered, the plan's every type unit loaded
        // (06.126)
        ServeTarget::StartTypes { session } => opened(ctx, at, |o| {
            crate::check::checking(ctx, o, |c| {
                let started = c.servers().start_types(session.as_deref().map(Holder::Session))?;
                started.notes.into_iter().for_each(notes);
                Ok::<_, AppError>(())
            })?
        })?,
        // 06.133: the plan's every type unit loaded (06.126), then the client relayed to its language's server
        ServeTarget::LspProxy { language } => opened(ctx, at, |o| {
            crate::check::checking(ctx, o, |c| {
                let started = c.servers().start_types(None)?;
                started.notes.into_iter().for_each(notes);
                client::relay(&started.socket, language.as_str(), c.servers().relayed(language.as_str())?)?;
                Ok::<_, AppError>(())
            })?
        })?,
        ServeTarget::Mcp { server } => opened(ctx, at, |o| {
            let config = crate::check::checking(ctx, o, |c| c.servers().mcp_config(&server))??;
            o.stages.project().runtime(ctx.exe).run_mcp(&config, &notes)?;
            Ok(())
        })?,
    }
    Ok(Exit::Done)
}

/// What a project's servers are prepared from: its plan, its units and the Project's tool table; and the Project's
/// runtime, which starts them.
pub(crate) struct ProjectServers<'a, 'f, 'c> {
    pub(crate) world: &'a World,
    pub(crate) stages: Stages<'c, 'c>,
    pub(crate) plan: &'a Plan<'f, 'c>,
    pub(crate) root: &'a Path,
    pub(crate) tools: &'a ToolTable<'a>,
    pub(crate) units: &'a FactsUnits,
    pub(crate) forge: &'a Path,
    pub(crate) runtime: Runtime<'a>,
}

impl<'f, 'c> ProjectServers<'_, 'f, 'c> {
    fn facts(&self) -> &'f ProjectFacts<'c> {
        self.plan.facts()
    }

    /// Starts the type service when none answers, registers `holder` with it, and loads every type unit of the plan
    /// with the configuration prepared here (06.124, 06.126: every starter loads them all, so a service restarted
    /// after it idled or crashed runs every unit again): a unit whose configuration cannot be prepared is a note.
    pub(crate) fn start_types(&self, holder: Option<Holder<'_>>) -> Result<client::Started, ServiceError> {
        let mut notes = Vec::new();
        let mut configs = Vec::new();
        for unit in &self.plan.type_units(|_| true) {
            match self.types(unit) {
                Ok(config) => configs.push(config),
                Err(e) => notes.push(Note::new(forge_core::output::NoteKind::Machine, e.to_string())),
            }
        }
        let mut started = self.runtime.start_types(&configs, holder)?;
        notes.into_iter().for_each(|n| forge_core::output::record(&mut started.notes, n));
        Ok(started)
    }

    /// [`ProjectServers::start_types`] as `forge check` and pack tests ask it: what starting said, and the hold; with
    /// servers off, nothing (06.119); with no type unit in the plan, nothing is started (06.126).
    pub(crate) fn ensure_types(&self, holder: Option<Holder<'_>>) -> (Vec<Note>, Option<Held>) {
        if self.plan.type_units(|_| true).is_empty() {
            return (Vec::new(), None);
        }
        match self.start_types(holder) {
            Ok(started) => (started.notes, started.held),
            Err(ServiceError::Disabled) => (Vec::new(), None),
            Err(e) => (vec![Note::new(forge_core::output::NoteKind::Machine, e.to_string())], None),
        }
    }

    /// Hands `f` how tools resolve in the unit `id` at `dir`: the Project's tool table, the unit's installed
    /// packages (06.18, 06.24).
    fn resolving<R>(
        &self,
        (id, dir): (UnitId, &str),
        f: impl FnOnce(Resolution<'_, '_>) -> Result<R, ServiceError>,
    ) -> Result<R, ServiceError> {
        let installed = |eco: &EcosystemId, name: &str| self.installed(id, eco, name);
        let package_dir = |eco: &EcosystemId, name: &str| self.package_dir(dir, eco, name);
        let platform = Platform::current()
            .ok_or_else(|| ServiceError::Unavailable("this platform is not supported".to_owned()))?;
        f(Resolution {
            table: self.tools,
            unit: self.units.at(dir),
            platform,
            installed: &installed,
            package_dir: &package_dir,
        })
    }

    /// A unit's type service: the tools whose `serve.types` its active rules ask, the packages their questions
    /// need, its environment and the files that restart it (06.125, 06.128).
    pub(crate) fn types(&self, unit: &str) -> Result<TypesConfig, ServiceError> {
        let catalog = self.facts().catalog();
        let id = self.facts().units().of_path(unit);
        let mut tools: Vec<&Tool> = Vec::new();
        for rule in self.plan.rules() {
            for u in rule.units.iter().filter(|u| u.unit == id) {
                for tool in u.type_tools(catalog).into_iter().filter_map(|t| catalog.tool(t)) {
                    if !tools.iter().any(|t| t.id == tool.id) {
                        tools.push(tool);
                    }
                }
            }
        }
        self.prepared(id, tools, false)
    }

    /// What the server an LSP client asks for `language` runs with (06.133): the root unit's, of the tool whose
    /// `serve.lsp` serves it, whether or not a rule asks that tool.
    fn relayed(&self, language: &str) -> Result<TypesConfig, ServiceError> {
        let serves = |t: &&Tool| {
            t.serve.as_ref().and_then(|s| s.lsp.as_ref()).is_some_and(|l| l.languages.iter().any(|l| l == language))
        };
        let tool = self.facts().catalog().tools().find(serves);
        let tool = tool.ok_or_else(|| ServiceError::Unavailable(format!("no tool serves {language}")))?;
        self.prepared(UnitId::ROOT, vec![tool], true)
    }

    /// What `tools`' servers run with in the unit `id`; `lazy`: they wait for a relayed client.
    fn prepared(&self, id: UnitId, tools: Vec<&Tool>, lazy: bool) -> Result<TypesConfig, ServiceError> {
        let units = self.facts().units();
        let unit = units.get(id);
        let dir = unit.dir();
        // the project root's directory when the unit runs in its environments, else its own (06.124)
        let project = units.get(unit.project_root()).dir();
        let roots = |d: &str| self.units.at(d).environments().iter().map(|e| e.root.clone()).collect::<Vec<_>>();
        let folder = if roots(project) == roots(dir) { project } else { dir };
        self.resolving((id, dir), |resolution| {
            let input = TypesInput {
                root: self.root,
                unit: dir,
                folder: folder.to_owned(),
                tools,
                lazy,
                resolution,
                environment_files: self.environment_files(dir),
                files: unit.files().iter().filter_map(|f| unit.path_of(f)).collect(),
            };
            Ok(types_config::prepare(input))
        })
    }

    /// An MCP server (06.138), with the languages that hold in the project (06.141).
    fn mcp_config(&self, server: &PathComponent) -> Result<McpConfig, ServiceError> {
        let tool = mcp::tool_for(self.facts().catalog().tools(), server.as_str())
            .ok_or_else(|| ServiceError::Unknown(server.to_string()))?;
        let servers = self.mcp().map_err(|e| ServiceError::Unavailable(e.to_string()))?;
        let holding = servers.into_iter().filter(|s| s.tool.id == tool.id).flat_map(|s| s.languages).collect();
        self.resolving((UnitId::ROOT, ""), |resolution| {
            mcp::prepare(McpInput {
                root: self.root,
                tool,
                holding: &holding,
                forge: self.forge,
                home: self.world.home.server_home(&tool.id),
                resolution,
            })
        })
    }

    /// The MCP servers the project has, a language's version judged on the package installed at the root.
    pub(crate) fn mcp(&self) -> Result<Vec<ProjectServer<'c>>, ProjectError> {
        self.stages.servers(&|eco, name| self.installed(UnitId::ROOT, eco, name))
    }

    /// `servers` as apply sets them up (10.32): their `.mcp.json` entry, files and plugin conflicts. A server whose
    /// name cannot name its state files (`forge serve mcp <server>`) has none.
    pub(crate) fn desired(&self, servers: &[ProjectServer<'_>], specs: &ToolSpecs) -> Vec<Server> {
        // 10.33: a shared file holds nothing of this clone's: not the name of its directory
        let name =
            std::cell::LazyCell::new(|| self.world.git.repo(self.root).name().unwrap_or_else(|| "project".to_owned()));
        let server = |s: &ProjectServer<'_>| {
            Some(Server {
                tool: s.tool.id.clone(),
                name: s.serves.server.clone(),
                entry: mcp::entry(&s.tool.id, s.serves, specs).ok()?,
                files: project_files(s.serves, self.root, &|| name.clone(), &s.languages),
                // 10.33 (176): the runtime-state directories the facet names.
                runtime: s.serves.runtime.clone(),
                conflicts: s.serves.conflicts.as_ref().map(|c| c.plugins.clone()).unwrap_or_default(),
            })
        };
        servers.iter().filter_map(server).collect()
    }

    /// The files of the roles marked `type_environment` (03.51), as globs from the repository root: a change to one
    /// restarts the unit's servers (06.128).
    fn environment_files(&self, unit: &str) -> Globs {
        let facts = self.facts();
        let entries = (facts.roles().marked(RoleMarker::TypeEnvironment).flat_map(|r| r.patterns()))
            .map(|p| GlobEntry {
                polarity: p.pattern.polarity,
                glob: match p.pattern.by {
                    By::Unit if !unit.is_empty() => p.pattern.glob.anchored(unit),
                    By::Unit | By::Repository | By::Name => p.pattern.glob.clone(),
                },
            })
            .collect();
        Globs::from_entries(entries)
    }

    /// The ecosystem, by id.
    fn ecosystem(&self, eco: &EcosystemId) -> Option<&Ecosystem> {
        self.facts().catalog().ecosystems().ecosystems.get(eco)
    }

    /// The directory of an installed package (`node_modules/<name>`).
    fn package_dir(&self, unit: &str, eco: &EcosystemId, name: &str) -> Option<PathBuf> {
        forge_tools::unit::package_dir(self.units.unit(unit), self.ecosystem(eco)?, name)
    }

    /// The installed version of a package.
    fn installed(&self, unit: UnitId, eco: &EcosystemId, name: &str) -> Option<Version> {
        let unit = self.units.unit(self.facts().units().get(unit).dir());
        forge_tools::unit::installed_version(unit, self.ecosystem(eco)?, name)
    }
}

/// A server's project files (`files`), for the languages that hold; each keeps the name it holds already, and a first one
/// gets the repository's, `name` (10.33).
fn project_files(
    mcp: &McpServe,
    root: &Path,
    name: &dyn Fn() -> String,
    languages: &[String],
) -> Vec<(String, String)> {
    let fill = |text: &Template<McpFileHole>, name: &dyn Fn() -> String| {
        text.fill(|hole| match hole {
            McpFileHole::Name => json!(name()).to_string().into(),
            McpFileHole::Languages => json!(languages).to_string().into(),
        })
    };
    let file = |(path, text): (&String, &Template<McpFileHole>)| {
        let kept = forge_core::fs::read_optional_text(&root.join(path)).ok().flatten().and_then(|now| {
            let read = |text: &str| yaml::parse_lenient(text).ok()?.into_iter().next();
            let key = key_of(&read(&fill(text, &|| NAMED.to_owned()))?, &json!(NAMED))?;
            read(&now)?.get(key)?.as_str().map(str::to_owned)
        });
        (path.clone(), fill(text, &|| kept.clone().unwrap_or_else(name)))
    };
    mcp.files.iter().map(file).collect()
}

/// A name no repository has, to find where a file holds one.
const NAMED: &str = "\u{0}name";

/// The top-level key of `doc` holding `value`.
fn key_of(doc: &serde_json::Value, value: &serde_json::Value) -> Option<String> {
    doc.as_object()?.iter().find(|(_, v)| *v == value).map(|(k, _)| k.clone())
}
