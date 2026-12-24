//! The run scratch directory (08.63): `runs/<run-id>/` in the level's state, removed when the run ends.

use std::path::{Path, PathBuf};

use forge_core::ids::PathComponent;
use forge_core::world::home::{Home, RepoId};

use crate::error::CheckError;

/// A run's own directory: base copies, reports, tool launchers, the run's tool table.
#[derive(Debug)]
pub struct Scratch {
    dir: PathBuf,
}

impl Scratch {
    /// Creates the run `id`'s directory in the state of the repository `repo` (`None`: the user level's).
    pub fn create(home: &Home, repo: Option<&RepoId>, id: &str) -> Result<Scratch, CheckError> {
        let run = PathComponent::parse(id)
            .map_err(|e| CheckError::io("the run's scratch directory", std::io::Error::other(e.to_string())))?;
        let dir = home.run_dir(repo, &run);
        forge_core::fs::private_dir(&dir).map_err(|e| CheckError::io("the run's scratch directory", e.source))?;
        Ok(Scratch { dir })
    }

    /// The directory.
    pub fn path(&self) -> &Path {
        &self.dir
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // What a failed removal leaves is the next cleanup's: the run's result does not depend on it.
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
