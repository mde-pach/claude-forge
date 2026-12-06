//! Getting a pinned Forge release into `<cache>/bin/forge-<version>` (spec 12.31–12.33): `SHA256SUMS`, then this
//! platform's archive, which must match its line, fetched and unpacked by forge-core's release installer under the
//! release's lock file.

use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};

use forge_core::fs::is_executable;
use forge_core::hash::Sha256Hex;
use forge_core::ids::{IdError, ReleaseVersion};
use forge_core::platform::Platform;
use forge_core::release::{self, FetchError};
use forge_core::world::World;
use forge_core::world::http::HttpError;

/// The executable inside a release archive.
const RELEASE_BINARY: &str = "claude-forge";

/// The largest `SHA256SUMS` accepted.
const SUMS_LIMIT: u64 = 64 * 1024;

/// A pinned release could not be installed into the cache.
#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    /// The version handed to the detached download is not exact.
    #[error("{0}")]
    Version(#[from] IdError),
    /// Forge publishes no release for this platform (spec 12.4).
    #[error("Forge publishes no release for this platform")]
    NoPlatform,
    /// `SHA256SUMS` could not be downloaded.
    #[error("cannot download Forge {version}'s SHA256SUMS: {source}")]
    Sums {
        /// The release.
        version: ReleaseVersion,
        /// Why.
        #[source]
        source: HttpError,
    },
    /// `SHA256SUMS` has no line for this platform's archive.
    #[error("Forge {version}'s SHA256SUMS lists no {asset}")]
    NotListed {
        /// The release.
        version: ReleaseVersion,
        /// The archive.
        asset: String,
    },
    /// The archive could not be downloaded, does not match its line, or could not be unpacked.
    #[error("cannot install {asset}: {source}")]
    Archive {
        /// The archive.
        asset: String,
        /// Why (a checksum mismatch included).
        #[source]
        source: FetchError,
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
pub(crate) fn download(world: &World, pin: &ReleaseVersion) -> Result<PathBuf, DownloadError> {
    let (dest, lock) = open(world, pin)?;
    lock.lock().map_err(|e| io_error(&dest, e))?;
    fill(world, pin, dest)
}

/// The detached download's own work (spec 12.32): installs `version` unless another download holds its lock.
/// `forge-cli` runs it for the hidden command the launcher starts ([`crate::BACKGROUND_DOWNLOAD`]).
pub fn background_download(world: &World, version: &str) -> Result<Fetched, DownloadError> {
    let pin = ReleaseVersion::parse(version)?;
    let (dest, lock) = open(world, &pin)?;
    match lock.try_lock() {
        Ok(()) => fill(world, &pin, dest).map(Fetched::Installed),
        Err(TryLockError::WouldBlock) => Ok(Fetched::Busy),
        Err(TryLockError::Error(e)) => Err(io_error(&dest, e)),
    }
}

/// The release's place in the writable cache, and its lock file open (not yet locked).
fn open(world: &World, pin: &ReleaseVersion) -> Result<(PathBuf, File), DownloadError> {
    let layer = world.home.writable_tool_cache();
    let lock_path = layer.forge_lock(pin);
    let lock = release::lock_file(&lock_path).map_err(|e| io_error(&lock_path, e))?;
    Ok((layer.forge_binary(pin), lock))
}

/// Downloads the release unless a download that held the lock before already did; the caller holds the lock.
fn fill(world: &World, pin: &ReleaseVersion, dest: PathBuf) -> Result<PathBuf, DownloadError> {
    if is_executable(&dest) {
        return Ok(dest);
    }
    let platform = Platform::current().ok_or(DownloadError::NoPlatform)?;
    let base = format!("{}/v{pin}", world.env.download_url());
    let sums = world
        .http
        .get_bytes(&format!("{base}/SHA256SUMS"), SUMS_LIMIT)
        .map_err(|source| DownloadError::Sums { version: pin.clone(), source })?;
    let asset = format!("{RELEASE_BINARY}-{pin}-{}.tar.gz", platform.forge_triple());
    let expected = sum_for(&String::from_utf8_lossy(&sums), &asset)
        .ok_or_else(|| DownloadError::NotListed { version: pin.clone(), asset: asset.clone() })?;
    let stage = release::fetch(&world.http, &format!("{base}/{asset}"), &expected, &[RELEASE_BINARY], &dest)
        .map_err(|source| DownloadError::Archive { asset, source })?;
    fs::rename(stage.path().join(RELEASE_BINARY), &dest).map_err(|e| io_error(&dest, e))?;
    Ok(dest)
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
