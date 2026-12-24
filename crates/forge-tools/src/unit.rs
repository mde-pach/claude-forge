//! What resolution needs to know about the unit a tool runs in: a port, implemented by the project facts
//! (forge-app), so forge-tools decides nothing about ecosystems, package managers or conditions itself.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use forge_core::relpath::ancestors;
use forge_core::template::Template;
use forge_core::version::Version;
use forge_packs::model::condition::{Condition, Run};
use forge_packs::model::ecosystem::Ecosystem;
use forge_packs::model::environment::{LaunchHole, ManifestSays};
use serde::{Deserialize, Serialize};

use forge_packs::model::items::Need;
use forge_packs::model::support::Tool;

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
    /// The runtime `launch` runs tools on (06.21).
    pub runtime: Option<String>,
    /// The probe's values (`interpreter`, `packages`, `version`), 03.69.
    pub values: BTreeMap<String, Vec<String>>,
    /// The way that found it, as `forge status` says it (`VIRTUAL_ENV`, `.venv`, `poetry env info --path`).
    pub found_by: String,
}

impl EnvironmentRecord {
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

    /// Whether the unit declares one of the tool's packages, in any group (06.18, 06.20).
    fn declares(&self, tool: &Tool) -> bool;

    /// Whether the package an enforcement needs (`needs`, 04.27) is not installed in the unit's environment.
    fn lacks(&self, need: &Need) -> bool;

    /// Whether a run-time condition holds in the unit (a substitute's `when`, a reader's `when`).
    fn holds(&self, when: &Condition<Run>) -> bool;

    /// The version in the manifest of the installed package that holds `real_exe` (06.15), read with the
    /// ecosystem's `installed` description; `None` when none is found.
    fn manifest_version(&self, tool: &Tool, real_exe: &Path) -> Option<Version>;
}

/// The environments of a unit a tool is looked for in: those of the ecosystems it names a package of, else all.
pub fn environments_of<'u>(unit: &'u dyn UnitView, tool: &Tool) -> Vec<&'u EnvironmentRecord> {
    unit.environments()
        .iter()
        .filter(|e| tool.packages.is_empty() || tool.packages.keys().any(|k| k.as_str() == e.ecosystem))
        .collect()
}

/// The directory of the installed package `name` of `ecosystem` (`node_modules/<name>`): in the unit's environment of
/// it (03.70), its package directories when its probe gives some, else its root; then under the ecosystem's default
/// directory in each directory above the unit (a hoisted install).
pub fn package_dir(unit: &dyn UnitView, ecosystem: &Ecosystem, name: &str) -> Option<PathBuf> {
    let (env, installed) = (ecosystem.environment.as_ref()?, ecosystem.installed.as_ref()?);
    let record = unit.environments().iter().find(|r| r.ecosystem == ecosystem.id.as_str());
    let own: Vec<PathBuf> = record
        .map(|r| match r.values.get("packages") {
            Some(dirs) => dirs.iter().map(PathBuf::from).collect(),
            None => r.root.iter().cloned().collect(),
        })
        .unwrap_or_default();
    let above = env.default_dir().map(|d| ancestors(unit.dir()).map(move |u| unit.root().join(u).join(d)));
    own.into_iter()
        .chain(above.into_iter().flatten())
        .map(|d| d.join(name))
        .find(|p| p.join(&installed.manifest).is_file())
}

/// The installed version of a package: its installed manifest's (06.15); `None` when it is not installed or its
/// version cannot be read.
pub fn installed_version(unit: &dyn UnitView, ecosystem: &Ecosystem, name: &str) -> Option<Version> {
    let installed = ecosystem.installed.as_ref()?;
    let text = std::fs::read_to_string(package_dir(unit, ecosystem, name)?.join(&installed.manifest)).ok()?;
    match installed.read(&text, name) {
        ManifestSays::Version(v) => Some(v),
        ManifestSays::Other | ManifestSays::Unreadable => None,
    }
}
