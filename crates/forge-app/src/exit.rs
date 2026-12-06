//! How a use case ends (11.31): an [`Exit`] for what it did, or an [`AppError`] when it could not run.

use std::path::PathBuf;

use forge_packs::Issue;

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
    /// A project-level command outside a git repository (11.36).
    #[error("not inside a git repository (use --user for the user-level setup)")]
    NotInRepository,
    /// No working directory in the World's snapshot.
    #[error("cannot read the working directory")]
    NoWorkingDirectory,
    /// git is not on the PATH (12.7).
    #[error("git is not installed")]
    NoGit,
    /// The packs did not load (02.53): every load issue, one line each.
    #[error("{}", lines(.0))]
    Packs(Vec<Issue>),
    /// `forge.yaml` or the personal file was refused (07.3, 07.20).
    #[error("{}", lines(.0))]
    Config(Vec<String>),
    /// Ids in `forge.yaml` that name nothing loaded (07.13): apply, diff and check stop.
    #[error("{}", lines(.0))]
    UnknownIds(Vec<String>),
    /// An id `forge explain` does not know (11.22).
    #[error("unknown id {0}")]
    UnknownId(String),
    /// A record that cannot be read or is refused (10.55, 10.56).
    #[error("{0}")]
    Record(#[from] forge_apply::RecordError),
    /// A project fact that cannot be read (03.28).
    #[error("{0}")]
    Facts(String),
    /// The desired state could not be built.
    #[error("{0}")]
    Desired(String),
    /// A file Forge reads or writes.
    #[error("{}: {source}", path.display())]
    Io {
        /// The file.
        path: PathBuf,
        /// Why.
        #[source]
        source: std::io::Error,
    },
    /// The machine has no cache or state root (12.43).
    #[error("cannot find a home directory: set HOME or FORGE_HOME to an absolute path")]
    NoHome,
    /// Run from the agent's own command (11.30).
    #[error(
        "This project's checks run by themselves after each edit and when you stop; they are not run by hand."
    )]
    RunByAgent,
    /// A server could not be prepared, started or run (`forge serve`).
    #[error(transparent)]
    Service(#[from] forge_services::ServiceError),
    /// Anything else that stopped the command, already worded for the person.
    #[error("{0}")]
    Other(String),
}

fn lines<T: std::fmt::Display>(items: &[T]) -> String {
    items
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

impl AppError {
    /// The exit code (11.31): 141 for a closed stdout, else 2.
    pub fn exit(&self) -> Exit {
        match self {
            AppError::StdoutClosed => Exit::StdoutClosed,
            _ => Exit::CouldNotRun,
        }
    }

    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> AppError {
        AppError::Io {
            path: path.into(),
            source,
        }
    }
}

impl From<StdoutClosed> for AppError {
    fn from(_: StdoutClosed) -> AppError {
        AppError::StdoutClosed
    }
}
