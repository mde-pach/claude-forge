//! Python's version notations: PEP 440 specifiers, Poetry and Pipenv constraints, PEP 508 requirement strings and
//! pip's requirements files.

use std::sync::LazyLock;

use forge_core::version::{Version, VersionRange};
use forge_sdk::version::DepVersion;
use regex::Regex;

/// The version a PEP 440 specifier pins or starts from (`==`, `>=`, `~=`, `===`): `>=0.110,<1` → `0.110.0`;
/// unknown without one.
pub(super) fn pep440_lowest(spec: &str) -> DepVersion {
    static PEP440: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?:===|==|>=|~=)\s*([0-9][0-9A-Za-z.]*)").expect("a valid regex"));
    PEP440.captures(spec).map_or(DepVersion::Unknown, |c| DepVersion::coerce(&c[1]))
}

/// A PEP 440 specifier as a range in npm's syntax (`>=5` → `>=5.0.0`, `~=1.4` → `>=1.4.0 <2.0.0`, `>=1,<2` →
/// `>=1.0.0 <2.0.0`), its markers left out and `!=` clauses dropped; `None` for an exact pin (`==`, `===`), a
/// wildcard, or what it cannot read.
pub(super) fn pep440_range(spec: &str) -> Option<VersionRange> {
    let spec = spec.split(';').next().unwrap_or_default().trim();
    let mut parts = Vec::new();
    for clause in spec.split(',').map(str::trim).filter(|c| !c.is_empty()) {
        let op = ["~=", "===", "==", "!=", ">=", "<=", ">", "<"].into_iter().find(|op| clause.starts_with(op))?;
        let text = clause[op.len()..].trim();
        if text.contains('*') || op == "==" || op == "===" {
            return None;
        }
        if op == "!=" {
            continue;
        }
        let version = Version::coerce(text)?;
        match op {
            "~=" => {
                let dots = text.split('.').count();
                let upper = if dots <= 2 {
                    format!("{}.0.0", version.major() + 1)
                } else {
                    format!("{}.{}.0", version.major(), version.minor() + 1)
                };
                parts.push(format!(">={version} <{upper}"));
            }
            _ => parts.push(format!("{op}{version}")),
        }
    }
    if parts.is_empty() {
        return None;
    }
    VersionRange::parse(&parts.join(" ")).ok()
}

/// A Poetry or Pipenv constraint as a range in npm's syntax: `^` and `~` as npm reads them, PEP 440 specifiers as
/// [`pep440_range`] reads them; `None` for `*`, an exact version, or what it cannot read.
pub(super) fn poetry_range(spec: &str) -> Option<VersionRange> {
    let s = spec.trim();
    if (s.starts_with('^') || s.starts_with('~')) && !s.starts_with("~=") {
        VersionRange::parse(s).ok()
    } else if s.is_empty() || s == "*" || s.starts_with(|c: char| c.is_ascii_digit()) {
        None
    } else {
        pep440_range(s)
    }
}

/// A Poetry or Pipenv constraint's lowest version (`^2.0`, `~1.4`, `>=1,<2`, `1.2.3`); `*` is unknown.
pub(super) fn poetry_lowest(spec: &str) -> DepVersion {
    let s = spec.trim();
    if s.is_empty() || s == "*" {
        DepVersion::Unknown
    } else if (s.starts_with('^') || s.starts_with('~')) && !s.starts_with("~=") {
        DepVersion::npm_lowest(s)
    } else if s.starts_with(|c: char| c.is_ascii_digit()) {
        DepVersion::coerce(s)
    } else {
        pep440_lowest(s)
    }
}

/// A PEP 508 requirement: its name as written and its version specifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Requirement {
    /// The distribution's name as written (`FastAPI`).
    pub(super) name: String,
    /// The text after the name and its extras, markers included (`>=0.110 ; python_version>"3"`).
    pub(super) specifier: String,
}

impl Requirement {
    /// Reads a requirement string (`fastapi[all]>=0.110 ; python_version>"3"`); `None` when it names nothing.
    pub(super) fn parse(req: &str) -> Option<Requirement> {
        static REQ: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^\s*([A-Za-z0-9][A-Za-z0-9._-]*)\s*(?:\[[^\]]*\])?\s*(.*)$").expect("a valid regex")
        });
        let c = REQ.captures(req)?;
        Some(Requirement { name: c[1].to_owned(), specifier: c[2].to_owned() })
    }

    /// The lowest version its specifier admits.
    pub(super) fn lowest(&self) -> DepVersion {
        pep440_lowest(&self.specifier)
    }
}

/// A requirements file's requirements, in order: options, includes, editable installs, URLs and comments skipped;
/// `name @ url` keeps its name.
pub(super) fn requirements_lines(text: &str) -> Vec<Requirement> {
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
