//! What a declaration's version specifier allows, one reader per notation: npm ranges, PEP 440 specifiers, Poetry
//! and Pipenv constraints. Each gives the lowest version the specifier allows (a dependency's version without a
//! lock, 03.25) and, where it is a range, the range in npm's syntax (06.158). Versions themselves are forge-core's.

pub use forge_core::version::{DepVersion, Version, VersionRange};

/// The lowest version an npm range allows (`^15.1.0` → `15.1.0`, `*` → `0.0.0`); unreadable when it is no range
/// (`workspace:*`, a URL).
pub fn npm_lowest(range: &str) -> DepVersion {
    VersionRange::parse(range).ok().and_then(|r| r.lowest()).into()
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

/// The version a PEP 440 specifier pins or starts from (its first `==`, `===`, `>=` or `~=`): `>=0.110,<1` →
/// `0.110.0`; unreadable without one.
pub fn pep440_lowest(spec: &str) -> DepVersion {
    pep440_clauses(spec)
        .and_then(|cs| cs.into_iter().find(|(op, _)| matches!(*op, "==" | "===" | ">=" | "~=")))
        .map_or(DepVersion::Unreadable, |(_, v)| DepVersion::read(v))
}

/// A PEP 440 specifier as a range in npm's syntax (`>=5` → `>=5.0.0`, `~=1.4` → `>=1.4.0 <2.0.0`, `>=1,<2` →
/// `>=1.0.0 <2.0.0`), `!=` clauses dropped; `None` for an exact pin (`==`, `===`), a wildcard, or what it cannot
/// read.
pub fn pep440_range(spec: &str) -> Option<VersionRange> {
    let mut parts = Vec::new();
    for (op, text) in pep440_clauses(spec)? {
        if text.contains('*') || op == "==" || op == "===" {
            return None;
        }
        if op == "!=" {
            continue;
        }
        let version = Version::read(text)?;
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
        DepVersion::read(s)
    } else {
        pep440_lowest(s)
    }
}
