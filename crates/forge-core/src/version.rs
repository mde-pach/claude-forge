//! Versions as Forge reads and compares them (spec 03.25, 03.26, 06 "Version" and "Version range"): one semver
//! [`Version`], read strictly from pack data and Forge's own files and leniently from what a project or a tool
//! writes; one npm-syntax [`VersionRange`]; a dependency's [`DepVersion`]; and the version `forge.lock` pins.

use std::fmt;

use crate::ids::{IdError, ReleaseVersion};
use crate::pattern::{Fixed, fixed};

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

/// A semver version: `MAJOR.MINOR.PATCH`, its pre-release kept, its build ignored. Ordered as semver orders
/// versions: a pre-release sorts below its release.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version(nodejs_semver::Version);

/// An identifier of a pre-release, as semver writes it.
macro_rules! identifier {
    () => {
        r"(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*)"
    };
}

/// Semver 2.0.0's own grammar (semver.org).
static STRICT: Fixed = fixed(concat!(
    r"^(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)(?:-",
    identifier!(),
    r"(?:\.",
    identifier!(),
    r")*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$"
));

/// `v1.2`, `22`, `1.2.3-rc.1`, `0.6.0.post1`: the numbers (two or three of them optional), then a pre-release.
static LENIENT: Fixed =
    fixed(r"^v?(\d{1,16})(?:\.(\d{1,16}))?(?:\.(\d{1,16}))?(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?");

/// The first `x.y` of a tool's output (06 "Version").
static IN_OUTPUT: Fixed = fixed(r"\d+\.\d+");

impl Version {
    /// Reads pack data or a file Forge writes: an exact semver version (`1.2.3`, `1.2.3-rc.1`), nothing else.
    pub fn parse(s: &str) -> Result<Version, VersionError> {
        let exact = STRICT.is_match(s).then(|| nodejs_semver::Version::parse(s).ok()).flatten();
        exact.map(Version).ok_or_else(|| VersionError::Version(s.to_owned()))
    }

    /// Reads what a project or a tool writes (a manifest, a lock): an optional leading `v`, missing numbers as 0
    /// (`22` → `22.0.0`), the pre-release kept, what follows dropped (`1.2.3+build` → `1.2.3`); `None` when it
    /// does not start with a number (`workspace:*`, `^1.2`, a URL). Python's notation has its own reader
    /// (forge-sdk's `pep440_version`).
    pub fn read(text: &str) -> Option<Version> {
        let c = LENIENT.captures(text.trim())?;
        let n = |i: usize| c.get(i).map_or("0", |m| m.as_str());
        let release = format!("{}.{}.{}", n(1), n(2), n(3));
        let pre = c.get(4).and_then(|p| nodejs_semver::Version::parse(format!("{release}-{}", p.as_str())).ok());
        pre.or_else(|| nodejs_semver::Version::parse(&release).ok()).map(Version)
    }

    /// The version a tool reports: the first `x.y` or `x.y.z` of its output, read as [`Version::read`] reads it.
    pub fn first_in(output: &str) -> Option<Version> {
        Version::read(&output[IN_OUTPUT.find(output)?.start()..])
    }

    /// The major number.
    pub fn major(&self) -> u64 {
        self.0.major()
    }

    /// The minor number.
    pub fn minor(&self) -> u64 {
        self.0.minor()
    }

    /// Whether it is a pre-release (`2.0.0-rc.1`).
    pub fn is_prerelease(&self) -> bool {
        self.0.is_prerelease()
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

/// A semver range in npm's syntax (`^1.2`, `>=5 <7`, `1.x || 2.x`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionRange {
    text: String,
    range: nodejs_semver::Range,
}

impl VersionRange {
    /// Parses a range. One with a word that is none (`>=1.0 !=1.5`) is refused, never read without it.
    pub fn parse(s: &str) -> Result<VersionRange, VersionError> {
        let refused = || VersionError::Range(s.to_owned());
        let range = nodejs_semver::Range::parse(s).map_err(|_| refused())?;
        // the parser drops an unknown word that stands beside a known one
        let mut words = s.split_whitespace().filter(|w| !matches!(*w, "-" | "||"));
        let operator = |w: &str| w.chars().all(|c| "<>=~^".contains(c));
        if !words.all(|w| operator(w) || nodejs_semver::Range::parse(w).is_ok()) {
            return Err(refused());
        }
        Ok(VersionRange { text: s.to_owned(), range })
    }

