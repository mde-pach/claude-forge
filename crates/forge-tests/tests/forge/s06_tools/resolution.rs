//! 06.11–06.32: source and resolution.

use forge_tests::{Pack, Project, json};

use super::support::*;

/// A project whose pack `t` has `tool` as `gg` and the rule `t/no-todo`, and a text file with a TODO at line 2.
fn with_tool(tool: forge_tests::Value) -> Project {
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .tool("gg", tool)
            .rule("no-todo", run_rule("gg", "lint")),
    );
    p.file("app.txt", "x\nTODO here\n");
    p
}

/// `gg` whose source is the repository's own install only.
fn project_only(options: forge_tests::Value) -> forge_tests::Value {
    let mut tool = gg();
    tool["source"] = if options.is_null() {
        json!(["project"])
    } else {
        json!([{"project": options}])
    };
    tool
}

/// A Python project root with a virtual environment holding a copy of git as `.venv/bin/gg`.
fn venv_with_gg(p: &Project) {
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0\"\n",
    );
    p.file(".venv/pyvenv.cfg", "home = /usr/bin\n");
    copy_exe(p, &real_git(), ".venv/bin/gg");
}

#[test]
fn s06_12_a_version_is_kept_in_the_facts_cache_across_runs() {
    let p = with_tool(gg());

    check_all(&p).exit(1);

    assert!(
        some_file_has(&p.state_root().join("facts"), &git_version()),
        "{} holds git's version",
        p.state_root().join("facts").display()
    );
}

#[test]
fn s06_13_an_uncached_version_is_never_kept() {
    let mut tool = gg();
    tool["version"] = json!({"cached": false});
    let p = with_tool(tool);

    check_all(&p).exit(1);

    assert!(
        !some_file_has(&p.state_root().join("facts"), &git_version()),
        "the facts cache keeps a version marked cached: false"
    );
}

