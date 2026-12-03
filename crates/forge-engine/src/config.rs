//! What the daemon runs with. Serializable, so the process that starts the daemon can hand it over
//! (an argument, a file, the environment): the caller decides.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::Lang;
use crate::types::ServerConfig;

fn idle_default() -> u64 {
    1800
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineConfig {
    /// The repository root.
    pub root: PathBuf,
    /// The socket's path as the caller names it (see [`crate::socket_addr`] for the one bound).
    pub socket: PathBuf,
    /// Seconds without a request after which the daemon exits.
    #[serde(default = "idle_default")]
    pub idle_secs: u64,
    /// Where the daemon and its servers log (none: nowhere).
    #[serde(default)]
    pub log: Option<PathBuf>,
    /// What the daemon was started with (pins, Forge's version, the untyped list's hash…): a client
    /// whose `want` differs stops it and starts another.
    #[serde(default)]
    pub want: String,
    /// The engines it runs, by the language table's `types.engine`.
    #[serde(default)]
    pub servers: BTreeMap<Lang, ServerConfig>,
    /// Globs of repository paths whose change restarts the servers on the new environment
    /// (the role `type-environment`: lock files, manifests, the type checkers' configs).
    #[serde(default)]
    pub restart: Vec<String>,
}

impl EngineConfig {
    pub fn new(root: impl Into<PathBuf>, socket: impl Into<PathBuf>) -> Self {
        EngineConfig {
            root: root.into(),
            socket: socket.into(),
            idle_secs: idle_default(),
            log: None,
            want: String::new(),
            servers: BTreeMap::new(),
            restart: Vec::new(),
        }
    }
}
