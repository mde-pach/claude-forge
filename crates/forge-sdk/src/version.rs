//! Dependency versions as pack code reads them from manifests and locks: a version, or the lowest a semver range
//! admits. A version that cannot be read is [`DepVersion::Unknown`], which satisfies every range (spec 03.26). Each
//! ecosystem's own notations (PEP 440, Poetry) are its pack code's.

use std::fmt;

use forge_core::version::{Prerelease, Version, VersionRange};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A dependency's version: the one a lock resolves, else the lowest its declaration admits.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DepVersion {
    /// A version, as semver.
    Known(Version),
    /// No version can be read (`workspace:*`, a URL, a bare name): it satisfies every range (03.26).
    Unknown,
}

impl DepVersion {
    /// `text` as an exact semver version (`1.2.3-rc.1`), else its first `N[.N[.N]]` (`v1.2` → `1.2.0`), else
    /// unknown.
    pub fn coerce(text: &str) -> DepVersion {
        Version::parse(text.trim())
            .ok()
            .or_else(|| Version::coerce(text))
            .map_or(DepVersion::Unknown, DepVersion::Known)
    }

    /// The lowest version an npm range admits (`^15.1.0` → `15.1.0`); unknown when it is not a range.
    pub fn npm_lowest(range: &str) -> DepVersion {
        VersionRange::parse(range).ok().and_then(|r| r.lowest()).map_or(DepVersion::Unknown, DepVersion::Known)
    }

    /// Whether the version is in `range`, pre-releases compared loosely; an unknown version is in every range.
    pub fn satisfies(&self, range: &VersionRange) -> bool {
        match self {
            DepVersion::Known(v) => range.contains(v, Prerelease::Included),
            DepVersion::Unknown => true,
        }
    }
}

impl fmt::Display for DepVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DepVersion::Known(v) => v.fmt(f),
            DepVersion::Unknown => f.write_str("unknown"),
        }
    }
}

/// As JSON: the version's text, or `null` when unknown.
impl Serialize for DepVersion {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            DepVersion::Known(v) => s.serialize_some(&v.to_string()),
            DepVersion::Unknown => s.serialize_none(),
        }
    }
}

impl<'de> Deserialize<'de> for DepVersion {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<DepVersion, D::Error> {
        let text: Option<String> = Option::deserialize(d)?;
        match text {
            Some(t) => Version::parse(&t).map(DepVersion::Known).map_err(serde::de::Error::custom),
            None => Ok(DepVersion::Unknown),
        }
    }
}
