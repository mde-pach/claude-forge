//! Builtins: the `forge_*` functions that pack checks call from their `run` commands
//! (`forge_do ruff lint {files}`, `forge_tflint`, …).
//!
//! A check's `run` is shell. The checker runs it with `sh -c`, after a preamble that defines each
//! builtin as a shell function calling `<forge executable> internal <name> "$@"`, so builtins compose
//! with pipes and `$(…)` as before. The checker passes the context in the environment ([`ENV_ROOT`]…);
//! a builtin process reads it with [`BuiltinCtx::from_env`].
//!
//! Output protocol of a builtin process:
//! - stdout: its findings, as the agent reads them (`path:line message`, one per line; continuation
//!   lines start with whitespace). The checker attributes them to the check's rule.
//! - notes for the person: JSON lines appended to the file named by [`ENV_NOTES`] (never stdout).
//! - exit status: 0 when nothing fails, 1 when a finding fails the check. A builtin that cannot run
//!   (missing tool, Forge failure) writes a note and exits 0: Forge's own problems never fail a check.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{Note, Report};

/// The repository root (absolute).
pub const ENV_ROOT: &str = "FORGE_ROOT";
/// A directory holding the base copy of the changed files (what the change is compared with); unset
/// when there is no base (`--all`).
pub const ENV_BASE: &str = "FORGE_BASE";
/// A file listing the changed files, repository-relative, one per line; unset with `--all`.
pub const ENV_CHANGED: &str = "FORGE_CHANGED";
/// The id of the rule whose check is running.
pub const ENV_RULE: &str = "FORGE_RULE";
/// `all`, `changed` or `turn`.
pub const ENV_SCOPE: &str = "FORGE_SCOPE";
/// The file notes are appended to.
pub const ENV_NOTES: &str = "FORGE_NOTES";
/// The file holding the changes the user accepted for this rule (forge.yaml `accept:`), one per line.
pub const ENV_ACCEPTED: &str = "FORGE_ACCEPTED";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Scope {
    /// The whole project (CI's `--all`).
    All,
    /// The files changed against a git base (`--changed`, `--since`).
    Changed,
    /// The files changed during the agent's turn (hooks).
    Turn,
}

/// What a builtin knows about the check it runs in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuiltinCtx {
    pub root: PathBuf,
    pub base: Option<PathBuf>,
    /// Changed files, repository-relative; empty with [`Scope::All`].
    pub changed: Vec<String>,
    pub rule: String,
    pub scope: Scope,
    /// Changes the user accepted for this rule: a finding whose text equals one is dropped.
    pub accepted: Vec<String>,
    pub notes_file: Option<PathBuf>,
}

impl BuiltinCtx {
    /// The context the checker put in the environment.
    pub fn from_env() -> Self {
        let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
        let lines = |k: &str| -> Vec<String> {
            var(k)
                .and_then(|p| std::fs::read_to_string(p).ok())
                .map(|s| {
                    s.lines()
                        .filter(|l| !l.is_empty())
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default()
        };
        let scope = match var(ENV_SCOPE).as_deref().and_then(|s| s.to_str()) {
            Some("changed") => Scope::Changed,
            Some("turn") => Scope::Turn,
            _ => Scope::All,
        };
        BuiltinCtx {
            root: var(ENV_ROOT)
                .map(PathBuf::from)
                .unwrap_or_else(|| std::env::current_dir().unwrap_or_default()),
            base: var(ENV_BASE).map(PathBuf::from),
            changed: lines(ENV_CHANGED),
            rule: var(ENV_RULE)
                .and_then(|v| v.into_string().ok())
                .unwrap_or_default(),
            scope,
            accepted: lines(ENV_ACCEPTED),
            notes_file: var(ENV_NOTES).map(PathBuf::from),
        }
    }

    /// Appends notes to the notes file (or drops them when there is none).
    pub fn write_notes(&self, notes: &[Note]) {
        let Some(path) = &self.notes_file else { return };
        if notes.is_empty() {
            return;
        }
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
            for n in notes {
                if let Ok(line) = serde_json::to_string(n) {
                    let _ = writeln!(f, "{line}");
                }
            }
        }
    }

    /// Prints a builtin's report by the protocol above and returns its exit status.
    pub fn finish(&self, mut report: Report) -> i32 {
        report.findings.retain(|f| {
            !self.accepted.iter().any(|a| {
                accepts(
                    a,
                    &f.agent_text(),
                    &f.message,
                    f.path.as_deref(),
                    Loose::default(),
                )
            })
        });
        self.write_notes(&report.notes);
        let out = report
            .findings
            .iter()
            .map(|f| f.agent_text())
            .collect::<Vec<_>>()
            .join("\n");
        if !out.is_empty() {
            println!("{out}");
        }
        i32::from(report.fails())
    }
}

/// A builtin implemented in Rust.
pub trait Builtin: Sync {
    /// The name without the `forge_` prefix (`do`, `helper`, `hadolint`, …).
    fn name(&self) -> &'static str;
    fn run(&self, ctx: &BuiltinCtx, args: &[String]) -> Report;
}

/// The forms of an accepted change that do not name the finding's path, which each caller allows
/// as it did before the matchers were one: the bare message (forge.yaml `accept:` entries, §10.5,
/// and a `keys` check's own filter), and an entry holding the text (the extensions' filter).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Loose {
    /// The entry may be the finding's message alone, without `<path>:<line> `.
    pub message: bool,
    /// The entry may hold the finding's text as a part of it.
    pub contains: bool,
}

