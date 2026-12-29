//! Layer 0 of Forge: what every other crate stands on.
//!
//! - [`ids`]: validated, cheaply cloned identifiers (pack, rule, tool, role, …) and path components.
//! - [`output`]: what Forge says: findings (for the agent), notes (for the person), grouped in an [`output::Output`].
//! - [`world`]: the only door to the outside world: environment, home, processes, git, HTTP and clock, built once
//!   by [`world::World::from_process`].
//! - [`pattern`], [`template`], [`json_template`], [`glob`]: a pack's texts, each parsed once where it is read.
//! - Utilities: [`jsonc`] (read), [`json_edit`] (edited in place), [`keypath`], [`yaml`] (read), [`yaml_tree`] (its
//!   places), [`yaml_edit`] (edited in place), [`tree`] (what both parse, with its places), [`toml_doc`], [`ini`],
//!   [`number`], [`duration`], [`lines`], [`text`], [`undo`], [`failure`], [`version`], [`fs`], [`state`],
//!   [`file_uri`], [`hash`], [`shell`], [`random`], [`relpath`], [`archive`], [`release`], [`platform`].
#![warn(missing_docs)]

pub mod archive;
pub mod config;
pub mod dotted;
pub mod duration;
pub mod failure;
pub mod file_uri;
pub mod fs;
pub mod glob;
pub mod hash;
pub mod ids;
pub mod ini;
pub mod json_edit;
pub mod json_template;
pub mod jsonc;
pub mod keypath;
pub mod lines;
pub mod number;
pub mod output;
pub mod pattern;
pub mod platform;
pub mod properties;
pub mod random;
pub mod release;
pub mod relpath;
pub mod shell;
pub mod state;
pub mod template;
pub mod text;
pub mod toml_doc;
pub mod tree;
pub mod undo;
pub mod version;
pub mod world;
pub mod xml;
pub mod yaml;
pub mod yaml_edit;
pub mod yaml_tree;

/// The version of this Forge build (the workspace's), as `forge --version` and the user agent show it.
pub const FORGE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Where Forge's source and releases are published.
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

/// Forge's program: its release binary, and the name the agent runs it by (05.51, 05.57).
pub const PROGRAM: &str = "claude-forge";

/// The subcommand of [`PROGRAM`] that prints an active capability or catalogue (05.57, 05.99).
pub const USE: &str = "use";

/// The command that prints the active capability or catalogue `name`: `claude-forge use <name>`.
pub fn use_command(name: &str) -> String {
    format!("{PROGRAM} {USE} {name}")
}

/// The shell that runs [`PROGRAM`] with `args` in its place, and `otherwise` where it is not installed: its two
/// commands, in order.
pub fn launch(args: &str, otherwise: &str) -> [String; 2] {
    [format!("command -v {PROGRAM} >/dev/null 2>&1 || {otherwise}"), format!("exec {PROGRAM} {args}")]
}

/// The arguments of the check of a commit's changes (10.40).
pub const CHECK_CHANGED: &str = "check --changed";

/// Whether a command name (a basename) runs Forge: either name every install provides (12.5).
pub fn is_forge(name: &str) -> bool {
    [PROGRAM, "forge"].contains(&name)
}
