//! The fixture layer of Forge's behaviour tests (design/rework/PLAN.md §7, ADR 0007).
//!
//! Tests drive the real `claude-forge` binary through its command line and the hook protocol, with real pinned tools
//! from a shared cache: no fakes, no skips. Nothing here imports a `forge_*` crate.
//!
//! - [`Project`]: a sandboxed repository (temp dir, git, files, commits, `forge.yaml`, project packs and items).
//! - [`Pack`]: a pack tree in the v2 layout.
//! - [`Forge`] / [`Run`]: one run of the binary and its assertions.
//! - [`Session`] / [`HookResponse`]: the hook protocol of chapter 09.
//! - [`snap!`] / [`snap_json!`]: insta snapshots with shared redactions.
//! - [`paths`]: the binary, the target directory and the shared tool cache.

// Tests drive the real binary: spawning it (and git) and reading the test runner's environment is this crate's job,
// so the ports-only rule of clippy.toml does not apply here.
#![allow(clippy::disallowed_methods)]

pub mod pack;
pub mod pack_test;
pub mod paths;
pub mod project;
pub mod run;
pub mod session;
pub mod snapshot;
pub mod yaml;

pub use insta;
pub use serde_json::{Value, json};

pub use pack::Pack;
pub use project::Project;
pub use run::{Forge, Run};
pub use session::{Cycle, HookResponse, Session, ToolCall};
pub use yaml::Doc;
