//! Layer 4 of Forge: every external program runs through it.
//!
//! - [`spec`]: each tool's sections typed once ([`spec::ToolSpecs`] from the Catalog).
//! - [`resolve`]: a tool resolved once per process and unit into a [`resolve::ToolTable`] (project, pinned cache,
//!   path; substitutes), with typed [`resolve::Unavailable`] reasons.
//! - [`provision`]: Forge's pins, checksum-verified downloads and installer packages under a lock, PATH
//!   directories.
//! - [`ops`]: an operation call bound to the resolved tool ([`ops::bind`]) and run through the one
//!   [`runner::ToolRunner`].
//! - [`read`]: readers turning a run's output into findings; diagnostics forms.
//! - [`config`]: config locations, dialects, and the layers apply writes, rendered as values.
//! - [`audit`]: the audit section typed, and its judging.
//! - [`format`]: bytes formatted by the active formatter covering their path (a tool declaring `format`).
//! - [`serve`]: launch candidates for forge-services.
//! - [`sdk`]: the SDK's tool port ([`sdk::PackTools`]): pack code's operation calls, run and read here.
//!
//! Nothing here holds a global cache: the table, the version cache and the provisioner are values.

#![warn(missing_docs)]

pub mod audit;
pub mod config;
pub mod format;
pub mod ops;
pub mod output;
pub mod provision;
pub mod read;
pub mod resolve;
pub mod runner;
pub mod sdk;
pub mod serve;
pub mod spec;
pub mod unit;
pub mod versions;

pub use ops::{BoundOp, OpCall, OpInputs, OpOutcome, Refusal, bind};
pub use resolve::{Provenance, Resolution, ResolvedTool, ToolResolver, ToolTable, Unavailable};
pub use spec::{SpecError, ToolSpec, ToolSpecs};
pub use unit::UnitView;
