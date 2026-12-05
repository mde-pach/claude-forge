//! Text templates: `{name}` placeholders filled in one pass. A value is never read again for
//! placeholders (a path holding `{x}` stays as it is), and a placeholder the values do not name
//! is kept as written, or removed ([`Unknown`]).

/// What becomes of a placeholder no value names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unknown {
    /// Kept as written (`{other}`), as text that only looks like one (`{ a: 1 }`) is.
    Keep,
    /// Removed.
    Blank,
}

/// Whether `name` can be a placeholder's: letters, digits, `_`, `-`, `.`.
fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

/// `t` with each `{name}` that `value` knows replaced by it, in one pass.
pub fn fill(t: &str, value: &dyn Fn(&str) -> Option<String>, unknown: Unknown) -> String {
    let mut out = String::with_capacity(t.len());
    let mut rest = t;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) if is_name(&after[..close]) => {
                let name = &after[..close];
                match (value(name), unknown) {
                    (Some(v), _) => out.push_str(&v),
                    (None, Unknown::Keep) => out.push_str(&rest[open..open + close + 2]),
                    (None, Unknown::Blank) => {}
                }
                rest = &after[close + 1..];
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// `t` with the placeholders `vars` names filled; the others kept.
pub fn fill_with(t: &str, vars: &[(&str, &str)]) -> String {
    fill(
        t,
        &|n| {
            vars.iter()
                .find(|(k, _)| *k == n)
                .map(|(_, v)| (*v).to_string())
        },
        Unknown::Keep,
    )
}

/// The names of `t`'s placeholders, in order, each once.
pub fn placeholders(t: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = t;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) if is_name(&after[..close]) => {
                let n = after[..close].to_string();
                if !out.contains(&n) {
                    out.push(n);
                }
                rest = &after[close + 1..];
            }
            _ => rest = after,
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_pass() {
        // a value holding a placeholder is not filled again
        assert_eq!(fill_with("{a}-{b}", &[("a", "{b}"), ("b", "x")]), "{b}-x");
        assert_eq!(
            fill_with("{a} {other} { a: 1 }", &[("a", "1")]),
            "1 {other} { a: 1 }"
        );
        assert_eq!(fill_with("{{a}}", &[("a", "1")]), "{1}");
        assert_eq!(
            fill(
                "x{a}{b}",
                &|n| (n == "a").then(|| "1".into()),
                Unknown::Blank
            ),
            "x1"
        );
        assert_eq!(
            fill_with(
                "{entry.path} {docker-socket}",
                &[("entry.path", "p"), ("docker-socket", "s")]
            ),
            "p s"
        );
        assert_eq!(placeholders("{a} {b} {a} { x }"), ["a", "b"]);
    }
}
