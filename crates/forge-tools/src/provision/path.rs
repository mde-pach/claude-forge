//! The PATH directories that expose pins to a session (06.100–06.102): `<cache>/path/<tool>/` holds links to the
//! executables a pin's `provision.path` names.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use forge_core::ids::ToolId;

use super::{InstallState, Provision, ProvisionError, Provisioner};

impl Provisioner<'_> {
    /// Links each installed pin's `provision.path` executables into `<cache>/path/<tool>/`, and removes every
    /// other entry of `<cache>/path/` (06.100).
    pub fn link_path_dirs(&self) -> Result<(), Box<(ToolId, ProvisionError)>> {
        let mut keep: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for pin in self.specs.iter().filter_map(|s| s.provision.as_ref()).filter(|p| !p.path.is_empty()) {
            if let InstallState::Installed { exe, .. } = self.state(pin) {
                self.link_path_dir(pin, &exe)?;
                keep.insert(pin.tool.to_string(), pin.path.clone());
            }
        }
        prune_path_root(&self.home.path_root(), &keep);
        Ok(())
    }

    /// Links the pin's `provision.path` executables, beside its installed `exe`, into its PATH directory.
    fn link_path_dir(&self, pin: &Provision, exe: &Path) -> Result<(), Box<(ToolId, ProvisionError)>> {
        let dir = self.home.path_dir(&pin.tool);
        let fail =
            |e: io::Error| Box::new((pin.tool.clone(), Self::cache_err(pin, "cannot link its PATH directory")(e)));
        // 06.100: anything else at the directory's path (a link, a file) is replaced by the directory.
        if fs::symlink_metadata(&dir).is_ok_and(|m| !m.is_dir()) {
            fs::remove_file(&dir).map_err(&fail)?;
        }
        for name in &pin.path {
            forge_core::fs::symlink_atomic(&dir.join(name), &exe.with_file_name(name)).map_err(|e| fail(e.source))?;
        }
        Ok(())
    }

    /// The PATH directories of the exposed tools, in tool id order (06.101): only pinned tools whose directory
    /// exists; a tool whose source has no `pinned` entry is never exposed (06.102).
    pub fn path_dirs<'a>(&self, exposed: impl IntoIterator<Item = &'a ToolId>) -> Vec<PathBuf> {
        let ids: BTreeSet<&ToolId> = exposed.into_iter().collect();
        ids.into_iter()
            .filter(|id| self.specs.get(id).is_some_and(|s| s.is_pinned()))
            .map(|id| self.home.path_dir(id))
            .filter(|d| d.is_dir())
            .collect()
    }
}

/// Removes every entry of the PATH root `root` but the links each `keep` directory names.
fn prune_path_root(root: &Path, keep: &BTreeMap<String, Vec<String>>) {
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        let p = entry.path();
        match keep.get(&*entry.file_name().to_string_lossy()) {
            Some(names) if p.is_dir() && !p.is_symlink() => {
                let entries = fs::read_dir(&p).into_iter().flatten().flatten();
                for e in entries.filter(|e| !names.iter().any(|n| e.file_name().to_string_lossy() == n.as_str())) {
                    let _ = fs::remove_file(e.path());
                }
            }
            _ => {
                let _ = fs::remove_dir_all(&p).or_else(|_| fs::remove_file(&p));
            }
        }
    }
}
