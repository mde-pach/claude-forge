//! A commit run judges the staged content (08.36, 08.37): unstaged edits of tracked files are saved as a patch, the
//! files get their index copy, the run goes, the patch is applied again and deleted.

use std::path::{Path, PathBuf};

use forge_core::world::git::GitRepo;

use crate::error::CheckError;

/// The patch's name among git's own files of the working tree.
const PATCH: &str = "forge-unstaged.patch";

/// Unstaged edits set aside for a commit run; [`Unstaged::restore`] puts them back.
#[derive(Debug)]
pub(crate) struct Unstaged {
    patch: Option<PathBuf>,
}

/// The patch at `path` is still there: where it is (from the repository's root when under it), and how to put the
/// edits back.
fn left_behind(git: &GitRepo, path: &Path) -> CheckError {
    let shown = path.strip_prefix(git.root()).unwrap_or(path).display().to_string();
    let quoted = forge_core::shell::quote(&shown);
    CheckError::Unstaged(format!(
        "unstaged edits are kept in {shown}; put them back with `git apply {quoted}`, then delete it"
    ))
}

impl Unstaged {
    /// Sets the unstaged edits of tracked files aside; a patch left by an earlier run refuses the run.
    pub(crate) fn set_aside(git: &GitRepo) -> Result<Unstaged, CheckError> {
        let path = git.git_path(PATCH)?;
        if path.exists() {
            return Err(left_behind(git, &path));
        }
        let patch = git.run(&["diff", "--binary", "--no-color", "--no-ext-diff"])?;
        if patch.is_empty() {
            return Ok(Unstaged { patch: None });
        }
        std::fs::write(&path, &patch).map_err(|e| CheckError::io("the unstaged edits' patch", e))?;
        git.run(&["checkout", "--", "."])?;
        Ok(Unstaged { patch: Some(path) })
    }

    /// Applies the patch again and deletes it; a patch that does not apply is kept, and the run ends `not-run`.
    pub(crate) fn restore(self, git: &GitRepo) -> Result<(), CheckError> {
        let Some(path) = self.patch else {
            return Ok(());
        };
        let text = path.to_string_lossy().into_owned();
        match git.run(&["apply", "--binary", &text]) {
            Ok(_) => std::fs::remove_file(&path).map_err(|e| CheckError::io("the unstaged edits' patch", e)),
            Err(_) => Err(left_behind(git, &path)),
        }
    }
}
