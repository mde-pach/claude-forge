//! The Forge version the repository's `forge.lock` pins (spec 12.20, 12.21), read with forge-core's one reader of
//! the lock's `forge` key.

use std::io;
use std::path::{Path, PathBuf};

use forge_core::ids::ReleaseVersion;
use forge_core::version::{PinError, lock_pin};

/// The shared record's file name.
const LOCK_FILE: &str = "forge.lock";

/// Why the lock's pin cannot be read (spec 12.29).
#[derive(Debug, thiserror::Error)]
pub enum LockError {
    /// The file cannot be read.
    #[error("cannot read {}: {source}", path.display())]
    Io {
        /// The lock.
        path: PathBuf,
        /// Why.
        #[source]
        source: io::Error,
    },
    /// It pins no exact version.
    #[error("{}: {source}", path.display())]
    Pin {
        /// The lock.
        path: PathBuf,
        /// Why.
        #[source]
        source: PinError,
    },
}

/// What the repository's lock says about the Forge version to run.
#[derive(Debug)]
pub enum LockState {
    /// No Forge repository here, or one without `forge.lock`: nothing is pinned (spec 12.20, 12.22).
    Unpinned,
    /// The lock pins this version.
    Pins(ReleaseVersion),
    /// The lock exists and its pin cannot be read.
    Unreadable(LockError),
}

/// Finds the repository's `forge.lock` from `start` (spec 12.20) and reads its pin.
///
/// The nearest `forge.lock` wins over any `forge.yaml`; a `forge.yaml` without a lock pins nothing, so only the lock
/// is looked for. The walk stops at the git root; outside a git repository nothing is pinned.
pub fn read_lock_state(start: &Path) -> LockState {
    match find_lock(start) {
        Some(path) => match read_pin(&path) {
            Ok(pin) => LockState::Pins(pin),
            Err(e) => LockState::Unreadable(e),
        },
        None => LockState::Unpinned,
    }
}

fn find_lock(start: &Path) -> Option<PathBuf> {
    let mut found = None;
    for dir in start.ancestors() {
        let lock = dir.join(LOCK_FILE);
        if found.is_none() && lock.is_file() {
            found = Some(lock);
        }
        if dir.join(".git").exists() {
            return found;
        }
    }
    None
}

/// Reads the pin of the lock at `path`.
fn read_pin(path: &Path) -> Result<ReleaseVersion, LockError> {
    let text = std::fs::read_to_string(path).map_err(|source| LockError::Io { path: path.to_path_buf(), source })?;
    lock_pin(&text).map_err(|source| LockError::Pin { path: path.to_path_buf(), source })
}
