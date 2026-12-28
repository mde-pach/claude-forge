//! The adapters between the layers below, built once per command over the World and the pack host: the units
//! forge-tools resolves in over the project facts ([`FactsUnits`], also what forge-cli hands the session). The tool table is the Project's (forge-project).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use forge_core::version::Version;
use forge_core::world::World;
use forge_project::PackHost;
use forge_project::model::ports::{InstalledHere, Machine, ThisMachine};
use forge_project::model::{Judge, Plan, ProjectFacts, Truth, UnitId};
use forge_project::packs::ids::EcosystemId;
use forge_project::packs::model::condition::{Condition, Run};
use forge_project::packs::model::ecosystem::Ecosystem;
use forge_project::packs::model::environment::ManifestSays;
use forge_project::packs::model::items::Enforcement;
use forge_project::packs::model::package::PackageOf;
use forge_project::packs::model::support::Tool;
use forge_sdk::ecosystem::Installed;
use forge_tools::unit::{EnvironmentRecord, installed_version, package_dir};
use forge_tools::{ToolTable, UnitView};

use crate::environments::{Finder, Holdings};

// ---------------------------------------------------------------------------------------------------------------
// Units, as forge-tools resolves in them

/// One unit, with what resolution asks of it worked out from the plan beforehand: forge-tools resolves from
/// several threads, and the project facts are read on one.
#[derive(Debug, Clone)]
pub struct FactsUnit<'a> {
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
    /// The ecosystems, which say where a package is and what reads its version.
    ecosystems: &'a BTreeMap<EcosystemId, Ecosystem>,
    /// What the environments hold.
    holdings: Arc<Holdings<'a>>,
}

impl UnitView for FactsUnit<'_> {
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

    fn held(&self, ecosystem: &Ecosystem, name: &str) -> Option<Installed> {
        let at = self.environments.iter().find(|e| e.ecosystem == ecosystem.id.as_str())?;
        self.holdings.package(ecosystem, at, name)
    }

    fn holds(&self, when: &Condition<Run>) -> bool {
        self.holds.get(&format!("{when:?}")).copied().unwrap_or(false)
    }

    /// 06.15: an executable of what is installed as a package of the tool has that installed version, whatever the
    /// manifest names (an alias). Else, walking up from its real path, the first directory holding its ecosystem's
    /// manifest whose name is a package of the tool decides: its version, or none when it cannot be read.
    fn manifest_version(&self, tool: &Tool, real_exe: &Path) -> Option<Version> {
        tool.packages.iter().find_map(|package| self.version_of(package, real_exe))
    }
}

impl FactsUnit<'_> {
    /// The version of `package`, which `real_exe` is an executable of (06.15); `None` when it is not.
    fn version_of(&self, package: &PackageOf, real_exe: &Path) -> Option<Version> {
        // 06.15: where what is installed is listed, no manifest says it
        let ecosystem = self.ecosystems.get(&package.ecosystem).filter(|e| !e.lists_installed())?;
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
pub struct FactsUnits<'a> {
    units: Vec<FactsUnit<'a>>,
    /// The units (by directory) where an ecosystem they use has no environment (03.70).
    missing: Vec<(String, String)>,
    /// What finding their environments read (09.115).
    read: crate::environments::Read,
}

impl<'a> FactsUnits<'a> {
    /// The units of `plan` in the checkout at `root`, the tools' substitutes and the environment entries judged on
    /// `machine`, their environments found with `world` and the pack host through `tools` (03.66–03.69).
    pub(crate) fn of(
        plan: &Plan<'_, 'a>,
        root: &Path,
        machine: &dyn Machine,
        (world, host): (&World, &'a PackHost<'a>),
        tools: &ToolTable<'_>,
    ) -> FactsUnits<'a> {
        let facts = plan.facts();
        let judge = plan.judge_at_run(machine);
        let holdings = Arc::new(Holdings::new(host));
        let finder =
            Finder { facts, judge: &judge, world, host, holdings: &holdings, tools, root, read: Default::default() };
        let (mut environments, missing) = finder.all();
        let mut units = Vec::new();
        for unit in facts.units().all() {
            let mut made = FactsUnit {
                root: root.to_path_buf(),
                dir: unit.dir().to_owned(),
                environments: environments.remove(&unit.id()).unwrap_or_default(),
                declared: declared(facts, unit.id()),
                holds: substitutes_hold(facts, &judge, unit.id()),
                lacking: Vec::new(),
                ecosystems: &facts.catalog().ecosystems().ecosystems,
                holdings: holdings.clone(),
            };
            made.lacking = lacking(plan, unit.id(), &made);
            units.push(made);
        }
        let dir = |unit| facts.units().get(unit).dir().to_owned();
        let missing = missing.into_iter().map(|(unit, eco)| (dir(unit), eco.to_string())).collect();
        FactsUnits { units, missing, read: finder.read.into_inner() }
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
    pub fn at(&self, path: &str) -> &FactsUnit<'a> {
        let dir = forge_core::relpath::deepest(self.units.iter().map(|u| u.dir.as_str()), path).unwrap_or_default();
        self.units.iter().find(|u| u.dir == dir).unwrap_or(&self.units[0])
    }
}

impl forge_check::UnitViews for FactsUnits<'_> {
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

/// The packages the unit's rules `need` (04.27) that its environment of their ecosystem does not hold: as the ecosystem's
/// `modules` code or its listing says (03.67, 03.74), else by their own manifests (06.15).
fn lacking(plan: &Plan<'_, '_>, unit: UnitId, at: &FactsUnit<'_>) -> Vec<PackageOf> {
    let here = plan.rules().filter(|r| r.units.iter().any(|u| u.unit == unit)).flat_map(|r| &r.rule.enforce);
    let mut needs: Vec<&PackageOf> = Vec::new();
    for need in here.filter_map(Enforcement::ast_grep).flat_map(|a| &a.typed_by) {
        if !needs.contains(&need) {
            needs.push(need);
        }
    }
    let lacks = |need: &PackageOf| {
        at.ecosystems.get(&need.ecosystem).is_none_or(|eco| match eco.lists_installed() {
            true => at.held(eco, &need.name).is_none(),
            false => package_dir(at, eco, &need.name).is_none(),
        })
    };
    needs.into_iter().filter(|n| lacks(n)).cloned().collect()
}

/// The tools a package of which the unit declares, in any group (06.18, 06.20).
fn declared(facts: &ProjectFacts<'_>, unit: UnitId) -> BTreeSet<String> {
    let declares = |tool: &&Tool| facts.tool_dependency(unit, &tool.packages).is_some();
    facts.catalog().tools().filter(declares).map(|t| t.id.to_string()).collect()
}

/// This machine, for run-time conditions, over the World's environment snapshot.
pub(crate) fn machine<'a>(world: &'a World, root: &'a Path) -> ThisMachine<'a> {
    ThisMachine::new(&world.env, root)
}

/// This machine once the units' environments are found: it also answers the `environment` atom (03.66) and `installed`.
pub(crate) struct WithEnvironments<'a> {
    pub(crate) here: ThisMachine<'a>,
    pub(crate) units: &'a FactsUnits<'a>,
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
