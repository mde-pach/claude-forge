//! The pack host: the one door into pack code (ARCHITECTURE.md invariants 5 and 9). It alone takes a function out of
//! the [`Registry`]; it builds its request, gives its ports, catches its panics, and answers for code that breaks in
//! the kind's own terms, or as a note ([`PackHost::failures`]) where the kind has none.
//!
//! | Kind | Called by | Tools |
//! |---|---|---|
//! | `check` (and the engine functions) | a run, through forge-check's [`PackCode`] | those its code entry declares |
//! | `setup-action` | apply's setups ([`PackHost::setup`]) | those its code entry declares |
//! | `form`, `lock-reader`, `names` | the project facts, through forge-model's [`EcosystemCode`] | no ports |
//! | `modules` | the environments' lookup ([`PackHost::holding`]) | no ports |
//! | `write-deps` | the pack tests ([`PackHost::write_deps`]) | no ports |
//! | `prepare` | a base tree's copy, through [`PackCode`] | refused (02.45) |
//! | `probe` | the environments' lookup ([`PackHost::probe`]) | refused (02.45) |
//! | `sandbox-value` | apply's settings ([`PackHost::sandbox_value`]) | refused (02.45) |
//! | `type-service` | the type service, through forge-services' [`LanguageCode`] | refused (02.45) |

mod server;

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use forge_check::{CheckCall, Function, Held, PackCode, Scratch, Tools};
use forge_core::ids::ToolId;
use forge_core::output::{Note, NoteKind};
use forge_core::world::World;
use forge_core::world::home::RepoId;
use forge_model::ports::CodeFailure;
use forge_model::{EcosystemCode, Machine, Plan, UnitId};
use forge_packs::ids::PackId;
use forge_packs::model::code::{CodeEntry, CodeRef, Declared, Locked, RunsAt, kind};
use forge_packs::model::items::Setup;
use forge_packs::{Catalog, CodeKind};
use forge_sdk::action::{ActionRequest, ActionResponse, Attribution, ResolvedTool, ToolSlot, Trigger, UnitRequest};
use forge_sdk::data::DataSet;
use forge_sdk::ecosystem::{EnvVar, Holding, PrepareInput, ProbeInput, Probed, WriteDepsInput, WrittenFile};
use forge_sdk::files::FileView;
use forge_sdk::registry::Contract;
use forge_sdk::sandbox::{SandboxRequest, SandboxValue};
use forge_sdk::setup::{SetupRequest, SetupResponse};
use forge_sdk::tools::Refused;
use forge_sdk::types::{LanguageClients, ServerError, ServerLaunch, TypeServer};
use forge_sdk::{Ports, Registry, RegistryIssue};
use forge_services::types::service::LanguageCode;
use forge_tools::sdk::PackTools;
use serde_json::Value;

/// How long a setup action may take (05.108).
const SETUP_LIMIT: Duration = Duration::from_secs(60);

/// Why pack code gave no answer: Forge's own failure, never a finding (08.60).
#[derive(Debug, thiserror::Error)]
enum HostError {
    /// The catalog names code this Forge has not (a catalog loaded with another registry).
    #[error(transparent)]
    Missing(#[from] RegistryIssue),
    /// It panicked.
    #[error("the {what} {name} broke")]
    Broke {
        /// Its kind's word.
        what: String,
        /// Its name.
        name: String,
    },
}

/// The pack host of one Project.
#[derive(Debug)]
pub struct PackHost<'w> {
    world: &'w World,
    registry: &'w Registry,
    /// What broke with no answer of its own to say it in.
    failures: Mutex<BTreeSet<String>>,
}

/// What a setup action is called over: the level's plan, its packs' settings, its tools and its base.
#[derive(Clone, Copy)]
pub struct SetupGround<'a, 'f, 'c> {
    /// The plan.
    pub plan: &'a Plan<'f, 'c>,
    /// `forge.yaml`'s `settings` (07.35).
    pub settings: &'a BTreeMap<PackId, Value>,
    /// This machine: what the conditions left to the run are judged on (03.10).
    pub machine: &'a dyn Machine,
    /// The level's tools.
    pub tools: &'a dyn Tools,
    /// The level's base, absolute, and its repository's id (`None` at user level): its state holds the call's directory.
    pub repository: (&'a Path, Option<&'a RepoId>),
}

/// What a code's unit request is built from, whatever its kind.
struct UnitCall<'a> {
    catalog: &'a Catalog,
    tools: &'a dyn Tools,
    root: &'a Path,
    held: &'a Held,
    /// The settings of the code's own pack (07.35).
    settings: Option<&'a Value>,
    timeout: Duration,
    tmp: PathBuf,
}

