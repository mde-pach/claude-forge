//! Spec chapter 10: apply (spec/10-*.md).
//!
//! One test per behaviour, named `s10_<M>_<slug>` after behaviour 10.M. The submodules follow the chapter's
//! sections.

// Not observable: none; every behaviour of the chapter shows on disk or in what apply, diff, status and remove print.
// 10.8 answers apply's question under a pseudo-terminal (`Forge::terminal`).

mod apply;
mod drift;
mod entries;
mod files;
mod interrupted;
mod record;
mod remove;
mod tools;
mod tour;

use forge_tests::{Pack, Project};

use forge_tests::files::{file_sha256, mtimes, tree};
use forge_tests::fixtures::*;
use forge_tests::record::{record_entries, record_table, recorded_files, text_of};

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

/// The owned norms file apply wrote for `acme`, relative to the root.
pub(crate) const NORMS: &str = ".claude/rules/forge-acme.md";

/// The lines Forge's block stands between (10.42).
pub(crate) const BLOCK_BEGIN: &str = "# forge: begin (claude-forge remove deletes this block)";
pub(crate) const BLOCK_END: &str = "# forge: end";

/// `text` without the two marker lines of Forge's block.
pub(crate) fn unmarked(text: &str) -> String {
    text.lines().filter(|l| ![BLOCK_BEGIN, BLOCK_END].contains(&l.trim())).map(|l| format!("{l}\n")).collect()
}

/// `fresh()` with a pre-commit configuration, applied with Forge's block in it.
pub(crate) fn hooked() -> Project {
    let p = fresh();
    p.file(".pre-commit-config.yaml", PRE_COMMIT_CONFIG).commit("pre-commit");
    p.forge(["apply", "--yes", "--pre-commit"]).success();
    p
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
pub(crate) fn key_path(entry: &forge_tests::record::Table) -> Option<String> {
    let shown = |s: &str| if s.contains('.') { format!("\"{s}\"") } else { s.to_owned() };
    let segments: Vec<String> = entry.get("path")?.as_array()?.iter().filter_map(|s| s.as_str().map(shown)).collect();
    Some(segments.join("."))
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
    p.file("pyproject.toml", PYPROJECT);
    p.file("shop.py", "def total(xs: list[int]) -> int:\n    return sum(xs)\n");
    p.pack(&normed());
    p.commit("init");
    p
}
