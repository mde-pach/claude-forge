//! Dependency versions as pack code reads them from manifests and locks: the version a declaration admits first
//! (npm ranges, PEP 440 specifiers, Poetry and Pipenv constraints), PEP 508 requirement strings, and requirements
//! files. A version that cannot be read is [`DepVersion::Unknown`], which satisfies every range (spec 03.26).

use std::fmt;
use std::sync::LazyLock;

use forge_core::version::{Prerelease, Version, VersionRange};
use regex::Regex;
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

    /// The version a PEP 440 specifier pins or starts from (`==`, `>=`, `~=`, `===`): `>=0.110,<1` → `0.110.0`;
    /// unknown without one.
    pub fn pep440_lowest(spec: &str) -> DepVersion {
        static PEP440: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?:===|==|>=|~=)\s*([0-9][0-9A-Za-z.]*)").expect("a valid regex"));
        PEP440.captures(spec).map_or(DepVersion::Unknown, |c| DepVersion::coerce(&c[1]))
    }

    /// A Poetry or Pipenv constraint's lowest version (`^2.0`, `~1.4`, `>=1,<2`, `1.2.3`); `*` is unknown.
    pub fn poetry_lowest(spec: &str) -> DepVersion {
        let s = spec.trim();
        if s.is_empty() || s == "*" {
            DepVersion::Unknown
        } else if (s.starts_with('^') || s.starts_with('~')) && !s.starts_with("~=") {
            DepVersion::npm_lowest(s)
        } else if s.starts_with(|c: char| c.is_ascii_digit()) {
            DepVersion::coerce(s)
        } else {
            DepVersion::pep440_lowest(s)
        }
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

/// A PEP 508 requirement: its name as written and its version specifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requirement {
    /// The distribution's name as written (`FastAPI`).
    pub name: String,
    /// The text after the name and its extras, markers included (`>=0.110 ; python_version>"3"`).
    pub specifier: String,
}

impl Requirement {
    /// Reads a requirement string (`fastapi[all]>=0.110 ; python_version>"3"`); `None` when it names nothing.
    pub fn parse(req: &str) -> Option<Requirement> {
        static REQ: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^\s*([A-Za-z0-9][A-Za-z0-9._-]*)\s*(?:\[[^\]]*\])?\s*(.*)$").expect("a valid regex")
        });
        let c = REQ.captures(req)?;
        Some(Requirement { name: c[1].to_owned(), specifier: c[2].to_owned() })
    }

    /// The lowest version its specifier admits.
    pub fn lowest(&self) -> DepVersion {
        DepVersion::pep440_lowest(&self.specifier)
    }
}

/// A requirements file's requirements, in order: options, includes, editable installs, URLs and comments skipped;
/// `name @ url` keeps its name.
pub fn requirements_lines(text: &str) -> Vec<Requirement> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let line = raw.find(" #").map_or(raw, |i| &raw[..i]).trim();
        let line = line.split(';').next().unwrap_or("");
        let line = line.split(" @ ").next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('-') || line.contains("://") {
            continue;
        }
        out.extend(Requirement::parse(line));
    }
    out
}

/// Whether a requirements-file line is a package entry without an exact version: a bare name or a range
/// (`requests`, `django>=5.0`). Pinned entries (`name==1.2.3`), URLs, options, comments and blank lines are not.
pub fn unpinned_requirement(line: &str) -> bool {
    static UNPINNED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^\s*[A-Za-z0-9][A-Za-z0-9._-]*(\[[^\]]*\])?\s*($|[;#<>!~])").expect("a valid regex")
    });
    UNPINNED.is_match(line)
}

/// How a requirements file pins its package entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pinning {
    /// It has no package entry (only options, comments, includes).
    NoEntries,
    /// Every entry has an exact version.
    AllPinned,
    /// An entry is a bare name or a range.
    SomeUnpinned,
}

/// How the requirements file `text` pins its entries.
pub fn requirements_pinning(text: &str) -> Pinning {
    let mut entries =
        text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with('-')).peekable();
    if entries.peek().is_none() {
        Pinning::NoEntries
    } else if entries.any(unpinned_requirement) {
        Pinning::SomeUnpinned
    } else {
        Pinning::AllPinned
    }
}
