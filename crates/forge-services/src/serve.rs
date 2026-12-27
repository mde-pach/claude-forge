//! `forge serve <server>` (spec 11): the one hidden command that runs every supervised server. The words after
//! `serve` name its target ([`ServeTarget::parse`]); forge-app runs it, each server given what it runs with by its
//! starter (the type service, 06.124) or prepared once when it starts (an MCP server, 06.138): no server reads the
//! project while it runs.

use forge_core::ids::PathComponent;

use crate::error::ServiceError;

/// What `forge serve` runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServeTarget {
    /// `forge serve types`: the repository's type service (06.124).
    Types,
    /// `forge serve start types [<session>]`: starts the type service as every starter does (06.115), registers the
    /// session with it, loads every unit whose rules need it (06.124) and exits; what a hook launches detached, so
    /// that its own wait never bounds the start (09.29).
    StartTypes {
        /// The session to register, when a hook launched it.
        session: Option<String>,
    },
    /// `forge serve lsp <language>`: a client's stdio relay to the type service, for the root unit (06.133).
    LspProxy {
        /// The language.
        language: PathComponent,
    },
    /// `forge serve mcp <server>`: a bundled tool's MCP server for one session (06.138).
    Mcp {
        /// The server.
        server: PathComponent,
    },
}

/// The words that start the type service detached as every starter does, registering `session` with it
/// (`forge serve start types <session>`, 09.29).
pub fn start_types_args(session: &str) -> [&str; 4] {
    ["serve", "start", "types", session]
}

impl ServeTarget {
    /// The target the words after `serve` name.
    pub fn parse(words: &[String]) -> Result<ServeTarget, ServiceError> {
        let name = |w: &String| PathComponent::parse(w).map_err(|e| ServiceError::Name(e.to_string()));
        match words {
            [kind] if kind == "types" => Ok(ServeTarget::Types),
            [start, kind] if start == "start" && kind == "types" => Ok(ServeTarget::StartTypes { session: None }),
            [start, kind, session] if start == "start" && kind == "types" => {
                Ok(ServeTarget::StartTypes { session: Some(session.clone()) })
            }
            [kind, language] if kind == "lsp" => Ok(ServeTarget::LspProxy { language: name(language)? }),
            [kind, server] if kind == "mcp" => Ok(ServeTarget::Mcp { server: name(server)? }),
            _ => Err(ServiceError::Name(format!(
                "usage: {} serve types | start types [<session>] | lsp <language> | mcp <server>",
                forge_core::PROGRAM
            ))),
        }
    }
}
