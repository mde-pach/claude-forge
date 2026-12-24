//! Layer 6 of Forge: the use cases. One function per command, each taking the [`Context`] the composition root
//! (forge-cli) builds once: the World, the registries and the ports. A use case returns an [`Exit`] (11.31) or an
//! [`AppError`] (exit 2, or 141 for a closed stdout); it prints only through [`port::Out`] and asks only through
//! [`port::Prompt`].
//!
//! | Command | Function |
//! |---|---|
//! | `forge apply` | [`apply::apply`] |
//! | `forge remove` | [`remove::remove`] |
//! | `forge status` | [`status::status`] |
//! | `forge explain <id>` | [`status::explain`] |
//! | `forge diff` | [`status::diff`] |
//! | `forge check` (and the pre-commit check) | [`check::check`] |
//! | `forge use <name> [<path>]` | [`capability::use_named`] |
//! | `forge pack validate / test / dump` | [`pack::validate`], [`pack::test`], [`pack::dump`] |
//! | `forge types <op>` | [`types::types`] |
//! | `forge serve <server>` | [`servers::serve`] |
//! | `forge activate`, `forge exec <tool> <name>` | [`activate::activate`], [`exec::exec`] |
//! | `forge self update` | [`self_update::self_update`] |
//! | `forge hook <event>`, `forge statusline` | [`hook::run`], [`hook::statusline`] |
//!
//! [`check::refuse_agent`] is 11.30's refusal, for the commands it covers.
#![warn(missing_docs)]

pub mod activate;
mod analysis;
pub mod apply;
mod audit;
pub mod capability;
mod catalogue;
pub mod check;
pub mod context;
mod environments;
pub mod exec;
pub mod exit;
mod forge_yaml;
pub mod hook;
mod host;
pub mod pack;
mod pipeline;
pub mod port;
pub mod project;
pub mod remove;
pub mod report;
pub mod self_update;
pub mod servers;
pub mod status;
pub mod types;
pub mod wiring;
mod writing;

pub use context::Context;
pub use exit::{AppError, Exit};
