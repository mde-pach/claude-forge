//! What resolution needs to know about the unit a tool runs in: a port, implemented by the project facts
//! (forge-app), so forge-tools decides nothing about ecosystems, package managers or conditions itself.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use forge_core::ids::ToolId;
use forge_core::relpath::upward;
use forge_core::template::Template;
use forge_core::version::Version;
use forge_packs::model::condition::{Condition, Run};
use forge_packs::model::ecosystem::Ecosystem;
use forge_packs::model::environment::LaunchHole;
use forge_sdk::ecosystem::Installed;
use serde::{Deserialize, Serialize};

use forge_packs::model::package::PackageOf;
use forge_packs::model::support::{EnvironmentValue, Tool};

/// A unit's environment of one ecosystem, as its package manager made it (spec 03.66–03.70): found once per run,
/// read by every consumer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvironmentRecord {
    /// The ecosystem.
    pub ecosystem: String,
    /// Its root; `None` when it has none (a launch-only entry with no directory found).
    pub root: Option<PathBuf>,
    /// Its executables' directory, when it exists.
    pub bin: Option<PathBuf>,
    /// Whether its root is inside the repository.
    pub inside: bool,
    /// How the unit's project tools run instead of from `bin`, 06.18.
    pub launch: Option<Vec<Template<LaunchHole>>>,
    /// The tool `launch` runs the unit's tools on (06.21).
    pub runs_on: Option<ToolId>,
    /// The probe's values (03.69).
    pub values: BTreeMap<EnvironmentValue, Vec<String>>,
    /// The way that found it, as `forge status` says it (`VIRTUAL_ENV`, `.venv`, `poetry env info --path`).
    pub found_by: String,
}

impl EnvironmentRecord {
    /// The folders its packages are installed in: its package directories when its probe gives some, else its root.
    pub fn packages(&self) -> Vec<PathBuf> {
        match self.values.get(&EnvironmentValue::Packages) {
            Some(dirs) => dirs.iter().map(PathBuf::from).collect(),
            None => self.root.iter().cloned().collect(),
        }
    }

    /// Where it is, for notes: its root (from the repository `repo` when inside it) and how its tools run.
    pub fn place(&self, repo: &Path) -> String {
        let launch = |l: &[Template<LaunchHole>]| l.iter().map(Template::as_str).collect::<Vec<_>>().join(" ");
        match (&self.root, &self.launch) {
            (Some(r), Some(l)) => format!("{}, run by {}", r.strip_prefix(repo).unwrap_or(r).display(), launch(l)),
            (Some(r), None) => r.strip_prefix(repo).unwrap_or(r).display().to_string(),
            (None, Some(l)) => launch(l),
            (None, None) => self.found_by.clone(),
        }
    }
}

/// One unit of the repository (the root or a workspace package), as resolution sees it (spec 06 "Unit").
pub trait UnitView {
    /// The repository root (absolute).
    fn root(&self) -> &Path;

    /// The unit's repository-relative directory (`""` for the root): with the tool, the key of a resolution.
    fn dir(&self) -> &str;

    /// The unit's environments (03.66), one per ecosystem: the unit's own, else the nearest unit's above it.
    fn environments(&self) -> &[EnvironmentRecord];

    /// Whether the unit declares a package of the tool, in any group (06.18, 06.20).
    fn declares(&self, tool: &Tool) -> bool;

    /// Whether the package an enforcement's types come from (`typed_by`, 04.27) is not installed in the unit's environment.
    fn lacks(&self, need: &PackageOf) -> bool;

    /// The package `name`, however written, in what the ecosystem's `modules` code, or its listing, says the unit's environment
    /// holds (03.67); `None` when it is not there.
    fn held(&self, ecosystem: &Ecosystem, name: &str) -> Option<Installed>;

    /// Whether a run-time condition holds in the unit (a substitute's `when`).
    fn holds(&self, when: &Condition<Run>) -> bool;

    /// The version in the manifest of the installed package that holds `real_exe` (06.15), read as the
    /// ecosystem's `package_manifest` says; `None` when none is found.
    fn manifest_version(&self, tool: &Tool, real_exe: &Path) -> Option<Version>;
}

/// The environments of a unit a tool is looked for in: those of its packages' ecosystems, else all.
pub fn environments_of<'u>(unit: &'u dyn UnitView, tool: &Tool) -> Vec<&'u EnvironmentRecord> {
    unit.environments()
        .iter()
        .filter(|e| tool.packages.is_empty() || tool.packages.iter().any(|p| p.ecosystem.as_str() == e.ecosystem))
        .collect()
}

/// The directory of the installed package `name` of `ecosystem` (`node_modules/<name>`): in the unit's environment of
/// it (03.70); then in the ecosystem's `folder` of each directory above the unit (a hoisted install).
pub fn package_dir(unit: &dyn UnitView, ecosystem: &Ecosystem, name: &str) -> Option<PathBuf> {
    let (env, manifest) = (ecosystem.environment.as_ref()?, ecosystem.package_manifest.as_ref()?);
    let record = unit.environments().iter().find(|r| r.ecosystem == ecosystem.id.as_str());
    let own = record.map(EnvironmentRecord::packages).unwrap_or_default();
    let there = |p: &PathBuf| p.join(&manifest.file).is_file();
    own.into_iter().map(|d| d.join(name)).find(there).or_else(|| {
        let package = format!("{}/{name}", env.folder.as_ref()?);
        upward(unit.dir(), &[&package]).map(|(_, _, p)| unit.root().join(p)).find(there)
    })
}

/// The installed version of a package: what the ecosystem's `modules` code or its listing says (03.74); else that of the
/// manifest in its folder (06.15), which has another name where an alias installed another package there; `None` when it is not installed or its version cannot be read.
pub fn installed_version(unit: &dyn UnitView, ecosystem: &Ecosystem, name: &str) -> Option<Version> {
    if ecosystem.lists_installed() {
        return unit.held(ecosystem, name)?.version;
    }
    let manifest = ecosystem.package_manifest.as_ref()?;
    let text = std::fs::read_to_string(package_dir(unit, ecosystem, name)?.join(&manifest.file)).ok()?;
    manifest.version(&text)
}
