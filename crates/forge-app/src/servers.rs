//! A project's servers, prepared from its plan, in one place: what `forge serve` runs (06.124, 06.133, 06.138), the
//! type services `forge check` starts (06.126), and the MCP servers apply writes (10.32–10.36).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use forge_apply::desired::{Server, ServerTools, SettingsTarget};
use forge_core::glob::{Dialect, Glob, Globs};
use forge_core::ids::{PathComponent, ToolId};
use forge_core::output::Note;
use forge_core::platform::Platform;
use forge_core::version::Version;
use forge_core::world::World;
use forge_model::{DepVersion, Plan, ProjectFacts, UnitId};
use forge_packs::ids::{EcosystemId, PackId};
use forge_packs::model::ecosystem::Ecosystem;
use forge_packs::model::support::{RoleMarker, Tool};
use forge_packs::model::tool_serve::McpServe;
use forge_packs::model::values::Polarity;
use forge_sdk::Registry;
use forge_sdk::tools::NoTools;
use forge_services::launch::Resolution;
use forge_services::mcp::{self, McpConfig, McpInput};
use forge_services::server::{Place, ServerName};
use forge_services::start::Starter;
use forge_services::types::client;
use forge_services::types::config::{self as types_config, TypesConfig, TypesInput};
use forge_services::types::service::Prepared;
use forge_services::{Prepare, ServeTarget, ServeWorld, ServiceError};
use forge_tools::provision::PinSource;
use forge_tools::unit::UnitView;
use forge_tools::{ToolResolver, ToolSpecs, ToolTable};
use serde_json::Value;

use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::project::{Loaded, Target};
use crate::wiring::FactsUnits;

/// `forge serve <words>` (hidden): runs the server the words name until it ends. What it runs with is prepared from
/// the project each time the server asks, so it keeps no catalog or plan while it runs.
pub fn serve(ctx: &Context<'_>, words: &[String]) -> Result<Exit, AppError> {
    let target = ServeTarget::parse(words)?;
    let root = crate::project::repository(ctx.world)?;
    let notes = |n: Note| ctx.out.note(&n);
    let sw = ServeWorld { world: ctx.world, tools: &NoTools, forge: ctx.exe, root: &root, notes: &notes };
    forge_services::serve(&target, &mut FromProject { ctx }, sw)?;
    Ok(Exit::Done)
}

/// What servers run with, read from the project as it is when asked.
struct FromProject<'a, 'b> {
    ctx: &'a Context<'b>,
}

impl FromProject<'_, '_> {
    /// `f` on the project's servers, prepared from its plan; 06.138: an MCP server's pin is installed first, under
    /// `allowed` (the checker's policy).
    fn with<R>(
        &self,
        f: impl FnOnce(&ProjectServers<'_, '_, '_>) -> Result<R, ServiceError>,
    ) -> Result<R, ServiceError> {
        let unavailable = |e: AppError| ServiceError::Unavailable(e.to_string());
        let loaded = Loaded::load(self.ctx, Target::Project(SettingsTarget::Shared)).map_err(unavailable)?;
        crate::check::checking(self.ctx, &loaded, forge_tools::provision::NetPolicy::Allowed, |c| f(&c.servers()))
            .map_err(unavailable)?
    }
}

impl Prepare for FromProject<'_, '_> {
    fn types(&mut self, units: &[String]) -> Result<Prepared, ServiceError> {
        self.with(|servers| {
            let mut all = servers.plan.type_units(|_| true);
            all.extend(units.iter().filter(|u| !all.contains(u)).cloned().collect::<Vec<_>>());
            let mut table = ToolTable::new();
            Ok(all
                .into_iter()
                .map(|unit| {
                    let config = servers.types(&mut table, &unit).map_err(|e| e.to_string());
                    (unit, config)
                })
                .collect())
        })
    }

