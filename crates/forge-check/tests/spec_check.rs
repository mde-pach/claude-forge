//! §10 (the checker) on small rules in temporary git repositories: the order of the steps and
//! where they stop, the check stages, attribution of a tool's diagnostics to the change, what a
//! skipped or stopped check says, advice, and what the agent and the person read.
//!
//! The check commands are plain shell (no project tool, no builtin), so no Forge executable or
//! machine tool is needed.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use forge_check::change::{ChangeSet, Mode};
use forge_check::{ActiveRule, Checker, Options, Status};
use forge_core::{NoteKind, Severity};
use forge_packs::model::Rule;
use serde_json::{Value, json};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=forge",
            "-c",
            "user.email=forge@localhost",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "maintenance.auto=false",
        ])
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("git");
    assert!(out.status.success(), "git {args:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn put(dir: &Path, path: &str, text: &str) {
    let f = dir.join(path);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(f, text).unwrap();
}

/// A repository with `files` committed.
fn repo(files: &[(&str, &str)]) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    git(d.path(), &["init", "-q", "-b", "main"]);
    for (p, t) in files {
        put(d.path(), p, t);
    }
    git(d.path(), &["add", "-A"]);
    git(d.path(), &["commit", "-qm", "head", "--allow-empty"]);
    d
}

/// A rule as its file would say it (loading's own fields left at their defaults).
fn rule(v: Value) -> Rule {
    serde_json::from_value(v).expect("rule")
}

/// A `check` rule of `stage` running `run` (shell) on Python files.
fn check_rule(id: &str, stage: &str, run: &str) -> Rule {
    rule(json!({
        "id": id, "description": format!("{id}."),
        "scope": {"language": "python"},
        "enforce": [{"target": "check", "stage": stage, "run": run}],
    }))
}

fn checker(root: &Path, rules: Vec<Rule>) -> Checker {
    Checker::new(
        root.to_path_buf(),
        rules.into_iter().map(ActiveRule::new).collect(),
    )
}

fn exe() -> PathBuf {
    PathBuf::from("/bin/false")
}

fn stop() -> Options {
    Options::stop(exe())
}

fn ran(root: &Path, marker: &str) -> bool {
    root.join(marker).exists()
}

#[test]
fn exit_codes() {
    assert_eq!(Status::Pass.exit_code(), 0);
    assert_eq!(Status::Fail.exit_code(), 1);
    assert_eq!(Status::AdviceOnly.exit_code(), 4);
}

/// Step 1 (counts) failing stops the run before the forbid rules and the stages.
#[test]
fn a_failing_count_stops_the_later_steps() {
    let d = repo(&[("a.py", "x = 1  # noqa\n")]);
    put(d.path(), "a.py", "x = 1  # noqa\ny = 2  # noqa\n");
    let count = rule(json!({
        "id": "acme/no-more-noqa", "description": "No new noqa comments.",
        "scope": {"language": "python"},
        "enforce": [{"target": "grep", "mode": "no-increase", "pattern": "# noqa"}],
    }));
    let lint = check_rule("acme/lint", "lint", "touch lint-ran");
    let o = checker(d.path(), vec![count, lint])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Fail);
    assert_eq!(o.report.findings.len(), 1, "{:?}", o.report.findings);
    let f = &o.report.findings[0];
    assert_eq!(f.agent_text(), "a.py No new noqa comments. (1 -> 2)");
    assert!(!ran(d.path(), "lint-ran"), "the lint stage must not run");
}

/// A `no-decrease` count fails when the file has fewer matches than in the base.
#[test]
fn no_decrease_counts() {
    let d = repo(&[("t.py", "assert a\nassert b\n")]);
    put(d.path(), "t.py", "assert a\n");
    let asserts = rule(json!({
        "id": "acme/asserts", "description": "Keep the asserts.",
        "scope": {"language": "python"},
        "enforce": [{"target": "grep", "mode": "no-decrease", "pattern": "^assert "}],
    }));
    let o = checker(d.path(), vec![asserts])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Fail);
    assert_eq!(
        o.report.findings[0].agent_text(),
        "t.py Keep the asserts. (2 -> 1)"
    );
    // adding one back passes
    put(d.path(), "t.py", "assert a\nassert c\n");
    let o = checker(
        d.path(),
        vec![rule(json!({
            "id": "acme/asserts", "description": "Keep the asserts.",
            "scope": {"language": "python"},
            "enforce": [{"target": "grep", "mode": "no-decrease", "pattern": "^assert "}],
        }))],
    )
    .check(Mode::Changed, &stop())
    .unwrap();
    assert_eq!(o.status, Status::Pass, "{:?}", o.report);
}

/// Counts are totals per rule over the changed files: a match moved to another file is not a
/// decrease; deleting the file that held it is.
#[test]
fn counts_are_totals_deleted_files_included() {
    let keep = || {
        rule(json!({
            "id": "acme/protect", "description": "Keep the protections.",
            "scope": {"language": "any"},
            "enforce": [{"target": "grep", "mode": "no-decrease", "pattern": "prevent_destroy"}],
        }))
    };
    let d = repo(&[("main.tf", "db prevent_destroy\nnet prevent_destroy\n")]);
    put(d.path(), "main.tf", "\n");
    put(d.path(), "db.tf", "db prevent_destroy\n");
    put(d.path(), "net.tf", "net prevent_destroy\n");
    let o = checker(d.path(), vec![keep()])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Pass, "{:?}", o.report);
    let d = repo(&[("db.tf", "db prevent_destroy\n"), ("app.tf", "x\n")]);
    std::fs::remove_file(d.path().join("db.tf")).unwrap();
    let o = checker(d.path(), vec![keep()])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Fail, "{:?}", o.report);
    assert_eq!(
        o.report.findings[0].agent_text(),
        "db.tf Keep the protections. (1 -> 0)"
    );
}

