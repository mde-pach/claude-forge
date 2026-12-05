//! Forge's behaviours, through the real binary and the hook protocol: one module per spec chapter, each test named
//! `sNN_M_<slug>` after spec behaviour NN.M. See crates/forge-tests/README.md.

// Tests drive the real binary; see the fixture layer's crate root.
#![allow(clippy::disallowed_methods)]

mod s02_packs;
mod s03_conditions;
mod s04_rules;
mod s05_norms_capabilities_setups;
mod s06_tools;
mod s07_decisions;
mod s08_runs;
mod s09_session;
mod s10_apply;
mod s11_outputs_cli;
mod s12_distribution;

use forge_tests::Project;

/// The binary under test runs at all: `claude-forge --version` exits 0 and names the program.
#[test]
fn smoke_version() {
    let p = Project::without_git();
    p.forge(["--version"]).success().stdout_has("claude-forge");
}
