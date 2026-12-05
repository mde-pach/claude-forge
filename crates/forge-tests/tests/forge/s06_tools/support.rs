//! Helpers chapters 06, 07 and 08 share: the bundled tools these chapters drive, and the harness's `gg` test tool,
//! report assertions and disk readers re-exported (`forge_tests::{gg, report, files}`).

use std::fs;
use std::path::{Path, PathBuf};

pub(crate) use forge_tests::files::{files_below, some_file_has};
pub(crate) use forge_tests::gg::{
    CLEAN_SHELL, git_version, gg, gg_out, gg_project, grep_rule, message_reader, or_broken, out_reader, real_git, run_rule,
    shell_rule, file_case,
};
pub(crate) use forge_tests::report::{
    assert_note_starts, assert_one_note, finding_tuples, note_texts, section_has, section_lacks,
};
use forge_tests::paths;
use forge_tests::{Project, Run, Value, json};

/// The rule id the gg rules get in pack `t`.
pub(crate) const RULE: &str = "t/no-todo";

/// `forge check --all --json`.
pub(crate) fn check_all(p: &Project) -> Run {
    p.forge(["check", "--all", "--json"])
}

/// `forge check --changed --json` (the commit check).
pub(crate) fn check_changed(p: &Project) -> Run {
    p.forge(["check", "--changed", "--json"])
}

/// stdout and stderr together, for a message whose stream the spec leaves open.
pub(crate) fn out(run: &Run) -> String {
    format!("{}\n{}", run.stdout, run.stderr)
}

/// The text of a bundled pack file (`packs/<rel>`), read from the workspace.
pub(crate) fn bundled(rel: &str) -> String {
    let path = paths::workspace_root().join("packs").join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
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

/// The pin (`provision.version`) of a bundled tool file.
pub(crate) fn bundled_pin(rel: &str) -> String {
    let text = bundled(rel);
    let re = regex::Regex::new(r#"(?m)^provision:\n(?:\s*#.*\n)*\s+version:\s*"?([^"\s]+)"?"#)
        .expect("test setup");
    re.captures(&text)
        .unwrap_or_else(|| panic!("packs/{rel} has no provision.version"))[1]
        .to_string()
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
pub(crate) const BAD_WORKFLOW: &str = "on: push\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo \"${{ github.events }}\"\n";

/// A project whose pack `t` lints its one bad workflow with actionlint (rule `t/workflows`).
pub(crate) fn actionlint_project() -> Project {
    let p = Project::new();
    p.pack(&forge_tests::Pack::new("t").rule("workflows", actionlint_rule()));
    p.file(".github/workflows/ci.yml", BAD_WORKFLOW);
    p
}

/// The executable named `name` anywhere below `dir`.
pub(crate) fn find_named(dir: &Path, name: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.file_name().is_some_and(|n| n == name) && path.is_file() {
            return Some(path);
        }
        if path.is_dir()
            && let Some(found) = find_named(&path, name)
        {
            return Some(found);
        }
    }
    None
}

/// The installed pin `<tool>/<version>` in the shared cache (or the read-only one), installing it first through a
/// throwaway project's `forge check` when absent. Returns its executable named `exe`.
pub(crate) fn installed_pin(
    tool: &str,
    version: &str,
    exe: &str,
    install: impl Fn() -> Project,
) -> PathBuf {
    let roots: Vec<PathBuf> = paths::readonly_tool_cache()
        .into_iter()
        .chain([paths::shared_cache_root()])
        .collect();
    let lookup = || {
        roots
            .iter()
            .find_map(|root| find_named(&root.join("tools").join(tool).join(version), exe))
    };
    if let Some(found) = lookup() {
        return found;
    }
    let p = install();
    check_all(&p);
    lookup().unwrap_or_else(|| panic!("{tool} {version} was not installed in the shared cache"))
}

/// The real actionlint pin's executable, from the shared cache.
pub(crate) fn actionlint_exe() -> PathBuf {
    installed_pin(
        "actionlint",
        &bundled_pin(ACTIONLINT),
        "actionlint",
        actionlint_project,
    )
}

/// Links `target` as `<sandbox>/<dir>/<name>` and puts that directory first on the project's `PATH`.
pub(crate) fn on_path(p: &Project, dir: &str, name: &str, target: &Path) -> PathBuf {
    let bin = p.sandbox().join(dir);
    fs::create_dir_all(&bin).expect("test setup");
    let link = bin.join(name);
    std::os::unix::fs::symlink(target, &link).expect("test setup");
    p.env(
        "PATH",
        &format!(
            "{}:{}:{}",
            bin.display(),
            p.sandbox_bin().display(),
            paths::base_path()
        ),
    );
    link
}

/// Copies `from` to `rel` below the project root and makes it executable (a real program at a repository path).
pub(crate) fn copy_exe(p: &Project, from: &Path, rel: &str) {
    use std::os::unix::fs::PermissionsExt;
    let to = p.path(rel);
    fs::create_dir_all(to.parent().expect("test setup")).expect("test setup");
    fs::copy(from, &to).expect("test setup");
    fs::set_permissions(&to, fs::Permissions::from_mode(0o755)).expect("test setup");
}
