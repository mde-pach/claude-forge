//! The adapters between the layers below, built once per command over the World and the registries: the
//! ecosystem code of forge-model over forge-sdk's registry ([`RegistryCode`]), the units forge-tools resolves in
//! over the project facts ([`FactsUnits`]), this machine's sandbox values ([`RegistrySandbox`]), and the tool
//! resolver of one invocation ([`ToolBase`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use forge_core::platform::Platform;
use forge_core::version::Version;
use forge_core::world::World;
use forge_core::world::home::RepoId;
use forge_model::ports::{CodeFailure, Declared, FormEntry, FormInput, Locked, Machine, ThisMachine};
use forge_model::{EcosystemCode, FactValue, Plan, Truth, UnitId};
use forge_packs::model::code::kind;
use forge_packs::model::condition::{Condition, Run};
use forge_packs::model::support::SubstituteWhen;
use forge_packs::{Catalog, CodeRef};
use forge_sdk::Registry;
use forge_sdk::ecosystem::{FormInput as SdkFormInput, KeyAt};
use forge_sdk::sandbox::{SandboxRequest, SandboxValue};
use forge_sdk::tools::NoTools;
use forge_sdk::version::DepVersion;
use forge_sdk::{Ports, data::DataSet};
use forge_tools::provision::{NetPolicy, ProvisionPolicy, ProvisionWorld, Provisioner};
use forge_tools::resolve::{ResolvePolicy, ResolverParts};
use forge_tools::runner::{SearchPath, ToolRunner};
use forge_tools::versions::{VersionCache, VersionCachePolicy};
use forge_tools::{ToolResolver, ToolSpec, ToolSpecs, UnitView};
use serde_json::Value;

/// forge-model's ecosystem code, answered by the pack code compiled into this Forge.
#[derive(Clone, Copy)]
pub(crate) struct RegistryCode<'r> {
    registry: &'r Registry,
}

impl<'r> RegistryCode<'r> {
    /// The ecosystem code of `registry`.
    pub(crate) fn new(registry: &'r Registry) -> RegistryCode<'r> {
        RegistryCode { registry }
    }
}

impl std::fmt::Debug for RegistryCode<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RegistryCode")
    }
}

fn declared(v: &DepVersion) -> Declared {
    match v {
        DepVersion::Known(v) => Declared::Exact(v.clone()),
        DepVersion::Unknown => Declared::Unreadable,
    }
}

impl EcosystemCode for RegistryCode<'_> {
    fn read_form(&self, form: &CodeRef<kind::Form>, input: FormInput<'_>) -> Result<Vec<FormEntry>, CodeFailure> {
        let code = self.registry.get(form).map_err(|e| CodeFailure { message: e.to_string() })?;
        let text;
        let value = match input {
            FormInput::Value(v) => v,
            FormInput::Text(t) => {
                text = Value::String(t.to_owned());
                &text
            }
        };
        let read = code(&SdkFormInput { value, at: KeyAt::Exact });
        let mut out: Vec<FormEntry> = read
            .deps
            .iter()
            .map(|d| FormEntry::Dependency { name: d.name.clone(), version: declared(&d.version) })
            .collect();
        if let Some(pin) = read.pin {
            out.push(FormEntry::Pin { manager: pin.name, version: declared(&pin.version) });
        }
        Ok(out)
    }

    fn read_lock(&self, reader: &CodeRef<kind::LockReader>, text: &str) -> Result<Vec<Locked>, CodeFailure> {
        let code = self.registry.get(reader).map_err(|e| CodeFailure { message: e.to_string() })?;
        let locked = code(text).map_err(|e| CodeFailure { message: e.to_string() })?;
        Ok(locked
            .into_iter()
            .filter_map(|l| match l.version {
                DepVersion::Known(v) => Some(Locked { name: l.name, version: v.to_string() }),
                DepVersion::Unknown => None,
            })
            .collect())
    }

    fn normalise(&self, names: &CodeRef<kind::Names>, name: &str) -> String {
        self.registry.get(names).map_or_else(|_| name.to_owned(), |code| code.normalise(name))
    }
}

/// The data a code entry declares, as forge-sdk hands it to the code.
pub(crate) fn declared_data(catalog: &Catalog, kind: forge_packs::CodeKind, name: &forge_packs::ids::CodeName) -> DataSet {
    let mut data = BTreeMap::new();
    if let Some(entry) = catalog.code_entry(kind, name) {
        for n in &entry.data {
            if let Some(d) = catalog.data(n) {
                data.insert(n.as_str().to_owned(), Value::Object(d.entries.clone().into_iter().collect()));
            }
        }
    }
    DataSet::new(data)
}

