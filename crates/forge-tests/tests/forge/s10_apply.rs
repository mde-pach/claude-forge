//! Spec chapter 10: apply (spec/10-*.md).
//!
//! One test per behaviour, named `s10_<M>_<slug>` after behaviour 10.M. The submodules follow the chapter's
//! sections.

// Not observable: none; every behaviour of the chapter shows on disk or in what apply, diff, status and remove print.
// 10.8 answers apply's question under a pseudo-terminal (`Forge::terminal`).

mod apply;
mod drift;
mod entries;
mod record;
mod remove;
mod tools;
mod tour;

use forge_tests::{Pack, Project};

use forge_tests::files::{file_sha256, mtimes, tree};
use forge_tests::fixtures::*;
use forge_tests::record::{record_entries, record_table, recorded_files};

/// The `acme` pack with a norm (so apply writes an owned norms file) and the TODO rule.
pub(crate) fn normed() -> Pack {
    Pack::new("acme").norm("Every module starts with a docstring.").rule("no-todo", TODO_RULE)
}

/// A committed project holding `normed()`, not applied yet.
pub(crate) fn fresh() -> Project {
    let p = Project::new();
    p.file("README.txt", "A test project.\n");
    p.pack(&normed());
    p.commit("init");
    p
}

/// The owned norms file apply wrote (`.claude/rules/forge-*.md`), relative to the root.
#[track_caller]
pub(crate) fn norms_file(p: &Project) -> String {
    recorded_files(&p.path("forge.lock"))
        .into_iter()
        .find(|f| f.starts_with(".claude/rules/forge-") && f.ends_with(".md"))
        .unwrap_or_else(|| panic!("no norms file in forge.lock:\n{}", p.read("forge.lock")))
}

/// `text` without the lines of forge's block markers (`# forge:`).
pub(crate) fn unmarked(text: &str) -> String {
    text.lines().filter(|l| !l.contains("# forge:")).map(|l| format!("{l}\n")).collect()
}

/// A pre-commit configuration (a hook manager's file, pack data of the pre-commit pack).
pub(crate) const PRE_COMMIT_CONFIG: &str =
    "repos:\n  - repo: https://example.com/hooks\n    rev: v1\n    hooks:\n      - id: lint\n";

/// The project-level shared settings file.
#[track_caller]
pub(crate) fn settings(p: &Project) -> forge_tests::Value {
    json_at(p, ".claude/settings.json")
}

/// A record entry's key path (`path = ["a", "b.c"]`, as the record writes it: a list of segments, 10 Formats) as
/// drift lines name it: its segments joined by `.`, a segment holding a dot quoted (10.73).
pub(crate) fn key_path(entry: &forge_tests::record::RecordEntry) -> Option<String> {
    let raw = entry.get("path")?;
    let inner = raw.trim().strip_prefix('[')?.strip_suffix(']')?;
    let shown = |s: &str| if s.contains('.') { format!("\"{s}\"") } else { s.to_owned() };
    let segs: Vec<String> =
        inner.split(',').map(|s| s.trim().trim_matches('"')).filter(|s| !s.is_empty()).map(shown).collect();
    Some(segs.join("."))
}

/// The project-pack sandbox policy of the tests.
pub(crate) const SANDBOX_ON: &str =
    "description: Sandboxed commands run without asking.\nsandbox:\n  - {key: autoAllowBashIfSandboxed, value: true}\n";
/// The settings key `SANDBOX_ON` sets.
pub(crate) const SANDBOX_KEY: &str = "autoAllowBashIfSandboxed";

/// `fresh()` plus a Python project, so a language of the bundled Serena server holds (06.141) and apply sets the
/// server up (10.32–10.36).
pub(crate) fn served() -> Project {
    let p = Project::new();
    p.file("README.txt", "A test project.\n");
    p.file("pyproject.toml", "[project]\nname = \"shop\"\nversion = \"0\"\n");
    p.file("shop.py", "def total(xs: list[int]) -> int:\n    return sum(xs)\n");
    p.pack(&normed());
    p.commit("init");
    p
}
