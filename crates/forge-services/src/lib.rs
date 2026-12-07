//! Layer 4 of Forge: supervised long-running servers (spec 06, "Servers"): the type service per unit, the LSP hub
//! per repository and language, and MCP servers per session.
//!
//! One lifecycle protocol for every kind (06.114, R33):
//!
//! - [`lifecycle`]: the states and the one transition function ([`lifecycle::Supervisor::step`]), returning effects.
//! - [`policy`]: the one supervision table (start wait, restart limit and window, retry, idle stop) and the waits.
//! - [`server`]: which server ([`server::ServerName`]), where it lives ([`server::Place`]: socket, log, start lock,
//!   supervision record) and its [`server::Fingerprint`].
//! - [`start`]: the starter side: ping, stale replacement, the start lock ([`lock`]), a detached `forge serve …`
//!   through core's `Proc`, the ready check; `FORGE_SERVERS=off` refuses (06.119).
//! - [`control`]: `ping` and `stop`, answered by every socket server.
//! - [`child`]: the supervised child every server kind relays through (started through forge-core's
//!   `Proc::spawn_piped`, read on its own thread, ended gracefully).
//!
//! The servers: [`types`] (the type service and its client), [`hub`] (the LSP hub and its stdio proxy), [`mcp`]
//! (an MCP server's pass-through). [`serve`] is the `forge serve <server>` entry. [`rpc`] is the language-server
//! client the type-service code drives its server through, in the wire that code gives (R83).
#![warn(missing_docs)]

pub mod child;
pub mod control;
pub mod error;
pub mod hub;
pub mod launch;
pub mod lifecycle;
pub mod lock;
pub mod mcp;
pub mod policy;
pub mod rpc;
pub mod serve;
pub mod server;
pub mod socket;
pub mod start;
pub mod types;

pub use error::{CallError, ServiceError};
pub use serve::{Prepare, ServeTarget, ServeWorld, serve};
