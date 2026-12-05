//! Small text and path helpers every crate shares: tool output (colour codes, the last line) and
//! repository-relative paths (`dir/name`, "." for the root).

use std::path::Path;
use std::sync::LazyLock;

/// Terminal escape sequences: CSI (colours, cursor moves: `ESC [ … m`), OSC (hyperlinks, titles:
/// `ESC ] … BEL` or `ESC ] … ESC \\`), and the two-byte ones.
static ANSI: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(
        "\x1b\\[[0-?]*[ -/]*[@-~]|\x1b\\][^\x07\x1b]*(?:\x07|\x1b\\\\)|\x1b[@-Z\\\\-_]",
    )
    .expect("regex")
});

/// The text without its terminal escape codes (colours, cursor moves, hyperlinks).
pub fn strip_ansi(s: &str) -> String {
    ANSI.replace_all(s, "").into_owned()
}

/// Why a command failed, from its error output: its lines that say error (`error: …`,
/// `ERROR …`, `ERR_PNPM_…`, `npm ERR! …`, a `× …` report and its `╰─▶ …` cause), at most
/// three, joined by `; `; else its last line.
pub fn failure(s: &str) -> String {
    let s = strip_ansi(s);
    let said: Vec<&str> = s
        .lines()
        .map(str::trim)
        .filter(|l| {
            let lower = l.to_lowercase();
            lower.starts_with("error")
                || l.starts_with("ERR")
                || l.contains("ERR_")
                || l.contains("ERR!")
                || lower.starts_with("fatal")
                || l.starts_with('×')
                || l.starts_with("╰─▶")
        })
        .take(3)
        .collect();
    if said.is_empty() {
        last_line(&s).to_string()
    } else {
        said.join("; ")
    }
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
    fn escapes_and_failures() {
        // Biome's coloured, hyperlinked diagnostic
        let biome = "\x1b[1msrc/a.ts\x1b[0m \x1b]8;;https://biomejs.dev/x\x1b\\format\x1b]8;;\x1b\\ \u{2501}";
        assert_eq!(strip_ansi(biome), "src/a.ts format \u{2501}");
        assert_eq!(strip_ansi("\x1b]0;title\x07a"), "a");
        // pnpm's error, then a hint line
        let pnpm = " ERROR  Unknown option: 'dev'\nDid you mean 'save-dev'? Use \"--config.unknown=value\" to force an unknown option.\nFor help, run: pnpm help add\n";
        assert_eq!(failure(pnpm), "ERROR  Unknown option: 'dev'");
        // pnpm 12: the cause is on the report's `╰─▶` line
        let pnpm = "Error: ERR_PNPM_IGNORED_BUILDS\n\n  × adding a new package\n  ╰─▶ Ignored build scripts: esbuild@0.28.2\n";
        assert_eq!(
            failure(pnpm),
            "Error: ERR_PNPM_IGNORED_BUILDS; × adding a new package; ╰─▶ Ignored build scripts: esbuild@0.28.2"
        );
        assert_eq!(
            failure("resolving\nno version matches\n"),
            "no version matches"
        );
    }

    #[test]
    fn helpers() {
        assert_eq!(last_line(&strip_ansi("a\n\x1b[31mb\x1b[0m\n\n")), "b");
        assert_eq!(dir("Dockerfile"), ".");
        assert_eq!(dir("a/b/c"), "a/b");
        assert_eq!(join(".", "x"), "x");
        assert_eq!(join("a", "x"), "a/x");
    }
}
