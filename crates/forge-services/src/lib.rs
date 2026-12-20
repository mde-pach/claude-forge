//! Layer 4 of Forge: supervised long-running servers (spec 06, "Servers"): the type service per unit, which also
//! serves the LSP clients relayed to its servers, and MCP servers per session.
//!
//! One lifecycle protocol for every kind (06.114):
//!
//! - [`lifecycle`]: the states and the one transition function ([`lifecycle::Supervisor::step`]), returning effects.
//! - [`policy`]: the one supervision table (start wait, restart limit and window, retry, idle stop) and the waits.
//! - [`server`]: which server ([`server::ServerName`]), where it lives ([`server::Place`]: socket, log, supervision
//!   record) and its [`server::Fingerprint`].
//! - [`start`]: the one starter: ping, stale replacement, the supervision record's lock held while starting, a
//!   detached `forge serve …` through core's `Proc`, the ready check; `FORGE_SERVERS=off` refuses (06.119). Only
//!   forge-project's runtime makes one (clippy `disallowed_methods`).
//! - [`control`]: `ping` and `stop`, answered by every socket server.
//! - [`child`]: the supervised child every server kind relays through (started through forge-core's
//!   `Proc::spawn_piped`, read on its own thread, ended gracefully).
//!
//! The servers: [`types`] (the type service, its client and an LSP client's relay to it), [`mcp`]
//! (an MCP server's pass-through). [`serve`] names the `forge serve <server>` targets. [`rpc`] is the language-server
//! client the type-service code drives its server through, in the wire that code gives.
#![warn(missing_docs)]

pub mod child;
pub mod control;
pub mod error;
pub mod launch;
pub mod lifecycle;
pub mod mcp;
pub mod policy;
pub mod rpc;
pub mod serve;
pub mod server;
pub mod socket;
pub mod start;
pub mod types;

pub use error::{CallError, ServiceError};
pub use serve::ServeTarget;