/// A failing check that names no file counts as it is, whatever the base had: an unrelated edit
/// of a file that already lacks what the check wants fails too.
#[test]
fn a_failure_that_names_no_file_counts_whatever_the_base_had() {
    let lacks = || {
        rule(json!({
            "id": "acme/conf", "description": "conf.txt declares REQUIRED.",
            "scope": {"language": "any"},
            "enforce": [{"target": "check", "stage": "lint", "when_changed": ["conf.txt"],
                "run": "grep -q REQUIRED conf.txt || { echo 'conf.txt does not declare REQUIRED'; exit 1; }"}],
        }))
    };
    for before in ["a = 1\n", "REQUIRED\n"] {
        let d = repo(&[("conf.txt", before)]);
        put(d.path(), "conf.txt", "a = 2\n");
        let o = checker(d.path(), vec![lacks()])
            .check(Mode::Changed, &stop())
            .unwrap();
        assert_eq!(o.status, Status::Fail, "{before:?}: {:?}", o.report);
        assert!(
            o.report.findings[0]
                .agent_text()
                .contains("does not declare REQUIRED")
        );
    }
}

/// Findings only in files the change did not touch count when the change caused them: the
/// check runs again on the base tree (reading it through `FORGE_ROOT`, as builtins do), and what
/// it already reported there is not the change's (a note says so).
#[test]
fn findings_in_other_files_count_when_the_change_caused_them() {
    let needs = rule(json!({
        "id": "acme/conf", "description": "conf.txt's value comes from app.txt.",
        "scope": {"language": "any"},
        "enforce": [{"target": "check", "stage": "lint",
            "run": "grep -q REQUIRED \"$FORGE_ROOT/app.txt\" || { echo 'conf.txt:1: needs REQUIRED from app.txt'; exit 1; }"}],
    }));
    // the change removed it from app.txt: the finding in conf.txt is the change's
    let d = repo(&[("app.txt", "REQUIRED\n"), ("conf.txt", "x\n")]);
    put(d.path(), "app.txt", "a = 2\n");
    let o = checker(d.path(), vec![needs.clone()])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Fail, "{:?}", o.report);
    // already missing: the base reports it too
    let d = repo(&[("app.txt", "a = 1\n"), ("conf.txt", "x\n")]);
    put(d.path(), "app.txt", "a = 2\n");
    let o = checker(d.path(), vec![needs])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Pass, "{:?}", o.report);
    assert!(
        o.report
            .notes
            .iter()
            .any(|n| n.text.contains("was already there")),
        "{:?}",
        o.report.notes
    );
}

/// A kube-linter-style finding at line 0 of a changed manifest (about the whole object) counts,
/// whether the manifest already had it or the change brought it.
#[test]
fn a_whole_file_finding_of_a_changed_file_counts() {
    let lint = || {
        rule(json!({
            "id": "acme/kube", "description": "Workloads set readOnlyRootFilesystem.",
            "scope": {"language": "any", "files": ["deploy/*.yaml"]},
            "enforce": [{"target": "check", "stage": "lint",
                "run": "grep -q readOnlyRootFilesystem deploy/web.yaml || { echo 'deploy/web.yaml:0: (object: <no namespace>/web apps/v1, Kind=Deployment) container \"web\" does not have a read-only root file system (check: no-read-only-root-fs)'; exit 1; }"}],
        }))
    };
    for before in [
        "kind: Deployment\nreplicas: 1\n",
        "kind: Deployment\nreadOnlyRootFilesystem: true\n",
    ] {
        let d = repo(&[("deploy/web.yaml", before)]);
        put(
            d.path(),
            "deploy/web.yaml",
            "kind: Deployment\nreplicas: 2\n",
        );
        let o = checker(d.path(), vec![lint()])
            .check(Mode::Changed, &stop())
            .unwrap();
        assert_eq!(o.status, Status::Fail, "{before:?}: {:?}", o.report);
        assert!(o.report.findings[0].agent_text().contains("read-only root"));
    }
}

/// Step 2: a forbid grep fails on every line of a changed file, old or new, names `path:line`
/// and the description, and stops the stages; documentation files are never grepped.
#[test]
fn forbid_in_changed_files_and_never_in_prose() {
    let d = repo(&[("a.py", "eval(x)\n"), ("README.md", "intro\n")]);
    put(d.path(), "a.py", "eval(x)\nok = 1\neval(y)\n");
    put(d.path(), "README.md", "intro\nNever call eval(x).\n");
    let forbid = rule(json!({
        "id": "acme/no-eval", "description": "No eval().",
        "scope": {"language": "any"},
        "enforce": [{"target": "grep", "mode": "forbid", "pattern": "eval\\("}],
    }));
    let lint = check_rule("acme/lint", "lint", "touch lint-ran");
    let o = checker(d.path(), vec![forbid, lint])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Fail);
    let texts: Vec<String> = o.report.findings.iter().map(|f| f.agent_text()).collect();
    assert_eq!(texts, ["a.py:1 No eval().", "a.py:3 No eval()."]);
    assert!(!ran(d.path(), "lint-ran"));
}

/// Step 3: the stages run in order and stop at the first failing one: a failing codegen check
/// stops the run before the typecheck; a passing one lets it run.
#[test]
fn a_failing_codegen_stage_stops_before_the_typecheck() {
    let d = repo(&[("a.py", "x = 1\n")]);
    put(d.path(), "a.py", "x = 2\n");
    let rules = |codegen: &str| {
        vec![
            check_rule("acme/codegen", "codegen", codegen),
            check_rule("acme/types", "typecheck", "touch types-ran"),
        ]
    };
    let o = checker(
        d.path(),
        // stale only after the change (a failure the base already had is not the change's)
        rules("grep -q 'x = 2' a.py || exit 0; echo 'the client is stale'; echo 'run make gen'; echo more; echo more; exit 1"),
    )
    .check(Mode::Changed, &stop())
    .unwrap();
    assert_eq!(o.status, Status::Fail);
    assert!(!ran(d.path(), "types-ran"));
    let m = &o.report.findings[0].message;
    assert!(
        m.starts_with(
            "The generated code is not up to date (expected: acme/codegen):\nthe client is stale"
        ),
        "{m}"
    );
    let o = checker(d.path(), rules("true"))
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Pass);
    assert!(ran(d.path(), "types-ran"));
}

