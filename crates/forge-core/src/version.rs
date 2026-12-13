//! Versions as Forge compares them: semver versions and npm-syntax semver ranges (a pack's `version` ranges, tool
//! release ranges, Forge's own pins). Any version text is first *coerced* to semver (`v1.2` → `1.2.0`).
//!
//! What an ecosystem's own specifiers mean (PEP 440, Poetry constraints) is that ecosystem's pack code, which turns
//! each into the version it admits first; it is not decided here.

use std::cmp::Ordering;
use std::fmt;

/// Text that is not a version or a range.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VersionError {
    /// Not a semver version.
    #[error("not a version: {0:?}")]
    Version(String),
    /// Not a semver range.
    #[error("not a version range: {0:?}")]
    Range(String),
}

/// A semver version.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version(nodejs_semver::Version);

impl Version {
    /// Parses an exact semver version (`1.2.3`, `1.2.3-rc.1+b5`).
    pub fn parse(s: &str) -> Result<Version, VersionError> {
        nodejs_semver::Version::parse(s).map(Version).map_err(|_| VersionError::Version(s.to_owned()))
    }

    /// The first `N[.N[.N]]` in `text` as a version (`v1.2` → `1.2.0`, `ruff 0.4.1` → `0.4.1`), `None` without a
    /// number; pre-release and build parts are dropped (node-semver's `coerce`).
    pub fn coerce(text: &str) -> Option<Version> {
        let b = text.as_bytes();
        let start = b.iter().position(u8::is_ascii_digit)?;
        let mut parts: Vec<u64> = Vec::with_capacity(3);
        let mut i = start;
        while parts.len() < 3 {
            let from = i;
            while i < b.len() && b[i].is_ascii_digit() && i - from < 16 {
                i += 1;
            }
            parts.push(text[from..i].parse().ok()?);
            if parts.len() < 3 && i + 1 < b.len() && b[i] == b'.' && b[i + 1].is_ascii_digit() {
                i += 1;
            } else {
                break;
            }
        }
        parts.resize(3, 0);
        Version::parse(&format!("{}.{}.{}", parts[0], parts[1], parts[2])).ok()
    }

    /// The major number.
    pub fn major(&self) -> u64 {
        self.0.major()
    }

    /// The minor number.
    pub fn minor(&self) -> u64 {
        self.0.minor()
    }
}

/// Written as its text (`1.2.3`).
impl serde::Serialize for Version {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for Version {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Version, D::Error> {
        let s = String::deserialize(d)?;
        Version::parse(&s).map_err(serde::de::Error::custom)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Whether a range admits pre-release versions outside its own pre-release tuples.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prerelease {
    /// `4.0.0-beta.1` is in `>=4.0.0-0` and in `>=3` (a declared dependency's version, compared loosely).
    Included,
    /// Strict semver: `4.0.0-beta.1` is not in `>=3`.
    Excluded,
}

/// A semver range in npm's syntax (`^1.2`, `>=5 <7`, `1.x || 2.x`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionRange {
    text: String,
    range: nodejs_semver::Range,
}

impl VersionRange {
    /// Parses a range.
    pub fn parse(s: &str) -> Result<VersionRange, VersionError> {
        let range = nodejs_semver::Range::parse(s).map_err(|_| VersionError::Range(s.to_owned()))?;
        Ok(VersionRange { text: s.to_owned(), range })
    }

    /// Whether `version` is in the range.
    pub fn contains(&self, version: &Version, prerelease: Prerelease) -> bool {
        match prerelease {
            Prerelease::Included => self.range.satisfies_with_prerelease(&version.0, true),
            Prerelease::Excluded => self.range.satisfies(&version.0),
        }
    }

    /// The lowest version the range admits (`^14.2.1` → `14.2.1`, `*` → `0.0.0`).
    pub fn lowest(&self) -> Option<Version> {
        self.range.min_version().map(Version)
    }

    /// Whether every version in the range is in `other`; conservative where `other` is a union (`1.x || 3.x`): a
    /// range covered only by the union's parts together counts as not within.
    pub fn within(&self, other: &VersionRange) -> bool {
        self.range.difference(&other.range).is_none()
    }

    /// Whether some version is in both ranges.
    pub fn allows_any(&self, other: &VersionRange) -> bool {
        self.range.allows_any(&other.range)
    }

    /// The range as written.
    pub fn as_str(&self) -> &str {
        &self.text
    }
}

/// A range is written as its text.
impl serde::Serialize for VersionRange {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.text)
    }
}

impl<'de> serde::Deserialize<'de> for VersionRange {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        VersionRange::parse(&text).map_err(serde::de::Error::custom)
    }
}

impl fmt::Display for VersionRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// Compares two dotted version texts on their first three numbers (`1.10.0` > `1.9.3`), a missing or non-numeric
/// part counting as 0; for versions that are not semver.
pub fn compare_dotted(a: &str, b: &str) -> Ordering {
    let parts = |s: &str| -> [u64; 3] {
        let mut out = [0; 3];
        for (slot, p) in out.iter_mut().zip(s.split('.')) {
            let digits: String = p.chars().take_while(char::is_ascii_digit).collect();
            *slot = digits.parse().unwrap_or(0);
        }
        out
    };
    parts(a).cmp(&parts(b))
}
