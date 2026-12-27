//! The Project's servers (spec 06, "Servers"): the one place a server of the repository is placed on disk and
//! started (ARCHITECTURE.md invariant 9). [`Runtime`] holds the one [`Starter`] (its supervision record, lock,
//! backoff and deadline, 06.114–06.117); each server is handed what it runs with by whoever starts it, so no server
//! reads the project while it runs (06.124, 06.138). `Place::of`, `Starter::of` and `mcp::run` are clippy
//! `disallowed_methods` everywhere else.

use std::path::{Path, PathBuf};

use forge_core::output::Note;
use forge_core::world::World;
use forge_core::world::env::Switch;
use forge_services::ServiceError;
use forge_services::mcp::{self, McpConfig, McpWorld};
use forge_services::policy::Waits;
use forge_services::server::Place;
use forge_services::start::{ServerStatus, Starter};
use forge_services::types::client::{self, Holder, Started, TypesClient};
use forge_services::types::config::TypesConfig;
use forge_services::types::running::Running;
use forge_services::types::service::{self, HostWorld};

use crate::host::PackHost;
use crate::inputs::Repository;

/// Where the type service of `repository` lives (spec 12's layout; a socket path too long for its directory goes under
/// `$TMPDIR`, 06.124): the one place it is decided.
#[expect(clippy::disallowed_methods, reason = "the Project's runtime is the one place the type service is placed")]
fn place_of(world: &World, repository: Option<&Repository>) -> Result<Place, ServiceError> {
    let repository = repository.ok_or_else(|| ServiceError::Unavailable("servers run in a repository".to_owned()))?;
    Ok(Place::of(&world.home, (&repository.root, &repository.id), &world.env.tmpdir()))
}

/// The repository's running type service, as the tool table's served port asks it (06.155); `None` outside a
/// repository.
#[expect(clippy::disallowed_methods, reason = "the Project's runtime makes the one served port")]
pub(crate) fn running(world: &World, repository: Option<&Repository>) -> Option<Running> {
    Some(Running::new(place_of(world, repository).ok()?))
}

/// The repository's servers as this Project starts, runs and reaches them.
#[derive(Debug, Clone, Copy)]
pub struct Runtime<'p> {
    world: &'p World,
    /// This Forge's executable: what runs `forge serve …`.
    forge: &'p Path,
    repository: Option<&'p Repository>,
    host: &'p PackHost<'p>,
}

impl<'p> Runtime<'p> {
    pub(crate) fn new(
        world: &'p World,
        forge: &'p Path,
        repository: Option<&'p Repository>,
        host: &'p PackHost<'p>,
    ) -> Runtime<'p> {
        Runtime { world, forge, repository, host }
    }

    /// Where the type service lives (its socket, log and supervision record).
    fn place(&self) -> Result<Place, ServiceError> {
        place_of(self.world, self.repository)
    }

    /// The one starter.
    #[expect(clippy::disallowed_methods, reason = "the Project's runtime holds the one starter")]
    fn starter(&self) -> Starter<'p> {
        Starter::of(self.world, self.forge)
    }

    /// The type service's socket; `None` outside a repository.
    pub fn types_socket(&self) -> Option<PathBuf> {
        Some(self.place().ok()?.socket)
    }

    /// A client of the running type service for `unit` (repository-relative), asking within `waits`; it never
    /// starts one (after an edit the service is only asked, 06.126).
    pub fn types_client(&self, unit: &str, waits: Waits) -> Option<TypesClient> {
        Some(TypesClient::new(&self.types_socket()?, unit, waits))
    }

    /// Makes sure the type service runs, started when none answers (06.115, 06.126), `holder` registered with it, and
    /// runs each of `configs`' units with the configuration prepared here (06.124).
    pub fn start_types(&self, configs: &[TypesConfig], holder: Option<Holder<'_>>) -> Result<Started, ServiceError> {
        client::start(&self.starter(), &self.place()?, configs, holder)
    }

    /// Whether the type service the starters want answers, with each of `units` loaded (a hook's wait for the
    /// starter it launched, 09.29); it never starts one.
    pub fn types_answer(&self, units: &[String], waits: Waits) -> bool {
        self.place().is_ok_and(|place| client::answers(&place, units, waits))
    }

    /// The state `forge status` shows for the type service (06.118, 06.119); it never starts it.
    pub fn types_status(&self) -> Option<ServerStatus> {
        Some(self.starter().status(&self.place().ok()?))
    }

    /// Runs the type service (`forge serve types`, 06.124) until it stops: it runs each unit with what its starter
    /// hands it, never the project.
    #[expect(clippy::disallowed_methods, reason = "the Project's runtime runs every server")]
    pub fn serve_types(&self) -> Result<(), ServiceError> {
        // only a starter runs it, and none starts one with servers off (06.119)
        if self.world.env.servers() == Switch::Off {
            return Err(ServiceError::Disabled);
        }
        service::serve(&self.place()?, HostWorld { world: self.world, code: self.host })
    }

    /// Runs the MCP server `config` prepared for this session (06.138–06.140), under its supervisor, until the
    /// session ends.
    #[expect(clippy::disallowed_methods, reason = "the Project's runtime starts every server")]
    pub fn run_mcp(&self, config: &McpConfig, notes: &dyn Fn(Note)) -> Result<(), ServiceError> {
        let world = self.world;
        mcp::run(config, McpWorld { proc: &world.proc, clock: &world.clock, servers: world.env.servers(), notes })
    }
}
