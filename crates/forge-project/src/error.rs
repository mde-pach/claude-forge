//! Why a Project could not be opened or a stage built, typed until the caller renders it: a command prints it
//! (`forge: <error>`, exit 2), a hook records it as a note (09.22, 09.108). Every caller gets the same text.

use std::path::PathBuf;

use forge_packs::Issue;

use crate::inputs::UnknownId;

/// What stopped a Project or one of its stages. Cloned: a stage that failed fails the same way for every asker.
#[derive(Debug, Clone, thiserror::Error)]
pub enum ProjectError {
    /// git is not on the PATH (12.7).
    #[error("git is not installed")]
    NoGit,
    /// The working directory is in no git repository (11.36).
    #[error("not inside a git repository (use --user for the user-level setup)")]
    NotInRepository,
    /// No working directory in the World's snapshot.
    #[error("cannot read the working directory")]
    NoWorkingDirectory,
    /// A file or directory the Project reads.
    #[error("{}: {message}", path.display())]
    Io {
        /// The file.
        path: PathBuf,
        /// Why.
        message: String,
    },
    /// The packs did not load (02.53): every load issue, one line each (02.52).
    #[error("{}", lines(.0))]
    Packs(Vec<Issue>),
    /// `forge.yaml` or the personal file is refused (07.3, 07.20): every issue, one line each.
    #[error("{}", lines(.0))]
    Refused(Vec<Issue>),
    /// Ids of `forge.yaml` or the personal file that name nothing loaded (07.13).
    #[error("{}", lines(.0))]
    UnknownIds(Vec<UnknownId>),
    /// The decisions cannot hold together (07.20).
    #[error("{0}")]
    Decisions(String),
    /// git could not list the repository's files (09.22).
    #[error("{0}")]
    Listing(String),
    /// A project fact cannot be read (03.28).
    #[error("{0}")]
    Facts(String),
}

fn lines<T: std::fmt::Display>(items: &[T]) -> String {
    items.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

impl ProjectError {
    pub(crate) fn io(path: impl Into<PathBuf>, e: &std::io::Error) -> ProjectError {
        ProjectError::Io { path: path.into(), message: e.to_string() }
    }
}