#[test]
fn s06_17_a_project_entry_finds_the_tool_in_the_units_environment() {
    let p = with_tool(project_only(json!(null)));
    venv_with_gg(&p);

    let run = check_all(&p);

    run.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s06_19_a_project_entry_never_takes_a_machine_copy() {
    let p = Project::new();
    let mut tool = gg();
    tool["source"] = json!(["project"]);
    p.pack(
        &Pack::new("t")
            .tool("git", tool)
            .rule("no-todo", run_rule("git", "lint")),
    );
    p.file("app.txt", "TODO\n");

    let run = check_all(&p);

    run.success().no_finding(RULE);
    assert_note_starts(
        &run,
        "missing-tool",
        "skipped: git is not installed (looked in ",
    );
}

#[test]
fn s06_20_a_configured_project_entry_yields_nothing_where_the_tool_is_not_configured() {
    let mut tool = project_only(json!({"configured": true}));
    tool["config"] = json!({"locations": [{"file": "gg.toml"}], "dialect": "toml"});
    let p = with_tool(tool);
    venv_with_gg(&p);

    let unconfigured = check_all(&p);
    p.file("gg.toml", "# gg's settings\n");
    let configured = check_all(&p);

    // The bundled python pack is active too, and its type check fails on the made-up .venv: only `t` is judged.
    unconfigured.no_finding(RULE);
    assert_note_starts(
        &unconfigured,
        "missing-tool",
        "skipped: gg is not installed",
    );
    configured.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s06_22_a_path_entry_takes_the_first_of_its_path_names() {
    let mut tool = gg();
    tool["source"] = json!([{"path": {"path_names": ["forge-test-no-such-program", "git"]}}]);
    let p = with_tool(tool);

    let run = check_all(&p);

    run.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s06_23_the_search_path_is_the_path_forge_started_with() {
    let mut tool = gg();
    tool["source"] = json!(["path"]);
    let p = with_tool(tool);
    on_path(&p, "extra-bin", "gg", &real_git());

    let run = check_all(&p);

    run.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s06_24_a_an_absent_pin_is_installed_when_downloads_are_allowed() {
    let p = actionlint_project();

    let run = p.cold(["check", "--all", "--json"]).run();

    run.exit(1)
        .has_finding_at("t/workflows", ".github/workflows/ci.yml");
}

#[test]
fn s06_24_b_without_downloads_a_pin_on_the_path_is_used() {
    let p = actionlint_project();
    on_path(&p, "extra-bin", "actionlint", &actionlint_exe());

    let run = p.cold(["check", "--all", "--json"])
        .env("FORGE_NO_DOWNLOAD", "1")
        .run();

    run.exit(1)
        .has_finding_at("t/workflows", ".github/workflows/ci.yml");
}

#[test]
fn s06_24_c_without_downloads_and_no_copy_a_pin_yields_nothing() {
    let p = actionlint_project();
    let pin = bundled_pin(ACTIONLINT);

    let run = p.cold(["check", "--all", "--json"])
        .env("FORGE_NO_DOWNLOAD", "1")
        .run();

    run.success().no_finding("t/workflows");
    assert_one_note(
        &run,
        "missing-tool",
        "t/workflows",
        &format!("skipped: Forge's actionlint {pin} is not installed"),
    );
}

#[test]
fn s06_25_a_copy_of_another_version_on_the_path_is_pin_missing() {
    let p = actionlint_project();
    let pin = bundled_pin(ACTIONLINT);
    let link = on_path(&p, "extra-bin", "actionlint", &real_git());

    let run = p.cold(["check", "--all", "--json"])
        .env("FORGE_NO_DOWNLOAD", "1")
        .run();

    run.success().no_finding("t/workflows");
    assert_one_note(
        &run,
        "missing-tool",
        "t/workflows",
        &format!(
            "skipped: Forge's actionlint {pin} is not installed; the actionlint on PATH ({}) is {}",
            link.display(),
            git_version()
        ),
    );
}

/// `gg2`: git again, whose lint looks for FIXME instead of TODO.
fn gg2() -> forge_tests::Value {
    let mut tool = gg();
    tool["versions"]["ranges"][0]["ops"]["lint"] =
        json!(["grep", "--no-index", "-n", "-e", "FIXME", "--", "{files}"]);
    tool
}

#[test]
fn s06_26_a_the_first_substitute_whose_condition_holds_replaces_the_tool() {
    let p = Project::new();
    let mut tool = gg();
    tool["substitutes"] = json!([{"tool": "gg2", "when": {"files": ["use-gg2"]}}]);
    p.pack(
        &Pack::new("t")
            .tool("gg", tool)
            .tool("gg2", gg2())
            .rule("no-todo", run_rule("gg", "lint")),
    );
    p.file("app.txt", "TODO one\nFIXME two\n");
    p.file("use-gg2", "");

    let run = check_all(&p);

    assert_eq!(
        finding_tuples(&run, RULE),
        vec![("app.txt".to_string(), 2, "FIXME two".to_string())],
        "{run:?}"
    );
}

#[test]
fn s06_26_b_a_when_unavailable_substitute_stands_in_only_for_an_unavailable_tool() {
    let p = Project::new();
    let mut tool = gg();
    tool["source"] = json!(["project"]);
    tool["substitutes"] = json!([{"tool": "gg2", "when_unavailable": true}]);
    p.pack(
        &Pack::new("t")
            .tool("gg", tool)
            .tool("gg2", gg2())
            .rule("no-todo", run_rule("gg", "lint")),
    );
    p.file("app.txt", "TODO one\nFIXME two\n");

    let run = check_all(&p);

    assert_eq!(
        finding_tuples(&run, RULE),
        vec![("app.txt".to_string(), 2, "FIXME two".to_string())],
        "{run:?}"
    );
}

#[test]
fn s06_27_notes_name_the_substitute_that_runs() {
    let p = Project::new();
    let mut tool = gg();
    tool["substitutes"] = json!([{"tool": "gg2", "when": {"files": ["use-gg2"]}}]);
    let mut sub = gg2();
    sub["source"] = json!(["project"]);
    p.pack(
        &Pack::new("t")
            .tool("gg", tool)
            .tool("gg2", sub)
            .rule("no-todo", run_rule("gg", "lint")),
    );
    p.file("app.txt", "TODO\n");
    p.file("use-gg2", "");

    let run = check_all(&p);

    run.success();
    assert_note_starts(&run, "missing-tool", "skipped: gg2 is not installed");
}

#[test]
fn s06_28_an_uncovered_version_with_uncovered_absent_is_not_covered() {
    let mut tool = gg();
    tool["version"] = json!({"uncovered": "absent"});
    tool["versions"]["ranges"][0]["from"] = json!("99.0.0");
    let p = with_tool(tool);
    let v = git_version();

    let run = check_all(&p);

    run.success().no_finding(RULE);
    assert_one_note(
        &run,
        "not-enforced",
        RULE,
        &format!(
            "not enforced: no Forge tool file covers gg {v} (Forge drives gg 99.0.0 and later)"
        ),
    );
}

#[test]
fn s06_29_a_not_installed_gives_exactly_one_note() {
    let mut tool = gg();
    tool["source"] = json!([{"path": {"path_names": ["forge-test-no-such-program"]}}]);
    let p = with_tool(tool);

    let run = check_all(&p);

    run.success();
    let notes = note_texts(&run, "missing-tool");
    assert_eq!(notes.len(), 1, "{run:?}");
    assert!(
        notes[0].starts_with("skipped: gg is not installed (looked in "),
        "{run:?}"
    );
}

#[test]
fn s06_29_b_a_version_that_cannot_be_read_is_version_unreadable() {
    let mut tool = gg();
    tool["version"] = json!({"args": ["rev-parse", "--is-inside-work-tree"]});
    let p = with_tool(tool);

    let run = check_all(&p);

    run.success().no_finding(RULE);
    assert_one_note(
        &run,
        "missing-tool",
        RULE,
        "skipped: the version of gg could not be read",
    );
}

#[test]
fn s06_30_an_unavailable_tool_passes_its_rule_with_the_note_attached() {
    let mut tool = gg();
    tool["source"] = json!(["project"]);
    let p = with_tool(tool);

    let run = check_all(&p);

    run.success().no_finding(RULE);
    assert_eq!(run.json()["status"], "pass", "{run:?}");
    assert!(
        run.notes()
            .iter()
            .any(|n| n["kind"] == "missing-tool" && n["rule"] == RULE),
        "{run:?}"
    );
}

#[test]
fn s06_31_a_missing_tool_is_named_by_its_label() {
    let mut tool = gg();
    tool["source"] = json!(["project"]);
    tool["label"] = json!("gg 9 or later");
    let p = with_tool(tool);

    let run = check_all(&p);

    assert_note_starts(
        &run,
        "missing-tool",
        "skipped: gg 9 or later is not installed (looked in ",
    );
}
