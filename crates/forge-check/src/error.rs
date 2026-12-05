//! Why a run could not run (run status `not-run`, 08.3, 08.9, 08.37). Everything else a run meets is a rule run's
//! skip or a note, never an error.

use forge_core::world::git::GitError;

/// A run that could not run.
#[derive(Debug, thiserror::Error)]
pub enum CheckError {
    /// Git failed.
    #[error("git: {0}")]
    Git(#[from] GitError),
    /// A file of the run could not be read or written.
    #[error("{what}: {source}")]
    Io {
        /// What was being done.
        what: String,
        /// Why it failed.
        #[source]
        source: std::io::Error,
    },
    /// A pull-request run whose reference has no merge base with HEAD (08.9).
    #[error(
        "no merge base for {reference} and HEAD (fetch it: git fetch origin <branch>, or check out with fetch-depth: 0)"
    )]
    NoMergeBase {
        /// The reference.
        reference: String,
    },
    /// INT, HUP or TERM came during a commit run: its actions were stopped and the edits put back (08.38).
    #[error("the run was interrupted: its checks were stopped and the unstaged edits put back")]
    Interrupted,
    /// The staged content could not be set up, or the person's edits could not be put back (08.36, 08.37).
    #[error("{0}")]
    Unstaged(String),
}

impl CheckError {
    /// An I/O error while doing `what`.
    pub(crate) fn io(what: impl Into<String>, source: std::io::Error) -> CheckError {
        CheckError::Io { what: what.into(), source }
    }
}
