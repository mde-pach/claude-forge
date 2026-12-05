//! Versions as Forge compares them: every declared or locked version becomes semver, and a
//! pack's `version` is a semver range (npm's syntax) checked against it. What an ecosystem's own
//! specifiers mean (PEP 440, Poetry constraints, npm ranges) is its pack's code
//! (`forge-ecosystems`), which turns each into the lowest version it admits with these.

use std::sync::LazyLock;

use nodejs_semver::{Range, Version};
use regex::Regex;

static COERCE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d{1,16})(?:\.(\d{1,16}))?(?:\.(\d{1,16}))?").expect("regex"));

/// A version string as semver (`v1.2` → `1.2.0`); `""` when it has no number (node-semver's `coerce`).
pub fn coerce(v: &str) -> String {
    let Some(c) = COERCE.captures(v) else {
        return String::new();
    };
    let n = |i: usize| {
        c.get(i)
            .map(|m| m.as_str().trim_start_matches('0'))
            .map(|s| if s.is_empty() { "0" } else { s })
            .unwrap_or("0")
            .to_string()
    };
    format!("{}.{}.{}", n(1), n(2), n(3))
}

/// The lowest version a semver range admits (`""` when it is not one: `workspace:*`, a URL).
pub fn lowest(range: &str) -> String {
    Range::parse(range)
        .ok()
        .and_then(|r| r.min_version())
        .map(|v| v.to_string())
        .unwrap_or_default()
}

/// Whether a declared version is in `range`; an unknown version (`""`, `workspace:*`, a git URL) is accepted.
pub fn satisfies(version: &str, range: Option<&str>) -> bool {
    let Some(range) = range.filter(|r| !r.is_empty()) else {
        return true;
    };
    let v = coerce(version);
    if v.is_empty() {
        return true;
    }
    match (Version::parse(&v), Range::parse(range)) {
        (Ok(v), Ok(r)) => r.satisfies_with_prerelease(&v, true),
        _ => false,
    }
}

/// Whether `version` (semver) is in the semver `range`; one that does not parse is not.
pub fn in_range(version: &str, range: &str) -> bool {
    match (Version::parse(version), Range::parse(range)) {
        (Ok(v), Ok(r)) => r.satisfies(&v),
        _ => false,
    }
}

/// The major version: the first number of a version as written (`v7.0.1` → 7).
pub fn major(version: &str) -> Option<u32> {
    let digits: String = version
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// Compares dotted versions on their first three numbers (1.10.0 > 1.9.3).
pub fn compare(a: &str, b: &str) -> std::cmp::Ordering {
    let parts = |s: &str| -> [u64; 3] {
        let mut out = [0; 3];
        for (i, p) in s.split('.').take(3).enumerate() {
            let digits: String = p.chars().take_while(char::is_ascii_digit).collect();
            out[i] = digits.parse().unwrap_or(0);
        }
        out
    };
    parts(a).cmp(&parts(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversions() {
        assert_eq!(coerce("v1.2"), "1.2.0");
        assert_eq!(coerce("x"), "");
        assert_eq!(lowest("^14.2.1"), "14.2.1");
        assert_eq!(lowest(">=5 <7"), "5.0.0");
        assert_eq!(lowest("*"), "0.0.0");
        assert_eq!(lowest("workspace:*"), "");
    }

    #[test]
    fn ranges() {
        assert!(satisfies("15.1.0", Some(">=15")));
        assert!(!satisfies("14.2.0", Some(">=15")));
        assert!(satisfies("", Some(">=15")));
        assert!(satisfies("4.0.0-beta.1", Some(">=4.0.0-0")));
        assert!(satisfies("1.0.0", None));
        assert_eq!(compare("1.10.0", "1.9.3"), std::cmp::Ordering::Greater);
        assert_eq!(compare("2.1.295", "2.1.295"), std::cmp::Ordering::Equal);
    }
}
