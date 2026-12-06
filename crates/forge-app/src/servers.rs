//! A project's servers, prepared from its plan, in one place: what `forge serve` runs (06.124, 06.133, 06.138), the
//! type services `forge check` starts (06.126), and the MCP servers apply writes (10.32–10.36).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use forge_apply::desired::{Server, ServerTools, SettingsTarget};
use forge_core::glob::{Dialect, Glob, GlobList};
use forge_core::ids::{PathComponent, ToolId};
use forge_core::output::Note;
use forge_core::platform::Platform;
use forge_core::version::Version;
use forge_core::world::World;
use forge_model::{DepVersion, Plan, ProjectFacts, UnitId};
use forge_packs::ids::{EcosystemId, PackId};
use forge_packs::model::support::{RoleMarker, Tool};
use forge_packs::model::values::Polarity;
use forge_sdk::tools::NoTools;
use forge_sdk::types::Environment;
use forge_sdk::{Ports, Registry};
use forge_services::hub::{self, HubConfig};
use forge_services::launch::Resolution;
use forge_services::mcp::{self, McpConfig, McpInput};
use forge_services::policy::{SUPERVISION, WAITS};
use forge_services::server::{Place, ServerName};
use forge_services::start::Starter;
use forge_services::types::client::{self, TypesClient};
use forge_services::types::config::{self as types_config, TypesConfig, TypesInput};
use forge_services::{Prepare, ServeTarget, ServeWorld, ServiceError};
use forge_tools::provision::{NetPolicy, PinSource};
use forge_tools::{ToolResolver, ToolSpecs, ToolTable};
use serde_json::Value;

use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::project::{Loaded, Target};
use crate::wiring::{FactsUnits, ToolBase, machine};