/// What the code declares (08.57).
struct Declares<'a> {
    data: Vec<&'a str>,
    roles: Vec<&'a str>,
    tools: Vec<&'a ToolId>,
}

impl<'a> Declares<'a> {
    fn of(entry: Option<&'a CodeEntry>) -> Declares<'a> {
        let e = entry.into_iter();
        Declares {
            data: e.clone().flat_map(|e| &e.data).map(|d| d.as_str()).collect(),
            roles: e.clone().flat_map(|e| &e.roles).map(|r| r.as_str()).collect(),
            tools: e.flat_map(|e| &e.tools).collect(),
        }
    }
}

/// Runs `code`, a panic caught.
fn caught<R>(what: impl ToString, name: &str, code: impl FnOnce() -> R) -> Result<R, HostError> {
    catch_unwind(AssertUnwindSafe(code)).map_err(|_| HostError::Broke { what: what.to_string(), name: name.to_owned() })
}

/// The declared data as the code reads it (08.57).
fn data_of(catalog: &Catalog, names: &[&str]) -> DataSet {
    let entries = |n: &&str| {
        let d = catalog.data(n)?;
        Some(((*n).to_owned(), Value::Object(d.entries.clone().into_iter().collect())))
    };
    DataSet::new(names.iter().filter_map(entries).collect())
}

/// The word a check entry's `runs` names `trigger` with (08.66).
fn runs_at(trigger: Trigger) -> RunsAt {
    match trigger {
        Trigger::AfterEdit { .. } => RunsAt::AfterEdit,
        Trigger::TurnEnd => RunsAt::TurnEnd,
        Trigger::Commit => RunsAt::Commit,
        Trigger::PullRequest => RunsAt::PullRequest,
        Trigger::FullReport => RunsAt::FullReport,
    }
}

impl<'w> PackHost<'w> {
    pub(crate) fn new(world: &'w World, registry: &'w Registry) -> PackHost<'w> {
        PackHost { world, registry, failures: Mutex::default() }
    }

    /// The pack code that broke where nothing else says so (a name rule, a form, a lock reader, an environment's
    /// probe): a `forge-failure` note each (08.60).
    pub fn failures(&self) -> Vec<Note> {
        let failures = self.failures.lock().unwrap_or_else(PoisonError::into_inner);
        failures.iter().map(|text| Note::new(NoteKind::ForgeFailure, text.clone())).collect()
    }

    /// The function of kind `K` named `name`.
    #[expect(clippy::disallowed_methods, reason = "the one place pack code is taken from the registry")]
    fn code<K: Contract>(&self, name: &str) -> Result<K::Code, HostError> {
        Ok(self.registry.get::<K>(name)?)
    }

    /// Calls the function `code` names with `call`, a panic caught.
    fn enter<K: Contract, R>(&self, code: &CodeRef<K>, call: impl FnOnce(K::Code) -> R) -> Result<R, HostError> {
        let function = self.code::<K>(code.name().as_str())?;
        caught(code.kind(), code.name().as_str(), || call(function))
    }

    /// [`PackHost::enter`] for a kind whose answer cannot say it broke: kept for [`PackHost::failures`].
    fn answer<K: Contract, R>(&self, code: &CodeRef<K>, call: impl FnOnce(K::Code) -> R) -> Option<R> {
        self.enter(code, call)
            .map_err(|e| self.failures.lock().unwrap_or_else(PoisonError::into_inner).insert(e.to_string()))
            .ok()
    }

