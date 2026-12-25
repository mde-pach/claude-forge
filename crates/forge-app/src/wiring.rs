//! The adapters between the layers below, built once per command over the World and the pack host: the units
//! forge-tools resolves in over the project facts ([`FactsUnits`], also what forge-cli hands the session) and this
//! machine's sandbox values ([`HostSandbox`]). The tool table is the Project's (forge-project).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_core::version::Version;
use forge_core::world::World;
use forge_project::PackHost;
use forge_project::model::ports::{InstalledHere, Machine, ThisMachine};
use forge_project::model::{Judge, Plan, ProjectFacts, Truth, UnitId};
use forge_project::packs::ids::EcosystemId;
use forge_project::packs::model::code::kind;
use forge_project::packs::model::condition::{Condition, Run};
use forge_project::packs::model::ecosystem::Ecosystem;
use forge_project::packs::model::environment::ManifestSays;
use forge_project::packs::model::items::Enforcement;
use forge_project::packs::model::package::PackageOf;
use forge_project::packs::model::support::Tool;
use forge_project::packs::{Catalog, CodeRef};
use forge_sdk::files::FileView;
use forge_tools::unit::{EnvironmentRecord, installed_version, package_dir};
use forge_tools::{ToolTable, UnitView};

use crate::environments::Finder;

/// This machine's sandbox values (04.117), found by the packs' `sandbox-value` code.
pub(crate) struct HostSandbox<'a> {
    pub(crate) host: &'a PackHost<'a>,
    pub(crate) catalog: &'a Catalog,
}

