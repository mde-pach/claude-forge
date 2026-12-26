//! The crate's failures, typed until the edge renders them (ARCHITECTURE.md design rule 7).

use std::path::PathBuf;

use forge_core::world::proc::ProcError;

use crate::lifecycle::{Refusal, State};

/// Why a server could not be started, served or reached.
#[derive(Debug, thiserror::Error)]
pub enum ServiceError {
    /// Servers are switched off (`FORGE_SERVERS=off`, 06.119).
    #[error("servers are switched off (FORGE_SERVERS=off)")]
    Disabled,
    /// The server gave up after too many restarts (06.118).
    #[error("{label} stopped too often and is not started again: {why}")]
    GaveUp {
        /// The server.
        label: String,
        /// Why it stopped the last time.
        why: String,
    },
    /// The server failed to start recently; it is tried again after the retry wait.
    #[error("{label} did not start: {why}")]
    Failed {
        /// The server.
        label: String,
        /// Why.
        why: String,
    },
    /// Another server already answers on the socket (06.116).
    #[error("a server already answers on {0}")]
    AlreadyServing(PathBuf),
    /// The socket could not be bound.
    #[error("cannot bind {path}: {why}")]
    Bind {
        /// The socket.
        path: PathBuf,
        /// Why.
        why: String,
    },
    /// Another starter holds the server's supervision record for longer than the start wait (06.115).
    #[error("another process is still starting {0}")]
    Locked(String),
    /// A process could not be run.
    #[error(transparent)]
    Proc(#[from] ProcError),
    /// A name that cannot be a file name.
    #[error("{0}")]
    Name(String),
    /// No bundled tool serves what was asked (`forge serve lsp <language>`, `forge serve mcp <server>`).
    #[error("no bundled tool serves {0}")]
    Unknown(String),
    /// A server's executable is not available (06.120, 06.123): the note to give.
    #[error("{0}")]
    Unavailable(String),
    /// A file of the server's state could not be read or written.
    #[error("{path}: {why}")]
    State {
        /// The file.
        path: PathBuf,
        /// Why.
        why: String,
    },
}

/// Why a start failed when the server did not pass its ready check within the start wait of `secs`.
pub(crate) fn not_ready(secs: u64, log: &std::path::Path) -> String {
    format!("not ready within {secs} s; see {}", log.display())
}

impl ServiceError {
    /// Why the server named `label` does not run after its supervisor was driven: the refusal, else the state its start
    /// ended in.
    pub(crate) fn ended(driven: Result<(), Refusal>, state: &State, label: &str) -> ServiceError {
        let refusal = match (driven, state) {
            (Err(refusal), _) => refusal,
            (Ok(()), State::GaveUp { why }) => Refusal::GaveUp(why.clone()),
            (Ok(()), State::Failed { why, .. }) => Refusal::Failed(why.clone()),
            (Ok(()), other) => Refusal::Failed(other.to_string()),
        };
        let label = label.to_owned();
        match refusal {
            Refusal::GaveUp(why) => ServiceError::GaveUp { label, why },
            Refusal::Failed(why) => ServiceError::Failed { label, why },
        }
    }

    pub(crate) fn state(path: &std::path::Path, why: impl ToString) -> ServiceError {
        ServiceError::State { path: path.to_path_buf(), why: why.to_string() }
    }
}

/// Why one call on a server's socket gave no answer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CallError {
    /// Nothing answers on the socket.
    #[error("not running: {0}")]
    NotRunning(String),
    /// No answer within the wait.
    #[error("no answer in time")]
    Timeout,
    /// The server closed the connection without answering.
    #[error("the server closed the connection")]
    Closed,
    /// The answer is not what the protocol says.
    #[error("unreadable answer: {0}")]
    Unreadable(String),
}
