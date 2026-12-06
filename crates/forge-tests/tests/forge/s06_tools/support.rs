//! Chapter 06's own setup (actionlint, ruff), and the harness modules its tests use (`forge_tests::{fixtures, gg,
//! report, files}`).

use std::fs;
use std::path::{Path, PathBuf};

pub(crate) use forge_tests::files::{files_below, some_file_has};
pub(crate) use forge_tests::fixtures::*;
pub(crate) use forge_tests::gg::*;
pub(crate) use forge_tests::report::{
    assert_note_starts, assert_one_note, finding_tuples, note_texts, section_has, section_lacks,
};
use forge_tests::{Project, Value, json};

/// A rule switching on ruff's `codes` in the Python files, `fields` set on its `tool` enforcement. Scoped to Python:
/// unscoped, ruff would count as the formatter of every file apply writes (10.13).
pub(crate) fn ruff_rule(codes: &[&str], fields: Value) -> Value {
    json!({
        "description": "ruff's checks hold.",
        "scope": {"files": ["**/*.py"]},
        "enforce": [{"tool": forge_tests::merge(json!({"tool": "ruff", "codes": codes}), fields)}],
        "tests": {"match": [{"files": {"app.py": "eval('1')\n"}}]}
    })
}

/// A bundled tool file without its `provision` and `serve` sections: what a project pack may hold to replace it.
pub(crate) fn bundled_without_provision(rel: &str) -> String {
    let text = bundled(rel);
    let mut out = String::new();
    let mut skipping = false;
    for line in text.lines() {
        let top = !line.starts_with(' ') && !line.starts_with('#') && !line.is_empty();
        if top {
            skipping = line.starts_with("provision:") || line.starts_with("serve:");
        }
        if !skipping {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// actionlint's tool file, a small release binary Forge pins.
pub(crate) const ACTIONLINT: &str = "github-actions/tools/actionlint.yaml";
/// ruff's tool file (a PyPI package, installed by uv).
pub(crate) const RUFF: &str = "python/tools/ruff.yaml";

/// A rule of pack `t` that lints the workflows with actionlint.
pub(crate) fn actionlint_rule() -> Value {
    json!({
        "description": "Workflows are valid.",
        "scope": {"files": [".github/workflows/*.yml"]},
        "enforce": [{"run": {"phase": "lint", "whole": {"tool": "actionlint", "op": "lint"}}}],
        "tests": {
            "match": [file_case(".github/workflows/ci.yml", BAD_WORKFLOW)],
            "no_match": [file_case(".github/workflows/ci.yml", "on: push\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo hello\n")]
        }
    })
}

/// A workflow actionlint reports at line 6 (`github.events` is no property of `github`).
pub(crate) const BAD_WORKFLOW: &str =
    "on: push\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo \"${{ github.events }}\"\n";

/// A project whose pack `t` lints its one bad workflow with actionlint (rule `t/workflows`).
pub(crate) fn actionlint_project() -> Project {
    let p = Project::new();
    p.pack(&forge_tests::Pack::new("t").rule("workflows", actionlint_rule()));
    p.file(".github/workflows/ci.yml", BAD_WORKFLOW);
    p
}

/// The real actionlint pin's executable, from the shared cache.
pub(crate) fn actionlint_exe() -> PathBuf {
    installed_pin("actionlint", &bundled_pin(ACTIONLINT), "actionlint", actionlint_project)
}

/// Copies `from` to `rel` below the project root and makes it executable (a real program at a repository path).
pub(crate) fn copy_exe(p: &Project, from: &Path, rel: &str) {
    use std::os::unix::fs::PermissionsExt;
    let to = p.path(rel);
    fs::create_dir_all(to.parent().expect("test setup")).expect("test setup");
    fs::copy(from, &to).expect("test setup");
    fs::set_permissions(&to, fs::Permissions::from_mode(0o755)).expect("test setup");
}