impl forge_apply::desired::SandboxValues for HostSandbox<'_> {
    fn find(&self, code: &CodeRef<kind::SandboxValue>) -> Result<Vec<String>, String> {
        self.host.sandbox_value(self.catalog, code)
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
    /// The packages its active rules `need` that its environment does not hold (04.27).
    lacking: Vec<PackageOf>,
    /// The ecosystems whose installed packages carry a manifest (06.15).
    packaged: BTreeMap<EcosystemId, Ecosystem>,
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

    fn lacks(&self, need: &PackageOf) -> bool {
        self.lacking.contains(need)
    }

    fn holds(&self, when: &Condition<Run>) -> bool {
        self.holds.get(&format!("{when:?}")).copied().unwrap_or(false)
    }

    /// 06.15: an executable of what is installed as the tool's package has that installed version, whatever the
    /// manifest names (an alias). Else, walking up from its real path, the first directory holding its ecosystem's
    /// manifest whose name is the tool's package decides: its version, or none when it cannot be read.
    fn manifest_version(&self, tool: &Tool, real_exe: &Path) -> Option<Version> {
        let package = tool.package.as_ref()?;
        let ecosystem = self.packaged.get(&package.ecosystem)?;
        let manifest = ecosystem.package_manifest.as_ref()?;
        let installed = package_dir(self, ecosystem, &package.name).and_then(|dir| dir.canonicalize().ok());
        if installed.is_some_and(|dir| real_exe.starts_with(dir)) {
            return installed_version(self, ecosystem, &package.name);
        }
        for dir in real_exe.ancestors().skip(1) {
            let Ok(text) = std::fs::read_to_string(dir.join(&manifest.file)) else {
                continue;
            };
            match manifest.read(&text, &package.name) {
                ManifestSays::Other => {}
                ManifestSays::Version(v) => return Some(v),
                ManifestSays::Unreadable => return None,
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
    /// `machine`, their environments found with `world` and the pack host through `tools` (03.66–03.69).
    pub(crate) fn of(
        plan: &Plan<'_, '_>,
        root: &Path,
        machine: &dyn Machine,
        (world, host): (&World, &PackHost<'_>),
        tools: &ToolTable<'_>,
    ) -> FactsUnits {
        let judge = plan.judge_at_run(machine);
        let finder = Finder { facts: plan.facts(), judge: &judge, world, host, tools, root, read: Default::default() };
        let (environments, missing) = finder.all();
        let mut units = FactsUnits::build(plan.facts(), &judge, root, environments);
        for unit in plan.facts().units().all() {
            if let Some(u) = units.units.iter_mut().find(|u| u.dir == unit.dir()) {
                u.lacking = lacking(plan, unit.id(), u, host);
            }
        }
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
        let packaged: BTreeMap<EcosystemId, Ecosystem> = (eco.ecosystems.iter())
            .filter(|(_, e)| e.package_manifest.is_some())
            .map(|(id, e)| (id.clone(), e.clone()))
            .collect();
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
                lacking: Vec::new(),
                packaged: packaged.clone(),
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
    let conditions = facts.catalog().tools().flat_map(|t| &t.substitutes).map(|s| &s.when);
    conditions.map(|c| (format!("{c:?}"), judge.eval(c, unit).truth == Truth::True)).collect()
}

/// The packages the unit's rules `need` (04.27) that its environment of their ecosystem does not hold: by the names its
/// package directories hold where the ecosystem's `modules` code reads them (03.67), else by their own manifests
/// (06.15).
fn lacking(plan: &Plan<'_, '_>, unit: UnitId, at: &FactsUnit, host: &PackHost<'_>) -> Vec<PackageOf> {
    let here = plan.rules().filter(|r| r.units.iter().any(|u| u.unit == unit)).flat_map(|r| &r.rule.enforce);
    let mut needs: Vec<&PackageOf> = Vec::new();
    for need in here.filter_map(Enforcement::ast_grep).flat_map(|a| &a.needs) {
        if !needs.contains(&need) {
            needs.push(need);
        }
    }
    let facts = plan.facts();
    let mut held: BTreeMap<&EcosystemId, BTreeSet<String>> = BTreeMap::new();
    let mut lacks = |need: &PackageOf| {
        let Some(eco) = facts.catalog().ecosystems().ecosystems.get(&need.ecosystem) else {
            return true;
        };
        let Some(code) = &eco.modules else {
            return package_dir(at, eco, &need.name).is_none();
        };
        let names = held.entry(&eco.id).or_insert_with(|| {
            let environment = at.environments.iter().find(|e| e.ecosystem == eco.id.as_str());
            let dirs = environment.and_then(|e| e.values.get("packages")).into_iter().flatten();
            let dirs: Vec<FileView> = dirs.map(FileView::new).collect();
            host.holding(code, &dirs).names.iter().map(|n| facts.normalise(&eco.id, n)).collect()
        });
        !names.contains(&facts.normalise(&eco.id, &need.name))
    };
    needs.into_iter().filter(|n| lacks(n)).cloned().collect()
}

/// The tools whose package the unit declares, in any group (06.18, 06.20).
fn declared(facts: &ProjectFacts<'_>, unit: UnitId) -> BTreeSet<String> {
    let declares = |tool: &&Tool| tool.package.as_ref().is_some_and(|p| facts.tool_dependency(unit, p).is_some());
    facts.catalog().tools().filter(declares).map(|t| t.id.to_string()).collect()
}

/// This machine, for run-time conditions, over the World's environment snapshot.
pub(crate) fn machine<'a>(world: &'a World, root: &'a Path) -> ThisMachine<'a> {
    ThisMachine::new(&world.env, root)
}

/// This machine once the units' environments are found: it also answers the `environment` atom (03.66) and `installed`.
pub(crate) struct WithEnvironments<'a> {
    pub(crate) here: ThisMachine<'a>,
    pub(crate) units: &'a FactsUnits,
    /// The ecosystems, which say where a package is.
    pub(crate) ecosystems: &'a BTreeMap<EcosystemId, Ecosystem>,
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

    fn installed(&self, unit: &str, ecosystem: &EcosystemId, name: &str) -> InstalledHere {
        let version = self.ecosystems.get(ecosystem);
        let version = version.and_then(|eco| installed_version(self.units.at(unit), eco, name));
        version.map_or(InstalledHere::Absent, InstalledHere::At)
    }
}
