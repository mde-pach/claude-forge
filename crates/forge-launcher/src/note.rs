//! What the launcher tells the person when the command runs in this process although the lock pins another version
//! (spec 12.26–12.29). The running command records it like its own notes; the SessionStart hook also shows it as
//! its `systemMessage` (spec 09.30).

use std::fmt;
use std::path::PathBuf;

use forge_core::output::{Note, NoteKind};
use forge_core::version::LOCK_ADVICE;
use forge_core::world::proc::ProcError;

use crate::download::DownloadError;
use forge_core::ids::ReleaseVersion;

use crate::pin::LockError;

/// Why the installed version ran instead of the pinned one.
#[derive(Debug)]
pub enum LauncherNote {
    /// The pinned release is not in the cache (spec 12.26).
    NotDownloaded {
        /// The pinned version.
        pinned: ReleaseVersion,
        /// The version that ran.
        running: &'static ReleaseVersion,
        /// What became of the download.
        download: Download,
    },
    /// The cached binary for the pin reports another version (spec 12.27).
    CachedReportsOther {
        /// The pinned version.
        pinned: ReleaseVersion,
        /// The version the cached binary is.
        running: &'static ReleaseVersion,
    },
    /// The cached binary could not be started (spec 12.28).
    CannotStart {
        /// The cached binary.
        path: PathBuf,
        /// Why.
        error: CannotStart,
    },
    /// The lock's pin cannot be read (spec 12.29).
    BadLock(LockError),
}

/// Why the cached binary could not be started.
#[derive(Debug, thiserror::Error)]
pub enum CannotStart {
    /// The system refused.
    #[error("{0}")]
    Refused(#[from] ProcError),
    /// Its permissions do not let it run.
    #[error("it is not executable")]
    NotExecutable,
    /// It is not a program: a download cut short, or a damaged file.
    #[error("it is not a program")]
    NoProgram,
}

/// What became of the pinned release's download.
#[derive(Debug)]
pub enum Download {
    /// A detached download was started.
    InBackground,
    /// No download happened.
    NotDone(NoDownload),
}

/// Why no download happened.
#[derive(Debug, thiserror::Error)]
pub enum NoDownload {
    /// `FORGE_NO_DOWNLOAD` is set (spec 12.34).
    #[error("downloads are turned off")]
    TurnedOff,
    /// This command never downloads (spec 12.25).
    #[error("only `{} apply` and the session start download it", forge_core::PROGRAM)]
    NotThisCommand,
    /// The download failed.
    #[error("{0}")]
    Failed(#[from] DownloadError),
    /// This executable's path, needed to start the detached download, is unknown.
    #[error("cannot find this executable")]
    NoExecutable,
    /// The detached download could not be started.
    #[error("cannot start the background download: {0}")]
    NotStarted(ProcError),
}

impl LauncherNote {
    /// The note's kind (spec 11 "Note kinds").
    pub fn kind(&self) -> NoteKind {
        match self {
            LauncherNote::NotDownloaded { .. } | LauncherNote::CannotStart { .. } => NoteKind::Machine,
            LauncherNote::CachedReportsOther { .. } | LauncherNote::BadLock(_) => NoteKind::Config,
        }
    }

    /// Why the pinned release did not run, after its name in a sentence.
    pub(crate) fn cause(&self) -> String {
        match self {
            LauncherNote::NotDownloaded { download: Download::InBackground, .. } => {
                "which is being downloaded".to_owned()
            }
            LauncherNote::NotDownloaded { download: Download::NotDone(why), .. } => {
                format!("which is not downloaded: {why}")
            }
            LauncherNote::CachedReportsOther { running, .. } => {
                format!("whose cached binary reports version {running}")
            }
            LauncherNote::CannotStart { path, error } => {
                format!("whose cached binary {} cannot start: {error}", path.display())
            }
            LauncherNote::BadLock(error) => format!("which cannot be read: {error}"),
        }
    }

    /// The note as Forge records it.
    pub fn to_note(&self) -> Note {
        Note::new(self.kind(), self.to_string())
    }
}

impl fmt::Display for LauncherNote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LauncherNote::NotDownloaded { pinned, running, download } => {
                write!(
                    f,
                    "This project pins Forge {pinned}, which is not downloaded yet, so Forge {running} ran instead."
                )?;
                match download {
                    Download::InBackground => write!(f, " Forge {pinned} is downloading in the background.")?,
                    Download::NotDone(why) => write!(f, " The download did not happen: {why}.")?,
                }
                write!(f, " Run `{} apply` to get it now.", forge_core::PROGRAM)
            }
            LauncherNote::CachedReportsOther { pinned, running } => write!(
                f,
                "The cached Forge {pinned} binary reports version {running}, so it ran as {running}. Delete it and run \
                 `{} apply` to download it again.",
                forge_core::PROGRAM
            ),
            LauncherNote::CannotStart { path, error } => write!(
                f,
                "Could not start the cached Forge binary {} ({error}), so the installed version ran instead. Run \
                 `{} apply` to get it again.",
                path.display(),
                forge_core::PROGRAM
            ),
            LauncherNote::BadLock(error) => {
                write!(f, "{error}; {LOCK_ADVICE}. The installed Forge version ran instead.")
            }
        }
    }
}
