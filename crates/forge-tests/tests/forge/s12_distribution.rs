//! Spec chapter 12: distribution (spec/12-*.md).
//!
//! One test per behaviour, named `s12_<M>_<slug>` after behaviour 12.M. Releases are local: a release directory
//! (archives of the binary under test, `SHA256SUMS`) served over loopback HTTP, which `install.sh`, the launcher and
//! `forge self update` accept as `FORGE_DOWNLOAD_URL`. A pinned version the launcher runs is a file in the test's own
//! cache root (`<cache>/bin/forge-<version>`).

// Not observable: 12.1, 12.2, 12.3, 12.4 (what the release workflow publishes and how it builds), 12.33 (the detached
// download's process group and stdio), 12.44 (the same roots on the other operating system), 12.53 (the minimum
// Rust version of the build).
// Need a harness helper (the npm and PyPI packages built and installed locally): 12.15, 12.16, 12.17, 12.18, 12.19.

mod install;
mod launcher;
mod roots;
mod update;

use std::path::PathBuf;

use forge_tests::Project;
pub(crate) use forge_tests::Run;
pub(crate) use forge_tests::release::{
    HttpServer as Server, cached_release as cached, release_dir, run_program as run_bin, running_version, triple,
    write_launcher_stub as write_stub,
};

pub(crate) use crate::s09_session::support::*;

/// The binary under test, resolved.
pub(crate) fn forge_bin() -> PathBuf {
    forge_tests::paths::require_forge_bin()
}

/// A project with its own cache, applied, whose lock pins `version`, with the launcher stub cached for it.
pub(crate) fn pinned(version: &str) -> Project {
    let p = Project::new();
    p.private_cache();
    p.file("README.txt", "x\n");
    p.pack(&todo_pack());
    p.commit("init");
    apply(&p);
    pin_version(&p, version);
    p.commit("pin");
    write_stub(&cached(&p, version));
    p
}

/// stdout and stderr together.
pub(crate) fn said(run: &Run) -> String {
    format!("{}\n{}", run.stdout, run.stderr)
}
