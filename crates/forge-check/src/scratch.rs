//! The run scratch directory (08.63): `<state>/<repo-id>/runs/<run-id>/`, removed when the run ends.

use std::path::{Path, PathBuf};

use crate::error::CheckError;

/// A run's own directory: base copies, reports, tool launchers, the run's tool table.
#[derive(Debug)]
pub(crate) struct Scratch {
    dir: PathBuf,
}

impl Scratch {
    /// Creates `<repo_state>/runs/<id>/`.
    pub(crate) fn create(repo_state: &Path, id: &str) -> Result<Scratch, CheckError> {
        let dir = repo_state.join("runs").join(id);
        std::fs::create_dir_all(&dir).map_err(|e| CheckError::io("the run's scratch directory", e))?;
        Ok(Scratch { dir })
    }

    /// The directory.
    pub(crate) fn path(&self) -> &Path {
        &self.dir
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // What a failed removal leaves is the next cleanup's: the run's result does not depend on it.
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
