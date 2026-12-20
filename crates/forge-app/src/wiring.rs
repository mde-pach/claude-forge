//! The adapters between the layers below, built once per command over the World and the registries: the units
//! forge-tools resolves in over the project facts ([`FactsUnits`], also what forge-cli hands the session), this
//! machine's sandbox values (`RegistrySandbox`), and the tool resolver of one invocation (`ToolBase`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_core::platform::Platform;
use forge_core::version::Version;
use forge_core::world::World;
use forge_core::world::home::RepoId;
use forge_project::model::ports::{Machine, ThisMachine};
use forge_project::model::{Judge, Plan, ProjectFacts, Truth, UnitId};
use forge_project::packs::model::code::kind;
use forge_project::packs::model::condition::{Condition, Run};
use forge_project::packs::model::environment::{Installed, ManifestSays};
use forge_project::packs::model::support::SubstituteWhen;
use forge_project::packs::model::support::Tool;
use forge_project::packs::{Catalog, CodeRef};
use forge_sdk::Registry;
use forge_sdk::sandbox::{SandboxRequest, SandboxValue};
use forge_sdk::tools::NoTools;
use forge_sdk::{Ports, data::DataSet};
use forge_services::types::running::Running;
use forge_tools::provision::{NetPolicy, ProvisionWorld, Provisioner};
use forge_tools::resolve::ResolverParts;
use forge_tools::runner::{SearchPath, ToolRunner};
use forge_tools::unit::EnvironmentRecord;
use forge_tools::versions::VersionCache;
use forge_tools::{ToolResolver, ToolSpecs, UnitView};

use crate::environments::Finder;
use serde_json::Value;