/// Whether an accepted change (a forge.yaml `accept:` entry's `change`, §10.5) covers a finding.
/// Always: the finding's text, or a form naming its path that earlier releases wrote,
/// `<path>: <message>`, `<path>:0 <message>` or `<path>:0 <rest>` for the text `<path> <rest>` (a
/// finding about a file as a whole). The path-less forms only where `loose` allows them.
/// The one matcher of accepted changes: the checker's, the builtins' and the extensions'.
pub fn accepts(change: &str, text: &str, message: &str, path: Option<&str>, loose: Loose) -> bool {
    let (c, text, message) = (change.trim(), text.trim(), message.trim());
    if c == text
        || (loose.message && c == message)
        || (loose.contains && !text.is_empty() && c.contains(text))
    {
        return true;
    }
    if let Some(p) = path.filter(|p| !p.is_empty())
        && (c == format!("{p}: {message}") || c == format!("{p}:0 {message}"))
    {
        return true;
    }
    // `<path>:0 <text>`: the text of a finding about the file as a whole, as written then
    c.split_once(":0 ")
        .is_some_and(|(p, rest)| !p.contains(char::is_whitespace) && format!("{p} {rest}") == text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "src/cli.py:12 print() call";
    const MESSAGE: &str = "print() call";
    const PATH: Option<&str> = Some("src/cli.py");
    /// forge.yaml `accept:` entries (the checker's `Accept::holds`).
    const ACCEPT_ENTRY: Loose = Loose {
        message: true,
        contains: false,
    };

    fn holds(entry: &str, loose: Loose) -> bool {
        accepts(entry, TEXT, MESSAGE, PATH, loose)
    }

    #[test]
    fn every_finding_is_accepted_by_its_text_and_its_path_forms() {
        for loose in [Loose::default(), ACCEPT_ENTRY] {
            for a in [
                TEXT,
                "  src/cli.py:12 print() call ",
                "src/cli.py: print() call",
                "src/cli.py:0 print() call",
            ] {
                assert!(holds(a, loose), "{a} {loose:?}");
            }
            // a finding about the file as a whole, by `<path>:0 <message>`
            assert!(accepts(
                "src/cli.py:0 print() call",
                "src/cli.py print() call",
                MESSAGE,
                PATH,
                loose
            ));
            // another file's, or another message, never
            for a in [
                "lib/x.py: print() call",
                "lib/x.py:0 print() call",
                "src/cli.py:13 print() call",
                "src/cli.py: other",
            ] {
                assert!(!holds(a, loose), "{a} {loose:?}");
            }
        }
    }

    #[test]
    fn the_bare_message_holds_only_where_allowed() {
        assert!(holds(MESSAGE, ACCEPT_ENTRY));
        // a builtin's own filter of a generic check: the finding stays reported
        assert!(!holds(MESSAGE, Loose::default()));
        assert!(holds(
            MESSAGE,
            Loose {
                message: true,
                contains: false
            }
        ));
    }

    #[test]
    fn an_entry_holding_the_text_holds_only_where_allowed() {
        let entry = "accepted: src/cli.py:12 print() call, for the CLI";
        assert!(!holds(entry, Loose::default()));
        assert!(!holds(entry, ACCEPT_ENTRY));
        assert!(holds(
            entry,
            Loose {
                message: false,
                contains: true
            }
        ));
        // containing the message only is not containing the text
        assert!(!holds(
            "print() call everywhere",
            Loose {
                message: false,
                contains: true
            }
        ));
    }
}
