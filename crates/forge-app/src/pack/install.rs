//! A rule case's declared packages (`tests.deps`, 04.83): declared in its manifests, installed once per set of
//! manifests under the cache root, linked into the case repository.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use forge_apply::setup::with_package;
use forge_core::fs::{Lock, Mode, private_dir, write_atomic};
use forge_core::hash::Sha256Hex;
use forge_core::ids::PathComponent;
use forge_core::release;
use forge_project::model::{declarations_in, normalise};
use forge_project::packs::ids::EcosystemId;
use forge_project::packs::model::ecosystem::{Ecosystem, TestManifest};
use forge_project::packs::model::package::PackageOf;
use forge_project::packs::model::support::OperationOf;
use forge_tools::ops::{BoundOp, OpCall, OpInputs, bind_resolved};
use forge_tools::provision::{INSTALL_TIMEOUT, MARKER};
use forge_tools::resolve::{Provenance, ResolvedTool};

use super::files::write_files;
use super::{Installed, RuleCases};

/// The hex digits of a test project's hash in its directory name.
const TEST_PROJECT_HASH_LEN: usize = 16;

/// Links each installed environment into the case repository (a case that writes that directory itself keeps
/// its own), left out of git's listing through `.git/info/exclude`.
pub(super) fn link_environments(dir: &Path, installed: &[Installed]) -> std::io::Result<()> {
    let mut exclude = String::new();
    for i in installed {
        let link = dir.join(&i.dir);
        if link.symlink_metadata().is_err() {
            forge_core::fs::symlink(&link, &i.at)?;
            exclude.push_str(&format!("/{}\n", i.dir));
        }
    }
    if !exclude.is_empty() {
        let info = dir.join(".git").join("info");
        std::fs::create_dir_all(&info)?;
        let file = info.join("exclude");
        let mut text = std::fs::read_to_string(&file).unwrap_or_default();
        text.push_str(&exclude);
        std::fs::write(file, text)?;
    }
    Ok(())
}

/// A package a rule test's project declares (a `tests.deps` entry, 04.83).
pub(super) struct TestPackage {
    /// Its name.
    pub name: String,
    /// Its version, exact.
    pub version: String,
}

/// A package a test declares, with its ecosystem: at one version (checked at load).
pub(super) fn tested(package: &PackageOf) -> Option<(EcosystemId, TestPackage)> {
    let version = package.version()?.to_string();
    Some((package.ecosystem.clone(), TestPackage { name: package.name.clone(), version }))
}

