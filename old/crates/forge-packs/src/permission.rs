//! Claude Code permission rules on file tools (`Read(**/.env)`, `Edit(**/pnpm-lock.yaml)`), read
//! the way Claude Code reads them, so Forge's PreToolUse hook can decide a `via: hook` permission
//! target itself, with a reason, and the examples of every permission target can be tested.
//!
//! - The tool: `Read` covers Read and NotebookRead; `Edit` covers every tool that edits a file
//!   (Edit, MultiEdit, Write, NotebookEdit); `Write` covers Write.
//! - The path, gitignore-style: `*` and `?` stop at `/`, `**` crosses directories. `~/…` is under
//!   the home directory, `//…` an absolute path, `/…` and a bare pattern are relative to the
//!   project root, and `**/…` matches at any depth, inside the project or outside it.

use std::path::Path;

use regex::Regex;

/// A file tool and the path it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Call<'a> {
    pub tool: &'a str,
    /// Absolute, or relative to `root`.
    pub path: &'a str,
}

/// A parsed permission rule: its tool and, when it has one, its path pattern.
#[derive(Debug, Clone)]
pub struct FileRule {
    tool: String,
    pattern: Option<Pattern>,
}

#[derive(Debug, Clone)]
struct Pattern {
    anchor: Anchor,
    re: Regex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Anchor {
    /// Matched against the path relative to the root, and against an absolute path.
    Anywhere,
    Root,
    Home,
    Absolute,
}

/// The tools a rule's tool name covers.
pub fn covers(rule_tool: &str, tool: &str) -> bool {
    match rule_tool {
        "Read" => matches!(tool, "Read" | "NotebookRead"),
        "Edit" => matches!(tool, "Edit" | "MultiEdit" | "Write" | "NotebookEdit"),
        other => other == tool,
    }
}

/// Whether `rule` (`Tool` or `Tool(specifier)`) names a file tool.
pub fn is_file_rule(rule: &str) -> bool {
    let tool = rule.split('(').next().unwrap_or(rule);
    matches!(
        tool,
        "Read" | "Edit" | "Write" | "MultiEdit" | "NotebookEdit" | "NotebookRead"
    )
}

/// Whether `rule` names a search tool by itself (`Grep`, `Glob`): decided by the hook only for a
/// rule with `history` (§6.2), on any call of the tool.
pub fn is_search_rule(rule: &str) -> bool {
    matches!(rule, "Grep" | "Glob")
}

/// The tool a rule the hook decides covers, by name alone: a search tool's, or a file tool's
/// rule without a path.
pub fn tool_only(rule: &str) -> Option<&str> {
    (is_search_rule(rule) || (is_file_rule(rule) && !rule.contains('('))).then_some(rule)
}

fn glob_regex(glob: &str) -> Regex {
    let mut re = String::from("^");
    let b = glob.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'*' if b.get(i + 1) == Some(&b'*') => {
                if b.get(i + 2) == Some(&b'/') {
                    re.push_str("(?:.*/)?");
                    i += 3;
                } else {
                    re.push_str(".*");
                    i += 2;
                }
            }
            b'*' => {
                re.push_str("[^/]*");
                i += 1;
            }
            b'?' => {
                re.push_str("[^/]");
                i += 1;
            }
            _ => {
                let ch = glob[i..].chars().next().unwrap_or('?');
                re.push_str(&regex::escape(&ch.to_string()));
                i += ch.len_utf8();
            }
        }
    }
    re.push('$');
    Regex::new(&re).unwrap_or_else(|_| Regex::new("^$").expect("an empty pattern compiles"))
}

impl FileRule {
    /// Parses `Tool` or `Tool(specifier)`; None for a rule that is not a file tool's.
    pub fn parse(rule: &str) -> Option<FileRule> {
        if !is_file_rule(rule) {
            return None;
        }
        let (tool, spec) = match rule.split_once('(') {
            Some((t, rest)) => (t, rest.strip_suffix(')')),
            None => (rule, None),
        };
        let pattern = spec.filter(|s| !s.is_empty()).map(|s| {
            let (anchor, glob) = if let Some(g) = s.strip_prefix("~/") {
                (Anchor::Home, g)
            } else if let Some(g) = s.strip_prefix("//") {
                (Anchor::Absolute, g)
            } else if s.starts_with("**/") {
                (Anchor::Anywhere, s)
            } else {
                (Anchor::Root, s.strip_prefix('/').unwrap_or(s))
            };
            Pattern {
                anchor,
                re: glob_regex(glob),
            }
        });
        Some(FileRule {
            tool: tool.to_string(),
            pattern,
        })
    }

