//! Getting a pinned Forge release into `<cache>/bin/forge-<version>` (spec 12.31–12.33): `SHA256SUMS`, then this
//! platform's archive, which must match its line; unpacked under the release's lock file.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};

use forge_core::archive::{self, ArchiveError, ArchiveKind};
use forge_core::fs::is_executable;
use forge_core::hash::Sha256Hex;
use forge_core::platform::Platform;
use forge_core::world::World;
use forge_core::world::http::HttpError;

use crate::pin::{NotExact, Pin};

/// The executable inside a release archive.
const RELEASE_BINARY: &str = "claude-forge";

/// The largest `SHA256SUMS` accepted.
const SUMS_LIMIT: u64 = 64 * 1024;

/// The largest release archive accepted.
const ARCHIVE_LIMIT: u64 = 512 * 1024 * 1024;

/// A pinned release could not be installed into the cache.
#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    /// The version handed to the detached download is not exact.
    #[error("{0}")]
    Version(#[from] NotExact),
    /// Forge publishes no release for this platform (spec 12.4).
    #[error("Forge publishes no release for this platform")]
    NoPlatform,
    /// `SHA256SUMS` could not be downloaded.
    #[error("cannot download Forge {version}'s SHA256SUMS: {source}")]
    Sums {
        /// The release.
        version: String,
        /// Why.
        #[source]
        source: HttpError,
    },
    /// `SHA256SUMS` has no line for this platform's archive.
    #[error("Forge {version}'s SHA256SUMS lists no {asset}")]
    NotListed {
        /// The release.
        version: String,
        /// The archive.
        asset: String,
    },
    /// The archive could not be downloaded, or does not match its line.
    #[error("cannot download {asset}: {source}")]
    Archive {
        /// The archive.
        asset: String,
        /// Why (a checksum mismatch included).
        #[source]
        source: HttpError,
    },
    /// The archive could not be unpacked.
    #[error("cannot unpack {asset}: {source}")]
    Unpack {
        /// The archive.
        asset: String,
        /// Why.
        #[source]
        source: ArchiveError,
    },
    /// A file of the cache could not be written, locked or renamed.
    #[error("cannot write {}: {source}", path.display())]
    Io {
        /// The file.
        path: PathBuf,
        /// Why.
        #[source]
        source: io::Error,
    },
}

/// What a download that does not wait for the release's lock did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetched {
    /// The release is in the cache, at this path.
    Installed(PathBuf),
    /// Another download holds the release's lock; nothing was done (spec 12.32).
    Busy,
}

/// Installs `pin` into the cache, waiting for a concurrent download of it; returns the binary's path.
pub(crate) fn download(world: &World, pin: &Pin) -> Result<PathBuf, DownloadError> {
    let release = Release::open(world, pin)?;
    release.lock.lock().map_err(|e| io_error(&release.lock_path, e))?;
    release.fill(world, pin)
}

/// The detached download's own work (spec 12.32): installs `version` unless another download holds its lock.
/// `forge-cli` runs it for the hidden command the launcher starts ([`crate::BACKGROUND_DOWNLOAD`]).
pub fn background_download(world: &World, version: &str) -> Result<Fetched, DownloadError> {
    let pin = Pin::parse(version)?;
    let release = Release::open(world, &pin)?;
    match release.lock.try_lock() {
        Ok(()) => release.fill(world, &pin).map(Fetched::Installed),
        Err(TryLockError::WouldBlock) => Ok(Fetched::Busy),
        Err(TryLockError::Error(e)) => Err(io_error(&release.lock_path, e)),
    }
}

/// One release's place in the writable cache, with its lock file open (not yet locked).
struct Release {
    dest: PathBuf,
    lock_path: PathBuf,
    lock: File,
}

impl Release {
    fn open(world: &World, pin: &Pin) -> Result<Release, DownloadError> {
        let layer = world.home.writable_tool_cache();
        let dest = layer.forge_binary(pin.id());
        let lock_path = layer.forge_lock(pin.id());
        if let Some(dir) = dest.parent() {
            fs::create_dir_all(dir).map_err(|e| io_error(dir, e))?;
        }
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&lock_path)
            .map_err(|e| io_error(&lock_path, e))?;
        Ok(Release { dest, lock_path, lock })
    }

    /// Downloads the release unless a download that held the lock before already did; the lock is held.
    fn fill(self, world: &World, pin: &Pin) -> Result<PathBuf, DownloadError> {
        if !is_executable(&self.dest) {
            fetch_into(world, pin, &self.dest)?;
        }
        drop(self.lock);
        Ok(self.dest)
    }
}

fn fetch_into(world: &World, pin: &Pin, dest: &Path) -> Result<(), DownloadError> {
    let platform = Platform::current().ok_or(DownloadError::NoPlatform)?;
    let base = format!("{}/v{pin}", world.env.download_url());
    let version = pin.to_string();
    let sums = world
        .http
        .get_bytes(&format!("{base}/SHA256SUMS"), SUMS_LIMIT)
        .map_err(|source| DownloadError::Sums { version: version.clone(), source })?;
    let asset = format!("{RELEASE_BINARY}-{pin}-{}.tar.gz", platform.forge_triple());
    let expected = sum_for(&String::from_utf8_lossy(&sums), &asset)
        .ok_or_else(|| DownloadError::NotListed { version, asset: asset.clone() })?;
    let dir = dest.parent().unwrap_or(Path::new("."));
    let archive = tempfile::NamedTempFile::new_in(dir).map_err(|e| io_error(dir, e))?.into_temp_path();
    world
        .http
        .download_verified(&format!("{base}/{asset}"), &archive, ARCHIVE_LIMIT, &expected)
        .map_err(|source| DownloadError::Archive { asset: asset.clone(), source })?;
    let stage = tempfile::TempDir::new_in(dir).map_err(|e| io_error(dir, e))?;
    archive::extract(&archive, ArchiveKind::TarGz, &[RELEASE_BINARY], stage.path())
        .map_err(|source| DownloadError::Unpack { asset, source })?;
    fs::rename(stage.path().join(RELEASE_BINARY), dest).map_err(|e| io_error(dest, e))
}

/// The checksum `SHA256SUMS` gives `asset` (`<hex>  <name>` or `<hex> *<name>`).
fn sum_for(sums: &str, asset: &str) -> Option<Sha256Hex> {
    sums.lines().find_map(|line| {
        let mut it = line.split_whitespace();
        let (hex, name) = (it.next()?, it.next()?);
        if name.trim_start_matches('*') == asset { Sha256Hex::parse(hex).ok() } else { None }
    })
}

fn io_error(path: &Path, source: io::Error) -> DownloadError {
    DownloadError::Io { path: path.to_path_buf(), source }
}
