//! Layer 1 of Forge: pack files (the bundled packs built into the binary, and the repository's `.forge/`) into
//! one validated [`Catalog`], and `forge.yaml` into a [`ProjectConfig`] checked against it.
//!
//! - [`source`]: where files come from ([`FileTree`], [`Inputs`]); bytes only.
//! - `wire` (private): one serde + schemars type per file kind, exactly the spec's Formats.
//! - [`model`]: the domain the loader produces once: ids resolved, conditions compiled for their site,
//!   patterns compiled, code references typed by kind.
//! - [`hook`]: what the guard and a hook read of the packs, saved with a session and read back.
//! - [`Catalog::load`]: every check of spec 02–06, all issues collected ([`Issues`]).
//! - [`schemas`]: the JSON Schemas generated from the wire types.

#![warn(missing_docs)]

mod catalog;
mod fields;
mod files_below;
pub mod hook;
pub mod ids;
pub mod issues;
mod load;
pub mod model;
mod schemas;
pub mod source;
mod wire;

pub use catalog::Catalog;
pub use fields::{OneOrMany, refusal};
pub use hook::{CommandModels, HookPacks, ProgramPlace, Saved};
pub use issues::{FileRef, Issue, IssueLevel, Issues, Origin};
pub use model::code::{CodeKind, CodeRef, Inventory};
pub use model::condition::{Atom, Condition, EvalTime, Node, Plan, Run, Site};
pub use model::project::{PersonalConfig, ProjectConfig};
pub use schemas::schemas;
pub use source::{BundledChecks, FileTree, Inputs};
