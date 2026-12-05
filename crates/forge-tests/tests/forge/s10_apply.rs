//! Spec chapter 10: apply (spec/10-*.md).
//!
//! One test per behaviour, named `s10_<M>_<slug>` after behaviour 10.M. The submodules follow the chapter's
//! sections.

// Not observable: none; every behaviour of the chapter shows on disk or in what apply, diff, status and remove print.
// Need a harness helper (a pseudo-terminal to answer apply's questions): 10.8.

mod apply;
mod drift;
mod entries;
mod record;
mod remove;
mod tools;

use forge_tests::{Pack, Project};

use crate::s09_session::support::*;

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

/// stdout and stderr of a run, together.
pub(crate) fn said(run: &forge_tests::Run) -> String {
    format!("{}\n{}", run.stdout, run.stderr)
}

/// A pre-commit configuration (a hook manager's file, pack data of the pre-commit pack).
pub(crate) const PRE_COMMIT_CONFIG: &str =
    "repos:\n  - repo: https://example.com/hooks\n    rev: v1\n    hooks:\n      - id: lint\n";

/// The project-level shared settings file.
#[track_caller]
pub(crate) fn settings(p: &Project) -> forge_tests::Value {
    json_at(p, ".claude/settings.json")
}
