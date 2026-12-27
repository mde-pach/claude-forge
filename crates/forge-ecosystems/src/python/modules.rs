//! Modules `python`: what an environment's package directories hold, from the installed distributions' metadata
//! ([`super::installed`]): their names and versions, and the local folders they were installed from (PEP 610's `direct_url.json`,
//! which every installer writes for a folder: `pip install -e .`, `pip install ./lib`).

use forge_sdk::ecosystem::{Holding, Installed};
use forge_sdk::files::FileView;

use super::installed::dists;

/// The distributions in `dirs` and the local folders they were installed from.
pub(super) fn holding(dirs: &[FileView]) -> Holding {
    let mut out = Holding::default();
    for dist in dirs.iter().flat_map(dists) {
        out.folders.extend(dist.folder());
        out.packages.push(Installed { name: dist.name, version: dist.version });
    }
    out
}
