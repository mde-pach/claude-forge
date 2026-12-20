//! The session's failures, typed until they become a `forge-failure` note (09.108): a failure inside Forge never
//! denies, asks or blocks.

use std::path::PathBuf;

/// Something Forge could not do in a hook.
#[derive(Debug, thiserror::Error)]
pub enum HookError {
    /// A file of the session store or the state root could not be read or written.
    #[error("{}: {source}", path.display())]
    State {
        /// The file.
        path: PathBuf,
        /// Why.
        source: std::io::Error,
    },
    /// A state file could not be changed.
    #[error(transparent)]
    Stored(#[from] forge_core::state::StateError),
    /// A file of the state root could not be written.
    #[error(transparent)]
    Write(#[from] forge_core::fs::WriteError),
    /// The session's lock could not be taken.
    #[error(transparent)]
    Locked(#[from] forge_core::fs::LockError),
    /// git failed.
    #[error(transparent)]
    Git(#[from] forge_core::world::git::GitError),
    /// A process could not run.
    #[error(transparent)]
    Proc(#[from] forge_core::world::proc::ProcError),
    /// The packs did not load.
    #[error("the packs do not load: {0}")]
    Packs(String),
    /// `forge.yaml` or the personal file is refused.
    #[error("{0}")]
    Config(String),
    /// The project facts could not be gathered.
    #[error(transparent)]
    Facts(#[from] forge_model::FactsError),
    /// The guard could not be built.
    #[error(transparent)]
    Guard(#[from] forge_guard::GuardError),
    /// A run could not run.
    #[error(transparent)]
    Check(#[from] forge_check::CheckError),
    /// The repository's id could not be computed.
    #[error("{}: {source}", root.display())]
    Repository {
        /// The root.
        root: PathBuf,
        /// Why.
        source: std::io::Error,
    },
    /// The snapshot went past its budget.
    #[error("the snapshot took longer than {0:?}")]
    SnapshotBudget(std::time::Duration),
    /// The plan could not be made (the first failure, kept for every later asker in the process).
    #[error("{0}")]
    Plan(String),
    /// No session plan here (no project, or no record).
    #[error("no session plan here")]
    NoPlan,
}

impl HookError {
    /// A state file error.
    pub(crate) fn state(path: impl Into<PathBuf>, source: std::io::Error) -> HookError {
        HookError::State { path: path.into(), source }
    }
}
