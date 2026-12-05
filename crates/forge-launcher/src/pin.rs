//! The one field of the shared record the launcher reads: `forge = "<version>"`, the lock's first key (spec 12.21).
//!
//! This is deliberately not `forge-apply`'s record reader: the launcher runs before every hook, so it reads the
//! lines up to the first key and stops, and it must keep working whatever the rest of the record becomes.

use std::cmp::Ordering;
use std::fmt;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

use forge_core::ids::ReleaseVersion;
use forge_core::version::Version;

/// The shared record's file name.
const LOCK_FILE: &str = "forge.lock";

/// The pinned key.
const PIN_KEY: &str = "forge";

/// An exact Forge version (`MAJOR.MINOR.PATCH[-pre][+build]`), safe as a path component under the cache root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    id: ReleaseVersion,
    version: Version,
}

impl Pin {
    /// Parses an exact version; anything looser (a range, a `v` prefix, a missing part) is refused.
    pub fn parse(text: &str) -> Result<Pin, NotExact> {
        let not_exact = || NotExact(text.to_owned());
        if !is_exact_semver(text) {
            return Err(not_exact());
        }
        let id = ReleaseVersion::parse(text).map_err(|_| not_exact())?;
        let version = Version::parse(text).map_err(|_| not_exact())?;
        Ok(Pin { id, version })
    }

    /// The version as a path component (`bin/forge-<version>`).
    pub fn id(&self) -> &ReleaseVersion {
        &self.id
    }

    /// The version as written.
    pub fn as_str(&self) -> &str {
        self.id.as_str()
    }

    /// Semver precedence against another version (build metadata ignored).
    pub fn cmp_version(&self, other: &Pin) -> Ordering {
        self.version.cmp(&other.version)
    }
}

impl fmt::Display for Pin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id.as_str())
    }
}

/// A version that is not exact.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0:?} is not an exact version like \"1.2.3\"")]
pub struct NotExact(pub String);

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
    /// The first key is not `forge = "<version>"`.
    #[error("{}: line {line}: the first key must be forge = \"<version>\"", path.display())]
    NoPin {
        /// The lock.
        path: PathBuf,
        /// The 1-based line of the offending text (one past the end when the file has no key).
        line: usize,
    },
    /// `forge` holds a version that is not exact.
    #[error("{}: forge = {source}", path.display())]
    NotExact {
        /// The lock.
        path: PathBuf,
        /// The value.
        #[source]
        source: NotExact,
    },
}

/// What the repository's lock says about the Forge version to run.
#[derive(Debug)]
pub enum LockState {
    /// No Forge repository here, or one without `forge.lock`: nothing is pinned (spec 12.20, 12.22).
    Unpinned,
    /// The lock pins this version.
    Pins(Pin),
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

/// Reads the pin of the lock at `path`: blank and comment lines, then `forge = "<version>"`.
fn read_pin(path: &Path) -> Result<Pin, LockError> {
    let io_err = |source| LockError::Io { path: path.to_path_buf(), source };
    let reader = BufReader::new(File::open(path).map_err(io_err)?);
    let mut line_no = 0;
    for line in reader.lines() {
        let line = line.map_err(io_err)?;
        line_no += 1;
        let text = line.strip_prefix('\u{feff}').unwrap_or(&line).trim();
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        let value = pin_value(text).ok_or_else(|| LockError::NoPin { path: path.to_path_buf(), line: line_no })?;
        return Pin::parse(value).map_err(|source| LockError::NotExact { path: path.to_path_buf(), source });
    }
    Err(LockError::NoPin { path: path.to_path_buf(), line: line_no + 1 })
}

/// The string of `forge = "<v>"` or `forge = '<v>'`, with an optional trailing comment.
fn pin_value(line: &str) -> Option<&str> {
    let rest = line.strip_prefix(PIN_KEY)?.trim_start().strip_prefix('=')?.trim_start();
    let quote = rest.chars().next().filter(|q| matches!(q, '"' | '\''))?;
    let (value, after) = rest[1..].split_once(quote)?;
    let after = after.trim_start();
    (after.is_empty() || after.starts_with('#')).then_some(value)
}

/// `MAJOR.MINOR.PATCH[-pre][+build]` with numbers without leading zeros (semver 2.0.0).
fn is_exact_semver(v: &str) -> bool {
    let (rest, build) = match v.split_once('+') {
        Some((r, b)) => (r, Some(b)),
        None => (v, None),
    };
    let (core, pre) = match rest.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (rest, None),
    };
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) && (s == "0" || !s.starts_with('0'));
    let ident = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|p| number(p))
        && pre.is_none_or(|p| p.split('.').all(|i| ident(i) && (!i.bytes().all(|b| b.is_ascii_digit()) || number(i))))
        && build.is_none_or(|b| b.split('.').all(ident))
}