    fn mcp(&mut self, server: &PathComponent) -> Result<McpConfig, ServiceError> {
        self.with(|servers| servers.mcp(&mut ToolTable::new(), server))
    }
}

/// What a project's servers are prepared from: its plan, its units and the invocation's tool resolver.
pub(crate) struct ProjectServers<'a, 'f, 'c> {
    pub(crate) world: &'a World,
    pub(crate) registry: &'a Registry,
    pub(crate) plan: &'a Plan<'f, 'c>,
    pub(crate) root: &'a Path,
    pub(crate) resolver: &'a ToolResolver<'a>,
    pub(crate) units: &'a FactsUnits,
    pub(crate) forge: &'a Path,
}

impl<'f, 'c> ProjectServers<'_, 'f, 'c> {
    fn facts(&self) -> &'f ProjectFacts<'c> {
        self.plan.facts()
    }

    /// Starts the type service when none answers and loads each of `units` (06.126), as `forge check` does; what
    /// starting said, for the person.
    /// `holder`: the session that holds the service while the returned hold lives (06.126: a check's own).
    pub(crate) fn ensure_types(&self, units: &[String], holder: Option<&str>) -> (Vec<Note>, Option<client::Held>) {
        let starter = Starter::of(self.world, self.forge);
        let mut notes: Vec<Note> = Vec::new();
        let mut hold = None;
        let mut table = ToolTable::new();
        for unit in units {
            let started = self.types(&mut table, unit).and_then(|config| {
                let place = Place::of(&self.world.home, self.root, &ServerName::Types, &self.world.env.tmpdir())?;
                client::ensure(&config, &place, &starter)
            });
            match started {
                Ok((client, n)) => {
                    if let (None, Some(session)) = (&hold, holder) {
                        hold = client.hold(session).ok();
                    }
                    notes.extend(n.into_iter().filter(|n| !notes.contains(n)).collect::<Vec<_>>());
                }
                Err(ServiceError::Disabled) => {}
                Err(e) => notes.push(Note::new(forge_core::output::NoteKind::Machine, e.to_string())),
            }
        }
        (notes, hold)
    }

    /// Hands `f` how tools resolve in the unit `id` at `dir`: the run's table, the resolver, the unit's installed
    /// packages (06.18, 06.24).
    fn resolving<R>(
        &self,
        table: &mut ToolTable,
        (id, dir): (UnitId, &str),
        f: impl FnOnce(Resolution<'_, '_>) -> Result<R, ServiceError>,
    ) -> Result<R, ServiceError> {
        let installed = |eco: &str, name: &str| self.installed(id, eco, name);
        let package_dir = |eco: &str, name: &str| self.package_dir(dir, eco, name);
        let platform = Platform::current()
            .ok_or_else(|| ServiceError::Unavailable("this platform is not supported".to_owned()))?;
        f(Resolution {
            table,
            resolver: self.resolver,
            unit: self.units.at(dir),
            platform,
            installed: &installed,
            package_dir: &package_dir,
        })
    }

    /// A unit's type service: the tools whose `serve.types` its active rules ask, the packages their questions
    /// need, its environment and the files that restart it (06.125, 06.128).
    pub(crate) fn types(&self, table: &mut ToolTable, unit: &str) -> Result<TypesConfig, ServiceError> {
        let facts = self.facts();
        let catalog = facts.catalog();
        let id = self.facts().units().owning(unit);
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
        let dir = facts.units().get(id).dir().to_owned();
        // the project root's directory when the unit runs in its environments, else its own (06.124)
        let project = facts.units().get(facts.units().get(id).project_root()).dir().to_owned();
        let roots = |d: &str| self.units.at(d).environments().iter().map(|e| e.root.clone()).collect::<Vec<_>>();
        let folder = if roots(&project) == roots(&dir) { project } else { dir.clone() };
        self.resolving(table, (id, &dir), |resolution| {
            let input = TypesInput {
                root: self.root,
                unit,
                folder,
                tools,
                relayed: self.relayed(),
                registry: self.registry,
                resolution,
                environment_files: self.environment_files(&dir),
                files: facts.units().get(id).files().iter().map(|f| facts.units().get(id).path_of(f)).collect(),
            };
            types_config::prepare(input).map_err(|e| ServiceError::Unavailable(e.to_string()))
        })
    }

    /// The tools whose `serve.lsp` serves a language the project's MCP servers are given (06.141): every unit's type
    /// service can relay their clients, so units with the same servers still share one (06.133, 06.124).
    fn relayed(&self) -> Vec<&'f Tool> {
        let catalog = self.facts().catalog();
        let mut tools: Vec<&Tool> = Vec::new();
        for language in catalog.tools().filter_map(mcp::mcp_of).flat_map(|m| self.holding(m)) {
            let serves = |t: &&Tool| {
                t.serve.as_ref().and_then(|s| s.lsp.as_ref()).is_some_and(|l| l.languages.contains(&language))
            };
            if let Some(tool) = catalog.tools().find(serves)
                && !tools.iter().any(|t| t.id == tool.id)
            {
                tools.push(tool);
            }
        }
        tools
    }

    /// An MCP server (06.138), with the languages that hold in the project (06.141).
    fn mcp(&self, table: &mut ToolTable, server: &PathComponent) -> Result<McpConfig, ServiceError> {
        let tool = mcp::tool_for(self.facts().catalog().tools(), server.as_str())
            .ok_or_else(|| ServiceError::Unknown(server.to_string()))?;
        let holding: BTreeSet<String> = mcp::mcp_of(tool).map(|m| self.holding(m)).into_iter().flatten().collect();
        self.resolving(table, (UnitId::ROOT, ""), |resolution| {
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

    /// The ids of an MCP server's languages that hold here, in its order, each once (06.141): its pack is active
    /// or one of its `files` is at the root, and its `version` holds on the project's package.
    fn holding(&self, mcp: &McpServe) -> Vec<String> {
        let facts = self.facts();
        let active = self.plan.activation().active();
        let root_files: Vec<&String> = facts.units().root().files().iter().filter(|f| !f.contains('/')).collect();
        let mut out = Vec::new();
        for lang in &mcp.languages {
            if out.contains(&lang.id) {
                continue;
            }
            let by_pack =
                lang.pack.as_deref().and_then(|p| PackId::parse(p).ok()).is_some_and(|p| active.contains_key(&p));
            let by_file = lang
                .files
                .iter()
                .any(|g| Glob::new(g, Dialect::FILES).is_ok_and(|g| root_files.iter().any(|f| g.is_match(f))));
            let version = lang
                .version
                .as_ref()
                .is_none_or(|v| v.holds(self.installed(UnitId::ROOT, &v.ecosystem, &v.package).as_ref()));
            if (by_pack || by_file) && version {
                out.push(lang.id.clone());
            }
        }
        out
    }

    /// The active tools with an MCP server facet whose server is set up (10.32: at least one of its languages
    /// holds), with those languages.
    fn mcp_holding(&self) -> Vec<(&'c Tool, &'c McpServe, Vec<String>)> {
        let active = self.plan.activation().active();
        self.facts()
            .catalog()
            .tools()
            .filter(|t| t.provenance.owner.pack().is_none_or(|p| active.contains_key(p)))
            .filter_map(|tool| {
                let section = tool.serve.as_ref()?.mcp.as_ref()?;
                let holding = self.holding(section);
                (!holding.is_empty()).then_some((tool, section, holding))
            })
            .collect()
    }

    /// The tools the MCP servers set up run on (06.99): each server's tool, and the tools Forge provides its holding
    /// languages through.
    pub(crate) fn mcp_pins(&self) -> Vec<ToolId> {
        let mut out = Vec::new();
        for (tool, section, holding) in self.mcp_holding() {
            out.push(tool.id.clone());
            let provided = section.languages.iter().filter(|l| holding.contains(&l.id));
            out.extend(
                provided.flat_map(|l| l.provider.forge().unwrap_or_default()).filter_map(|t| ToolId::parse(t).ok()),
            );
        }
        out
    }

    /// The MCP servers of the active tools with a server facet (10.32): their `.mcp.json` entry, files, tools and
    /// plugin conflicts.
    pub(crate) fn mcp_servers(&self, specs: &ToolSpecs) -> Vec<Server> {
        let name = self.root.file_name().map_or_else(|| "project".to_owned(), |n| n.to_string_lossy().into_owned());
        self.mcp_holding()
            .into_iter()
            .map(|(tool, section, holding)| {
                let tools = section.tools.as_ref();
                Server {
                    tool: tool.id.clone(),
                    tools: ServerTools {
                        server: section.server.clone(),
                        read: tools.map(|t| t.read.clone()).unwrap_or_default(),
                        edit: tools.map(|t| t.edit.clone()).unwrap_or_default(),
                    },
                    entry: mcp_entry(&tool.id, section, specs),
                    files: project_files(section, &name, &holding),
                    // 10.33 (176): the runtime-state directories the facet names.
                    runtime: section.runtime.clone(),
                    conflicts: section.conflicts.as_ref().map(|c| c.plugins.clone()).unwrap_or_default(),
                }
            })
            .collect()
    }

    /// The files of the roles marked `type_environment` (03.51), as globs from the repository root: a change to one
    /// restarts the unit's servers (06.128).
    fn environment_files(&self, unit: &str) -> Globs {
        let facts = self.facts();
        let patterns: Vec<String> = (facts.roles().marked(RoleMarker::TypeEnvironment).flat_map(|r| r.patterns()))
            .map(|p| {
                let glob = match p.anchor {
                    forge_packs::model::support::RoleAnchor::Repository => p.glob.clone(),
                    _ if unit.is_empty() => p.glob.clone(),
                    _ => format!("{unit}/{}", p.glob),
                };
                if p.polarity == Polarity::Exclude { format!("!{glob}") } else { glob }
            })
            .collect();
        Globs::new(&patterns, Dialect::FILES).unwrap_or_default()
    }

    /// The ecosystem, by id.
    fn ecosystem(&self, eco: &str) -> Option<&Ecosystem> {
        let id = EcosystemId::parse(eco).ok()?;
        self.facts().catalog().ecosystems().ecosystems.get(&id)
    }

    /// `dir` and each directory above it up to the root, innermost first.
    fn up(dir: &str) -> Vec<String> {
        let above = std::iter::successors(Some(dir), |d| d.rsplit_once('/').map(|(head, _)| head));
        let mut out: Vec<String> = above.map(str::to_owned).collect();
        if !dir.is_empty() {
            out.push(String::new());
        }
        out
    }

    /// The directory of an installed package (`node_modules/<name>`): in the unit's environment of the ecosystem
    /// (03.70), its package directories when its probe gives some, else its root; then under the ecosystem's default
    /// directory in each directory above the unit (a hoisted install).
    fn package_dir(&self, unit: &str, eco: &str, name: &str) -> Option<PathBuf> {
        let e = self.ecosystem(eco)?;
        let (env, installed) = (e.environment.as_ref()?, e.installed.as_ref()?);
        let record = self.units.environments(unit).iter().find(|r| r.ecosystem == eco);
        let own: Vec<PathBuf> = record
            .map(|r| match r.values.get("packages") {
                Some(dirs) => dirs.iter().map(PathBuf::from).collect(),
                None => r.root.iter().cloned().collect(),
            })
            .unwrap_or_default();
        let above = env.default_dir().map(|d| Self::up(unit).into_iter().map(move |u| self.root.join(u).join(d)));
        own.into_iter()
            .chain(above.into_iter().flatten())
            .map(|d| d.join(name))
            .find(|p| p.join(&installed.manifest).is_file())
    }

    /// The installed version of a package: its installed manifest's, else the version the unit's dependencies give.
    fn installed(&self, unit: UnitId, eco: &str, name: &str) -> Option<Version> {
        let facts = self.facts();
        let dir = facts.units().get(unit).dir().to_owned();
        if let (Some(installed), Some(at)) =
            (self.ecosystem(eco).and_then(|e| e.installed.as_ref()), self.package_dir(&dir, eco, name))
        {
            let read = std::fs::read_to_string(at.join(&installed.manifest)).ok();
            if let Some(v) = read.and_then(|t| installed.version(&t, name)).and_then(|v| Version::coerce(&v)) {
                return Some(v);
            }
        }
        let id = EcosystemId::parse(eco).ok()?;
        let dep = facts.deps(unit).of(&id)?.get(&facts.normalise(&id, name))?;
        match &dep.version {
            DepVersion::Known(v) => Some(v.clone()),
            DepVersion::Unreadable => None,
        }
    }
}

/// A server's `.mcp.json` entry (10.32): Forge's `serve mcp` where Forge is installed, else the pinned server run
/// without Forge (`start.without_forge`, from the directory Claude Code started in); its tools load with the
/// session.
fn mcp_entry(tool: &ToolId, mcp: &McpServe, specs: &ToolSpecs) -> Value {
    let pin = specs.get(tool).and_then(|s| s.provision.as_ref());
    let (package, version) = match pin {
        Some(p) => match &p.source {
            PinSource::Package(pk) => (pk.name.clone(), p.version.to_string()),
            PinSource::Release(_) => (tool.to_string(), p.version.to_string()),
        },
        None => (tool.to_string(), String::new()),
    };
    let runtime = pin
        .and_then(|p| match &p.source {
            PinSource::Package(pk) => specs.installer(&pk.ecosystem),
            PinSource::Release(_) => None,
        })
        .and_then(|i| i.provision.as_ref()?.installs.as_ref()?.runtime.as_ref().map(|r| r.version.clone()))
        .unwrap_or_default();
    let vars = [("runtime", runtime), ("package", package), ("version", version), ("tool", tool.to_string())];
    let fill = |w: &str| vars.iter().fold(w.to_owned(), |t, (k, v)| t.replace(&format!("{{{k}}}"), v));
    let mut words: Vec<String> = mcp.start.without_forge.iter().map(|w| fill(w)).collect();
    let from_cwd = &mcp.start.from_cwd[..];
    let args = mcp.start.args.iter().flat_map(|a| if a == "{project}" { from_cwd } else { std::slice::from_ref(a) });
    words.extend(args.cloned());
    let server = &mcp.server;
    let words: Vec<String> = words.iter().map(|w| shell_word(w)).collect();
    let command = format!(
        "command -v claude-forge >/dev/null 2>&1 && exec claude-forge serve mcp {server}; exec {}",
        words.join(" ")
    );
    serde_json::json!({"command": "sh", "args": ["-c", command], "alwaysLoad": true})
}

/// A server's project files (`files`), `{name}` the repository's name as a JSON string and each `{languages}` line
/// one `- <id>` line per language that holds, at its indent.
fn project_files(mcp: &McpServe, name: &str, languages: &[String]) -> Vec<(String, String)> {
    let quoted = serde_json::to_string(name).unwrap_or_else(|_| "\"\"".to_owned());
    mcp.files
        .iter()
        .map(|(path, text)| {
            let text: String = text
                .split_inclusive('\n')
                .map(|line| match line.trim_end().strip_suffix("{languages}") {
                    Some(indent) if indent.trim().is_empty() => {
                        languages.iter().map(|l| format!("{indent}- {l}\n")).collect()
                    }
                    _ => line.to_owned(),
                })
                .collect();
            (path.clone(), text.replace("{name}", &quoted))
        })
        .collect()
}

/// A word for `sh`: as it is when it needs no quoting, else single-quoted.
fn shell_word(w: &str) -> String {
    let plain = !w.is_empty()
        && w.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | '=' | ':' | ',' | '+' | '@'));
    if plain { w.to_owned() } else { format!("'{}'", w.replace('\'', r"'\''")) }
}
