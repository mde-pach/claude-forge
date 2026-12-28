//! The numbers of supervision (06.117) and of the clients' waits: policy, one table for every server kind.
//! Logic never writes a bare duration; it reads it here.

use std::time::Duration;

/// The supervision table: one for the type service and MCP servers alike (06.117).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Supervision {
    /// How long a starting server has to pass its ready check.
    pub start_wait: Duration,
    /// How many restarts are allowed within [`Supervision::restart_window`] before the server gives up.
    pub restart_limit: usize,
    /// The window the restart limit counts in.
    pub restart_window: Duration,
    /// How long a `failed` server is left alone before a start is tried again.
    pub retry_after_failed: Duration,
    /// How long a server runs without a request or a client before it stops.
    pub idle_stop: Duration,
    /// How often a running server checks that its repository and its socket are still there.
    pub orphan_check: Duration,
    /// How long a stopping child is given to exit by itself before it is killed.
    pub stop_grace: Duration,
    /// How long what a look at the disk said holds for the requests of a relayed client, which sends them by the hundred.
    pub relayed_look: Duration,
    /// How many of a server's notes its supervision record keeps for `forge status`.
    pub notes_kept: usize,
}

/// How long the clients of a server wait (the callers of the type service, the starters).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Waits {
    /// A health check (`ping`) on a socket.
    pub ping: Duration,
    /// A question to the type service (`types`, `diagnostics`, `check`).
    pub question: Duration,
    /// A request a language server answers.
    pub language_request: Duration,
    /// What a language server says by itself, once in its life: a part of a question, whose asker has other means.
    pub language_settles: Duration,
    /// How long a stopped server's socket may take to go away.
    pub socket_gone: Duration,
    /// The pause between two polls (a lock, a socket, a child).
    pub poll: Duration,
}

impl Supervision {
    /// How long a starter waits for a server's supervision record lock (06.115): the longest a starter holds it
    /// (all it does under it is bounded by the start wait from when it took it) and the margin for writing the record.
    pub fn lock_wait(&self) -> Duration {
        self.start_wait + RECORD_MARGIN
    }
}

/// What a starter may take beyond its start wait to write the supervision record and release its lock.
const RECORD_MARGIN: Duration = Duration::from_secs(5);

/// The one supervision table (06.117).
pub const SUPERVISION: Supervision = Supervision {
    start_wait: Duration::from_secs(60),
    restart_limit: 5,
    restart_window: Duration::from_secs(5 * 60),
    retry_after_failed: Duration::from_secs(30),
    idle_stop: Duration::from_secs(30 * 60),
    orphan_check: Duration::from_secs(10),
    stop_grace: Duration::from_secs(3),
    relayed_look: Duration::from_secs(1),
    notes_kept: 10,
};

/// The clients' waits.
pub const WAITS: Waits = Waits {
    ping: Duration::from_secs(2),
    question: Duration::from_secs(20),
    language_request: Duration::from_secs(60),
    language_settles: Duration::from_secs(5),
    socket_gone: Duration::from_secs(5),
    poll: Duration::from_millis(20),
};