/// This machine's sandbox values (04.117), found by the `sandbox-value` pack code.
pub(crate) struct RegistrySandbox<'a> {
    pub(crate) registry: &'a Registry,
    pub(crate) catalog: &'a Catalog,
    pub(crate) world: &'a World,
}

impl forge_apply::desired::SandboxValues for RegistrySandbox<'_> {
    fn find(&self, code: &CodeRef<kind::SandboxValue>) -> Result<Vec<String>, String> {
        let f = self.registry.get(code).map_err(|e| e.to_string())?;
        let request = SandboxRequest { data: declared_data(self.catalog, code.kind(), code.name()) };
        match f(&request, &Ports::of(self.world, &NoTools)) {
            Ok(SandboxValue::Found(paths)) => Ok(paths.iter().map(|p| p.to_string_lossy().into_owned()).collect()),
            Ok(SandboxValue::Missing(why)) => Err(why),
            Err(e) => Err(e.to_string()),
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Units, as forge-tools resolves in them

/// One unit, with what resolution asks of it worked out from the plan beforehand: forge-tools resolves from
/// several threads, and the project facts are read on one.
#[derive(Debug, Clone)]
pub(crate) struct FactsUnit {
    root: PathBuf,
    dir: String,
    bins: Vec<PathBuf>,
    /// `(tool, runtime)` → the words that launch the tool's declared package.
    launches: BTreeMap<(String, Option<String>), Vec<String>>,
    /// Each run-time condition a tool's substitute names, by its form, and whether it holds here.
    holds: BTreeMap<String, bool>,
}

impl UnitView for FactsUnit {
    fn root(&self) -> &Path {
        &self.root
    }

    fn dir(&self) -> &str {
        &self.dir
    }

    fn environment_bins(&self) -> Vec<PathBuf> {
        self.bins.clone()
    }

    fn launch(&self, tool: &ToolSpec, runtime: Option<&str>) -> Option<Vec<String>> {
        self.launches.get(&(tool.id().as_str().to_owned(), runtime.map(str::to_owned))).cloned()
    }

    fn holds(&self, when: &Condition<Run>) -> bool {
        self.holds.get(&format!("{when:?}")).copied().unwrap_or(false)
    }

    fn manifest_version(&self, _: &ToolSpec, _: &Path) -> Option<Version> {
        None
    }
}

/// Every unit of a plan, as forge-tools and forge-check see them.
#[derive(Debug, Clone)]
pub(crate) struct FactsUnits {
    units: Vec<FactsUnit>,
}

fn text_at<'v>(v: &'v Value, key: &str) -> Option<&'v str> {
    v.get(key).and_then(Value::as_str)
}

impl FactsUnits {
    /// The units of `plan` in the checkout at `root`, with `specs`' substitutes judged on this machine.
    pub(crate) fn of(plan: &Plan<'_, '_>, specs: &ToolSpecs, root: &Path, machine: &dyn Machine) -> FactsUnits {
        let facts = plan.facts();
        let catalog = facts.catalog();
        let eco = catalog.ecosystems();
        let judge = plan.judge_at_run(machine);
        let units = facts
            .units()
            .all()
            .iter()
            .map(|unit| {
                let mut bins = Vec::new();
                let mut at = Some(unit.id());
                while let Some(id) = at {
                    let u = facts.units().get(id);
                    for e in eco.ecosystems.values() {
                        let env = e.spec.value().get("environment");
                        if let (Some(dir), Some(bin)) =
                            (env.and_then(|v| text_at(v, "dir")), env.and_then(|v| text_at(v, "bin")))
                        {
                            let p = root.join(u.dir()).join(dir).join(bin);
                            if p.is_dir() && !bins.contains(&p) {
                                bins.push(p);
                            }
                        }
                    }
                    at = parent_unit(plan, id);
                }
                let mut holds = BTreeMap::new();
                for tool in catalog.tools() {
                    for s in &tool.substitutes {
                        if let SubstituteWhen::Holds(c) = &s.when {
                            holds.insert(format!("{c:?}"), judge.eval(c, unit.id()).truth == Truth::True);
                        }
                    }
                }
                FactsUnit {
                    root: root.to_path_buf(),
                    dir: unit.dir().to_owned(),
                    bins,
                    launches: launches(plan, specs, unit.id()),
                    holds,
                }
            })
            .collect();
        FactsUnits { units }
    }

    /// The unit at `dir`, else the root.
    pub(crate) fn at(&self, dir: &str) -> &FactsUnit {
        self.units.iter().find(|u| u.dir == dir).unwrap_or(&self.units[0])
    }
}

impl forge_check::UnitViews for FactsUnits {
    fn unit(&self, dir: &str) -> &(dyn UnitView + Sync) {
        self.at(dir)
    }
}

