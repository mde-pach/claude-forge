//! `forge serve <server>` (spec 11): the one hidden command that runs every supervised server. forge-cli
//! parses the words after `serve` with [`ServeTarget::parse`] and calls [`serve`]; what each server runs with comes
//! from the composition root through [`Prepare`], which reads the project each time it is asked, so a server keeps
//! no catalog or plan while it runs.

use std::path::Path;

use forge_core::ids::PathComponent;
use forge_core::output::Note;
use forge_core::world::World;
use forge_core::world::env::Switch;
use forge_sdk::tools::Tools;

use crate::error::ServiceError;
use crate::mcp::{self, McpConfig};
use crate::policy::{SUPERVISION, WAITS};
use crate::server::{Place, ServerName};
use crate::start::Starter;
use crate::types::client::{TypesClient, label};
use crate::types::service::{self, HostWorld, Prepared};

/// What `forge serve` runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServeTarget {
    /// `forge serve types`: the repository's type service (06.124).
    Types,
    /// `forge serve start types`: starts the type service as every starter does (06.115) and exits once it answers
    /// or the start ends; what a hook launches detached, so that its own wait never bounds the start (09.29).
    StartTypes,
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

impl ServeTarget {
    /// The target the words after `serve` name.
    pub fn parse(words: &[String]) -> Result<ServeTarget, ServiceError> {
        let name = |w: &String| PathComponent::parse(w).map_err(|e| ServiceError::Name(e.to_string()));
        match words {
            [kind] if kind == "types" => Ok(ServeTarget::Types),
            [start, kind] if start == "start" && kind == "types" => Ok(ServeTarget::StartTypes),
            [kind, language] if kind == "lsp" => Ok(ServeTarget::LspProxy { language: name(language)? }),
            [kind, server] if kind == "mcp" => Ok(ServeTarget::Mcp { server: name(server)? }),
            _ => Err(ServiceError::Name(format!(
                "usage: {} serve types | start types | lsp <language> | mcp <server>",
                forge_core::PROGRAM
            ))),
        }
    }
}

/// What each server runs with, prepared by the composition root from the project as it is when asked (with
/// [`crate::types::config::prepare`], [`crate::mcp::prepare`]).
pub trait Prepare {
    /// The type service configuration of `units` and of every unit whose rules need the service (06.124).
    fn types(&mut self, units: &[String]) -> Result<Prepared, ServiceError>;
    /// An MCP server.
    fn mcp(&mut self, server: &PathComponent) -> Result<McpConfig, ServiceError>;
}

/// What `forge serve` needs from the composition root.
#[derive(Clone, Copy)]
pub struct ServeWorld<'a> {
    /// The World.
    pub world: &'a World,
    /// The declared tools' operations pack code runs through.
    pub tools: &'a (dyn Tools + Sync),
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
        ServeTarget::Types => {
            let place = sw.place(&ServerName::Types)?;
            let world = HostWorld { world: sw.world, tools: sw.tools, supervision: &SUPERVISION, waits: &WAITS };
            let mut types = |units: &[String]| prepare.types(units).map_err(|e| e.to_string());
            service::serve(sw.root, &place, world, &mut types)
        }
        ServeTarget::StartTypes => {
            let place = sw.place(&ServerName::Types)?;
            let running = sw.starter().ensure(&ServerName::Types, &place, &label(), &service::fingerprint(sw.root))?;
            running.notes.into_iter().for_each(|n| (sw.notes)(n));
            Ok(())
        }
        ServeTarget::LspProxy { language } => {
            let place = sw.place(&ServerName::Types)?;
            let running = sw.starter().ensure(&ServerName::Types, &place, &label(), &service::fingerprint(sw.root))?;
            running.notes.into_iter().for_each(|n| (sw.notes)(n));
            let client = TypesClient::new(&running.socket, "", WAITS);
            client.load(None).map_err(|e| ServiceError::Unavailable(e.to_string()))?;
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
