//! The run scratch directory (08.63): `runs/<run-id>/` in the level's state, removed when the run ends.

use std::path::{Path, PathBuf};

use forge_core::world::World;
use forge_core::world::home::RepoId;

use crate::error::CheckError;

/// A run's own directory: base copies, reports, tool launchers, the run's tool table. The directory, open to its user
/// alone (0700), is what keeps them private: the files in it have the modes they were made with (a launcher is
/// executable, and tools write there too).
#[derive(Debug)]
pub struct Scratch {
    dir: PathBuf,
}

impl Scratch {
    /// Creates a run's directory in the state of the repository `repo` (`None`: the user level's).
    pub fn create(world: &World, repo: Option<&RepoId>) -> Result<Scratch, CheckError> {
        let dir = world.home.runs_dir(repo).join(world.unique_name());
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
        // What a failed removal leaves, as a killed run does, is the SessionStart sweep's (09.31).
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