/// The data a code entry declares, as forge-sdk hands it to the code.
pub(crate) fn declared_data(
    catalog: &Catalog,
    kind: forge_project::packs::CodeKind,
    name: &forge_project::packs::ids::CodeName,
) -> DataSet {
    let mut data = BTreeMap::new();
    if let Some(entry) = catalog.code_entry(kind, name) {
        for n in &entry.data {
            if let Some(d) = catalog.data(n.as_str()) {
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
pub struct FactsUnit {
    root: PathBuf,
    dir: String,
    /// Its environments, one per ecosystem (03.66): its own, else the nearest unit's above it.
    environments: Vec<EnvironmentRecord>,
    /// The tools one of whose packages it declares (06.18, 06.20).
    declared: BTreeSet<String>,
    /// Each run-time condition a tool's substitute names, by its form, and whether it holds here.
    holds: BTreeMap<String, bool>,
    /// Each ecosystem's `installed` description: the manifest file and its name and version keys (06.15).
    installed: BTreeMap<String, Installed>,
}

impl UnitView for FactsUnit {
    fn root(&self) -> &Path {
        &self.root
    }

    fn dir(&self) -> &str {
        &self.dir
    }

    fn environments(&self) -> &[EnvironmentRecord] {
        &self.environments
    }

    fn declares(&self, tool: &Tool) -> bool {
        self.declared.contains(tool.id.as_str())
    }

    fn holds(&self, when: &Condition<Run>) -> bool {
        self.holds.get(&format!("{when:?}")).copied().unwrap_or(false)
    }

    /// 06.15: walking up from the executable's real path, the first directory holding an ecosystem's manifest
    /// whose name is the tool's package decides: its version, or none when it cannot be read.
    fn manifest_version(&self, tool: &Tool, real_exe: &Path) -> Option<Version> {
        let wanted: Vec<(&Installed, &String)> =
            tool.packages.iter().filter_map(|(eco, pkg)| self.installed.get(eco.as_str()).map(|i| (i, pkg))).collect();
        for dir in real_exe.ancestors().skip(1) {
            for (i, pkg) in &wanted {
                let Ok(text) = std::fs::read_to_string(dir.join(&i.manifest)) else {
                    continue;
                };
                match i.read(&text, pkg) {
                    ManifestSays::Other => {}
                    ManifestSays::Version(v) => return Some(v),
                    ManifestSays::Unreadable => return None,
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
    /// The units (by directory) where an ecosystem they use has no environment (03.70).
    missing: Vec<(String, String)>,
    /// What finding their environments read (09.115).
    read: crate::environments::Read,
}

impl FactsUnits {
    /// The units of `plan` in the checkout at `root`, the tools' substitutes and the environment entries judged on
    /// `machine`, their environments found with the context's world and registry, the answers kept in `kept`
    /// (03.66–03.69).
    pub(crate) fn of(
        plan: &Plan<'_, '_>,
        root: &Path,
        machine: &dyn Machine,
        ctx: &crate::context::Context<'_>,
        kept: &VersionCache,
    ) -> FactsUnits {
        let judge = plan.judge_at_run(machine);
        let (world, registry) = (ctx.world, ctx.registry);
        let finder =
            Finder { facts: plan.facts(), judge: &judge, world, registry, kept, root, read: Default::default() };
        let (environments, missing) = finder.all();
        let mut units = FactsUnits::build(plan.facts(), &judge, root, environments);
        units.read = finder.read.into_inner();
        let units_of = plan.facts().units();
        units.missing =
            missing.into_iter().map(|(u, eco)| (units_of.get(u).dir().to_owned(), eco.to_string())).collect();
        units
    }

    fn build<'c>(
        facts: &ProjectFacts<'c>,
        judge: &Judge<'_, 'c>,
        root: &Path,
        mut environments: BTreeMap<UnitId, Vec<EnvironmentRecord>>,
    ) -> FactsUnits {
        let catalog = facts.catalog();
        let eco = catalog.ecosystems();
        let installed: BTreeMap<String, Installed> =
            eco.ecosystems.iter().filter_map(|(id, e)| Some((id.as_str().to_owned(), e.installed.clone()?))).collect();
        let units = facts
            .units()
            .all()
            .iter()
            .map(|unit| FactsUnit {
                root: root.to_path_buf(),
                dir: unit.dir().to_owned(),
                environments: environments.remove(&unit.id()).unwrap_or_default(),
                declared: declared(facts, unit.id()),
                holds: substitutes_hold(facts, judge, unit.id()),
                installed: installed.clone(),
            })
            .collect();
        FactsUnits { units, missing: Vec::new(), read: Default::default() }
    }

    /// What `forge status` says of the units' environments (03.70): per unit and ecosystem, where it is and the way
    /// that found it, or that none was found.
    pub(crate) fn environment_lines(&self) -> Vec<String> {
        let shown = |dir: &str| if dir.is_empty() { ".".to_owned() } else { dir.to_owned() };
        let mut lines = Vec::new();
        let mut seen: Vec<&EnvironmentRecord> = Vec::new();
        for u in &self.units {
            for r in &u.environments {
                if seen.contains(&r) {
                    continue;
                }
                seen.push(r);
                lines.push(format!(
                    "{} ({}): {} (found by {})",
                    shown(&u.dir),
                    r.ecosystem,
                    r.place(&u.root),
                    r.found_by
                ));
            }
        }
        lines.extend(self.missing.iter().map(|(d, eco)| format!("{} ({eco}): no environment found", shown(d))));
        lines
    }

    /// The root unit's environments, and the ecosystems it uses where none was found (03.70).
    pub(crate) fn at_root(&self) -> (&[EnvironmentRecord], Vec<&str>) {
        let missing = self.missing.iter().filter(|(d, _)| d.is_empty()).map(|(_, eco)| eco.as_str()).collect();
        (&self.at("").environments, missing)
    }

    /// What finding the environments read (09.115).
    pub(crate) fn read(&self) -> &crate::environments::Read {
        &self.read
    }

    /// The environments of the unit at `dir` (03.70).
    pub(crate) fn environments(&self, dir: &str) -> &[EnvironmentRecord] {
        &self.at(dir).environments
    }

    /// The unit holding `path` (a unit's directory is that unit): the deepest whose directory is at or above it.
    pub fn at(&self, path: &str) -> &FactsUnit {
        let dir = forge_core::relpath::deepest(self.units.iter().map(|u| u.dir.as_str()), path).unwrap_or_default();
        self.units.iter().find(|u| u.dir == dir).unwrap_or(&self.units[0])
    }
}

impl forge_check::UnitViews for FactsUnits {
    fn unit(&self, dir: &str) -> &(dyn UnitView + Sync) {
        self.at(dir)
    }

    fn environments(&self) -> Vec<EnvironmentRecord> {
        let mut out: Vec<EnvironmentRecord> = Vec::new();
        for r in self.units.iter().flat_map(|u| &u.environments) {
            if !out.contains(r) {
                out.push(r.clone());
            }
        }
        out
    }
}

/// Each run-time condition a tool's substitute names, by its form, and whether it holds in the unit.
fn substitutes_hold<'c>(facts: &ProjectFacts<'c>, judge: &Judge<'_, 'c>, unit: UnitId) -> BTreeMap<String, bool> {
    let conditions = facts.catalog().tools().flat_map(|t| &t.substitutes).filter_map(|s| match &s.when {
        SubstituteWhen::Holds(c) => Some(c),
        _ => None,
    });
    conditions.map(|c| (format!("{c:?}"), judge.eval(c, unit).truth == Truth::True)).collect()
}

/// The tools one of whose packages the unit declares, in any group (06.18, 06.20).
fn declared(facts: &ProjectFacts<'_>, unit: UnitId) -> BTreeSet<String> {
    // a workspace member's declarations are its own and its project root's (06.20)
    let units = [unit, facts.units().get(unit).project_root()];
    let declares = |tool: &&Tool| {
        tool.packages.iter().any(|(ecosystem, package)| {
            let name = facts.normalise(ecosystem, package);
            units.iter().any(|u| facts.deps(*u).of(ecosystem).is_some_and(|deps| deps.contains_key(&name)))
        })
    };
    facts.catalog().tools().filter(declares).map(|t| t.id.to_string()).collect()
}

// ---------------------------------------------------------------------------------------------------------------
// Tools

/// What the tool resolver of one invocation is built from: the tool specs, the search path, the version cache.
pub(crate) struct ToolBase<'w> {
    pub(crate) specs: ToolSpecs,
    versions: VersionCache,
    search: SearchPath,
    repo: RepoId,
    world: &'w World,
    /// The repository's running servers, which every tool run asks first (06.155).
    servers: Running,
}

impl<'w> ToolBase<'w> {
    /// The catalog's tools, for `repo` at `root`.
    pub(crate) fn new(world: &'w World, catalog: &Catalog, (repo, root): (RepoId, &Path)) -> ToolBase<'w> {
        ToolBase::of_specs(world, ToolSpecs::from_catalog(catalog), (repo, root))
    }

    /// [`ToolBase::new`] from specs already made, for `repo` at `root`.
    pub(crate) fn of_specs(world: &'w World, specs: ToolSpecs, (repo, root): (RepoId, &Path)) -> ToolBase<'w> {
        let exposed = provisioner(world, &specs, &repo, NetPolicy::Allowed).path_dirs(specs.iter().map(|s| &s.id));
        // Forge's launchers (06.102) are never what a tool resolves to: they run Forge.
        let launchers = world.home.launch_root();
        let inherited = world.env.path_dirs().into_iter().filter(|d| !d.starts_with(&launchers)).collect();
        let search = SearchPath::new(exposed, inherited);
        let versions = VersionCache::new(&world.home);
        ToolBase { specs, versions, search, repo, world, servers: Running::new(world, root) }
    }

    /// The cross-run cache of versions and other kept answers.
    pub(crate) fn kept(&self) -> &VersionCache {
        &self.versions
    }

    /// The resolver under `wants` (06.96), `FORGE_NO_DOWNLOAD` applied.
    pub(crate) fn resolver(&self, wants: NetPolicy) -> ToolResolver<'_> {
        let net = NetPolicy::decide(self.world.env.downloads(), wants);
        ToolResolver::new(ResolverParts {
            specs: &self.specs,
            provisioner: provisioner(self.world, &self.specs, &self.repo, net),
            runner: ToolRunner::new(&self.world.proc, &self.search, Some(&self.servers)),
            versions: &self.versions,
            platform: Platform::current(),
        })
    }
}

/// The provisioner of `specs` for `repo` on this platform, under `net`.
fn provisioner<'a>(world: &'a World, specs: &'a ToolSpecs, repo: &'a RepoId, net: NetPolicy) -> Provisioner<'a> {
    let parts = ProvisionWorld {
        home: &world.home,
        http: &world.http,
        proc: &world.proc,
        specs,
        platform: Platform::current(),
        repo,
    };
    Provisioner::new(parts, net)
}

/// This machine, for run-time conditions, over the World's environment snapshot.
pub(crate) fn machine<'a>(world: &'a World, root: &'a Path) -> ThisMachine<'a> {
    ThisMachine::new(&world.env, root)
}

/// This machine once the units' environments are found: it also answers the `environment` atom (03.66).
pub(crate) struct WithEnvironments<'a> {
    pub(crate) here: ThisMachine<'a>,
    pub(crate) units: &'a FactsUnits,
}

impl Machine for WithEnvironments<'_> {
    fn env(&self, var: &str) -> Option<String> {
        self.here.env(var)
    }

    fn read_local(&self, path: &str) -> Option<Vec<u8>> {
        self.here.read_local(path)
    }

    fn environment(&self, unit: &str, ecosystem: &str) -> Option<bool> {
        Some(self.units.at(unit).environments.iter().any(|e| e.ecosystem == ecosystem))
    }
}

/// The tool table's answer to whether a tool is configured for a unit (06.20, 04.47), as the plan asks it:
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

impl forge_project::model::ToolConfigs for ToolsConfigured<'_> {
    fn configured(&self, tool: &forge_core::ids::ToolId, unit_dir: &str) -> bool {
        self.specs.get(tool).is_none_or(|s| forge_tools::config::configured(s, self.root, unit_dir))
    }

    fn project_configures(&self, tool: &forge_core::ids::ToolId, unit_dir: &str) -> bool {
        self.specs.get(tool).is_some_and(|s| forge_tools::config::project_configures(s, self.root, unit_dir))
    }
}
