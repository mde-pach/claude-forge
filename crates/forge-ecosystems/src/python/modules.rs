//! Modules `python-modules`: what an installed distribution provides, from its metadata ([`super::installed`]); for
//! one that is not installed, the ecosystem's `import_names`, else its name in lower case with `-` and `.` as `_`.
//! What package directories hold: the distributions' names and the local folders they were installed from (PEP 610's
//! `direct_url.json`, which every installer writes for a folder: `pip install -e .`, `pip install ./lib`).

use forge_sdk::ecosystem::{Holding, ImportNames, InstalledModules, ModulesCode, NamesCode};
use forge_sdk::files::FileView;

use super::installed::dists;

/// The code.
pub(super) const PYTHON_MODULES: ModulesCode = ModulesCode { installed, guess, holding };

/// A distribution's modules by its name alone.
fn guess(dist: &str, import_names: &ImportNames) -> Vec<String> {
    match import_names.get(dist) {
        Some(names) => names.clone(),
        None => vec![dist.to_lowercase().replace(['-', '.'], "_")],
    }
}

/// Installed distributions → their top-level modules, from their metadata in the package directories.
fn installed(dirs: &[FileView], names: &NamesCode) -> InstalledModules {
    let mut out = InstalledModules::new();
    for dist in dirs.iter().flat_map(dists) {
        out.entry(names.normalise(&dist.name)).or_default().extend(dist.modules());
    }
    out
}

/// The distributions in `dirs` and the local folders they were installed from.
fn holding(dirs: &[FileView]) -> Holding {
    let mut out = Holding::default();
    for dist in dirs.iter().flat_map(dists) {
        out.folders.extend(dist.folder());
        out.names.push(dist.name);
    }
    out
}
