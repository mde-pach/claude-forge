//! Chapter 06's own setup (actionlint, ruff), and the harness modules its tests use (`forge_tests::{fixtures, gg,
//! report, files}`).

pub(crate) use forge_tests::files::{copy_exe, files_below, find_named, some_file_has, write_exe};
pub(crate) use forge_tests::fixtures::*;
pub(crate) use forge_tests::gg::*;
pub(crate) use forge_tests::pinned::pinned;
pub(crate) use forge_tests::report::{
    assert_note_starts, assert_one_note, finding_tuples, note_texts, section_has, section_lacks,
};
use forge_tests::{Project, Value, json};

/// The bundled tool `id` without what only a bundled one may say (its pin and its servers), nor its operations' `served`
/// (which name them): what a project pack may hold to replace it.
pub(crate) fn bundled_for_a_project(id: &str) -> Value {
    let mut tool = bundled_tool(id);
    let fields = tool.as_object_mut().expect("a tool is a map");
    for bundled_only in ["pin", "on_path_when", "installer", "language_server", "mcp"] {
        fields.remove(bundled_only);
    }
    for op in fields.get_mut("operations").and_then(Value::as_object_mut).into_iter().flat_map(|o| o.values_mut()) {
        if let Some(op) = op.as_object_mut() {
            op.remove("served");
        }
    }
    tool
}

/// ruff's replacement whose code S307 is listed since 99.0.0, a release newer than any installed.
pub(crate) fn ruff_s307_too_new() -> Value {
    let mut ruff = bundled_for_a_project(RUFF);
    for codes in ruff["codes"].as_object_mut().expect("ruff's codes by release").values_mut() {
        codes.as_array_mut().expect("a list of codes").retain(|c| c != "S307");
    }
    ruff["codes"]["99.0.0"] = json!(["S307"]);
    ruff
}

/// A rule of pack `t` that lints the YAML files with yamllint (a PyPI package Forge installs with uv).
pub(crate) fn yamllint_rule() -> Value {
    let mut rule = run_rule("yamllint", "lint");
    rule["scope"] = json!({"files": ["**/*.yaml"]});
    rule["tests"] = json!({"match": [file_case("app.yaml", "a: 1\na: 2\n")]});
    rule
}

/// actionlint, a small release binary Forge pins.
pub(crate) const ACTIONLINT: &str = "actionlint";
/// ruff (a PyPI package, installed by uv).
pub(crate) const RUFF: &str = "ruff";

/// A rule of pack `t` that lints the workflows with actionlint.
pub(crate) fn actionlint_rule() -> Value {
    json!({
        "description": "Workflows are valid.",
        "scope": {"files": [".github/workflows/*.yml"]},
        "enforce": [{"run": "actionlint/lint", "phase": "lint"}],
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

/// A project whose pack `t` has `gg` with `out` running `script`, its output holding `findings`, and `t/no-todo` calling it.
pub(crate) fn out_project(script: &str, findings: Option<Value>) -> Project {
    let p = Project::new();
    p.pack(&forge_tests::Pack::new("t").tool("gg", gg_out(script, findings)).rule("no-todo", run_rule("gg", "out")));
    p.file("app.txt", "a\nb\nc\n");
    p.file("other.txt", "a\nb\n");
    p
}

/// A project whose package `mylib` is the folder `code`, installed editable by setuptools: an import hook serves it,
/// which ty cannot run: it finds the folder only as pep660-static gives it (06.151).
pub(crate) fn editable_project() -> Project {
    let p = forge_tests::uv::six_project(
        "t",
        "\n[build-system]\nrequires = [\"setuptools>=64\"]\nbuild-backend = \"setuptools.build_meta\"\n\n\
         [tool.setuptools]\npackages = [\"mylib\"]\npackage-dir = {\"mylib\" = \"code\"}\n",
    );
    p.file("code/__init__.py", "thing = 1\n");
    p.file("app.py", "import six\nfrom mylib import thing\n\nsix.ensure_text(str(thing))\n");
    p.uv(["sync", "--quiet", "--python", "3.12"]).run().success();
    p
}