impl RuleCases<'_> {
    /// The case project's declared packages (`tests.deps`, 04.83): declared in the case's manifest, the head's and the
    /// change's when the case changes it, else in the head as the ecosystem's `test_manifest` starts it; those of the
    /// ecosystems in `reads` are installed.
    pub(super) fn declare_deps(
        &self,
        packages: &[(EcosystemId, TestPackage)],
        reads: &BTreeSet<EcosystemId>,
        head: &mut BTreeMap<String, String>,
        files: &mut BTreeMap<String, String>,
    ) -> Result<Vec<Installed>, String> {
        let mut by_ecosystem: Vec<(&EcosystemId, Vec<&TestPackage>)> = Vec::new();
        for (ecosystem, package) in packages {
            match by_ecosystem.iter_mut().find(|(e, _)| *e == ecosystem) {
                Some((_, list)) => list.push(package),
                None => by_ecosystem.push((ecosystem, vec![package])),
            }
        }
        let mut out = Vec::new();
        for (id, deps) in by_ecosystem {
            let eco = self.catalog.ecosystems().ecosystems.get(id).ok_or_else(|| format!("no ecosystem {id}"))?;
            let manifest = eco.test_manifest.as_ref().ok_or_else(|| {
                format!("the ecosystem {id} has no test_manifest: the case's tests.deps cannot be declared (04.83)")
            })?;
            let with = |text: Option<&String>| {
                let text = self.declaring(eco, manifest, text.unwrap_or(&manifest.start), &deps);
                text.map_err(|e| format!("cannot declare the test's packages in {}: {e}", manifest.file))
            };
            match files.get_mut(&manifest.file) {
                Some(changed) => {
                    *changed = with(Some(changed))?;
                    if let Some(committed) = head.get_mut(&manifest.file) {
                        *committed = with(Some(committed))?;
                    }
                }
                None => {
                    let text = with(head.get(&manifest.file))?;
                    head.insert(manifest.file.clone(), text);
                }
            }
            if reads.contains(id) {
                out.push(self.install(id, eco, (&manifest.file, &with(None)?))?);
            }
        }
        Ok(out)
    }

    /// `text`, the manifest `to`, declaring `deps`; a package it declares already keeps the case's own version (the case
    /// may test it).
    fn declaring(
        &self,
        eco: &Ecosystem,
        to: &TestManifest,
        text: &str,
        deps: &[&TestPackage],
    ) -> Result<String, String> {
        let ecosystems = self.catalog.ecosystems();
        let read = declarations_in(&ecosystems.dependencies, self.host, &to.file, text).unwrap_or_default();
        let of_it = read.into_iter().filter(|(source, _)| source.ecosystem == eco.id).flat_map(|(_, found)| found);
        let declared: BTreeSet<String> = of_it.map(|d| d.name).collect();
        let mut text = text.to_owned();
        for package in deps.iter().filter(|p| !declared.contains(&normalise(ecosystems, self.host, &eco.id, &p.name))) {
            text = with_package(to, &text, (&package.name, &package.version))?;
        }
        Ok(text)
    }

    /// Installs the packages `manifest`, a file and its text, declares with the ecosystem's `test_install`, once per
    /// text: `test-projects/<hash>/` under the cache root (spec 12).
    fn install(&self, id: &EcosystemId, eco: &Ecosystem, (file, text): (&str, &str)) -> Result<Installed, String> {
        let folder = eco.environment.as_ref().and_then(|env| env.folder.as_deref());
        let (Some(env_dir), Some(install)) = (folder, &eco.test_install) else {
            return Err(format!(
                "the ecosystem {id} gives no test_install, or no environment.folder it fills: the case's tests.deps cannot be installed"
            ));
        };
        let words = String::from(install.clone());
        let key = format!("{id}\0{words}\0{file}\0{text}\0");
        let hash = Sha256Hex::of_bytes(key.as_bytes());
        let name = PathComponent::parse(&hash.as_str()[..TEST_PROJECT_HASH_LEN]).map_err(|e| e.to_string())?;
        let project = self.ctx.world.home.test_project_dir(&name);
        // 06.91: the package install's marker, written last; the directory's name is the install's key.
        let marker = project.join(MARKER);
        // Another case, or another `forge pack test`, installing the same packages is waited for.
        let _lock = Lock::of(&project, release::INSTALL_WAIT).map_err(|e| e.to_string())?;
        if !marker.is_file() {
            let io = |e: std::io::Error| format!("{}: {e}", project.display());
            let _ = std::fs::remove_dir_all(&project);
            private_dir(&project).map_err(|e| e.to_string())?;
            write_files(&project, &BTreeMap::from([(file.to_owned(), text.to_owned())])).map_err(io)?;
            let bound = self.pinned(install)?;
            let inputs = OpInputs { cwd: Some(project.clone()), timeout: INSTALL_TIMEOUT, ..OpInputs::default() };
            let out = bound.run(&self.tools.runner(), &inputs).output().map_err(|note| note.text)?;
            if out.code() != Some(0) {
                return Err(format!("installing the case's tests.deps ({words}) failed: {}", out.both().trim()));
            }
            write_atomic(&marker, key.as_bytes(), Mode::Private).map_err(|e| e.to_string())?;
        }
        Ok(Installed { dir: env_dir.to_owned(), at: project.join(env_dir) })
    }

    /// `install`, of Forge's own pin of its tool: a failure is this machine's, not one of the case project's tools (no
    /// note of a missing tool).
    fn pinned(&self, install: &OperationOf) -> Result<BoundOp, String> {
        let OperationOf { tool, op } = install;
        let spec = self.tools.catalog().tool(tool).ok_or_else(|| format!("Forge has no tool {tool}"))?;
        let pin = spec.pin.as_ref().ok_or_else(|| format!("Forge pins no {tool} to install the case's tests.deps"))?;
        let exe = self.tools.provisioner().ensure(pin).map_err(|e| format!("{tool}: {e}"))?;
        let resolved = ResolvedTool {
            requested: tool.clone(),
            tool: tool.clone(),
            argv: vec![exe.to_string_lossy().into_owned()],
            provenance: Provenance::Pin,
            version: Some(pin.version.version().clone()),
            personal_layer: None,
            settings: None,
            theirs: BTreeMap::default(),
            values: BTreeMap::new(),
            notes: Vec::new(),
        };
        let call = OpCall { tool: tool.clone(), op: op.clone(), args: Vec::new() };
        bind_resolved(self.tools.catalog(), resolved, &call).map_err(|refusal| refusal.to_string())
    }
}