    /// The ports of a kind that runs no tool (02.45).
    fn without_tools<R>(&self, kind: CodeKind, call: impl FnOnce(&Ports<'_>) -> R) -> R {
        self.with_ports(&Refused(kind), call)
    }

    /// The ports of a call that runs `resolved`, those of `request`'s tools that can run here.
    #[expect(clippy::disallowed_methods, reason = "the one place pack code is given tools")]
    fn with_tools<R>(
        &self,
        (tools, env): (&dyn Tools, &[(String, OsString)]),
        (request, resolved): (&UnitRequest, Vec<forge_tools::ResolvedTool>),
        call: impl FnOnce(&Ports<'_>) -> R,
    ) -> R {
        self.with_ports(&PackTools::new(request, tools.specs(), tools.runner().in_tree(env), resolved), call)
    }

    #[expect(clippy::disallowed_methods, reason = "the one place pack code is given ports")]
    fn with_ports<R>(&self, tools: &dyn forge_sdk::tools::Tools, call: impl FnOnce(&Ports<'_>) -> R) -> R {
        call(&Ports::of(self.world, tools))
    }

    /// The environment at `path` (03.69), `None` when the path is none.
    pub fn probe(&self, code: &CodeRef<kind::Probe>, path: &Path) -> Option<Probed> {
        self.without_tools(code.kind(), |ports| self.answer(code, |f| f(&ProbeInput { path }, ports))).flatten()
    }

    /// What an environment's package directories hold (03.67).
    pub fn holding(&self, code: &CodeRef<kind::Modules>, dirs: &[FileView]) -> Holding {
        self.answer(code, |f| f(dirs)).unwrap_or_default()
    }

    /// The manifest files declaring a rule test's packages (04.83).
    pub fn write_deps(
        &self,
        code: &CodeRef<kind::WriteDeps>,
        input: &WriteDepsInput<'_>,
    ) -> Result<Vec<WrittenFile>, String> {
        self.enter(code, |f| f(input)).map_err(|e| e.to_string())?.map_err(|e| e.to_string())
    }

    /// The paths a sandbox value stands for on this machine, or why it has none (04.117).
    pub fn sandbox_value(&self, catalog: &Catalog, code: &CodeRef<kind::SandboxValue>) -> Result<Vec<String>, String> {
        let entry = catalog.code_entry(code.kind(), code.name());
        let request = SandboxRequest { data: data_of(catalog, &Declares::of(entry).data) };
        let found = self.without_tools(code.kind(), |ports| self.enter(code, |f| f(&request, ports)));
        match found.map_err(|e| e.to_string())?.map_err(|e| e.to_string())? {
            SandboxValue::Found(paths) => Ok(paths.iter().map(|p| p.to_string_lossy().into_owned()).collect()),
            SandboxValue::Missing(why) => Err(why),
        }
    }

    /// What an action of `setup` proposes in the unit at `dir` (05.67), given its `value`.
    pub fn setup(
        &self,
        on: &SetupGround<'_, '_, '_>,
        setup: &Setup,
        code: &CodeRef<kind::SetupAction>,
        (dir, value): (&str, &Value),
    ) -> SetupResponse {
        let (root, repo) = on.repository;
        let scratch = match Scratch::create(self.world, repo) {
            Ok(s) => s,
            Err(e) => return SetupResponse::Failed(e.to_string()),
        };
        let facts = on.plan.facts();
        let (catalog, unit): (_, UnitId) = (facts.catalog(), facts.units().of_path(dir));
        let declares = Declares::of(catalog.code_entry(code.kind(), code.name()));
        let roles = declares.roles.iter().map(|r| (*r).to_owned()).collect();
        let judge = on.plan.judge_at_run(on.machine);
        let held = Held::of(on.plan, unit, &judge).with_roles(on.plan, unit, &roles);
        let settings = on.settings.get(code.pack());
        let tmp = scratch.path().to_path_buf();
        let call = UnitCall { catalog, tools: on.tools, root, held: &held, settings, timeout: SETUP_LIMIT, tmp };
        let (at, resolved) = call.request(&declares);
        let version = |eco: &str, name: &String| {
            let eco = catalog.ecosystems().ecosystems.values().find(|e| e.id.as_str() == eco)?;
            Some((name.clone(), on.tools.installed(dir, eco, name)?.to_string()))
        };
        let installed = at
            .dependencies
            .iter()
            .map(|(eco, names)| (eco.clone(), names.keys().filter_map(|n| version(eco, n)).collect()))
            .collect();
        let request = SetupRequest { at, installed, value: value.clone(), templates: setup.templates.clone() };
        self.with_tools((on.tools, &[]), (&request.at, resolved), |ports| self.enter(code, |f| f(&request, ports)))
            .unwrap_or_else(|e| SetupResponse::Failed(e.to_string()))
    }
}

impl UnitCall<'_> {
    /// The unit request of a call: only what its code `declares` (08.57), never an accept entry (08.61); and its
    /// tools' resolutions, for its port.
    fn request(self, declares: &Declares<'_>) -> (UnitRequest, Vec<forge_tools::ResolvedTool>) {
        // A call without its own directory still runs; its code reports what it could not write.
        let _ = std::fs::create_dir_all(&self.tmp);
        let held = self.held;
        let mut resolved = Vec::new();
        let mut slots = BTreeMap::new();
        for tool in &declares.tools {
            let slot = match self.tools.resolve(&held.dir, tool) {
                Ok(r) => {
                    let mut argv = r.argv.iter().cloned();
                    let slot = ToolSlot::Resolved(ResolvedTool {
                        program: argv.next().unwrap_or_default().into(),
                        args: argv.collect(),
                        version: r.version.as_ref().map(ToString::to_string),
                    });
                    resolved.push(r);
                    slot
                }
                Err(u) => ToolSlot::Unavailable { note: u.note() },
            };
            slots.insert(tool.as_str().to_owned(), slot);
        }
        let places = |t: &&ToolId| {
            (t.as_str().to_owned(), self.tools.spec(t).map(forge_tools::config::places).unwrap_or_default())
        };
        let role = |r: &&str| held.roles.get(*r).map(|files| ((*r).to_owned(), files.clone()));
        let request = UnitRequest {
            root: self.root.to_path_buf(),
            unit: held.dir.clone(),
            roles: declares.roles.iter().filter_map(role).collect(),
            facts: held.facts.clone(),
            dependencies: held.dependencies.clone(),
            data: data_of(self.catalog, &declares.data),
            tools: slots,
            config: declares.tools.iter().map(places).collect(),
            active_rules: held.active_rules.clone(),
            active_packs: held.active_packs.clone(),
            settings: self.settings.cloned().unwrap_or_default(),
            downloads: self.tools.downloads(),
            timeout_ms: u64::try_from(self.timeout.as_millis()).unwrap_or(u64::MAX),
            tmp: self.tmp,
        };
        (request, resolved)
    }
}

impl PackCode for PackHost<'_> {
    fn check(&self, function: Function<'_>, call: &CheckCall<'_>) -> ActionResponse {
        let (declares, settings) = match function {
            Function::Extension(code) => {
                let entry = call.catalog.code_entry(code.kind(), code.name());
                // A check that does not run at this trigger finds nothing (08.66).
                if entry.and_then(|e| e.runs.as_ref()).is_some_and(|at| !at.contains(&runs_at(call.trigger))) {
                    return ActionResponse::ran(Vec::new(), Attribution::ByFile);
                }
                (Declares::of(entry), call.settings.get(code.pack()))
            }
            Function::Engine { tool, .. } => {
                (Declares { data: Vec::new(), roles: Vec::new(), tools: tool.into_iter().collect() }, None)
            }
        };
        let unit = UnitCall {
            catalog: call.catalog,
            tools: call.tools,
            root: call.root,
            held: call.held,
            settings,
            timeout: call.timeout,
            tmp: call.tmp.clone(),
        };
        let (at, resolved) = unit.request(&declares);
        let request = ActionRequest {
            at,
            rule: call.rule.clone(),
            trigger: call.trigger,
            files: call.files.clone(),
            listing: call.held.listing.clone(),
            change: call.change.clone(),
            as_base: call.as_base.clone(),
            new_dependencies: call.new_dependencies.clone(),
            with: call.with.clone(),
        };
        let answer = self.with_tools((call.tools, call.env), (&request.at, resolved), |ports| match function {
            Function::Extension(code) => self.enter(code, |f| f(&request, ports)),
            Function::Engine { name, run, .. } => caught("function", name, || run(&request, ports)),
        });
        answer.unwrap_or_else(|e| ActionResponse::failure(&e))
    }

    fn prepare(&self, code: &CodeRef<kind::Prepare>, input: &PrepareInput<'_>) -> Result<Vec<EnvVar>, String> {
        let ready = self.without_tools(code.kind(), |ports| self.enter(code, |f| f(input, ports)));
        ready.map_err(|e| e.to_string())?.map_err(|e| e.0)
    }
}

impl EcosystemCode for PackHost<'_> {
    fn read_form(&self, form: &CodeRef<kind::Form>, entry: &Value) -> Result<Vec<Declared>, CodeFailure> {
        Ok(self.answer(form, |f| f(entry)).unwrap_or_default())
    }

    fn read_lock(&self, reader: &CodeRef<kind::LockReader>, text: &str) -> Result<Vec<Locked>, CodeFailure> {
        self.answer(reader, |f| f(text))
            .unwrap_or_else(|| Ok(Vec::new()))
            .map_err(|e| CodeFailure { message: e.to_string() })
    }

    fn normalise(&self, names: &CodeRef<kind::Names>, name: &str) -> String {
        self.answer(names, |f| f(name)).unwrap_or_else(|| name.to_owned())
    }
}

impl LanguageCode for PackHost<'_> {
    fn start(
        &self,
        name: &str,
        launch: &ServerLaunch,
        clients: &dyn LanguageClients,
    ) -> Result<Box<dyn TypeServer>, ServerError> {
        let failed = |e: HostError| ServerError::Failed(e.to_string());
        let code = self.code::<kind::TypeService>(name).map_err(failed)?;
        let kind = CodeKind::TypeService;
        let server = self.without_tools(kind, |ports| caught(kind, name, || (code.start)(launch, clients, ports)));
        Ok(Box::new(server::Guarded::new(name, server.map_err(failed)??)))
    }
}