    /// Whether the rule covers `call`, for a project at `root` and a home directory `home`.
    pub fn matches(&self, call: Call, root: &Path, home: Option<&Path>) -> bool {
        if !covers(&self.tool, call.tool) {
            return false;
        }
        let Some(p) = &self.pattern else {
            return true;
        };
        let path = Path::new(call.path);
        let abs = if path.is_absolute() {
            path.to_path_buf()
        } else {
            root.join(path)
        };
        let abs = normalize(&abs);
        let rel = abs.strip_prefix(root).ok();
        let s = |p: &Path| p.to_string_lossy().replace('\\', "/");
        let abs_s = s(&abs);
        let abs_s = abs_s.trim_start_matches('/');
        match p.anchor {
            Anchor::Anywhere => rel.is_some_and(|r| p.re.is_match(&s(r))) || p.re.is_match(abs_s),
            Anchor::Root => rel.is_some_and(|r| p.re.is_match(&s(r))),
            Anchor::Home => home
                .and_then(|h| abs.strip_prefix(h).ok())
                .is_some_and(|r| p.re.is_match(&s(r))),
            Anchor::Absolute => p.re.is_match(abs_s),
        }
    }
}

/// `p` with `.` and `..` resolved lexically.
fn normalize(p: &Path) -> std::path::PathBuf {
    let mut out = std::path::PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// An example of a permission target, `Tool(path)`: the call it stands for, with `~/` expanded
/// under `home`.
pub fn example_call(example: &str) -> Option<(String, String)> {
    let (tool, rest) = example.split_once('(')?;
    let path = rest.strip_suffix(')')?;
    Some((tool.to_string(), path.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(rule: &str, tool: &str, path: &str) -> bool {
        FileRule::parse(rule).unwrap().matches(
            Call { tool, path },
            Path::new("/repo"),
            Some(Path::new("/home/me")),
        )
    }

    #[test]
    fn paths_read_like_claude_codes_rules() {
        assert!(m("Edit(**/pnpm-lock.yaml)", "Edit", "pnpm-lock.yaml"));
        assert!(m(
            "Edit(**/pnpm-lock.yaml)",
            "Write",
            "/repo/web/pnpm-lock.yaml"
        ));
        assert!(!m(
            "Edit(**/pnpm-lock.yaml)",
            "Edit",
            "docs/pnpm-lock.yaml.md"
        ));
        assert!(!m("Edit(**/pnpm-lock.yaml)", "Read", "pnpm-lock.yaml"));
        assert!(m(
            "Edit(**/node_modules/**)",
            "Edit",
            "/tmp/x/node_modules/a/b.js"
        ));
        assert!(m(
            "Edit(**/meta/*_snapshot.json)",
            "Edit",
            "drizzle/meta/0001_snapshot.json"
        ));
        assert!(!m(
            "Edit(**/meta/*_snapshot.json)",
            "Edit",
            "drizzle/meta/x/0001_snapshot.json"
        ));
        assert!(m("Read(~/.ssh/id_*)", "Read", "/home/me/.ssh/id_ed25519"));
        assert!(!m("Read(~/.ssh/id_*)", "Read", "/home/me/.ssh/known_hosts"));
        assert!(m(
            "Write(**/requirements*.txt)",
            "Write",
            "requirements-dev.txt"
        ));
        assert!(!m(
            "Write(**/requirements*.txt)",
            "Edit",
            "requirements.txt"
        ));
        assert!(m("Edit(src/gen.ts)", "Edit", "/repo/src/gen.ts"));
        assert!(!m("Edit(src/gen.ts)", "Edit", "/other/src/gen.ts"));
        assert!(m("Read(//etc/passwd)", "Read", "/etc/passwd"));
        assert!(m("Edit", "NotebookEdit", "a.ipynb"));
        assert!(FileRule::parse("Bash(git reset --hard:*)").is_none());
    }
}
