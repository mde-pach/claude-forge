//! What a declaration's version specifier allows, one reader per notation: npm ranges, PEP 440 specifiers (in PEP 508
//! requirements and pip's requirements files), Poetry and Pipenv constraints; and PEP 503 names. Each reader gives the
//! lowest version the specifier allows (a dependency's version without a lock, 03.25) and, where it is a range, the
//! range in npm's syntax (06.158). Versions themselves are forge-core's.

use forge_core::pattern::{Fixed, fixed};

pub use forge_core::version::{DepVersion, Version, VersionRange};

/// The range an npm declaration allows; an alias (`npm:other@^6.0.2`, `npm:^6.0.2`) that of the package it names.
/// `None` when it is no range (`workspace:*`, a URL).
pub fn npm_range(declared: &str) -> Option<VersionRange> {
    let declared = declared.trim();
    let range = declared.strip_prefix("npm:").map_or(declared, |alias| match alias.rfind('@') {
        // `@` first is a scope's: the alias says no version
        Some(at) if at > 0 => &alias[at + 1..],
        _ => alias,
    });
    VersionRange::parse(range).ok()
}

/// The lowest version an npm declaration allows (`^15.1.0` → `15.1.0`, `*` → `0.0.0`); unreadable when it is no range.
pub fn npm_lowest(declared: &str) -> DepVersion {
    npm_range(declared).and_then(|range| range.lowest()).into()
}

/// A PEP 440 version as Forge orders versions (03.25): its first three release numbers (a missing one 0), a
/// pre-release `aN`, `bN`, `rcN` (and the spellings PEP 440 normalises to them) as `alpha.N`, `beta.N`, `rc.N`, a
/// development release `.devN` as `0.dev.N`, which semver orders below `alpha` as PEP 440 does; a post-release and a
/// local version are their release, and a development release of a pre-release is that pre-release. `None` for what
/// is not a PEP 440 version, or one with an epoch.
pub fn pep440_version(text: &str) -> Option<Version> {
    static PEP440: Fixed = fixed(
        r"(?ix)^v?(?:0!)?
            (\d+(?:\.\d+)*)
            (?:[-_.]?(a|alpha|b|beta|rc|c|pre|preview)[-_.]?(\d*))?
            (?:-\d+|[-_.]?(?:post|rev|r)[-_.]?\d*)?
            (?:[-_.]?(dev)[-_.]?(\d*))?
            (?:\+[a-z0-9]+(?:[-_.][a-z0-9]+)*)?$",
    );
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

/// A Python distribution's name as PEP 503 compares it: lower case, each run of `-`, `_` and `.` one `-`.
pub fn pep503(name: &str) -> String {
    static RUN: Fixed = fixed(r"[-_.]+");
    RUN.replace_all(&name.to_lowercase(), "-").into_owned()
}

/// A PEP 508 requirement: its name as written and what it asks of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requirement {
    /// The distribution's name as written (`FastAPI`).
    pub name: String,
    /// Its extras as written, brackets included (`[all]`); empty without.
    pub extras: String,
    /// The text after the name and its extras, markers included (`>=0.110 ; python_version>"3"`, `@ https://…`).
    pub specifier: String,
}

impl Requirement {
    /// Reads a requirement string (`fastapi[all]>=0.110 ; python_version>"3"`); `None` when it names nothing.
    pub fn parse(req: &str) -> Option<Requirement> {
        static REQ: Fixed = fixed(r"^\s*([A-Za-z0-9][A-Za-z0-9._-]*)\s*(\[[^\]]*\])?\s*(.*)$");
        let c = REQ.captures(req)?;
        let extras = c.get(2).map_or("", |m| m.as_str()).to_owned();
        Some(Requirement { name: c[1].to_owned(), extras, specifier: c[3].to_owned() })
    }

    /// Reads a requirements file's line: `None` for a blank line, a comment, an option, an include, an editable
    /// install, a path or a URL without a name.
    pub fn of_line(line: &str) -> Option<Requirement> {
        let line = line.find(" #").map_or(line, |i| &line[..i]).trim();
        let r = Requirement::parse(line)?;
        // what follows a name is a specifier, a marker, options or `@ <url>`: anything else is a path or a URL
        let follows = r.specifier.is_empty() || r.specifier.starts_with(['=', '<', '>', '!', '~', ';', '@', '(', '-']);
        follows.then_some(r)
    }

    /// Whether it names its source (`name @ https://…`), not a version.
    pub fn is_direct(&self) -> bool {
        self.specifier.starts_with('@')
    }

    /// Whether it pins an exact version (`==1.2.3`, `===1.2.3`).
    pub fn is_pinned(&self) -> bool {
        pep440_clauses(&self.specifier)
            .is_some_and(|cs| cs.iter().any(|(op, v)| matches!(*op, "==" | "===") && !v.contains('*')))
    }

    /// The lowest version its specifier allows.
    pub fn lowest(&self) -> DepVersion {
        pep440_lowest(&self.specifier)
    }
}

/// A requirements file's requirements, in order.
pub fn requirements_lines(text: &str) -> Vec<Requirement> {
    text.lines().filter_map(Requirement::of_line).collect()
}