/// A check whose tool is missing is skipped: a note for the person, never a failure.
#[test]
fn a_missing_tool_is_a_note_and_the_check_passes() {
    let d = repo(&[("a.py", "x = 1\n")]);
    put(d.path(), "a.py", "x = 2\n");
    let mut c = checker(
        d.path(),
        vec![check_rule("acme/tests", "test", "vitest run")],
    );
    c.tools = std::sync::Arc::new(forge_check::tools::LocalTools {
        path: Some("/nonexistent".into()),
        ..Default::default()
    });
    let o = c.check(Mode::Changed, &stop()).unwrap();
    assert_eq!(o.status, Status::Pass);
    assert!(o.report.findings.is_empty());
    let n = &o.report.notes[0];
    assert_eq!(n.kind, NoteKind::MissingTool);
    assert_eq!(n.to_string(), "acme/tests: skipped: vitest not installed");
}

/// `when_changed`: the check runs only when one of those files changed.
#[test]
fn when_changed_gates_a_check() {
    let d = repo(&[("a.py", "x = 1\n"), ("migrations/1.sql", "select 1;\n")]);
    put(d.path(), "a.py", "x = 2\n");
    let mut r = check_rule("acme/migrations", "migration", "touch migration-ran");
    if let forge_packs::model::Target::Check(c) = &mut r.enforce[0] {
        c.when_changed = Some(vec!["migrations/**".into()]);
    }
    let o = checker(d.path(), vec![r.clone()])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Pass);
    assert!(!ran(d.path(), "migration-ran"));
    put(d.path(), "migrations/1.sql", "select 2;\n");
    checker(d.path(), vec![r])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert!(ran(d.path(), "migration-ran"));
}

/// A check past its own `timeout` fails, saying so first, with its output until then.
#[test]
fn a_check_past_its_timeout_fails_saying_so() {
    let d = repo(&[("a.py", "x = 1\n")]);
    put(d.path(), "a.py", "x = 2\n");
    let mut r = check_rule("acme/tests", "test", "echo collecting; sleep 5");
    if let forge_packs::model::Target::Check(c) = &mut r.enforce[0] {
        c.timeout = Some(1);
    }
    let o = checker(d.path(), vec![r])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Fail);
    let m = &o.report.findings[0].message;
    assert!(m.starts_with("timed out after 1s and was stopped"), "{m}");
    assert!(m.ends_with("collecting"), "{m}");
}

/// A run whose time budget runs out stops the check: a note (Forge's), never a failure.
#[test]
fn a_spent_budget_is_a_note_not_a_failure() {
    let d = repo(&[("a.py", "x = 1\n")]);
    put(d.path(), "a.py", "x = 2\n");
    let mut opts = stop();
    opts.budget = Duration::from_millis(300);
    let o = checker(d.path(), vec![check_rule("acme/tests", "test", "sleep 5")])
        .check(Mode::Changed, &opts)
        .unwrap();
    assert_eq!(o.status, Status::Pass);
    assert!(o.report.findings.is_empty());
    let n = &o.report.notes[0];
    assert_eq!(n.kind, NoteKind::ForgeFailure);
    assert!(
        n.text
            .starts_with("not checked: the run's time budget ran out"),
        "{n}"
    );
}

/// Lint diagnostics count on every line of a changed file, old or new.
#[test]
fn lint_is_attributed_by_changed_file() {
    let d = repo(&[("a.py", "a = 1\nb = 2\n")]);
    put(d.path(), "a.py", "a = 1\nb = 2\nc = 3\n");
    let lint = |line: u32| {
        check_rule(
            "acme/lint",
            "lint",
            &format!("echo 'a.py:{line}:1: error E1 bad'; exit 1"),
        )
    };
    let o = checker(d.path(), vec![lint(1)])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Fail, "{:?}", o.report);
    assert_eq!(o.report.findings[0].agent_text(), "a.py:1 error E1 bad");
    let o = checker(d.path(), vec![lint(3)])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Fail);
    assert_eq!(o.report.findings[0].agent_text(), "a.py:3 error E1 bad");
    // --all: every diagnostic counts
    let o = checker(d.path(), vec![lint(1)])
        .check(Mode::All, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Fail);
}

/// A check that compared with the base itself (it created `$FORGE_ATTRIBUTED`) keeps its
/// findings wherever they are: a function the change left unused in a file it did not touch.
#[test]
fn self_attributed_findings_are_taken_as_they_are() {
    let d = repo(&[("a.py", "a = 1\n"), ("b.py", "def f(): pass\n")]);
    put(d.path(), "a.py", "a = 2\n");
    let rule = |touch: bool| {
        check_rule(
            "acme/dead",
            "lint",
            &format!(
                "{}echo 'b.py:1 function `f` is unused'; exit 1",
                if touch {
                    ": > \"$FORGE_ATTRIBUTED\"; "
                } else {
                    ""
                }
            ),
        )
    };
    let o = checker(d.path(), vec![rule(false)])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Pass, "{:?}", o.report);
    let o = checker(d.path(), vec![rule(true)])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Fail);
    assert_eq!(
        o.report.findings[0].agent_text(),
        "b.py:1 function `f` is unused"
    );
}

/// A run failing with warnings only passes (a note); with `fail_on_warnings` a warning on an
/// added line fails.
#[test]
fn warnings_count_only_with_fail_on_warnings() {
    let d = repo(&[("a.py", "a = 1\n")]);
    put(d.path(), "a.py", "a = 1\nb = 2\n");
    let mut r = check_rule(
        "acme/lint",
        "lint",
        "echo 'a.py:2:1: warning W1 meh'; exit 1",
    );
    let o = checker(d.path(), vec![r.clone()])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Pass, "{:?}", o.report);
    assert_eq!(o.report.notes[0].text, "ok: only warnings");
    if let forge_packs::model::Target::Check(c) = &mut r.enforce[0] {
        c.fail_on_warnings = Some(true);
    }
    let o = checker(d.path(), vec![r])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Fail);
}

