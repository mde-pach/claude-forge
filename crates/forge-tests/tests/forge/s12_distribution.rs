//! Spec chapter 12: distribution (spec/12-*.md).
//!
//! One test per behaviour, named `s12_<M>_<slug>` after behaviour 12.M. Releases are local: a release directory
//! (archives of the binary under test, `SHA256SUMS`) served over loopback HTTP, which `install.sh`, the launcher and
//! `forge self update` accept as `FORGE_DOWNLOAD_URL`. A pinned version the launcher runs is a file in the test's own
//! cache root (`<cache>/bin/forge-<version>`).

// Not observable: 12.1, 12.2, 12.3, 12.4 (what the release workflow publishes and how it builds), 12.19 (nothing records an
// install's method: what 12.38's test reads), 12.33 (the detached
// download's process group and stdio), 12.44 (the same roots on the other operating system), 12.53 (the minimum
// Rust version of the build).
// Release workflow only: 12.17 (the npm tag of a pre-release).

mod install;
mod launcher;
mod packages;
mod roots;
mod update;

pub(crate) use forge_tests::HttpServer;
use forge_tests::Project;
pub(crate) use forge_tests::Run;
pub(crate) use forge_tests::paths::require_forge_bin;
pub(crate) use forge_tests::release::{
    cached_release, release_dir, run_program, running_version, triple, write_launcher_stub,
};

pub(crate) use forge_tests::files::{copy_exe, tree, wait_until, write_exe};
pub(crate) use forge_tests::fixtures::*;
pub(crate) use forge_tests::record::pin_version;

/// A project with its own cache, applied, whose lock pins `version`, which the cache does not hold.
pub(crate) fn pinned_only(version: &str) -> Project {
    let p = Project::new();
    p.private_cache();
    p.file("README.txt", "x\n");
    p.pack(&todo_pack());
    p.commit("init");
    p.apply();
    pin_version(&p, version);
    p.commit("pin");
    p
}

/// [`pinned_only`], with the launcher stub cached for the pinned version.
pub(crate) fn pinned(version: &str) -> Project {
    let p = pinned_only(version);
    write_launcher_stub(&cached_release(&p, version));
    p
}
