//! Layer 4 of Forge: every external program runs through it.
//!
//! - [`spec`]: the Catalog's tools by id ([`spec::ToolSpecs`]); their sections are typed in forge-packs `model`.
//! - [`resolve`]: the one [`resolve::ToolTable`] of a Project: specs, search path, version cache, provisioning, and
//!   each tool resolved once per process and unit (project, pinned cache, path; substitutes), with typed
//!   [`resolve::Unavailable`] reasons.
//! - [`provision`]: Forge's pins, checksum-verified downloads and installer packages under a lock, under the
//!   invocation's downloads; PATH directories.
//! - [`ops`]: an operation call bound to the resolved tool ([`ops::bind`]) and run through the one
//!   [`runner::ToolRunner`].
//! - [`read`]: a run's output turned into findings.
//! - [`config`]: config locations, dialects, and the layers apply writes, rendered as values.
//! - [`audit`]: judging a tool's audit.
//! - [`format`]: bytes formatted by the active formatter covering their path (a tool declaring `format`).
//! - [`launch`]: a tool as the agent's own calls run it, through Forge's launcher on the session's PATH.
//! - [`served`]: the served port ([`served::Servers`]: the running servers every tool run and code question asks,
//!   06.155) and an operation a server answers, written as the command line's output.
//! - [`serve`]: the program a tool's language server runs, found among its launch candidates.
//! - [`sdk`]: the SDK's tool port ([`sdk::PackTools`]): pack code's operation calls, run and read here.
//!
//! Nothing here holds a global cache: the table, with its version cache and provisioner, is a value forge-project
//! builds once per Project.

#![warn(missing_docs)]

pub mod audit;
pub mod config;
pub mod format;
pub mod launch;
pub mod ops;
pub mod output;
pub mod provision;
pub mod read;
pub mod resolve;
pub mod run_files;
pub mod runner;
pub mod sdk;
pub mod serve;
pub mod served;
pub mod spec;
pub mod unit;
mod values;
pub mod versions;

pub use ops::{BoundOp, OpCall, OpInputs, OpOutcome, Refusal, bind};
pub use resolve::{Provenance, Resolution, Resolutions, ResolvedTool, TableParts, ToolTable, Unavailable};
pub use spec::ToolSpecs;
pub use unit::UnitView;