/// A typecheck counts every error in the changed files; one in another file counts only when the
/// change caused it (the base run does not report it).
#[test]
fn typecheck_errors_in_unchanged_files_count_when_the_change_caused_them() {
    let d = repo(&[("a.py", "a = 1\n"), ("old.py", "o = 1\n")]);
    put(d.path(), "a.py", "a = 2\n");
    let o = checker(
        d.path(),
        vec![check_rule(
            "acme/types",
            "typecheck",
            "echo 'old.py:1:1: error: bad type'; exit 1",
        )],
    )
    .check(Mode::Changed, &stop())
    .unwrap();
    assert_eq!(o.status, Status::Pass, "already there: {:?}", o.report);
    // the change in a.py breaks old.py
    let run =
        "grep -q 'a = 1' \"$FORGE_ROOT/a.py\" || { echo 'old.py:1:1: error: a is not 1'; exit 1; }";
    let o = checker(d.path(), vec![check_rule("acme/types", "typecheck", run)])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Fail, "{:?}", o.report);
    assert_eq!(o.report.agent_text(20), "old.py:1 error: a is not 1");
}

/// An unresolved import of a dependency the project declares is the environment's state (the
/// dependency is not installed where the type check looks): a note, not a finding. One of a
/// package the project does not declare stays a finding.
#[test]
fn an_uninstalled_declared_dependency_is_a_note() {
    let d = repo(&[
        ("app.py", "x = 1\n"),
        ("requirements.txt", "beautifulsoup4==4.12.3\n"),
    ]);
    put(
        d.path(),
        "app.py",
        "from bs4 import BeautifulSoup\nimport numpy\n",
    );
    let ty = |modules: &str| {
        format!(
            "st=0; for m in {modules}; do grep -q \"$m\" app.py || continue; st=1; echo \"app.py:1:6: error[unresolved-import] Cannot resolve imported module \\`$m\\`\"; done; echo 'Found 1 diagnostic'; exit $st"
        )
    };
    let o = checker(
        d.path(),
        vec![check_rule("acme/types", "typecheck", &ty("bs4"))],
    )
    .check(Mode::Changed, &stop())
    .unwrap();
    assert_eq!(o.status, Status::Pass, "{:?}", o.report);
    assert_eq!(o.report.agent_text(20), "");
    assert!(
        o.report.notes.iter().any(|n| n.text
            == "dependencies are not installed in the environment Forge type-checks with: beautifulsoup4 (bs4); their imports are not checked until they are"),
        "{:?}",
        o.report.notes
    );
    let o = checker(
        d.path(),
        vec![check_rule("acme/types", "typecheck", &ty("bs4 numpy"))],
    )
    .check(Mode::Changed, &stop())
    .unwrap();
    assert_eq!(o.status, Status::Fail, "{:?}", o.report);
    let text = o.report.agent_text(20);
    assert!(
        text.contains("`numpy`") && !text.contains("`bs4`"),
        "{text}"
    );
}

/// A check that runs in workspace packages gets each changed file in the deepest package that
/// holds it: a package inside another (`clients/apps/web` in `clients`) is checked once.
#[test]
fn a_file_of_a_nested_package_is_checked_once() {
    let d = repo(&[
        ("clients/package.json", "{}"),
        ("clients/apps/web/package.json", "{}"),
        ("clients/apps/web/a.py", "x = 1\n"),
        ("clients/b.py", "x = 1\n"),
    ]);
    put(d.path(), "clients/apps/web/a.py", "x = 2\n");
    put(d.path(), "clients/b.py", "x = 2\n");
    let mut r = ActiveRule::new(rule(json!({
        "id": "acme/lint", "description": "acme/lint.",
        "scope": {"language": "python"},
        "enforce": [{"target": "check", "stage": "lint", "run": "true", "changed_run": "for f in {files}; do echo \"$f:1: error: bad\"; done; exit 1"}],
    })));
    r.dirs = Some(vec!["clients".into(), "clients/apps/web".into()]);
    let o = Checker::new(d.path().to_path_buf(), vec![r])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Fail, "{:?}", o.report);
    let mut paths: Vec<String> = o
        .report
        .findings
        .iter()
        .filter_map(|f| f.path.clone())
        .collect();
    paths.sort();
    assert_eq!(
        paths,
        ["clients/apps/web/a.py", "clients/b.py"],
        "{:?}",
        o.report
    );
}

/// An unresolved import of a declared dependency that is installed in the project's environment
/// is the checker's verdict (a module that release does not have, or makes only at run time):
/// a finding, never "not installed".
#[test]
fn an_installed_dependency_s_unresolved_import_is_a_finding() {
    let d = repo(&[
        ("app.py", "x = 1\n"),
        (
            "requirements.txt",
            "stripe==14.4.1\nbeautifulsoup4==4.12.3\n",
        ),
        (
            ".venv/lib/python3.12/site-packages/stripe-14.4.1.dist-info/top_level.txt",
            "stripe\n",
        ),
    ]);
    put(
        d.path(),
        "app.py",
        "from stripe.params._modify_customer_params import P\nfrom bs4 import BeautifulSoup\n",
    );
    let ty = "st=0; for m in stripe.params._modify_customer_params bs4; do st=1; echo \"app.py:1:6: error[unresolved-import] Cannot resolve imported module \\`$m\\`\"; done; exit $st";
    let o = checker(d.path(), vec![check_rule("acme/types", "typecheck", ty)])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Fail, "{:?}", o.report);
    let text = o.report.agent_text(20);
    assert!(
        text.contains("`stripe.params._modify_customer_params`") && !text.contains("`bs4`"),
        "{text}"
    );
    assert!(
        o.report.notes.iter().any(|n| n.text
            == "dependencies are not installed in the environment Forge type-checks with: beautifulsoup4 (bs4); their imports are not checked until they are"),
        "{:?}",
        o.report.notes
    );
}

