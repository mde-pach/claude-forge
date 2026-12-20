//! A rule case's declared packages (`tests.deps`, 04.83): declared in its manifests, installed once per set of
//! manifests under the cache root, linked into the case repository.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

use forge_core::fs::{Lock, Mode, private_dir, write_atomic};
use forge_core::hash::Sha256Hex;
use forge_core::ids::{PathComponent, ToolId};
use forge_core::release;
use forge_packs::ids::EcosystemId;
use forge_packs::model::ecosystem::Ecosystem;
use forge_sdk::ecosystem::{TestPackage, WriteDepsInput, WrittenFile};
use forge_tools::provision::NetPolicy;
use forge_tools::resolve::ToolResolver;

use super::files::write_files;
use super::{Installed, RuleCases};
use crate::wiring::ToolBase;

/// How long installing a case project's packages may take.
const INSTALL_TIMEOUT: Duration = Duration::from_secs(600);

/// The hex digits of a test project's hash in its directory name.
const TEST_PROJECT_HASH_LEN: usize = 16;

/// Written last into a test project: it holds the install's key, and its presence means the install completed.
const INSTALLED_MARKER: &str = ".forge-installed";

/// Links each installed environment into the case repository (a case that writes that directory itself keeps
/// its own), left out of git's listing through `.git/info/exclude`.
pub(super) fn link_environments(dir: &Path, installed: &[Installed]) -> std::io::Result<()> {
    let mut exclude = String::new();
    for i in installed {
        let link = dir.join(&i.dir);
        if link.symlink_metadata().is_err() {
            std::os::unix::fs::symlink(&i.at, &link)?;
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

impl RuleCases<'_> {
    /// The case project's declared packages (`tests.deps`, 04.83, resolution 190): each ecosystem's `write-deps`
    /// code declares them in the case's manifest (the head's, and the change's when the case changes it; a manifest
    /// only the code writes goes in the head); those of the ecosystems in `reads` are installed.
    pub(super) fn declare_deps(
        &self,
        packages: &[(EcosystemId, TestPackage)],
        reads: &BTreeSet<EcosystemId>,
        head: &mut BTreeMap<String, String>,
        files: &mut BTreeMap<String, String>,
    ) -> Result<Vec<Installed>, String> {
        let repo = forge_core::world::home::RepoId::of_root(self.scratch).map_err(|e| e.to_string())?;
        let base = ToolBase::of_specs(self.ctx.world, self.specs.clone(), (repo, self.scratch));
        let resolver = &base.resolver(NetPolicy::Allowed);
        let mut by_ecosystem: Vec<(&EcosystemId, Vec<TestPackage>)> = Vec::new();
        for (ecosystem, package) in packages {
            match by_ecosystem.iter_mut().find(|(e, _)| *e == ecosystem) {
                Some((_, list)) => list.push(package.clone()),
                None => by_ecosystem.push((ecosystem, vec![package.clone()])),
            }
        }
        let mut out = Vec::new();
        for (id, deps) in by_ecosystem {
            let eco = self.catalog.ecosystems().ecosystems.get(id).ok_or_else(|| format!("no ecosystem {id}"))?;
            let code = eco.write_deps.as_ref().ok_or_else(|| {
                format!("the ecosystem {id} has no write_deps: the case's tests.deps cannot be declared (04.83)")
            })?;
            let write = self.ctx.registry.get(code).map_err(|e| e.to_string())?;
            let call = |given: &BTreeMap<String, String>| {
                write(&WriteDepsInput { deps: &deps, files: given }).map_err(|e| e.to_string())
            };
            let mut merged = head.clone();
            merged.extend(files.iter().map(|(k, v)| (k.clone(), v.clone())));
            let of_head = call(head)?;
            for w in call(&merged)? {
                let Some(changed) = files.get_mut(&w.path) else {
                    head.insert(w.path, w.text);
                    continue;
                };
                if let Some(h) = of_head.iter().find(|h| h.path == w.path)
                    && let Some(committed) = head.get_mut(&h.path)
                {
                    committed.clone_from(&h.text);
                }
                *changed = w.text;
            }
            if reads.contains(id) {
                out.push(self.install(id, eco, &call(&BTreeMap::new())?, resolver)?);
            }
        }
        Ok(out)
    }

    /// Installs the packages `manifests` declare with the ecosystem's `install` (its first word a tool, run as
    /// Forge's pin of it), once per set of manifests: `test-projects/<hash>/` under the cache root (spec 12).
    fn install(
        &self,
        id: &EcosystemId,
        eco: &Ecosystem,
        manifests: &[WrittenFile],
        resolver: &ToolResolver<'_>,
    ) -> Result<Installed, String> {
        let Some((words, env_dir)) = eco.install.as_ref().map(|i| (&i.run, i.into.as_str())) else {
            return Err(format!(
                "the ecosystem {id} gives no install and environment: the case's tests.deps cannot be installed"
            ));
        };
        let Some((tool, args)) = words.split_first() else {
            return Err(format!(
                "the ecosystem {id} gives no install and environment: the case's tests.deps cannot be installed"
            ));
        };
        let mut key = format!("{id}\0{}\0", words.join(" "));
        for m in manifests {
            key.push_str(&format!("{}\0{}\0", m.path, m.text));
        }
        let hash = Sha256Hex::of_bytes(key.as_bytes());
        let name = PathComponent::parse(&hash.as_str()[..TEST_PROJECT_HASH_LEN]).map_err(|e| e.to_string())?;
        let project = self.ctx.world.home.test_project_dir(&name);
        let marker = project.join(INSTALLED_MARKER);
        // Another case, or another `forge pack test`, installing the same packages is waited for.
        let _lock = Lock::of(&project, release::INSTALL_WAIT).map_err(|e| e.to_string())?;
        if !marker.is_file() {
            let io = |e: std::io::Error| format!("{}: {e}", project.display());
            let _ = std::fs::remove_dir_all(&project);
            private_dir(&project).map_err(|e| e.to_string())?;
            for m in manifests {
                write_files(&project, &BTreeMap::from([(m.path.clone(), m.text.clone())])).map_err(io)?;
            }
            let tool = ToolId::parse(tool).map_err(|e| e.to_string())?;
            let spec = resolver.specs().get(&tool).ok_or_else(|| format!("Forge has no tool {tool}"))?;
            let pin = spec
                .provision
                .as_ref()
                .ok_or_else(|| format!("Forge pins no {tool} to install the case's tests.deps"))?;
            let exe = resolver.provisioner().ensure(pin).map_err(|e| format!("{tool}: {e}"))?;
            let argv: Vec<String> =
                std::iter::once(exe.to_string_lossy().into_owned()).chain(args.iter().cloned()).collect();
            let runner = resolver.runner();
            let inv = runner.invocation(spec, &argv).cwd(&project).timeout(INSTALL_TIMEOUT);
            let out = runner.run(&tool, &inv).map_err(|e| e.to_string())?;
            if out.code() != Some(0) {
                return Err(format!(
                    "installing the case's tests.deps ({}) failed: {}",
                    words.join(" "),
                    out.both().trim()
                ));
            }
            write_atomic(&marker, key.as_bytes(), Mode::Private).map_err(|e| e.to_string())?;
        }
        Ok(Installed { dir: env_dir.to_owned(), at: project.join(env_dir) })
    }
}
