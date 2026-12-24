//! Getting a pinned Forge release into `<cache>/bin/forge-<version>` (spec 12.31–12.33): `SHA256SUMS`, then this
//! platform's archive, which must match its line, fetched and unpacked by forge-core's release installer under the
//! release's lock (`<cache>/bin/.forge-<version>.lock`).

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use forge_core::fs::{Lock, LockError, WriteError, is_executable};
use forge_core::hash::Sha256Hex;
use forge_core::ids::ReleaseVersion;
use forge_core::platform::Platform;
use forge_core::release::{self, FetchError};
use forge_core::world::World;
use forge_core::world::http::HttpError;

use crate::note::CannotStart;

/// The largest `SHA256SUMS` accepted.
const SUMS_LIMIT: u64 = 64 * 1024;

/// A pinned release could not be installed into the cache.
#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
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
    /// The latest release's `SHA256SUMS` could not be downloaded, so its version is unknown.
    #[error("cannot find the latest release: {0}")]
    Latest(#[source] HttpError),
    /// The latest release's `SHA256SUMS` lists no archive for this platform.
    #[error("cannot find the latest release: {url} lists no archive for this platform")]
    LatestNotListed {
        /// The `SHA256SUMS`.
        url: String,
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
    /// The release's lock could not be taken.
    #[error(transparent)]
    Lock(#[from] LockError),
    /// A file of the cache could not be written or renamed.
    #[error(transparent)]
    Write(#[from] WriteError),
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
    let dest = world.home.writable_tool_cache().forge_binary(pin);
    let _lock = Lock::of(&dest, release::INSTALL_WAIT)?;
    fill(world, pin, dest)
}

/// The detached download's own work (spec 12.32): installs `version` unless another download holds its lock.
/// `forge-cli` runs it for the hidden command the launcher starts ([`crate::BACKGROUND_DOWNLOAD`]).
pub fn background_download(world: &World, version: &ReleaseVersion) -> Result<Fetched, DownloadError> {
    let dest = world.home.writable_tool_cache().forge_binary(version);
    match Lock::of(&dest, Duration::ZERO) {
        Ok(_lock) => fill(world, version, dest).map(Fetched::Installed),
        Err(LockError::Locked { .. }) => Ok(Fetched::Busy),
        Err(e) => Err(e.into()),
    }
}

/// The latest release's version: the one its `SHA256SUMS` gives this platform's archive (spec 12.36).
pub fn latest_release(world: &World) -> Result<ReleaseVersion, DownloadError> {
    let platform = Platform::current().ok_or(DownloadError::NoPlatform)?;
    let url = format!("{}/SHA256SUMS", world.env.latest_download_url());
    let sums = world.http.get_bytes(&url, SUMS_LIMIT).map_err(DownloadError::Latest)?;
    let (before, after) = archive_name(platform);
    listed(&String::from_utf8_lossy(&sums))
        .find_map(|(_, name)| ReleaseVersion::parse(name.strip_prefix(&before)?.strip_suffix(&after)?).ok())
        .ok_or(DownloadError::LatestNotListed { url })
}

/// What an archive's name holds before and after its version (spec 12 "Archive").
fn archive_name(platform: Platform) -> (String, String) {
    (format!("{}-", forge_core::PROGRAM), format!("-{}.tar.gz", platform.forge_triple()))
}

/// How a program this system can start begins: a script, or an ELF or Mach-O file (one architecture's or several's).
const PROGRAMS: [&[u8]; 5] = [b"#!", b"\x7fELF", b"\xcf\xfa\xed\xfe", b"\xce\xfa\xed\xfe", b"\xca\xfe\xba\xbe"];

/// Why the file at `path` cannot be started, read from its permissions and its first bytes: a shell would take a file
/// that is no program for its own script (spec 12.28). `None` when nothing says so.
pub(crate) fn unusable(path: &Path) -> Option<CannotStart> {
    if !is_executable(path) {
        return Some(CannotStart::NotExecutable);
    }
    let mut start = Vec::new();
    let read = fs::File::open(path).and_then(|file| file.take(4).read_to_end(&mut start));
    let program = read.is_err() || PROGRAMS.iter().any(|magic| start.starts_with(magic));
    (!program).then_some(CannotStart::NoProgram)
}

/// Downloads the release unless a download that held the lock before already did; the caller holds the lock.
fn fill(world: &World, pin: &ReleaseVersion, dest: PathBuf) -> Result<PathBuf, DownloadError> {
    if unusable(&dest).is_none() {
        return Ok(dest);
    }
    let platform = Platform::current().ok_or(DownloadError::NoPlatform)?;
    let base = format!("{}/v{pin}", world.env.download_url());
    let sums = world
        .http
        .get_bytes(&format!("{base}/SHA256SUMS"), SUMS_LIMIT)
        .map_err(|source| DownloadError::Sums { version: pin.clone(), source })?;
    let (before, after) = archive_name(platform);
    let asset = format!("{before}{pin}{after}");
    let expected = listed(&String::from_utf8_lossy(&sums))
        .find(|(_, name)| *name == asset)
        .and_then(|(hex, _)| Sha256Hex::parse(hex).ok())
        .ok_or_else(|| DownloadError::NotListed { version: pin.clone(), asset: asset.clone() })?;
    let stage = release::fetch(&world.http, &format!("{base}/{asset}"), &expected, &[forge_core::PROGRAM], &dest)
        .map_err(|source| DownloadError::Archive { asset, source })?;
    fs::rename(stage.path().join(forge_core::PROGRAM), &dest).map_err(WriteError::at(&dest))?;
    Ok(dest)
}

/// The checksum and the name of each asset `SHA256SUMS` lists (`<hex>  <name>` or `<hex> *<name>`).
fn listed(sums: &str) -> impl Iterator<Item = (&str, &str)> {
    sums.lines().filter_map(|line| {
        let mut words = line.split_whitespace();
        Some((words.next()?, words.next()?.trim_start_matches('*')))
    })
}
