//! The adapters between the layers below, built once per command over the World and the registries: the units
//! forge-tools resolves in over the project facts ([`FactsUnits`], also what forge-cli hands the session), this
//! machine's sandbox values (`RegistrySandbox`), and the tool resolver of one invocation (`ToolBase`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use forge_core::platform::Platform;
use forge_core::version::Version;
use forge_core::world::World;
use forge_core::world::env::Env;
use forge_core::world::home::RepoId;
use forge_model::ports::{Machine, ThisMachine};
use forge_model::{FactValue, Judge, Moment, Plan, PlanState, ProjectFacts, Truth, UnitId};
use forge_packs::model::code::kind;
use forge_packs::model::condition::{Condition, Run};
use forge_packs::model::support::SubstituteWhen;
use forge_packs::{Catalog, CodeRef};
use forge_sdk::Registry;
use forge_sdk::sandbox::{SandboxRequest, SandboxValue};
use forge_sdk::tools::NoTools;
use forge_sdk::{Ports, data::DataSet};
use forge_tools::provision::{NetPolicy, ProvisionPolicy, ProvisionWorld, Provisioner};
use forge_tools::resolve::{ResolvePolicy, ResolverParts};
use forge_tools::runner::{SearchPath, ToolRunner};
use forge_tools::versions::{VersionCache, VersionCachePolicy};
use forge_tools::{ToolResolver, ToolSpec, ToolSpecs, UnitView};
use serde_json::Value;

/// The data a code entry declares, as forge-sdk hands it to the code.
pub(crate) fn declared_data(
    catalog: &Catalog,
    kind: forge_packs::CodeKind,
    name: &forge_packs::ids::CodeName,
) -> DataSet {
    let mut data = BTreeMap::new();
    if let Some(entry) = catalog.code_entry(kind, name) {
        for n in &entry.data {
            if let Some(d) = catalog.data(n) {
                data.insert(
                    n.as_str().to_owned(),
                    Value::Object(d.entries.clone().into_iter().collect()),
                );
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
        let request = SandboxRequest {
            data: declared_data(self.catalog, code.kind(), code.name()),
        };
        match f(&request, &Ports::of(self.world, &NoTools)) {
            Ok(SandboxValue::Found(paths)) => Ok(paths
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect()),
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
pub struct FactsUnit {
    root: PathBuf,
    dir: String,
    bins: Vec<PathBuf>,
    /// `(tool, runtime)` → the words that launch the tool's declared package.
    launches: BTreeMap<(String, Option<String>), Vec<String>>,
    /// Each run-time condition a tool's substitute names, by its form, and whether it holds here.
    holds: BTreeMap<String, bool>,
    /// Each ecosystem's `installed` description: the manifest file and its name and version keys (06.15).
    installed: BTreeMap<String, Installed>,
}

/// How an ecosystem's installed package names itself and its version (`installed`, JSON manifests).
#[derive(Debug, Clone)]
struct Installed {
    manifest: String,
    name: String,
    version: String,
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
        self.launches
            .get(&(tool.id().as_str().to_owned(), runtime.map(str::to_owned)))
            .cloned()
    }

    fn holds(&self, when: &Condition<Run>) -> bool {
        self.holds
            .get(&format!("{when:?}"))
            .copied()
            .unwrap_or(false)
    }

    /// 06.15: walking up from the executable's real path, the first directory holding an ecosystem's manifest
    /// whose name is the tool's package gives the version.
    fn manifest_version(&self, tool: &ToolSpec, real_exe: &Path) -> Option<Version> {
        let wanted: Vec<(&Installed, &String)> = tool
            .tool
            .packages
            .iter()
            .filter_map(|(eco, pkg)| self.installed.get(eco.as_str()).map(|i| (i, pkg)))
            .collect();
        for dir in real_exe.ancestors().skip(1) {
            for (i, pkg) in &wanted {
                let Ok(text) = std::fs::read_to_string(dir.join(&i.manifest)) else {
                    continue;
                };
                let Ok(doc) = serde_json::from_str::<Value>(&text) else {
                    continue;
                };
                if text_at(&doc, &i.name) == Some(pkg.as_str()) {
                    return text_at(&doc, &i.version).and_then(|v| Version::parse(v).ok());
                }
            }
        }
        None
    }
}

/// Every unit of a repository, as forge-tools and forge-check see them.
#[derive(Debug, Clone)]
pub struct FactsUnits {
    units: Vec<FactsUnit>,
}

fn text_at<'v>(v: &'v Value, key: &str) -> Option<&'v str> {
    v.get(key).and_then(Value::as_str)
}

impl FactsUnits {
    /// The units of `plan` in the checkout at `root`, the tools' substitutes judged on `machine`.
    pub(crate) fn of(plan: &Plan<'_, '_>, root: &Path, machine: &dyn Machine) -> FactsUnits {
        FactsUnits::build(plan.facts(), &plan.judge_at_run(machine), root)
    }

    /// The units of `facts` in the checkout at `root`, the tools' substitutes judged on this machine (`env`): what
    /// the session resolves tools in.
    pub fn of_facts(facts: &ProjectFacts<'_>, root: &Path, env: &Env) -> FactsUnits {
        let machine = ThisMachine::new(env, root);
        let state = PlanState::default();
        FactsUnits::build(facts, &facts.judge(Moment::Run(&machine), &state), root)
    }

    fn build<'c>(facts: &ProjectFacts<'c>, judge: &Judge<'_, 'c>, root: &Path) -> FactsUnits {
        let catalog = facts.catalog();
        let eco = catalog.ecosystems();
        let installed: BTreeMap<String, Installed> = eco
            .ecosystems
            .iter()
            .filter_map(|(id, e)| {
                let i = e.spec.value().get("installed")?;
                (text_at(i, "format").is_none_or(|f| f == "json")).then(|| {
                    Some((
                        id.as_str().to_owned(),
                        Installed {
                            manifest: text_at(i, "manifest")?.to_owned(),
                            name: text_at(i, "name")?.to_owned(),
                            version: text_at(i, "version")?.to_owned(),
                        },
                    ))
                })?
            })
            .collect();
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
                        if let (Some(dir), Some(bin)) = (
                            env.and_then(|v| text_at(v, "dir")),
                            env.and_then(|v| text_at(v, "bin")),
                        ) {
                            let p = root.join(u.dir()).join(dir).join(bin);
                            if p.is_dir() && !bins.contains(&p) {
                                bins.push(p);
                            }
                        }
                    }
                    at = parent_unit(facts, id);
                }
                let mut holds = BTreeMap::new();
                for tool in catalog.tools() {
                    for s in &tool.substitutes {
                        if let SubstituteWhen::Holds(c) = &s.when {
                            holds.insert(
                                format!("{c:?}"),
                                judge.eval(c, unit.id()).truth == Truth::True,
                            );
                        }
                    }
                }
                FactsUnit {
                    root: root.to_path_buf(),
                    dir: unit.dir().to_owned(),
                    bins,
                    launches: launches(facts, unit.id()),
                    holds,
                    installed: installed.clone(),
                }
            })
            .collect();
        FactsUnits { units }
    }

    /// The unit at `dir`, else the root.
    pub fn at(&self, dir: &str) -> &FactsUnit {
        self.units
            .iter()
            .find(|u| u.dir == dir)
            .unwrap_or(&self.units[0])
    }
}

