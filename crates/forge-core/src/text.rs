//! Small text and path helpers every crate shares: tool output (colour codes, the last line) and
//! repository-relative paths (`dir/name`, "." for the root).

use std::path::Path;
use std::sync::LazyLock;

static ANSI: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new("\x1b\\[[0-9;]*[A-Za-z]").expect("regex"));

/// The text without its terminal escape codes (colours, cursor moves).
pub fn strip_ansi(s: &str) -> String {
    ANSI.replace_all(s, "").into_owned()
}

/// The last non-blank line, trimmed (`""`: none): why a tool failed.
pub fn last_line(s: &str) -> &str {
    s.lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim()
}

/// A repository path's directory, "." for a file at the root.
pub fn dir(p: &str) -> String {
    match p.rsplit_once('/') {
        Some((d, _)) if !d.is_empty() => d.to_owned(),
        _ => ".".to_owned(),
    }
}

/// `dir/name`, or `name` where `dir` is the root ("" or ".").
pub fn join(dir: &str, name: &str) -> String {
    if dir == "." || dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

/// Whether `p` is an executable file.
pub fn is_exe(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        assert_eq!(last_line(&strip_ansi("a\n\x1b[31mb\x1b[0m\n\n")), "b");
        assert_eq!(dir("Dockerfile"), ".");
        assert_eq!(dir("a/b/c"), "a/b");
        assert_eq!(join(".", "x"), "x");
        assert_eq!(join("a", "x"), "a/x");
    }
}
