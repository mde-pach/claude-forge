//! Installing a pinned release into the tool cache, for Forge's own releases (spec 12.31–12.32) and the tools' pins
//! (06.86–06.88) alike: a lock file per release, the asset downloaded beside its place and checked against its
//! sha256 before anything is extracted, and its executables taken out into a stage directory that the caller renames
//! into place, so the place exists only when complete.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use tempfile::TempDir;

use crate::archive::{self, ArchiveError, ArchiveKind};
use crate::hash::Sha256Hex;
use crate::world::http::{Http, HttpError};

/// The largest release asset downloaded (06.95).
pub const MAX_DOWNLOAD: u64 = 512 * 1024 * 1024;

/// A release could not be fetched.
#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    /// The download failed, or the asset is not the pinned one ([`HttpError::Checksum`]).
    #[error("{0}")]
    Download(HttpError),
    /// The verified asset does not hold the wanted files.
    #[error("{0}")]
    Extract(ArchiveError),
    /// The cache cannot be written.
    #[error("{what}: {source}")]
    Cache {
        /// What failed.
        what: &'static str,
        /// Why.
        #[source]
        source: io::Error,
    },
}

/// The lock file at `path`, created with its directory, open and not yet locked.
pub fn lock_file(path: &Path) -> io::Result<File> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    OpenOptions::new().create(true).truncate(false).write(true).open(path)
}

/// Downloads the asset at `url` beside `place`, checks it against `sha256`, and takes the executables `files` out of
/// it into a new stage directory beside `place` (mode `0777` less the umask, as `create_dir` gives). The caller holds
/// the release's lock and renames what it needs from the stage into place.
pub fn fetch(http: &Http, url: &str, sha256: &Sha256Hex, files: &[&str], place: &Path) -> Result<TempDir, FetchError> {
    let cache = |what| move |source| FetchError::Cache { what, source };
    let dir = place.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir).map_err(cache("cannot create its directory"))?;
    let download = tempfile::NamedTempFile::new_in(dir).map_err(cache("cannot write the download"))?.into_temp_path();
    http.download_verified(url, &download, MAX_DOWNLOAD, sha256).map_err(|e| match e {
        HttpError::Write { source, .. } => cache("cannot write the download")(source),
        other => FetchError::Download(other),
    })?;
    let stage = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o777))
        .tempdir_in(dir)
        .map_err(cache("cannot create its directory"))?;
    archive::extract(&download, ArchiveKind::of(url), files, stage.path()).map_err(FetchError::Extract)?;
    Ok(stage)
}
