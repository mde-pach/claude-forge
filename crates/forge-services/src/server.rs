//! Which server: its kind and name, where it lives on disk (socket, log, start lock, supervision record), the
//! `forge serve` words that start it, and its fingerprint (06.121).

use std::fmt;
use std::path::{Path, PathBuf};

use forge_core::FORGE_VERSION;
use forge_core::hash::hex;
use forge_core::ids::PathComponent;
use forge_core::world::home::{Home, RepoId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::error::ServiceError;
use crate::socket;

/// One server of a repository.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ServerName {
    /// The repository's type service (06.124).
    Types,
    /// The MCP server a tool's `serve.mcp.server` names.
    Mcp {
        /// The server.
        server: PathComponent,
    },
}

/// The type service's `<server>` in its state files (06.122).
pub const TYPES_STEM: &str = "types";

impl ServerName {
    /// The `<server>` of its state files (`<state>/<repo-id>/<server>.log`, 06.122).
    pub fn stem(&self) -> String {
        match self {
            ServerName::Types => TYPES_STEM.to_owned(),
            ServerName::Mcp { server } => format!("mcp-{server}"),
        }
    }

    /// The words that start the type service detached as every starter does, registering `session` with it
    /// (`forge serve start types <session>`, 09.29).
    pub fn start_types_args(session: &str) -> Vec<String> {
        ["serve", "start", "types", session].map(str::to_owned).to_vec()
    }

    /// The arguments of the Forge command that runs this server itself: `serve types`, `serve mcp <server>`.
    pub fn serve_args(&self) -> Vec<String> {
        match self {
            ServerName::Types => vec!["serve".to_owned(), "types".to_owned()],
            ServerName::Mcp { server } => {
                vec!["serve".to_owned(), "mcp".to_owned(), server.to_string()]
            }
        }
    }
}

impl fmt::Display for ServerName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.stem())
    }
}

/// Where a server lives on disk (spec 12's layout). Only forge-project's runtime places a server ([`Place::of`] is
/// clippy-disallowed elsewhere).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Place {
    /// The repository, absolute.
    pub root: PathBuf,
    /// The address it binds and clients connect to; `None` for a stdio server (MCP).
    pub socket: Option<PathBuf>,
    /// Its log (06.122).
    pub log: PathBuf,
    /// Its supervision record, kept by starters under its lock (see [`crate::start`]).
    pub record: PathBuf,
}

impl Place {
    /// The place of `name` in the repository at `root` with the id `repo`; `tmpdir` takes a socket path too long for
    /// its own directory (06.124).
    pub fn of(
        home: &Home,
        (root, repo): (&Path, &RepoId),
        name: &ServerName,
        tmpdir: &Path,
    ) -> Result<Place, ServiceError> {
        let stem = PathComponent::parse(&name.stem()).map_err(|e| ServiceError::Name(e.to_string()))?;
        let socket = match name {
            ServerName::Types => Some(home.types_socket(repo)),
            ServerName::Mcp { .. } => None,
        };
        Ok(Place {
            root: root.to_path_buf(),
            socket: socket.map(|s| socket::address(&s, tmpdir)),
            log: home.server_log(repo, &stem),
            record: home.supervision_record(repo, &stem),
        })
    }
}

/// A stable hash of Forge's version and a server's full configuration (06.121). A running server with another
/// fingerprint is stale. The default is no fingerprint: a unit the type service has not prepared.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Fingerprint(String);

impl Fingerprint {
    /// The fingerprint of `configuration` (everything the server runs with, as JSON) under this Forge.
    pub fn of(configuration: &Value) -> Fingerprint {
        let mut h = Sha256::new();
        h.update(FORGE_VERSION.as_bytes());
        h.update(b"\n");
        h.update(configuration.to_string().as_bytes());
        Fingerprint(hex(&h.finalize()))
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A server's log (06.122): each line after the seconds since the server started.
#[derive(Debug)]
pub struct Log {
    path: PathBuf,
    started: std::time::Instant,
}

impl Log {
    /// The log at `path`, appended to.
    pub fn open(path: &Path) -> Log {
        Log { path: path.to_path_buf(), started: std::time::Instant::now() }
    }

    /// Writes one line. A log that cannot be written loses the line: the server goes on.
    pub fn line(&mut self, msg: &str) {
        let t = self.started.elapsed().as_secs_f64();
        let _ = forge_core::fs::append(&self.path, &[format!("{t:>9.3} {msg}")]);
    }
}