    /// The releases from `from` (every one without it) to before `to` (every later one without it).
    pub fn span(from: Option<&Version>, to: Option<&Version>) -> VersionRange {
        let text = match (from, to) {
            (Some(from), Some(to)) => format!(">={from} <{to}"),
            (Some(from), None) => format!(">={from}"),
            (None, Some(to)) => format!("<{to}"),
            (None, None) => "*".to_owned(),
        };
        VersionRange::parse(&text).expect("versions make a range")
    }

    /// Whether `version` is in the range, by semver order: `1.0.0-rc.1` is in `>=0.9`, `2.0.0-rc.1` is not in
    /// `>=2.0.0`.
    pub fn contains(&self, version: &Version) -> bool {
        self.range.satisfies_with_prerelease(&version.0, true)
    }

    /// The lowest version the range allows (`^14.2.1` → `14.2.1`; `*` and `<5` → `0.0.0`); `None` when it allows
    /// none.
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

/// A dependency's version (03.25, 03.26): the one a lock resolves, else the lowest its declaration allows.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DepVersion {
    /// A version.
    Known(Version),
    /// It cannot be read (`workspace:*`, a URL): it satisfies every range.
    Unreadable,
}

impl DepVersion {
    /// A version a manifest or a lock writes, read as [`Version::read`] reads it.
    pub fn read(text: &str) -> DepVersion {
        Version::read(text).map_or(DepVersion::Unreadable, DepVersion::Known)
    }

    /// Whether it is in `range`; an unreadable version is in every range.
    pub fn satisfies(&self, range: &VersionRange) -> bool {
        match self {
            DepVersion::Known(v) => range.contains(v),
            DepVersion::Unreadable => true,
        }
    }
}

impl From<Option<Version>> for DepVersion {
    fn from(v: Option<Version>) -> DepVersion {
        v.map_or(DepVersion::Unreadable, DepVersion::Known)
    }
}

impl fmt::Display for DepVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DepVersion::Known(v) => v.fmt(f),
            DepVersion::Unreadable => f.write_str("an unreadable version"),
        }
    }
}

/// As JSON: the version's text, or `null` when it cannot be read.
impl serde::Serialize for DepVersion {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            DepVersion::Known(v) => s.serialize_some(v),
            DepVersion::Unreadable => s.serialize_none(),
        }
    }
}

impl<'de> serde::Deserialize<'de> for DepVersion {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<DepVersion, D::Error> {
        Option::<Version>::deserialize(d).map(DepVersion::from)
    }
}

/// Why `forge.lock` pins no version (12.29).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PinError {
    /// It is not TOML, or its `forge` is not a string.
    #[error("{0}")]
    Toml(String),
    /// It has no `forge` key.
    #[error("no forge = \"<version>\" key")]
    Missing,
    /// `forge` holds a version that is not exact.
    #[error("forge = {0}")]
    NotExact(#[source] IdError),
}

/// The shared record's file name, at a project's root.
pub const LOCK_FILE: &str = "forge.lock";

/// What to do about a `forge.lock` that does not read, as the launcher and every command say it (10.55, 12.29).
pub const LOCK_ADVICE: &str = "restore it from git, or delete it and run `claude-forge apply`";

/// The version a `forge.lock`'s text pins: its `forge` key, the lock read as TOML (12.21); of a lock git left in
/// conflict, the newest its two sides pin (12.29).
pub fn lock_pin(lock: &str) -> Result<ReleaseVersion, PinError> {
    let Some(sides) = crate::lines::sides(lock) else { return pin_of(lock) };
    match sides.each_ref().map(|side| pin_of(side)) {
        [Ok(ours), Ok(theirs)] => Ok(if ours.version() < theirs.version() { theirs } else { ours }),
        [Ok(pin), Err(_)] | [Err(_), Ok(pin)] => Ok(pin),
        [Err(e), Err(_)] => Err(e),
    }
}

/// The version a whole lock pins.
fn pin_of(lock: &str) -> Result<ReleaseVersion, PinError> {
    #[derive(serde::Deserialize)]
    struct Lock {
        forge: Option<String>,
    }
    let lock: Lock = toml::from_str(lock).map_err(|e| PinError::Toml(e.message().to_owned()))?;
    ReleaseVersion::parse(&lock.forge.ok_or(PinError::Missing)?).map_err(PinError::NotExact)
}