/// A failure that names no location is shown under the stage's header with an excerpt; more
/// than 15 attributed findings are capped, the count said at the end of the last one kept.
#[test]
fn failure_text_and_caps() {
    let d = repo(&[("a.py", "")]);
    let body: String = (1..=20).map(|i| format!("v{i} = {i}\n")).collect();
    put(d.path(), "a.py", &body);
    let o = checker(
        d.path(),
        vec![check_rule(
            "acme/lint",
            "lint",
            "i=1; while [ $i -le 20 ]; do echo \"a.py:$i:1: error E$i\"; i=$((i+1)); done; exit 1",
        )],
    )
    .check(Mode::Changed, &stop())
    .unwrap();
    // the count at the end of the last one kept, at its file: an accept of the file covers it
    assert_eq!(o.report.findings.len(), 15);
    assert_eq!(o.report.findings[14].message, "error E15\n... and 5 more");
    assert_eq!(o.report.findings[14].path.as_deref(), Some("a.py"));
    // accepted for the file: every one, the count with them
    let mut c = checker(
        d.path(),
        vec![check_rule(
            "acme/lint",
            "lint",
            "i=1; while [ $i -le 20 ]; do echo \"a.py:$i:1: error E$i\"; i=$((i+1)); done; exit 1",
        )],
    );
    c.accept = vec![accept(
        serde_json::json!({"rule": "acme/lint", "file": "a.py", "reason": "r"}),
    )];
    let o = c.check(Mode::Changed, &stop()).unwrap();
    assert!(o.report.findings.is_empty(), "{:?}", o.report.findings);
    assert_ne!(o.status, Status::Fail);
    let o = checker(
        d.path(),
        vec![check_rule(
            "acme/tests",
            "test",
            "grep -q v1 a.py || exit 0; echo one; echo two; echo three; echo four; exit 1",
        )],
    )
    .check(Mode::Changed, &stop())
    .unwrap();
    assert_eq!(
        o.report.findings[0].message,
        "Tests failed (expected: acme/tests):\none\ntwo\nthree\nfour"
    );
}

/// A whole-project lint run (`--all`) whose output starts with its summary still reads each line
/// naming a file as a finding there, and a diagnostic whose message is below its line (Biome's)
/// reads `path:line category: message`; only output naming no file is one finding about none.
#[test]
fn located_lines_are_findings_whatever_comes_first() {
    let d = repo(&[("a.py", "")]);
    put(d.path(), "a.py", "x == y\n");
    let biome = "printf 'Found 2 errors.\\n  \\342\\234\\227 Some errors were emitted while running checks.\\n\\na.py:1:3 lint/suspicious/noDoubleEquals  FIXABLE  \\342\\224\\201\\342\\224\\201\\342\\224\\201\\n\\n  \\303\\227 Using == may be unsafe.\\n  \\n  > 1 \\342\\224\\202 x == y\\n\\nb.py format \\342\\224\\201\\342\\224\\201\\n\\n  \\303\\227 File content differs from formatting output\\n'; exit 1";
    let o = checker(d.path(), vec![check_rule("acme/lint", "lint", biome)])
        .check(Mode::All, &stop())
        .unwrap();
    let f = &o.report.findings;
    assert_eq!(f.len(), 2, "{f:?}");
    assert_eq!(f[0].path.as_deref(), Some("a.py"));
    assert_eq!(f[0].line, Some(1));
    assert_eq!(
        f[0].agent_text(),
        "a.py:1 lint/suspicious/noDoubleEquals: Using == may be unsafe."
    );
    assert_eq!(f[1].path.as_deref(), Some("b.py"));
    assert_eq!(f[1].message, "File content differs from formatting output");
    // the change's run (a commit, the turn) reads the message too
    let o = checker(d.path(), vec![check_rule("acme/lint", "lint", biome)])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(
        o.report.findings[0].agent_text(),
        "a.py:1 lint/suspicious/noDoubleEquals: Using == may be unsafe."
    );
    // a line naming a file and nothing else reads as its form's message
    let o = checker(
        d.path(),
        vec![check_rule(
            "acme/format",
            "format",
            "echo '[warn] a.py'; echo '[warn] Code style issues found in the above file.'; exit 1",
        )],
    )
    .check(Mode::All, &stop())
    .unwrap();
    assert_eq!(
        o.report.findings[0].agent_text().lines().next(),
        Some("a.py This file is not formatted as Prettier writes it.")
    );
    // naming no file: one finding about none
    let o = checker(
        d.path(),
        vec![check_rule(
            "acme/lint",
            "lint",
            "echo 'config broken'; echo 'see docs'; echo 'x'; echo 'y'; exit 1",
        )],
    )
    .check(Mode::All, &stop())
    .unwrap();
    assert_eq!(o.report.findings.len(), 1, "{:?}", o.report.findings);
    assert!(o.report.findings[0].path.is_none());
}

/// A rule with `where` needs the types engine: without one it is a note, never a finding.
#[test]
fn a_typed_rule_without_the_types_engine_is_a_note() {
    let d = repo(&[("a.py", "")]);
    put(d.path(), "a.py", "x.query()\n");
    let typed = rule(json!({
        "id": "acme/typed", "description": "No query().",
        "scope": {"language": "python"},
        "enforce": [{"target": "ast-grep", "mode": "forbid",
            "rule": {"pattern": "$S.query()"},
            "where": {"S": {"type": {"module": "sqlalchemy.orm", "name": "Session"}}}}],
    }));
    let o = checker(d.path(), vec![typed])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Pass);
    let n = &o.report.notes[0];
    assert_eq!(n.kind, NoteKind::NotEnforced);
    assert_eq!(
        n.text,
        "not enforced: its matches need the types engine, which is not available"
    );
}

/// After an edit: `advise` rules report on added lines as advice (never a failure), and the
/// `check` stages other than format and lint do not run.
#[test]
fn after_an_edit_advice_and_no_later_stages() {
    let d = repo(&[("a.py", "a = 1\n")]);
    put(d.path(), "a.py", "a = 1\nprint(a)\n");
    let advise = rule(json!({
        "id": "acme/no-print", "description": "Prefer logging to print().",
        "scope": {"language": "python"},
        "enforce": [{"target": "grep", "mode": "advise", "pattern": "print\\("}],
    }));
    let tests = check_rule("acme/tests", "test", "touch tests-ran");
    let c = checker(d.path(), vec![advise, tests]);
    let o = c
        .check_files(&["a.py".to_string()], None, &Options::post_edit(exe()))
        .unwrap();
    assert_eq!(o.status, Status::AdviceOnly);
    assert_eq!(o.report.findings[0].severity, Severity::Advice);
    assert_eq!(
        o.report.agent_text(20),
        "a.py:2 Advice: Prefer logging to print()."
    );
    assert!(!ran(d.path(), "tests-ran"));
    // at Stop and in CI, advise-mode patterns are not run
    let o = c.check(Mode::Changed, &stop()).unwrap();
    assert!(o.report.findings.is_empty(), "{:?}", o.report);
}

