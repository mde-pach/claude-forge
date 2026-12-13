//! `forge serve <server>` (spec 11): the one hidden command that runs every supervised server. forge-cli
//! parses the words after `serve` with [`ServeTarget::parse`] and calls [`serve`]; what each server runs with comes
//! from the composition root through [`Prepare`] (it holds the catalog, the plan and the tool table).

use std::path::Path;

use forge_core::ids::PathComponent;
use forge_core::output::Note;
use forge_core::world::World;
use forge_core::world::env::Switch;
use forge_sdk::Ports;

use crate::error::ServiceError;
use crate::mcp::{self, McpConfig};
use crate::policy::{SUPERVISION, WAITS};
use crate::server::{Place, ServerName};
use crate::start::Starter;
use crate::types::config::TypesConfig;
use crate::types::service::{self, ServiceWorld};

/// What `forge serve` runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServeTarget {
    /// `forge serve types [<unit>]`: a unit's type service (06.124); no unit is the root.
    Types {
        /// The unit, repository-relative.
        unit: String,
    },
    /// `forge serve lsp <language>`: a client's stdio relay to the root unit's type service (06.133).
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

impl ServeTarget {
    /// The target the words after `serve` name.
    pub fn parse(words: &[String]) -> Result<ServeTarget, ServiceError> {
        let name = |w: &String| PathComponent::parse(w).map_err(|e| ServiceError::Name(e.to_string()));
        match words {
            [kind, rest @ ..] if kind == "types" => match rest {
                [] => Ok(ServeTarget::Types { unit: String::new() }),
                [unit] => Ok(ServeTarget::Types { unit: unit.trim_end_matches('/').to_owned() }),
                _ => Err(ServiceError::Name("usage: forge serve types [<unit>]".to_owned())),
            },
            [kind, language] if kind == "lsp" => Ok(ServeTarget::LspProxy { language: name(language)? }),
            [kind, server] if kind == "mcp" => Ok(ServeTarget::Mcp { server: name(server)? }),
            _ => {
                Err(ServiceError::Name("usage: forge serve types [<unit>] | lsp <language> | mcp <server>".to_owned()))
            }
        }
    }
}

/// What each server runs with, prepared by the composition root from the catalog, the plan and the tool table
/// (with [`crate::types::config::prepare`], [`crate::mcp::prepare`]).
pub trait Prepare {
    /// A unit's type service.
    fn types(&mut self, unit: &str) -> Result<TypesConfig, ServiceError>;
    /// An MCP server.
    fn mcp(&mut self, server: &PathComponent) -> Result<McpConfig, ServiceError>;
}

/// What `forge serve` needs from the composition root.
#[derive(Clone, Copy)]
pub struct ServeWorld<'a> {
    /// The World.
    pub world: &'a World,
    /// The declared tools' operations pack code runs through.
    pub tools: &'a dyn forge_sdk::tools::Tools,
    /// This Forge's executable (what starts a type service).
    pub forge: &'a Path,
    /// The repository, absolute.
    pub root: &'a Path,
    /// Where notes for the person go.
    pub notes: &'a dyn Fn(Note),
}

impl<'a> ServeWorld<'a> {
    /// The starter of this world's servers.
    pub fn starter(&self) -> Starter<'a> {
        Starter::of(self.world, self.forge)
    }

    /// Where `name` lives.
    pub fn place(&self, name: &ServerName) -> Result<Place, ServiceError> {
        Place::of(&self.world.home, self.root, name, &self.world.env.tmpdir())
    }
}

/// Runs `target` until it ends. With servers switched off (06.119) nothing starts.
pub fn serve(target: &ServeTarget, prepare: &mut dyn Prepare, sw: ServeWorld<'_>) -> Result<(), ServiceError> {
    if sw.world.env.servers() == Switch::Off {
        return Err(ServiceError::Disabled);
    }
    match target {
        ServeTarget::Types { unit } => {
            let config = prepare.types(unit)?;
            let place = sw.place(&ServerName::shared(unit, &config.fingerprint))?;
            let (Some(address), Some(socket)) =
                (sw.place(&ServerName::Types { unit: unit.clone() })?.socket, place.socket.clone())
            else {
                return Err(ServiceError::Unknown("the type service's socket".to_owned()));
            };
            // the unit's address leads to the service it shares (06.124); one that answers already serves it
            crate::socket::link(&address, &socket)
                .map_err(|e| ServiceError::Bind { path: address.clone(), why: e.to_string() })?;
            let fingerprint = config.fingerprint.clone();
            let answers = |s: &std::path::Path| {
                crate::control::ping(s, crate::policy::WAITS.ping).is_ok_and(|h| h.fingerprint == fingerprint)
            };
            if answers(&socket) {
                return Ok(());
            }
            let world = ServiceWorld {
                ports: Ports::of(sw.world, sw.tools),
                clock: &sw.world.clock,
                supervision: &SUPERVISION,
                waits: &WAITS,
            };
            match service::serve(config, &place, world) {
                // another unit's start won the socket: the same service
                Err(ServiceError::AlreadyServing(_)) if answers(&socket) => Ok(()),
                served => served,
            }
        }
        ServeTarget::LspProxy { language } => {
            let config = prepare.types("")?;
            if !config.relays.contains_key(language.as_str()) {
                return Err(ServiceError::Unknown(language.to_string()));
            }
            let place = sw.place(&ServerName::Types { unit: String::new() })?;
            let shared = sw.place(&ServerName::shared("", &config.fingerprint))?;
            let (client, notes) = crate::types::client::ensure(&config, &place, &shared, &sw.starter())?;
            notes.into_iter().for_each(|n| (sw.notes)(n));
            crate::types::client::relay(&client, language.as_str())
        }
        ServeTarget::Mcp { server } => {
            let config = prepare.mcp(server)?;
            let world = mcp::McpWorld {
                proc: &sw.world.proc,
                clock: &sw.world.clock,
                supervision: &SUPERVISION,
                waits: &WAITS,
                notes: sw.notes,
            };
            mcp::run(&config, world)
        }
    }
}
