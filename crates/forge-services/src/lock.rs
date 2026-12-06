//! Starters of one server are serialised by an exclusive lock on a file; the system releases it when its holder
//! exits, so a dead starter never holds it (06.115).

use std::fs::{File, TryLockError};
use std::path::Path;
use std::time::Instant;

use crate::error::ServiceError;
use crate::policy::Waits;

/// The start lock, held until dropped.
#[derive(Debug)]
pub struct StartLock {
    _file: File,
}

impl StartLock {
    /// Takes the lock on `path`, waiting until `until` for another starter to release it.
    pub fn take(path: &Path, until: Instant, waits: &Waits) -> Result<StartLock, ServiceError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| ServiceError::state(parent, e))?;
        }
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)
            .map_err(|e| ServiceError::state(path, e))?;
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(StartLock { _file: file }),
                Err(TryLockError::Error(e)) => return Err(ServiceError::state(path, e)),
                Err(TryLockError::WouldBlock) if Instant::now() >= until => {
                    return Err(ServiceError::Locked(path.display().to_string()));
                }
                Err(TryLockError::WouldBlock) => std::thread::sleep(waits.poll),
            }
        }
    }
}