/// What the person reads (rule ids, then the notes) and the JSON for scripts; the agent's
/// text has no rule id and no note.
#[test]
fn person_text_json_and_agent_text() {
    let d = repo(&[("a.py", "a = 1\n")]);
    put(d.path(), "a.py", "a = 1\neval(a)\n");
    let forbid = rule(json!({
        "id": "acme/no-eval", "description": "No eval().",
        "scope": {"language": "python"},
        "enforce": [{"target": "grep", "mode": "forbid", "pattern": "eval\\("}],
    }));
    let mut c = checker(
        d.path(),
        vec![forbid, check_rule("acme/tests", "test", "vitest")],
    );
    c.tools = std::sync::Arc::new(forge_check::tools::LocalTools {
        path: Some("/nonexistent".into()),
        ..Default::default()
    });
    let o = c.check(Mode::Changed, &stop()).unwrap();
    assert_eq!(o.report.agent_text(20), "a.py:2 No eval().");
    assert_eq!(
        forge_check::output::person_text(&o),
        "acme/no-eval a.py:2 No eval().\n"
    );
    let v = forge_check::output::json(&o);
    assert_eq!(v["status"], "fail");
    assert_eq!(v["exit"], 1);
    assert_eq!(v["findings"][0]["rule"], "acme/no-eval");
    assert_eq!(v["findings"][0]["agent_text"], "a.py:2 No eval().");
    // the stage step was not reached: no note; a run that reaches it has one
    put(d.path(), "a.py", "a = 2\n");
    let o = c.check(Mode::Changed, &stop()).unwrap();
    assert_eq!(
        forge_check::output::person_text(&o),
        "Notes:\n  acme/tests: skipped: vitest not installed\n"
    );
    assert_eq!(o.report.agent_text(20), "");
}

/// Every typecheck error in a changed file counts, the ones the base already had included, and
/// no base run is needed for them.
#[test]
fn typecheck_errors_of_a_changed_file_all_count() {
    let run = "n=0; while read -r l; do n=$((n+1)); case $l in *bad*) echo \"a.py:$n:1: error: $l is bad\"; st=1 ;; esac; done < a.py; exit ${st:-0}";
    let d = repo(&[("a.py", "bad1\nok\n")]);
    put(d.path(), "a.py", "bad1\nok\nbad2\n");
    let o = checker(d.path(), vec![check_rule("acme/types", "typecheck", run)])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Fail, "{:?}", o.report);
    assert_eq!(
        o.report.agent_text(20),
        "a.py:1 error: bad1 is bad\na.py:3 error: bad2 is bad"
    );
}

/// The builtin protocol: a finding the user accepted (forge.yaml `accept:`, by its exact text)
/// is dropped; notes go to the notes file as JSON lines; the status is 1 only for an error.
#[test]
fn builtin_protocol_accepts_and_notes() {
    use forge_core::builtin::{BuiltinCtx, Scope};
    use forge_core::{Finding, Note, Report};
    let d = tempfile::tempdir().unwrap();
    let notes = d.path().join("notes");
    let ctx = BuiltinCtx {
        root: d.path().to_path_buf(),
        base: None,
        changed: vec![],
        rule: "acme/ratchet".into(),
        scope: Scope::Changed,
        accepted: vec!["pyproject.toml:3 ruff ignore E501 added".into()],
        notes_file: Some(notes.clone()),
    };
    let report = |msg: &str| Report {
        findings: vec![Finding::error("acme/ratchet", msg).at("pyproject.toml", Some(3))],
        notes: vec![Note::new(NoteKind::Environment, "ruff 0.6 read the config")],
    };
    assert_eq!(ctx.finish(report("ruff ignore E501 added")), 0, "accepted");
    assert_eq!(ctx.finish(report("ruff ignore E722 added")), 1);
    let text = std::fs::read_to_string(&notes).unwrap();
    assert_eq!(text.lines().count(), 2, "{text}");
    let n: Note = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    assert_eq!(n.kind, NoteKind::Environment);
}

/// `--since` a ref with no merge base fails with what to fetch.
#[test]
fn since_without_a_merge_base_says_what_to_fetch() {
    let d = repo(&[("a.py", "a\n")]);
    let e = ChangeSet::compute(d.path(), Mode::Since("origin/nope".into())).unwrap_err();
    assert_eq!(
        e.to_string(),
        "no merge base for origin/nope and HEAD (fetch it: git fetch origin <branch>, or check out with fetch-depth: 0)"
    );
}

fn accept(v: Value) -> forge_packs::model::Accept {
    serde_json::from_value(v).expect("accept entry")
}