/// `forge serve <words>` (hidden, R37): runs the server the words name, prepared from the project's plan, until it
/// ends.
pub fn serve(ctx: &Context<'_>, words: &[String]) -> Result<Exit, AppError> {
    let target = ServeTarget::parse(words)?;
    let world = ctx.world;
    let loaded = Loaded::load(ctx, Target::Project(SettingsTarget::Shared))?;
    let facts = loaded.facts(world)?;
    let plan = loaded.plan(&facts)?;
    let root = loaded.base().to_path_buf();
    let tools = ToolBase::new(world, &loaded.catalog, loaded.repo.clone());
    // 06.138: an MCP server's pin is installed first, under `allowed`.
    let resolver = tools.resolver(NetPolicy::Allowed);
    let here = machine(world, &root);
    let units = FactsUnits::of(&plan, &root, &here);
    let servers = ProjectServers {
        world,
        registry: ctx.registry,
        plan: &plan,
        root: &root,
        resolver: &resolver,
        units: &units,
        forge: ctx.exe,
    };
    let mut prepared = Prepared {
        servers: &servers,
        table: ToolTable::new(),
    };
    let notes = |n: Note| ctx.out.note(&n);
    let sw = ServeWorld {
        world,
        tools: &NoTools,
        forge: ctx.exe,
        root: &root,
        notes: &notes,
    };
    forge_services::serve(&target, &mut prepared, sw)?;
    Ok(Exit::Done)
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

/// [`ProjectServers`] as forge-services' `Prepare`, with the tool table of the one server it runs.
struct Prepared<'s, 'a, 'f, 'c> {
    servers: &'s ProjectServers<'a, 'f, 'c>,
    table: ToolTable,
}

impl Prepare for Prepared<'_, '_, '_, '_> {
    fn types(&mut self, unit: &str) -> Result<TypesConfig, ServiceError> {
        self.servers.types(&mut self.table, unit)
    }

    fn hub(&mut self, language: &PathComponent) -> Result<HubConfig, ServiceError> {
        self.servers.hub(&mut self.table, language)
    }

    fn mcp(&mut self, server: &PathComponent) -> Result<McpConfig, ServiceError> {
        self.servers.mcp(&mut self.table, server)
    }
}

impl<'f, 'c> ProjectServers<'_, 'f, 'c> {
    fn facts(&self) -> &'f ProjectFacts<'c> {
        self.plan.facts()
    }

    fn unit_id(&self, dir: &str) -> UnitId {
        let units = self.facts().units();
        units.of_dir(dir).unwrap_or_else(|| units.root().id())
    }

    /// The units whose active rules ask their type service (06.126): what `forge check` starts.
    pub(crate) fn type_units(
        &self,
        only: impl Fn(&forge_core::ids::RuleId) -> bool,
    ) -> Vec<String> {
        let facts = self.facts();
        let mut out: Vec<String> = self
            .plan
            .rules()
            .filter(|r| r.binding.audience() != forge_model::Audience::Nobody && only(&r.rule.id))
            .flat_map(|r| r.units.iter())
            .filter(|u| u.asks_types())
            .map(|u| facts.units().get(u.unit).dir().to_owned())
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// Starts the type service of each of `units` when none answers (06.126), as `forge check` does; what starting
    /// said, for the person.
    pub(crate) fn ensure_types(&self, units: &[String]) -> Vec<Note> {
        let starter = Starter {
            proc: &self.world.proc,
            clock: &self.world.clock,
            servers: self.world.env.servers(),
            forge: self.forge,
            supervision: &SUPERVISION,
            waits: &WAITS,
        };
        let mut notes = Vec::new();
        let mut table = ToolTable::new();
        for unit in units {
            let name = ServerName::Types { unit: unit.clone() };
            let started = self
                .types(&mut table, unit)
                .and_then(|config| {
                    let place =
                        Place::of(&self.world.home, self.root, &name, &self.world.env.tmpdir())?;
                    client::ensure(&config, &place, &starter)
                })
                .map(|(_, n): (TypesClient, Vec<Note>)| n);
            match started {
                Ok(n) => notes.extend(n),
                Err(ServiceError::Disabled) => {}
                Err(e) => notes.push(Note::new(
                    forge_core::output::NoteKind::Machine,
                    e.to_string(),
                )),
            }
        }
        notes
    }

    /// Stops the type service of each of `units` (a pack test case's, once its run ended: its repository goes away).
    pub(crate) fn stop_types(&self, units: &[String]) {
        for unit in units {
            let name = ServerName::Types { unit: unit.clone() };
            if let Ok(Place {
                socket: Some(socket),
                ..
            }) = Place::of(&self.world.home, self.root, &name, &self.world.env.tmpdir())
            {
                let _ = TypesClient::new(&socket, WAITS).stop();
            }
        }
    }

    /// A unit's type service: the tools whose `serve.types` its active rules ask, the packages their questions
    /// need, its environment and the files that restart it (06.125, 06.128).
    pub(crate) fn types(
        &self,
        table: &mut ToolTable,
        unit: &str,
    ) -> Result<TypesConfig, ServiceError> {
        let facts = self.facts();
        let catalog = facts.catalog();
        let id = self.unit_id(unit);
        let mut tools: Vec<&Tool> = Vec::new();
        let mut asked = BTreeSet::new();
        for rule in self
            .plan
            .rules()
            .filter(|r| r.binding.audience() != forge_model::Audience::Nobody)
        {
            for u in rule.units.iter().filter(|u| u.unit == id && u.asks_types()) {
                if let Some(tool) = u
                    .scope
                    .language()
                    .and_then(|l| l.types.as_ref())
                    .and_then(|(t, _)| catalog.tool(t))
                    && !tools.iter().any(|t| t.id == tool.id)
                {
                    tools.push(tool);
                }
                for e in &u.enforcements {
                    if let forge_packs::model::items::Enforcement::AstGrep(a) = e.enforcement {
                        asked.extend(a.needs.iter().map(|n| n.name.clone()));
                    }
                }
            }
        }
        let dir = facts.units().get(id).dir().to_owned();
        let installed = |eco: &str, name: &str| self.installed(id, eco, name);
        let package_dir = |eco: &str, name: &str| self.package_dir(&dir, eco, name);
        let environment = |eco: &str| self.environment(&dir, eco);
        let platform = Platform::current().ok_or_else(|| {
            ServiceError::Unavailable("this platform is not supported".to_owned())
        })?;
        let input = TypesInput {
            root: self.root,
            unit,
            tools,
            registry: self.registry,
            resolution: Resolution {
                table,
                resolver: self.resolver,
                unit: self.units.at(&dir),
                platform,
                installed: &installed,
                package_dir: &package_dir,
            },
            environment: &environment,
            asked: &asked,
            environment_files: self.environment_files(&dir),
            ports: Ports::of(self.world, &NoTools),
        };
        types_config::prepare(input).map_err(|e| ServiceError::Unavailable(e.to_string()))
    }

    /// A language's LSP hub (06.133), at the root.
    fn hub(
        &self,
        table: &mut ToolTable,
        language: &PathComponent,
    ) -> Result<HubConfig, ServiceError> {
        let tool = hub::tool_for(self.facts().catalog().tools(), language.as_str())
            .ok_or_else(|| ServiceError::Unknown(language.to_string()))?;
        let installed = |eco: &str, name: &str| self.installed(UnitId::ROOT, eco, name);
        let package_dir = |eco: &str, name: &str| self.package_dir("", eco, name);
        let platform = Platform::current().ok_or_else(|| {
            ServiceError::Unavailable("this platform is not supported".to_owned())
        })?;
        let mut resolution = Resolution {
            table,
            resolver: self.resolver,
            unit: self.units.at(""),
            platform,
            installed: &installed,
            package_dir: &package_dir,
        };
        hub::prepare(self.root.to_path_buf(), tool, language, &mut resolution)
    }

    /// An MCP server (06.138), with the languages that hold in the project (06.141).
    fn mcp(
        &self,
        table: &mut ToolTable,
        server: &PathComponent,
    ) -> Result<McpConfig, ServiceError> {
        let tool = mcp::tool_for(self.facts().catalog().tools(), server.as_str())
            .ok_or_else(|| ServiceError::Unknown(server.to_string()))?;
        let section = tool
            .serve
            .as_ref()
            .and_then(|s| s.get("mcp"))
            .cloned()
            .unwrap_or(Value::Null);
        let holding: BTreeSet<String> = self.holding(&section).into_iter().collect();
        let installed = |eco: &str, name: &str| self.installed(UnitId::ROOT, eco, name);
        let package_dir = |eco: &str, name: &str| self.package_dir("", eco, name);
        let platform = Platform::current().ok_or_else(|| {
            ServiceError::Unavailable("this platform is not supported".to_owned())
        })?;
        mcp::prepare(McpInput {
            root: self.root,
            tool,
            holding: &holding,
            forge: self.forge,
            home: self.world.home.server_home(&tool.id),
            resolution: Resolution {
                table,
                resolver: self.resolver,
                unit: self.units.at(""),
                platform,
                installed: &installed,
                package_dir: &package_dir,
            },
        })
    }

    /// The ids of an MCP server's languages that hold here, in its order, each once (06.141): its pack is active
    /// or one of its `files` is at the root, and its `version` holds on the project's package.
    fn holding(&self, mcp: &Value) -> Vec<String> {
        let facts = self.facts();
        let active = self.plan.activation().active();
        let root_files: Vec<&String> = facts
            .units()
            .root()
            .files()
            .iter()
            .filter(|f| !f.contains('/'))
            .collect();
        let mut out = Vec::new();
        for lang in mcp
            .get("languages")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let id = text(lang, "id");
            if out.contains(&id) {
                continue;
            }
            let by_pack = lang
                .get("pack")
                .and_then(Value::as_str)
                .and_then(|p| PackId::parse(p).ok())
                .is_some_and(|p| active.contains_key(&p));
            let by_file = strings(lang.get("files")).iter().any(|g| {
                Glob::new(g, Dialect::FILES).is_ok_and(|g| root_files.iter().any(|f| g.is_match(f)))
            });
            let version = lang.get("version").is_none_or(|v| {
                let major = self
                    .installed(UnitId::ROOT, &text(v, "ecosystem"), &text(v, "package"))
                    .map(|v| v.major());
                match major {
                    Some(m) => {
                        v.get("min").and_then(Value::as_u64).is_none_or(|x| m >= x)
                            && v.get("max").and_then(Value::as_u64).is_none_or(|x| m <= x)
                    }
                    None => v.get("absent").and_then(Value::as_bool) == Some(true),
                }
            });
            if (by_pack || by_file) && version {
                out.push(id);
            }
        }
        out
    }

    /// The MCP servers of the active tools with a server facet (10.32): their `.mcp.json` entry, files, tools and
    /// plugin conflicts.
    pub(crate) fn mcp_servers(&self, specs: &ToolSpecs) -> Vec<Server> {
        let facts = self.facts();
        let active = self.plan.activation().active();
        let name = self.root.file_name().map_or_else(
            || "project".to_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        facts
            .catalog()
            .tools()
            .filter(|t| {
                t.provenance
                    .owner
                    .pack()
                    .is_none_or(|p| active.contains_key(p))
            })
            .filter_map(|tool| {
                let section = tool.serve.as_ref()?.get("mcp")?.clone();
                // 10.32 (177): set up only when at least one of its languages holds.
                let holding = self.holding(&section);
                if holding.is_empty() {
                    return None;
                }
                let server = text(&section, "server");
                let tools = section.get("tools").cloned().unwrap_or(Value::Null);
                Some(Server {
                    tool: tool.id.clone(),
                    tools: ServerTools {
                        server: server.clone(),
                        read: strings(tools.get("read")),
                        edit: strings(tools.get("edit")),
                    },
                    entry: mcp_entry(&tool.id, &section, specs),
                    files: project_files(&section, &name, &holding),
                    // 10.33 (176): the runtime-state directories the facet names.
                    runtime: strings(section.get("runtime")),
                    conflicts: strings(section.pointer("/conflicts/plugins")),
                })
            })
            .collect()
    }

    /// The files of the roles marked `type_environment` (03.51), as globs from the repository root: a change to one
    /// restarts the unit's servers (06.128).
    fn environment_files(&self, unit: &str) -> GlobList {
        let facts = self.facts();
        let mut patterns = Vec::new();
        for role in facts.roles().marked(RoleMarker::TypeEnvironment) {
            for p in role.patterns() {
                let glob = match p.anchor {
                    forge_packs::model::support::RoleAnchor::Repository => p.glob.clone(),
                    _ if unit.is_empty() => p.glob.clone(),
                    _ => format!("{unit}/{}", p.glob),
                };
                patterns.push(if p.polarity == Polarity::Exclude {
                    format!("!{glob}")
                } else {
                    glob
                });
            }
        }
        GlobList::new(&patterns, Dialect::FILES).unwrap_or_default()
    }

    /// The ecosystem's spec section, by id.
    fn ecosystem_spec(&self, eco: &str) -> Option<&Value> {
        let id = EcosystemId::parse(eco).ok()?;
        self.facts()
            .catalog()
            .ecosystems()
            .ecosystems
            .get(&id)
            .map(|e| e.spec.value())
    }

    /// `dir` and each directory above it up to the root, innermost first.
    fn up(dir: &str) -> Vec<String> {
        let mut out = vec![dir.to_owned()];
        let mut at = dir;
        while let Some((head, _)) = at.rsplit_once('/') {
            out.push(head.to_owned());
            at = head;
        }
        if !dir.is_empty() {
            out.push(String::new());
        }
        out
    }

    /// The directory of an installed package (`node_modules/<name>`): under the ecosystem's environment of the unit
    /// or a directory above it, holding the package's manifest.
    fn package_dir(&self, unit: &str, eco: &str, name: &str) -> Option<PathBuf> {
        let spec = self.ecosystem_spec(eco)?;
        let env_dir = spec.pointer("/environment/dir").and_then(Value::as_str)?;
        let manifest = spec
            .pointer("/installed/manifest")
            .and_then(Value::as_str)?;
        Self::up(unit)
            .into_iter()
            .map(|d| self.root.join(d).join(env_dir).join(name))
            .find(|p| p.join(manifest).is_file())
    }

    /// The installed version of a package: its installed manifest's, else the version the unit's dependencies give.
    fn installed(&self, unit: UnitId, eco: &str, name: &str) -> Option<Version> {
        let facts = self.facts();
        let dir = facts.units().get(unit).dir().to_owned();
        if let (Some(spec), Some(at)) =
            (self.ecosystem_spec(eco), self.package_dir(&dir, eco, name))
        {
            let manifest = spec
                .pointer("/installed/manifest")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let key = spec
                .pointer("/installed/version")
                .and_then(Value::as_str)
                .unwrap_or("version");
            let read = std::fs::read(at.join(manifest))
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
            if let Some(v) = read
                .as_ref()
                .and_then(|m| m.get(key))
                .and_then(Value::as_str)
                .and_then(Version::coerce)
            {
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

    /// The project's installed environment of an ecosystem (its `environment` with a `runtime`), in the unit or a
    /// directory above it: the interpreter, the prefix, the package directory and the version its name gives.
    fn environment(&self, unit: &str, eco: &str) -> Option<Environment> {
        let spec = self.ecosystem_spec(eco)?.get("environment")?;
        let (dir, bin) = (
            spec.get("dir").and_then(Value::as_str)?,
            spec.get("bin").and_then(Value::as_str)?,
        );
        let runtime = spec.get("runtime")?;
        let marker = spec.get("marker").and_then(Value::as_str);
        let prefix = Self::up(unit)
            .into_iter()
            .map(|d| self.root.join(d).join(dir))
            .find(|p| p.is_dir() && marker.is_none_or(|m| p.join(m).is_file()))?;
        let exe = prefix
            .join(bin)
            .join(runtime.get("exe").and_then(Value::as_str)?);
        let pattern = runtime.get("packages").and_then(Value::as_str)?;
        let (version, packages) = installed_packages(&prefix, pattern).unwrap_or_else(|| {
            (
                text(runtime, "version"),
                prefix.join(pattern.replace("{version}", &text(runtime, "version"))),
            )
        });
        Some(Environment {
            exe,
            prefix,
            packages: vec![packages],
            version,
        })
    }
}

/// The package directory `pattern` names under `prefix` (`lib/python{version}/site-packages`), with the version
/// its existing directory gives.
fn installed_packages(prefix: &Path, pattern: &str) -> Option<(String, PathBuf)> {
    let (head, tail) = pattern.split_once("{version}")?;
    let (parent, before) = head.rsplit_once('/').unwrap_or(("", head));
    let (after, rest) = tail.split_once('/').unwrap_or((tail, ""));
    let entries = std::fs::read_dir(prefix.join(parent)).ok()?;
    let mut found: Vec<(String, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let version = name.strip_prefix(before)?.strip_suffix(after)?.to_owned();
            let path = e.path().join(rest);
            path.is_dir().then_some((version, path))
        })
        .collect();
    found.sort();
    found.pop()
}

/// A server's `.mcp.json` entry (10.32): Forge's `serve mcp` where Forge is installed, else the pinned server run
/// without Forge (`start.without_forge`, from the directory Claude Code started in); its tools load with the
/// session.
fn mcp_entry(tool: &ToolId, mcp: &Value, specs: &ToolSpecs) -> Value {
    let pin = specs.get(tool).and_then(|s| s.pin.as_ref());
    let (package, version) = match pin {
        Some(p) => match &p.source {
            PinSource::Package(pk) => (pk.name.clone(), p.release.to_string()),
            PinSource::Release(_) => (tool.to_string(), p.release.to_string()),
        },
        None => (tool.to_string(), String::new()),
    };
    let runtime = pin
        .and_then(|p| match &p.source {
            PinSource::Package(pk) => specs.installer(&pk.ecosystem),
            PinSource::Release(_) => None,
        })
        .and_then(|i| {
            i.pin
                .as_ref()?
                .installs
                .as_ref()?
                .runtime
                .as_ref()
                .map(|(_, v)| v.clone())
        })
        .unwrap_or_default();
    let vars = [
        ("runtime", runtime),
        ("package", package),
        ("version", version),
        ("tool", tool.to_string()),
    ];
    let fill = |w: &str| {
        vars.iter()
            .fold(w.to_owned(), |t, (k, v)| t.replace(&format!("{{{k}}}"), v))
    };
    let start = mcp.get("start").cloned().unwrap_or(Value::Null);
    let from_cwd = strings(start.get("from_cwd"));
    let mut words: Vec<String> = strings(start.get("without_forge"))
        .iter()
        .map(|w| fill(w))
        .collect();
    for a in strings(start.get("args")) {
        if a == "{project}" {
            words.extend(from_cwd.iter().cloned());
        } else {
            words.push(a);
        }
    }
    let server = text(mcp, "server");
    let words: Vec<String> = words.iter().map(|w| shell_word(w)).collect();
    let command = format!(
        "command -v claude-forge >/dev/null 2>&1 && exec claude-forge serve mcp {server}; exec {}",
        words.join(" ")
    );
    serde_json::json!({"command": "sh", "args": ["-c", command], "alwaysLoad": true})
}

/// A server's project files (`files`), `{name}` the repository's name as a JSON string and each `{languages}` line
/// one `- <id>` line per language that holds, at its indent.
fn project_files(mcp: &Value, name: &str, languages: &[String]) -> Vec<(String, String)> {
    let quoted = serde_json::to_string(name).unwrap_or_else(|_| "\"\"".to_owned());
    let Some(files) = mcp.get("files").and_then(Value::as_object) else {
        return Vec::new();
    };
    files
        .iter()
        .map(|(path, text)| {
            let text: String = text
                .as_str()
                .unwrap_or_default()
                .split_inclusive('\n')
                .map(|line| match line.trim_end().strip_suffix("{languages}") {
                    Some(indent) if indent.trim().is_empty() => languages
                        .iter()
                        .map(|l| format!("{indent}- {l}\n"))
                        .collect(),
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
        && w.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '-' | '_' | '.' | '/' | '=' | ':' | ',' | '+' | '@')
        });
    if plain {
        w.to_owned()
    } else {
        format!("'{}'", w.replace('\'', r"'\''"))
    }
}

fn text(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}
