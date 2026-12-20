//! What a declaration's version specifier allows, one reader per notation: npm ranges, PEP 440 specifiers, Poetry
//! and Pipenv constraints. Each gives the lowest version the specifier allows (a dependency's version without a
//! lock, 03.25) and, where it is a range, the range in npm's syntax (06.158). Versions themselves are forge-core's.

use std::sync::LazyLock;

use regex::Regex;

pub use forge_core::version::{DepVersion, Version, VersionRange};

/// The lowest version an npm range allows (`^15.1.0` → `15.1.0`, `*` → `0.0.0`); unreadable when it is no range
/// (`workspace:*`, a URL).
pub fn npm_lowest(range: &str) -> DepVersion {
    VersionRange::lowest_of(range).into()
}

/// A PEP 440 version as Forge orders versions (03.25): its first three release numbers (a missing one 0), a
/// pre-release `aN`, `bN`, `rcN` (and the spellings PEP 440 normalises to them) as `alpha.N`, `beta.N`, `rc.N`, a
/// development release `.devN` as `0.dev.N`, which semver orders below `alpha` as PEP 440 does; a post-release and a
/// local version are their release, and a development release of a pre-release is that pre-release. `None` for what
/// is not a PEP 440 version, or one with an epoch.
pub fn pep440_version(text: &str) -> Option<Version> {
    static PEP440: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?ix)^v?(?:0!)?
            (\d+(?:\.\d+)*)
            (?:[-_.]?(a|alpha|b|beta|rc|c|pre|preview)[-_.]?(\d*))?
            (?:-\d+|[-_.]?(?:post|rev|r)[-_.]?\d*)?
            (?:[-_.]?(dev)[-_.]?(\d*))?
            (?:\+[a-z0-9]+(?:[-_.][a-z0-9]+)*)?$",
        )
        .expect("a valid regex")
    });
    let c = PEP440.captures(text.trim())?;
    let mut numbers = c[1].split('.').map(|n| n.parse::<u64>().ok());
    let mut next = || numbers.next().flatten().unwrap_or(0);
    let release = format!("{}.{}.{}", next(), next(), next());
    let n = |i: usize| c.get(i).map_or("0", |m| if m.as_str().is_empty() { "0" } else { m.as_str() }).parse::<u64>();
    let pre = match (c.get(2).map(|m| m.as_str().to_lowercase()), c.get(4)) {
        (Some(kind), _) => {
            let kind = match kind.as_str() {
                "a" | "alpha" => "alpha",
                "b" | "beta" => "beta",
                _ => "rc",
            };
            Some(format!("{kind}.{}", n(3).ok()?))
        }
        (None, Some(_)) => Some(format!("0.dev.{}", n(5).ok()?)),
        (None, None) => None,
    };
    let text = match pre {
        Some(p) => format!("{release}-{p}"),
        None => release,
    };
    Version::parse(&text).ok()
}

/// The clauses of a PEP 440 specifier, its markers left out: (operator, version text).
fn pep440_clauses(spec: &str) -> Option<Vec<(&'static str, &str)>> {
    let spec = spec.split(';').next().unwrap_or_default().trim().trim_start_matches('(').trim_end_matches(')');
    spec.split(',')
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(|clause| {
            let op = ["~=", "===", "==", "!=", ">=", "<=", ">", "<"].into_iter().find(|op| clause.starts_with(op))?;
            Some((op, clause[op.len()..].trim()))
        })
        .collect()
}

/// The lowest version a PEP 440 specifier allows: its range's lowest (`>=0.110,<1` → `0.110.0`, `<5` →
/// `0.0.0`), else the version it pins (`==1.2.3`); unreadable without either.
pub fn pep440_lowest(spec: &str) -> DepVersion {
    if let Some(range) = pep440_range(spec) {
        return range.lowest().into();
    }
    pep440_clauses(spec)
        .and_then(|cs| cs.into_iter().find(|(op, _)| matches!(*op, "==" | "===")))
        .and_then(|(_, v)| pep440_version(v))
        .into()
}

/// A version a Python manifest or lock writes, read as [`pep440_version`] reads it.
pub fn pep440_dep(text: &str) -> DepVersion {
    pep440_version(text).into()
}

/// A PEP 440 specifier as a range in npm's syntax (`>=5` → `>=5.0.0`, `~=1.4` → `>=1.4.0 <2.0.0`, `>=1,<2` →
/// `>=1.0.0 <2.0.0`, `==1.2.*` → `1.2.x`), `!=` clauses dropped; `None` for an exact pin (`==`, `===`), another
/// wildcard, or what it cannot read.
pub fn pep440_range(spec: &str) -> Option<VersionRange> {
    let mut parts = Vec::new();
    for (op, text) in pep440_clauses(spec)? {
        if op == "!=" {
            continue;
        }
        if let Some(prefix) = text.strip_suffix(".*").filter(|_| op == "==") {
            parts.push(format!("{prefix}.x"));
            continue;
        }
        if text.contains('*') || op == "==" || op == "===" {
            return None;
        }
        let version = pep440_version(text)?;
        match op {
            "~=" => {
                let upper = if text.split('.').count() <= 2 {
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

/// Whether a Poetry or Pipenv constraint is written as npm writes a range (`*`, `^2.0`, `~1.4`, not PEP 440's
/// `~=`).
fn npm_like(constraint: &str) -> bool {
    constraint == "*" || ((constraint.starts_with('^') || constraint.starts_with('~')) && !constraint.starts_with("~="))
}

/// A Poetry or Pipenv constraint as a range in npm's syntax: `*`, `^` and `~` as npm reads them, PEP 440
/// specifiers as [`pep440_range`] reads them; `None` for an exact version, or what it cannot read.
pub fn poetry_range(constraint: &str) -> Option<VersionRange> {
    let s = constraint.trim();
    if npm_like(s) {
        VersionRange::parse(s).ok()
    } else if s.is_empty() || s.starts_with(|c: char| c.is_ascii_digit()) {
        None
    } else {
        pep440_range(s)
    }
}

/// The lowest version a Poetry or Pipenv constraint allows (`*` → `0.0.0`, `^2.0`, `~1.4`, `>=1,<2`, `1.2.3`).
pub fn poetry_lowest(constraint: &str) -> DepVersion {
    let s = constraint.trim();
    if npm_like(s) {
        npm_lowest(s)
    } else if s.starts_with(|c: char| c.is_ascii_digit()) {
        pep440_dep(s)
    } else {
        pep440_lowest(s)
    }
}