/// forge.yaml `accept:` (§10.5) holds for every kind of finding: by rule and file (a glob; for
/// a count over several files, every one of them), by the finding's text (with or without its
/// `path:line`), or both. An accepted failure no longer fails, so the later steps run.
#[test]
fn accepted_findings_of_every_kind_are_dropped() {
    let forbid = || {
        rule(json!({
            "id": "acme/no-print", "description": "No print().",
            "scope": {"language": "python"},
            "enforce": [{"target": "grep", "mode": "forbid", "pattern": "print\\("}],
        }))
    };
    let count = || {
        rule(json!({
            "id": "acme/no-more-noqa", "description": "No new noqa comments.",
            "scope": {"language": "python"},
            "enforce": [{"target": "grep", "mode": "no-increase", "pattern": "# noqa"}],
        }))
    };
    let lint = || {
        check_rule(
            "acme/lint",
            "lint",
            "touch lint-ran; echo 'scripts/run.py:2:1: error E1 bad'; exit 1",
        )
    };
    let d = repo(&[
        ("app/a.py", "x = 1\n"),
        ("app/b.py", "y = 1\n"),
        ("scripts/run.py", "z = 1\n"),
    ]);
    put(d.path(), "app/a.py", "x = 1\nprint(x)\n");
    put(d.path(), "app/b.py", "y = 1  # noqa\n");
    put(d.path(), "scripts/run.py", "z = 1\nw = 2  # noqa\n");
    let run = |accepts: Vec<Value>| {
        let mut c = checker(d.path(), vec![forbid(), count(), lint()]);
        c.accept = accepts.into_iter().map(accept).collect();
        let _ = std::fs::remove_file(d.path().join("lint-ran"));
        c.check(Mode::Changed, &stop()).unwrap()
    };
    // nothing accepted: the count fails first and stops the run
    let o = run(vec![]);
    assert_eq!(o.status, Status::Fail);
    assert_eq!(
        o.report.findings[0].agent_text(),
        "No new noqa comments. (0 -> 2) in app/b.py, scripts/run.py"
    );
    // a count over two files: a file glob covering only one of them does not hold
    let o = run(vec![
        json!({"rule": "acme/no-more-noqa", "file": "app/**", "reason": "legacy"}),
    ]);
    assert_eq!(o.report.findings[0].rule, "acme/no-more-noqa");
    // covering both: the count passes, the forbid rule is next
    let o = run(vec![
        json!({"rule": "acme/no-more-noqa", "file": "{app,scripts}/*.py", "reason": "legacy"}),
    ]);
    assert_eq!(o.status, Status::Fail);
    assert_eq!(o.report.findings[0].agent_text(), "app/a.py:2 No print().");
    // the forbid finding by its message alone (its line moves), and the check's by file
    let o = run(vec![
        json!({"rule": "acme/no-more-noqa", "file": "**/*.py", "reason": "legacy"}),
        json!({"rule": "acme/no-print", "change": "No print().", "reason": "a CLI"}),
        json!({"rule": "acme/lint", "file": "scripts/run.py", "reason": "generated"}),
    ]);
    assert_eq!(o.status, Status::Pass, "{:?}", o.report);
    assert!(o.report.findings.is_empty());
    assert!(ran(d.path(), "lint-ran"), "the stages ran");
    // by the full text: path, line and message must all be the finding's
    let o = run(vec![
        json!({"rule": "acme/no-more-noqa", "file": "**", "reason": "legacy"}),
        json!({"rule": "acme/no-print", "change": "app/a.py:2 No print().", "reason": "x"}),
        json!({"rule": "acme/lint", "file": "scripts/run.py", "change": "scripts/run.py:3 error E1 bad", "reason": "x"}),
    ]);
    assert_eq!(o.status, Status::Fail);
    assert_eq!(o.report.findings.len(), 1, "{:?}", o.report.findings);
    assert_eq!(
        o.report.findings[0].agent_text(),
        "scripts/run.py:2 error E1 bad"
    );
    // another rule's entry never holds
    let o = run(vec![
        json!({"rule": "acme/other", "file": "**", "reason": "x"}),
    ]);
    assert_eq!(o.report.findings[0].rule, "acme/no-more-noqa");
}

/// The person whose commit the commit-time check refused reads the entry that would accept each
/// failing finding; the agent never does.
#[test]
fn a_refused_commit_says_how_to_accept() {
    let d = repo(&[("app/a.py", "x = 1\n")]);
    put(d.path(), "app/a.py", "x = 1\nprint(x)\n");
    let o = checker(
        d.path(),
        vec![rule(json!({
            "id": "acme/no-print", "description": "No print().",
            "scope": {"language": "python"},
            "enforce": [{"target": "grep", "mode": "forbid", "pattern": "print\\("}],
        }))],
    )
    .check(Mode::Changed, &stop())
    .unwrap();
    // no forge.yaml: the whole file, with the version it needs
    let hint = forge_check::output::accept_hint(&o, None, "0.6");
    assert_eq!(
        hint,
        "\nTo accept one of these instead of fixing it, create forge.yaml with its entry, with your reason (it then holds for that rule in that file):\nforge: \"0.6\"\naccept:\n  - {rule: acme/no-print, file: \"app/a.py\", reason: \"<why>\"}\n"
    );
    let entry = "  - {rule: acme/no-print, file: \"app/a.py\", reason: \"<why>\"}\n";
    // a forge.yaml without accept: the list to add; with one, the entry for it
    let hint = forge_check::output::accept_hint(&o, Some("forge: \"0.6\"\n"), "0.6");
    assert!(hint.ends_with(&format!(":\naccept:\n{entry}")), "{hint}");
    let hint = forge_check::output::accept_hint(
        &o,
        Some("forge: \"0.6\"\naccept:\n  - {rule: x/y, file: a, reason: r}\n"),
        "0.6",
    );
    assert!(
        hint.contains("add its entry to the accept: list of forge.yaml"),
        "{hint}"
    );
    assert!(
        hint.ends_with(&format!(":\n{entry}")) && !hint.contains("\naccept:\n"),
        "{hint}"
    );
    // pasted into an empty repository, the snippet is a valid forge.yaml
    let snippet = forge_check::output::accept_hint(&o, None, "0.6");
    let yaml = snippet
        .split_once(":\n")
        .unwrap()
        .1
        .replace("<why>", "a CLI");
    put(d.path(), "forge.yaml", &yaml);
    assert!(
        forge_packs::load_project_config(d.path())
            .unwrap()
            .is_some()
    );
    assert!(!o.report.agent_text(40).contains("forge.yaml"));
    // the entry it gives, filled in, accepts the finding
    let yaml = "forge: \"0.6\"\naccept:\n  - {rule: acme/no-print, file: \"app/a.py\", reason: \"a CLI\"}\n";
    put(d.path(), "forge.yaml", yaml);
    let config = forge_packs::load_project_config(d.path()).unwrap().unwrap();
    let mut c = checker(
        d.path(),
        vec![rule(json!({
            "id": "acme/no-print", "description": "No print().",
            "scope": {"language": "python"},
            "enforce": [{"target": "grep", "mode": "forbid", "pattern": "print\\("}],
        }))],
    );
    c.accept = config.accept.unwrap();
    assert_eq!(
        c.check(Mode::Changed, &stop()).unwrap().status,
        Status::Pass
    );
    // an entry naming neither a file nor a change is refused
    put(
        d.path(),
        "forge.yaml",
        "forge: \"0.6\"\naccept:\n  - {rule: acme/no-print, reason: everywhere}\n",
    );
    let e = forge_packs::load_project_config(d.path()).unwrap_err();
    assert!(e.to_string().contains("give file, change or both"), "{e}");
}

