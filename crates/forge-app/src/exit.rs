//! How a use case ends (11.31): an [`Exit`] for what it did, or an [`AppError`] when it could not run.

use forge_apply::journal::JournalError;
use forge_core::fs::{PathError, ReadError, WriteError};
use forge_core::world::home::HomeError;

use crate::port::StdoutClosed;

/// The status a command ends with (11.31). No command exits 3 or 4 (11.32).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    /// 0: done, nothing wrong.
    Done,
    /// 1: done, the answer is no.
    No,
    /// 2: could not run.
    CouldNotRun,
    /// 141: stdout closed (11.16).
    StdoutClosed,
}

impl Exit {
    /// The process exit code.
    pub fn code(self) -> u8 {
        match self {
            Exit::Done => 0,
            Exit::No => 1,
            Exit::CouldNotRun => 2,
            Exit::StdoutClosed => 141,
        }
    }

    /// 1 when `no`, else 0.
    pub fn no_when(no: bool) -> Exit {
        if no { Exit::No } else { Exit::Done }
    }
}

/// A use case that could not run. Rendered once at the edge as `forge: <error>` (11.14), except
/// [`AppError::StdoutClosed`], which ends quietly.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// stdout closed early.
    #[error("stdout is closed")]
    StdoutClosed,
    /// The Project could not be opened or a stage built: outside a git repository (11.36), git missing (12.7), the
    /// packs not loading (02.53), `forge.yaml` or the personal file refused (07.3), ids naming nothing (07.13).
    #[error(transparent)]
    Project(#[from] forge_project::ProjectError),
    /// An id `forge explain` does not know (11.22).
    #[error("unknown id {0}")]
    UnknownId(String),
    /// A record that cannot be read or is refused (10.55, 10.56).
    #[error("{0}")]
    Record(#[from] forge_apply::RecordError),
    /// Another apply or remove is writing here (10.89).
    #[error("{0}")]
    Busy(JournalError),
    /// The desired state could not be built.
    #[error("{0}")]
    Desired(String),
    /// A file Forge reads or finds.
    #[error(transparent)]
    Io(#[from] PathError),
    /// A file Forge reads before it edits it.
    #[error(transparent)]
    Read(#[from] ReadError),
    /// A file Forge writes.
    #[error(transparent)]
    Write(#[from] WriteError),
    /// The machine has no cache or state root (12.43).
    #[error(transparent)]
    NoHome(#[from] HomeError),
    /// The machine has no Claude Code directory (10 "Level").
    #[error("cannot find Claude Code's directory: set HOME or CLAUDE_CONFIG_DIR to an absolute path")]
    NoClaudeDir,
    /// Run from the agent's own command (11.30).
    #[error("This project's checks run by themselves after each edit and when you stop; they are not run by hand.")]
    RunByAgent,
    /// A server could not be prepared, started or run (`forge serve`).
    #[error(transparent)]
    Service(#[from] forge_services::ServiceError),
    /// Anything else that stopped the command, already worded for the person.
    #[error("{0}")]
    Other(String),
}

impl AppError {
    /// The exit code (11.31): 141 for a closed stdout, 1 while another command writes, else 2.
    pub fn exit(&self) -> Exit {
        match self {
            AppError::StdoutClosed => Exit::StdoutClosed,
            AppError::Busy(_) => Exit::No,
            _ => Exit::CouldNotRun,
        }
    }
}

impl From<JournalError> for AppError {
    fn from(e: JournalError) -> AppError {
        match e {
            JournalError::Busy => AppError::Busy(e),
            e => AppError::Other(e.to_string()),
        }
    }
}

impl From<StdoutClosed> for AppError {
    fn from(_: StdoutClosed) -> AppError {
        AppError::StdoutClosed
    }
}
