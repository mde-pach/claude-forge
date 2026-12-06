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
    /// The type service of a unit.
    Types {
        /// The unit's repository-relative directory (`""`: the root).
        unit: String,
    },
    /// The hub of a language (an id of a tool's `serve.lsp.languages`).
    Lsp {
        /// The language.
        language: PathComponent,
    },
    /// The MCP server a tool's `serve.mcp.server` names.
    Mcp {
        /// The server.
        server: PathComponent,
    },
}

/// The 8 hex digits naming a unit in file names (06.124): the sha256 of its repository-relative directory.
pub fn unit_id(unit: &str) -> String {
    hex(&Sha256::digest(unit.as_bytes())[..4])
}

/// What the state files of every type service start with.
pub const TYPES_STEM: &str = "types-";

impl ServerName {
    /// The `<server>` of its state files (`<state>/<repo-id>/<server>.log`, 06.122).
    pub fn stem(&self) -> String {
        match self {
            ServerName::Types { unit } => format!("{TYPES_STEM}{}", unit_id(unit)),
            ServerName::Lsp { language } => format!("lsp-{language}"),
            ServerName::Mcp { server } => format!("mcp-{server}"),
        }
    }

    /// The arguments of the Forge command that runs this server itself (R37): `serve types <unit>`,
    /// `serve lsp <language> --hub`, `serve mcp <server>`.
    pub fn serve_args(&self) -> Vec<String> {
        match self {
            ServerName::Types { unit } => {
                let mut args = vec!["serve".to_owned(), "types".to_owned()];
                if !unit.is_empty() {
                    args.push(unit.clone());
                }
                args
            }
            ServerName::Lsp { language } => {
                vec!["serve".to_owned(), "lsp".to_owned(), language.to_string(), HUB_FLAG.to_owned()]
            }
            ServerName::Mcp { server } => {
                vec!["serve".to_owned(), "mcp".to_owned(), server.to_string()]
            }
        }
    }
}

/// The flag that makes `forge serve lsp <language>` the hub itself rather than a client's proxy to it.
pub const HUB_FLAG: &str = "--hub";

impl fmt::Display for ServerName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.stem())
    }
}

/// Where a server lives on disk (spec 12's layout).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The repository, absolute.
    pub root: PathBuf,
    /// The address it binds and clients connect to; `None` for a stdio server (MCP).
    pub socket: Option<PathBuf>,
    /// Its log (06.122).
    pub log: PathBuf,
    /// Its starters' lock file (06.115).
    pub lock: PathBuf,
    /// Its supervision record, kept by starters (see [`crate::start`]).
    pub record: PathBuf,
}

impl Place {
    /// The place of `name` in the repository at `root`; `tmpdir` takes a socket path too long for its own directory
    /// (06.124).
    pub fn of(home: &Home, root: &Path, name: &ServerName, tmpdir: &Path) -> Result<Place, ServiceError> {
        let repo = RepoId::of_root(root)
            .map_err(|e| ServiceError::Repository { root: root.to_path_buf(), why: e.to_string() })?;
        let stem = PathComponent::parse(&name.stem()).map_err(|e| ServiceError::Name(e.to_string()))?;
        let state = home.repo_state_dir(&repo);
        let socket = match name {
            ServerName::Types { unit } => Some(home.types_socket(&repo, unit)),
            ServerName::Lsp { language } => Some(home.lsp_socket(&repo, language)),
            ServerName::Mcp { .. } => None,
        };
        Ok(Place {
            root: root.to_path_buf(),
            socket: socket.map(|s| socket::address(&s, tmpdir)),
            log: home.server_log(&repo, &stem),
            lock: state.join(format!("{stem}.starting")),
            record: state.join(format!("{stem}.supervision.json")),
        })
    }
}

/// A stable hash of Forge's version and a server's full configuration (06.121). A running server with another
/// fingerprint is stale.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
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

    /// The hex digits.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// `path` opened for appending, its directory made.
pub fn append(path: &Path) -> Option<std::fs::File> {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::OpenOptions::new().create(true).append(true).open(path).ok()
}

/// A server's log (06.122): each line after the seconds since the server started.
#[derive(Debug)]
pub struct Log(Option<std::fs::File>, std::time::Instant);

impl Log {
    /// The log at `path`, appended to.
    pub fn open(path: &Path) -> Log {
        Log(append(path), std::time::Instant::now())
    }

    /// Writes one line.
    pub fn line(&mut self, msg: &str) {
        use std::io::Write;
        let t = self.1.elapsed().as_secs_f64();
        if let Some(f) = self.0.as_mut() {
            let _ = writeln!(f, "{t:>9.3} {msg}");
        }
    }
}