/// A failing test counts whatever its cause, the environment's included, and whether it failed
/// before the change or not: the agent reads the failure as the run printed it.
#[test]
fn a_failing_test_counts_whatever_its_cause() {
    let d = repo(&[("a.py", "x = 1\n")]);
    put(d.path(), "a.py", "x = 2\n");
    let tests = check_rule(
        "acme/tests",
        "test",
        "echo 'FAILED tests/test_db.py::test_connect - ConnectionRefusedError: [Errno 111] Connection refused'; exit 1",
    );
    let o = checker(d.path(), vec![tests])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.status, Status::Fail, "{:?}", o.report);
    let text = o.report.agent_text(20);
    assert!(
        text.contains("test_connect - ConnectionRefusedError"),
        "{text}"
    );
    assert!(
        !text.contains("start of the turn") && !text.contains("environmental"),
        "{text}"
    );
}

/// The checker with the roles forge.yaml's `files:` makes of Forge's defaults.
fn checker_with_files(root: &Path, rules: Vec<Rule>, files: Value) -> Checker {
    let cfg: indexmap::IndexMap<String, forge_packs::model::RoleChange> =
        serde_json::from_value(files).unwrap();
    let roles = forge_detect::roles::resolve_roles(forge_packs::roles::builtin(), None, Some(&cfg))
        .unwrap();
    let mut c = checker(root, rules);
    c.roles = forge_check::scope::Roles::from_map(
        roles.iter().map(|(n, r)| (n.clone(), r.globs())).collect(),
    );
    c
}

/// What is never part of a change (the role `installed-dependencies`) and which deleted files
/// are tests (the role `test-files`) are pack data a project changes in forge.yaml.
#[test]
fn excluded_paths_and_deleted_tests_are_roles_a_project_changes() {
    let d = repo(&[("checks/c.py", "x = 1\n"), ("tests/t.py", "y = 1\n")]);
    put(d.path(), "deps/a.py", "eval(x)\n");
    put(d.path(), "node_modules/m/a.py", "eval(x)\n");
    std::fs::remove_file(d.path().join("checks/c.py")).unwrap();
    let forbid = || {
        rule(json!({
            "id": "acme/no-eval", "description": "No eval().",
            "scope": {"language": "any"},
            "enforce": [{"target": "grep", "mode": "forbid", "pattern": "eval\\("}],
        }))
    };
    let texts = |o: &forge_check::Outcome| -> Vec<String> {
        o.report.findings.iter().map(|f| f.agent_text()).collect()
    };
    // Forge's defaults: node_modules is left out, deps/ is checked, checks/c.py is no test
    let o = checker(d.path(), vec![forbid()])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(texts(&o), ["deps/a.py:1 No eval()."]);
    // the project's: deps/ is installed dependencies, checks/ holds tests
    let c = checker_with_files(
        d.path(),
        vec![forbid()],
        json!({"installed-dependencies": {"add": ["deps/**"]}, "test-files": {"add": ["checks/*"]}}),
    );
    let o = c.check(Mode::Changed, &stop()).unwrap();
    assert_eq!(
        texts(&o),
        [
            "checks/c.py This test file was deleted: restore it (removing tests is the user's decision: ask them)."
        ]
    );
}

/// A rule's `when.facts` (§6.1) is judged when it runs, on this machine: `db.url` and
/// `db.host` read `.env` here. A rule the facts leave out does not run; a check target with a
/// `note` is reported skipped.
#[test]
fn facts_gate_a_rule_when_it_runs() {
    if std::env::var_os("DATABASE_URL").is_some() {
        // the process environment decides db.url before .env
        return;
    }
    let d = repo(&[
        (".env", "DATABASE_URL=mysql://app@db.example.com/app\n"),
        ("a.py", "a = 1\n"),
    ]);
    put(d.path(), "a.py", "a = 1\nprint(a)\n");
    let forbid = rule(json!({
        "id": "acme/no-print", "description": "No print().",
        "scope": {"language": "python"},
        "when": {"facts": {"db.url": ["none", "postgresql"]}},
        "enforce": [{"target": "grep", "mode": "forbid", "pattern": "print\\("}],
    }));
    let local = rule(json!({
        "id": "acme/migrations", "description": "Migrations run.",
        "scope": {"language": "python"},
        "when": {"facts": {"db.host": "local"}, "note": "no local database"},
        "enforce": [{"target": "check", "stage": "lint", "run": "touch migrations-ran"}],
    }));
    let o = checker(d.path(), vec![forbid.clone(), local.clone()])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert!(o.report.findings.is_empty(), "{:?}", o.report);
    assert!(!ran(d.path(), "migrations-ran"));
    let n = o
        .report
        .notes
        .iter()
        .find(|n| n.rule.as_deref() == Some("acme/migrations"))
        .expect("the skip note");
    assert_eq!(
        (n.kind, n.text.as_str()),
        (NoteKind::Environment, "skipped: no local database")
    );
    // a local Postgres: both run
    put(
        d.path(),
        ".env",
        "export DATABASE_URL=\"postgresql://app@localhost:5432/app\"\n",
    );
    let o = checker(d.path(), vec![forbid])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert_eq!(o.report.agent_text(20), "a.py:2 No print().");
    let o = checker(d.path(), vec![local])
        .check(Mode::Changed, &stop())
        .unwrap();
    assert!(o.report.notes.is_empty(), "{:?}", o.report);
    assert!(ran(d.path(), "migrations-ran"));
}
