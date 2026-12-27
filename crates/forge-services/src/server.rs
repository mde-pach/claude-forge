//! Where the type service lives on disk (socket, log, supervision record), a server's fingerprint (06.121) and its
//! log.

use std::fmt;
use std::path::{Path, PathBuf};

use forge_core::FORGE_VERSION;
use forge_core::hash::Sha256Hex;
use forge_core::world::home::{Home, RepoId};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::socket;

/// Where a repository's type service lives on disk (spec 12's layout). Only forge-project's runtime places it
/// ([`Place::of`] is clippy-disallowed elsewhere).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Place {
    /// The repository, absolute.
    pub root: PathBuf,
    /// The address it binds and clients connect to.
    pub socket: PathBuf,
    /// Its log (06.122).
    pub log: PathBuf,
    /// Its supervision record, kept by starters under its lock (see [`crate::start`]).
    pub record: PathBuf,
}

impl Place {
    /// The place of the type service of the repository at `root` with the id `repo`; `tmpdir` takes a socket path too
    /// long for its own directory (06.124).
    pub fn of(home: &Home, (root, repo): (&Path, &RepoId), tmpdir: &Path) -> Place {
        Place {
            root: root.to_path_buf(),
            socket: socket::address(&home.types_socket(repo), tmpdir),
            log: home.types_log(repo),
            record: home.types_supervision(repo),
        }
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
        Fingerprint(Sha256Hex::of_bytes(format!("{FORGE_VERSION}\n{configuration}").as_bytes()).to_string())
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
