//! Forge's own state files (spec 12.44): JSON it writes under its state and cache roots and reads back. Each is
//! derived state Forge rebuilds: an absent file is the value's default, and so is one that does not read (a crash
//! cut it short, another Forge wrote it), told once to the debug log. A file is written privately and atomically
//! ([`fs::write_atomic`] with [`Mode::Private`]), and every change of one is made under its lock ([`Lock`]), on the
//! file as it is then, so two processes never lose each other's change.

use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::fs::{self, Lock, LockError, Mode, WriteError};
use crate::world::debug;
use crate::world::home::Home;

/// How long a change of a state file waits for another process's change of it.
pub const STATE_WAIT: Duration = Duration::from_secs(30);

/// A state file could not be changed.
#[derive(Debug, thiserror::Error)]
pub enum StateError {
    /// Its lock could not be taken.
    #[error(transparent)]
    Lock(#[from] LockError),
    /// It could not be written or removed.
    #[error(transparent)]
    Write(#[from] WriteError),
    /// The value does not make JSON.
    #[error("cannot write {}: {source}", path.display())]
    Encode {
        /// The file.
        path: PathBuf,
        /// Why.
        #[source]
        source: serde_json::Error,
    },
}

/// One state file holding a `T` as JSON.
#[derive(Debug, Clone)]
pub struct StateFile<T> {
    path: PathBuf,
    debug: Option<PathBuf>,
    wait: Duration,
    of: PhantomData<fn() -> T>,
}

impl<T: Serialize + DeserializeOwned + Default> StateFile<T> {
    /// The state file at `path` (a path of `home`), its changes waiting up to [`STATE_WAIT`] for each other.
    pub fn new(home: &Home, path: PathBuf) -> StateFile<T> {
        StateFile { path, debug: home.debug_log().map(Path::to_path_buf), wait: STATE_WAIT, of: PhantomData }
    }

    /// The same file, its changes waiting up to `wait` for each other.
    #[must_use]
    pub fn waiting(self, wait: Duration) -> StateFile<T> {
        StateFile { wait, ..self }
    }

    /// Where it is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The value: the default when the file is absent or does not read.
    pub fn read(&self) -> T {
        self.load().0
    }

    /// The value, and whether the file holds it as it is (absent, or read): `false` when it did not read.
    fn load(&self) -> (T, bool) {
        let bytes = match std::fs::read(&self.path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (T::default(), true),
            Err(e) => return (self.unreadable(&e), false),
        };
        match serde_json::from_slice(&bytes) {
            Ok(v) => (v, true),
            Err(e) => (self.unreadable(&e), false),
        }
    }

    fn unreadable(&self, why: &dyn std::fmt::Display) -> T {
        let line = serde_json::json!({"state": self.path.to_string_lossy(), "unreadable": why.to_string()});
        debug::log(self.debug.as_deref(), line);
        T::default()
    }

    fn put(&self, value: &T) -> Result<(), StateError> {
        let bytes =
            serde_json::to_vec(value).map_err(|source| StateError::Encode { path: self.path.clone(), source })?;
        Ok(fs::write_atomic(&self.path, &bytes, Mode::Private)?)
    }

    /// Replaces the value.
    pub fn write(&self, value: &T) -> Result<(), StateError> {
        let _lock = Lock::of(&self.path, self.wait)?;
        self.put(value)
    }

    /// Changes the value as it is now, under the file's lock: re-read, `change`, written back when it changed the
    /// value (or the file did not read); `change`'s answer.
    pub fn update<R>(&self, change: impl FnOnce(&mut T) -> R) -> Result<R, StateError> {
        let _lock = Lock::of(&self.path, self.wait)?;
        let (mut value, as_read) = self.load();
        let before = serde_json::to_vec(&value).ok();
        let answer = change(&mut value);
        if !as_read || serde_json::to_vec(&value).ok() != before {
            self.put(&value)?;
        }
        Ok(answer)
    }

    /// Removes the file and its lock file, for a file nothing uses after (one call's): a process waiting on the lock
    /// then would hold a lock nobody else sees.
    pub fn remove(&self) {
        let lock = Lock::of(&self.path, self.wait);
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_file(Lock::file_of(&self.path));
        drop(lock);
    }

    /// The value, the file removed, under its lock.
    pub fn take(&self) -> Result<T, StateError> {
        let _lock = Lock::of(&self.path, self.wait)?;
        let value = self.read();
        match std::fs::remove_file(&self.path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(StateError::Write(WriteError { path: self.path.clone(), source: e }))
            }
            _ => Ok(value),
        }
    }
}