/// The unit holding `id`'s directory, one level up; `None` at the root.
fn parent_unit(plan: &Plan<'_, '_>, id: UnitId) -> Option<UnitId> {
    let units = plan.facts().units();
    let dir = units.get(id).dir();
    if dir.is_empty() {
        return None;
    }
    let mut up = dir;
    while let Some((head, _)) = up.rsplit_once('/') {
        if let Some(u) = units.of_dir(head) {
            return Some(u);
        }
        up = head;
    }
    Some(units.root().id())
}

/// The ecosystem `tool_runs` launches of each tool whose package the unit declares (06.18, 06.21).
fn launches(plan: &Plan<'_, '_>, specs: &ToolSpecs, unit: UnitId) -> BTreeMap<(String, Option<String>), Vec<String>> {
    let facts = plan.facts();
    let eco = facts.catalog().ecosystems();
    let mut out = BTreeMap::new();
    let mut runs: Vec<_> = eco.tool_runs.iter().filter(|r| !r.run.is_empty()).collect();
    runs.sort_by_key(|r| r.rank);
    for spec in specs.iter() {
        for (ecosystem, package) in &spec.tool.packages {
            let declared = facts
                .deps(unit)
                .of(ecosystem)
                .is_some_and(|deps| deps.contains_key(&facts.normalise(ecosystem, package)));
            if !declared {
                continue;
            }
            let manager = eco.ecosystems.get(ecosystem).and_then(|e| e.manager.as_ref()).and_then(|m| {
                match facts.repo_fact(m, unit) {
                    FactValue::Known { value, .. } => Some(value),
                    FactValue::Unknown => None,
                }
            });
            for run in runs.iter().filter(|r| &r.ecosystem == ecosystem) {
                let s = run.spec.value();
                if text_at(s, "manager").is_some_and(|m| Some(m) != manager.as_deref()) {
                    continue;
                }
                let runtime = text_at(s, "runtime").map(str::to_owned);
                let words = run.run.iter().map(|w| w.replace("{tool}", spec.id().as_str())).collect();
                out.entry((spec.id().as_str().to_owned(), runtime)).or_insert(words);
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------
// Tools

/// What the tool resolver of one invocation is built from: the tool specs, the search path, the version cache.
pub(crate) struct ToolBase<'w> {
    pub(crate) specs: ToolSpecs,
    pub(crate) refused: Vec<String>,
    versions: VersionCache,
    search: SearchPath,
    repo: RepoId,
    world: &'w World,
}

impl<'w> ToolBase<'w> {
    /// The catalog's tools (those whose tool file forge-tools refuses are left out, with why), for `repo`.
    pub(crate) fn new(world: &'w World, catalog: &Catalog, repo: RepoId) -> ToolBase<'w> {
        let (specs, refused) = match ToolSpecs::from_catalog(catalog) {
            Ok(specs) => (specs, Vec::new()),
            Err(errors) => {
                let bad: Vec<_> = errors.iter().map(|e| e.tool.clone()).collect();
                let ok = ToolSpecs::from_tools(catalog.tools().filter(|t| !bad.contains(&t.id))).unwrap_or_default();
                (ok, errors.iter().map(ToString::to_string).collect())
            }
        };
        let platform = Platform::current();
        let exposed = {
            let p = Provisioner::new(
                ProvisionWorld {
                    home: &world.home,
                    http: &world.http,
                    proc: &world.proc,
                    specs: &specs,
                    platform,
                    repo: &repo,
                },
                NetPolicy::Allowed,
                ProvisionPolicy::default(),
            );
            p.path_dirs(specs.iter().map(|s| s.id()))
        };
        let search = SearchPath::new(exposed, world.env.path_dirs());
        let versions = VersionCache::new(&world.home, VersionCachePolicy::default());
        ToolBase { specs, refused, versions, search, repo, world }
    }

    /// The resolver under `wants` (06.96), `FORGE_NO_DOWNLOAD` applied.
    pub(crate) fn resolver(&self, wants: NetPolicy) -> ToolResolver<'_> {
        let platform = Platform::current();
        let provisioner = Provisioner::new(
            ProvisionWorld {
                home: &self.world.home,
                http: &self.world.http,
                proc: &self.world.proc,
                specs: &self.specs,
                platform,
                repo: &self.repo,
            },
            NetPolicy::decide(self.world.env.downloads(), wants),
            ProvisionPolicy::default(),
        );
        ToolResolver::new(
            ResolverParts {
                specs: &self.specs,
                provisioner,
                runner: ToolRunner::new(&self.world.proc, &self.search),
                versions: &self.versions,
                platform,
            },
            ResolvePolicy::default(),
        )
    }
}

/// This machine, for run-time conditions, over the World's environment snapshot.
pub(crate) fn machine<'a>(world: &'a World, root: &'a Path) -> ThisMachine<'a> {
    ThisMachine::new(&world.env, root)
}
