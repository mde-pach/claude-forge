//! The fixture layer of Forge's behaviour tests (ADR 0007).
//!
//! Tests drive the real `claude-forge` binary through its command line and the hook protocol, with real pinned tools
//! from a shared cache: no fakes, no skips. Nothing here imports a `forge_*` crate.
//!
//! - [`Project`]: a sandboxed repository (temp dir, git, files, commits, `forge.yaml`, project packs and items).
//! - [`Pack`]: a pack tree in the v2 layout.
//! - [`Forge`] / [`Run`]: one run of the binary and its assertions.
//! - [`Session`] / [`HookResponse`]: the hook protocol of chapter 09.
//! - [`paths`]: the binary, the target directory and the shared tool cache.
//! - [`Terminal`]: the binary under a pseudo-terminal, to answer its questions ([`Forge::terminal`]).
//! - [`Running`]: a command in the background, to interrupt it mid-run ([`Forge::spawn`]).
//! - [`Served`]: `forge serve <…>` for one test, and its socket ([`Project::serve`]).
//! - [`state`]: where Forge keeps a project's state (spec 12), and `status`/`pack validate` JSON accessors.
//! - [`Selector`]: a loopback capability selector with scripted answers, recording each request.
//! - [`http`]: one loopback HTTP server with a handler ([`HttpServer`]), and the release mirror every project's Forge
//!   downloads through (12.54), which fetches each upstream file once into the shared cache.
//! - [`release`]: local releases over loopback HTTP, launcher stubs.
//! - [`fixtures`]: the test items and projects several chapters share.
//! - [`issues`]: the load issues of a test's packs, and assertions on them.
//! - [`gg`]: the `gg` test tool (git) and its rules; [`report`]: note, finding and section assertions;
//!   [`record`]: record readers; [`files`]: hashes, tree snapshots, waiting.
//! - [`pinned`]: the pinned tools the harness runs; [`npm`] and [`uv`]: a fixture's packages installed with them.

// Tests drive the real binary: spawning it (and git) and reading the test runner's environment is this crate's job,
// so the ports-only rule of clippy.toml does not apply here.
#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

pub mod files;
pub mod fixtures;
pub mod gg;
pub mod http;
pub mod issues;
pub mod lsp;
pub mod mcp;
pub mod npm;
pub mod pack;
pub mod pack_test;
pub mod paths;
pub mod pinned;
pub mod process;
pub mod project;
pub mod record;
pub mod release;
pub mod report;
pub mod run;
pub mod selector;
pub mod serve;
pub mod session;
pub mod state;
pub mod terminal;
pub mod uv;
pub mod yaml;

pub use serde_json::{Value, json};

pub use http::HttpServer;
pub use issues::LoadIssues;
pub use pack::Pack;
pub use process::{Running, Signal};
pub use project::Project;
pub use run::{Forge, Run};
pub use selector::Selector;
pub use serve::Served;
pub use session::{Cycle, HookResponse, Session, ToolCall, contexts};
pub use terminal::{Key, Terminal};
pub use yaml::Doc;

/// `base` with the members of `fields` set on it (both JSON objects).
pub fn merge(mut base: Value, fields: Value) -> Value {
    if let (Some(to), Value::Object(from)) = (base.as_object_mut(), fields) {
        to.extend(from);
    }
    base
}
