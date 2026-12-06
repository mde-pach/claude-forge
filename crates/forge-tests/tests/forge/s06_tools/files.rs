//! 06.1–06.10 and 06.148: tool files, command models and formatters.

use forge_tests::{Pack, Project, json};

use super::support::*;

#[test]
fn s06_1_a_tool_file_naming_itself_is_refused() {
    for field in ["id", "name", "tool"] {
        let p = Project::new();
        let mut tool = gg();
        tool[field] = json!("gg");
        p.pack(&Pack::new("t").tool("gg", tool));

        let issues = p.load_errors();

        assert!(
            issues.iter().any(|i| i["file"].as_str().is_some_and(|f| f.ends_with(".forge/packs/t/tools/gg.yaml"))
                && i["pointer"] == format!("/{field}")),
            "no load issue at /{field}: {issues:#?}"
        );
    }
}

#[test]
fn s06_3_a_project_tool_replaces_the_bundled_one_and_status_lists_it() {
    let p = Project::new();
    p.pack(&Pack::new("t").tool("actionlint", bundled_without_provision(ACTIONLINT)));

    let run = p.forge(["status"]);

    run.success().stdout_has("actionlint").stdout_has(".forge/packs/t/tools/actionlint.yaml");
}

#[test]
fn s06_4_a_project_tool_with_provision_or_serve_is_refused() {
    for section in ["provision", "serve"] {
        let p = Project::new();
        let mut tool = gg();
        tool[section] = json!({"version": "1.0.0"});
        p.pack(&Pack::new("t").tool("gg", tool));

        p.assert_refused("tools/gg.yaml",
            &format!(
                "invalid tool: gg has a {section} section; Forge downloads and serves only what its bundled packs declare"
            ),
        );
    }
}

#[test]
fn s06_5_a_project_pin_no_bundled_tool_pins_is_refused() {
    let p = Project::new();
    let mut tool = gg();
    tool["source"] = json!(["pinned"]);
    p.pack(&Pack::new("t").tool("gg", tool));

    p.assert_refused("tools/gg.yaml", "invalid tool: gg pins a release no bundled pack pins");
}

#[test]
fn s06_5_b_a_replaced_pinned_tool_keeps_the_bundled_pin() {
    let p = actionlint_project();
    actionlint_exe();
    p.pack(&Pack::new("u").tool("actionlint", bundled_without_provision(ACTIONLINT)));

    let run = p.check_all();

    run.exit(1).has_finding_at("t/workflows", ".github/workflows/ci.yml");
}

#[test]
fn s06_6_a_tool_of_an_inactive_pack_is_known() {
    let p = Project::new();
    p.pack(
        // Not named `tools`: a pack named after a reserved directory is refused (02.35).
        &Pack::new("linters").when(json!({"files": ["never-here/**"]})).tool("gg", gg()),
    );
    p.pack(&Pack::new("t").rule("no-todo", run_rule("gg", "lint")));
    p.file("app.txt", "x\nTODO here\n");

    let run = p.check_all();

    run.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s06_7_a_tool_file_the_schema_refuses_stops_every_command() {
    let p = Project::new();
    let mut tool = gg();
    tool["operations"] = json!(5);
    p.pack(&Pack::new("t").tool("gg", tool));

    for args in [vec!["check", "--all"], vec!["status"]] {
        let run = p.forge(args);
        run.exit(2);
        let text = run.output();
        assert!(
            text.contains(".forge/packs/t/tools/gg.yaml") && text.contains("/operations"),
            "the message names the file and the field\n{run:?}"
        );
    }
}

/// A policy that denies `rm` wherever it runs.
fn no_rm() -> forge_tests::Value {
    json!({
        "description": "No rm.",
        "guards": [{"decision": "deny", "command": {"name": ["rm"]}, "reason": "rm is not used here"}],
        "tests": {"match": ["rm -rf build"], "no_match": ["ls"]}
    })
}

#[test]
fn s06_8_a_a_project_command_model_replaces_the_bundled_one() {
    let p = Project::new();
    p.pack(&Pack::new("t").policy("no-rm", no_rm()).command("eval", json!({"does": "read"})));
    p.forge(["apply", "--yes"]).success();
    let s = p.session();

    let answer = s.pre_tool(&s.bash("eval rm -rf build"));

    answer.no_opinion();
}

#[test]
fn s06_8_b_a_project_command_model_adds_a_command() {
    let p = Project::new();
    p.pack(&Pack::new("t").policy("no-rm", no_rm()).command("myeval", json!({"interprets": "argument"})));
    p.forge(["apply", "--yes"]).success();
    let s = p.session();

    let answer = s.pre_tool(&s.bash("myeval rm -rf build"));

    answer.denies("rm is not used here");
}

#[test]
fn s06_9_a_command_model_naming_an_unknown_fact_is_refused() {
    let p = Project::new();
    p.pack(&Pack::new("t").command("mytool", json!({"managed_by": "no.such-fact"})));

    let issues = p.load_errors();

    assert!(
        issues.iter().any(|i| i["file"].as_str().is_some_and(|f| f.ends_with("commands/mytool.yaml"))
            && i["pointer"] == "/managed_by"),
        "{issues:#?}"
    );
}

#[test]
fn s06_148_a_formatting_operation_not_reading_stdin_is_refused() {
    let p = Project::new();
    let mut tool = gg();
    tool["operations"]["lint"]["formats"] = json!(true);
    p.pack(&Pack::new("t").tool("gg", tool));

    p.assert_refused(
        "tools/gg.yaml",
        "an operation that formats reads standard input and takes one file (`stdin: true`, `files: one`)",
    );
}