impl forge_check::UnitViews for FactsUnits {
    fn unit(&self, dir: &str) -> &(dyn UnitView + Sync) {
        self.at(dir)
    }
}

/// The unit holding `id`'s directory, one level up; `None` at the root.
fn parent_unit(facts: &ProjectFacts<'_>, id: UnitId) -> Option<UnitId> {
    let units = facts.units();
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
fn launches(
    facts: &ProjectFacts<'_>,
    unit: UnitId,
) -> BTreeMap<(String, Option<String>), Vec<String>> {
    let eco = facts.catalog().ecosystems();
    let mut out = BTreeMap::new();
    let mut runs: Vec<_> = eco.tool_runs.iter().filter(|r| !r.run.is_empty()).collect();
    runs.sort_by_key(|r| r.rank);
    for tool in facts.catalog().tools() {
        for (ecosystem, package) in &tool.packages {
            let declared = facts
                .deps(unit)
                .of(ecosystem)
                .is_some_and(|deps| deps.contains_key(&facts.normalise(ecosystem, package)));
            if !declared {
                continue;
            }
            let manager = eco
                .ecosystems
                .get(ecosystem)
                .and_then(|e| e.manager.as_ref())
                .and_then(|m| match facts.repo_fact(m, unit) {
                    FactValue::Known { value, .. } => Some(value),
                    FactValue::Unknown => None,
                });
            for run in runs.iter().filter(|r| &r.ecosystem == ecosystem) {
                let s = run.spec.value();
                if text_at(s, "manager").is_some_and(|m| Some(m) != manager.as_deref()) {
                    continue;
                }
                let runtime = text_at(s, "runtime").map(str::to_owned);
                let words = run
                    .run
                    .iter()
                    .map(|w| w.replace("{tool}", tool.id.as_str()))
                    .collect();
                out.entry((tool.id.as_str().to_owned(), runtime))
                    .or_insert(words);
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
                let ok = ToolSpecs::from_tools(catalog.tools().filter(|t| !bad.contains(&t.id)))
                    .unwrap_or_default();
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
        ToolBase {
            specs,
            refused,
            versions,
            search,
            repo,
            world,
        }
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

/// The tool table's answer to whether a tool is configured for a unit (06.20, 04.47), as the plan asks it (R88):
/// a tool forge-tools refuses or does not know counts as configured, so the plan places it and the run reports it.
pub struct ToolsConfigured<'a> {
    specs: &'a ToolSpecs,
    root: &'a Path,
}

impl<'a> ToolsConfigured<'a> {
    /// The answer over `specs` for the repository at `root`.
    pub fn new(specs: &'a ToolSpecs, root: &'a Path) -> ToolsConfigured<'a> {
        ToolsConfigured { specs, root }
    }
}

impl forge_model::ToolConfigs for ToolsConfigured<'_> {
    fn configured(&self, tool: &forge_core::ids::ToolId, unit_dir: &str) -> bool {
        self.specs
            .get(tool)
            .is_none_or(|s| forge_tools::config::configured(s, self.root, unit_dir))
    }
}

/// The catalog's tools forge-tools accepts (a refused tool file is reported where the tools are resolved).
pub(crate) fn accepted_specs(catalog: &Catalog) -> ToolSpecs {
    ToolSpecs::from_tools(catalog.tools().filter(|t| ToolSpec::from_tool(t).is_ok()))
        .unwrap_or_default()
}
