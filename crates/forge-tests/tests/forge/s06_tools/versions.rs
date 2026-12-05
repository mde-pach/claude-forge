//! 06.33–06.42 and 06.144: versions and operations.

use forge_tests::{Pack, Project, Value, json};

use super::support::*;

/// A project whose pack `t` has `tool` as `gg`, `rule` as `t/no-todo`, and a text file with a TODO at line 2.
fn with(tool: Value, rule: Value) -> Project {
    let p = Project::new();
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", rule));
    p.file("app.txt", "x\nTODO here\nfixme later\nFIXME now\n");
    p
}

/// `gg` with these ranges.
fn ranged(ranges: Value) -> Value {
    let mut tool = gg();
    tool["versions"]["ranges"] = ranges;
    tool
}

const TODO: &[&str] = &["grep", "--no-index", "-n", "-e", "TODO", "--", "{files}"];
const FIXME: &[&str] = &["grep", "--no-index", "-n", "-e", "FIXME", "--", "{files}"];

#[test]
fn s06_33_ranges_with_a_gap_or_a_missing_template_are_refused() {
    let gap = Project::new();
    gap.pack(&Pack::new("t").tool(
        "gg",
        ranged(json!([
            {"from": "1.0.0", "to": "2.0.0", "source": "a", "ops": {"lint": TODO}},
            {"from": "3.0.0", "source": "b", "ops": {"lint": TODO}}
        ])),
    ));
    let missing = Project::new();
    let mut tool = gg();
    tool["operations"]["other"] = json!({});
    missing.pack(&Pack::new("t").tool("gg", tool));

    assert!(!gap.load_errors().is_empty());
    assert!(
        missing.load_errors().iter().any(|i| i["file"]
            .as_str()
            .is_some_and(|f| f.ends_with("tools/gg.yaml"))),
        "a range without a template for `other` is refused"
    );
}

#[test]
fn s06_34_an_operation_call_takes_the_range_covering_the_version() {
    let tool = ranged(json!([
        {"from": "1.0.0", "to": "99.0.0", "source": "a", "ops": {"lint": TODO}},
        {"from": "99.0.0", "source": "b", "ops": {"lint": FIXME}}
    ]));
    let p = with(tool, run_rule("gg", "lint"));

    let run = check_all(&p);

    assert_eq!(
        finding_tuples(&run, RULE),
        vec![("app.txt".to_string(), 2, "TODO here".to_string())],
        "{run:?}"
    );
}

#[test]
fn s06_35_a_null_template_is_refused_with_cannot() {
    let tool = ranged(json!([
        {"from": "1.0.0", "to": "99.0.0", "source": "a", "ops": {"lint": null}},
        {"from": "99.0.0", "source": "b", "ops": {"lint": TODO}}
    ]));
    let p = with(tool, run_rule("gg", "lint"));
    let v = git_version();

    let run = check_all(&p);

    run.success().no_finding(RULE);
    assert_one_note(
        &run,
        "not-enforced",
        RULE,
        &format!("not enforced: gg {v} cannot lint (it needs gg 99.0.0 or later)"),
    );
}

#[test]
fn s06_36_a_call_on_an_uncovered_version_is_refused() {
    let tool = ranged(json!([{"from": "99.0.0", "source": "a", "ops": {"lint": TODO}}]));
    let p = with(tool, run_rule("gg", "lint"));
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
fn s06_37_a_version_newer_than_verified_is_driven_by_the_newest_range() {
    let mut tool = gg();
    tool["versions"]["verified"] = json!("1.0.0");
    let p = with(tool, run_rule("gg", "lint"));
    let v = git_version();

    let checked = check_all(&p);
    let status = p.forge(["status"]);

    checked.exit(1).has_finding_at(RULE, "app.txt");
    status.success().stdout_has(&format!(
        "gg {v} is newer than the releases Forge's tool file was proven on (up to 1.0.0): driven as 1.0.0"
    ));
}

#[test]
fn s06_38_a_a_template_with_an_undeclared_placeholder_or_without_its_files_is_refused() {
    let unknown = Project::new();
    let mut tool = gg();
    tool["versions"]["ranges"][0]["ops"]["lint"] = json!(["grep", "{bogus}", "{files}"]);
    unknown.pack(&Pack::new("t").tool("gg", tool));
    let without = Project::new();
    let mut tool = gg();
    tool["versions"]["ranges"][0]["ops"]["lint"] = json!(["grep", "-e", "TODO"]);
    without.pack(&Pack::new("t").tool("gg", tool));

    unknown.assert_refused("tools/gg.yaml", "{bogus}");
    without.assert_refused("tools/gg.yaml", "{files}");
}

#[test]
fn s06_38_b_a_double_braced_span_is_literal_text() {
    let p = Project::new();
    let tool = gg_out(r"printf '%s\n' '{{.File}}'", Some(message_reader()));
    p.pack(
        &Pack::new("t")
            .tool("gg", tool)
            .rule("no-todo", run_rule("gg", "out")),
    );

    let run = check_all(&p);

    assert_eq!(
        finding_tuples(&run, RULE),
        vec![(String::new(), 0, "{{.File}}".to_string())],
        "{run:?}"
    );
}

#[test]
fn s06_39_a_arguments_fill_the_positional_placeholders_then_args() {
    let mut tool = gg();
    tool["versions"]["ranges"][0]["ops"]["lint"] = json!([
        "grep",
        "--no-index",
        "-n",
        "-e",
        "{1}",
        "{args}",
        "--",
        "{files}"
    ]);
    tool["operations"]["lint"] = json!({"params": 1, "rest": true, "files": "many"});
    let rule = json!({
        "description": "No FIXME is left.",
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"run": {"phase": "lint", "whole": {"tool": "gg", "op": "lint", "args": ["FIXME", "-i"]}}}],
        "tests": {"match": [file_case("a.txt", "fixme\n")], "no_match": [file_case("a.txt", "fine\n")]}
    });
    let p = with(tool, rule);

    let run = check_all(&p);

    assert_eq!(
        finding_tuples(&run, RULE),
        vec![
            ("app.txt".to_string(), 3, "fixme later".to_string()),
            ("app.txt".to_string(), 4, "FIXME now".to_string()),
        ],
        "{run:?}"
    );
}

#[test]
fn s06_39_b_without_args_in_the_template_the_rest_is_appended() {
    let mut tool = gg();
    tool["versions"]["ranges"][0]["ops"]["lint"] = json!(["grep", "--no-index", "-n", "-e", "{1}"]);
    tool["operations"]["lint"] = json!({"params": 1, "rest": true});
    tool["read"]["lint"]["files"] = json!("none");
    let rule = json!({
        "description": "No FIXME is left.",
        "enforce": [{"run": {"phase": "lint", "whole": {"tool": "gg", "op": "lint", "args": ["FIXME", "--", "app.txt"]}}}],
        "tests": {"match": [file_case("app.txt", "FIXME\n")], "no_match": [file_case("app.txt", "fine\n")]}
    });
    let p = with(tool, rule);

    let run = check_all(&p);

    assert_eq!(
        finding_tuples(&run, RULE),
        vec![("app.txt".to_string(), 4, "FIXME now".to_string())],
        "{run:?}"
    );
}

#[test]
fn s06_40_a_call_with_fewer_arguments_than_params_is_refused() {
    let p = Project::new();
    let mut tool = gg();
    tool["versions"]["ranges"][0]["ops"]["lint"] =
        json!(["grep", "--no-index", "-n", "-e", "{1}", "--", "{files}"]);
    tool["operations"]["lint"] = json!({"params": 1, "files": "many"});
    p.pack(
        &Pack::new("t")
            .tool("gg", tool)
            .rule("no-todo", run_rule("gg", "lint")),
    );

    let issues = p.load_errors();

    assert!(
        issues.iter().any(|i| i["file"]
            .as_str()
            .is_some_and(|f| f.ends_with("rules/no-todo.yaml"))),
        "{issues:#?}"
    );
}

#[test]
fn s06_41_a_call_of_an_undeclared_operation_is_refused() {
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .tool("gg", gg())
            .rule("no-todo", run_rule("gg", "nope")),
    );

    p.assert_refused("rules/no-todo.yaml",
        "invalid rule: gg has no operation nope",
    );
}

#[test]
fn s06_42_a_status_says_a_version_could_not_be_read() {
    let mut tool = gg();
    tool["version"] = json!({"args": ["rev-parse", "--is-inside-work-tree"]});
    let p = with(tool, run_rule("gg", "lint"));

    let run = p.forge(["status"]);

    run.success()
        .stdout_has("gg: its version could not be read");
}

#[test]
fn s06_42_b_status_names_the_rules_an_uncovered_version_leaves_unenforced() {
    let tool = ranged(json!([{"from": "99.0.0", "source": "a", "ops": {"lint": TODO}}]));
    let p = with(tool, run_rule("gg", "lint"));
    let v = git_version();

    let run = p.forge(["status"]);

    run.success().stdout_has(&format!(
        "gg {v}: no Forge tool file covers it (Forge drives gg 99.0.0 and later): t/no-todo not enforced"
    ));
}

#[test]
fn s06_42_c_status_names_the_rules_a_release_that_cannot_leaves_unenforced() {
    let tool = ranged(json!([
        {"from": "1.0.0", "to": "99.0.0", "source": "a", "ops": {"lint": null}},
        {"from": "99.0.0", "source": "b", "ops": {"lint": TODO}}
    ]));
    let p = with(tool, run_rule("gg", "lint"));
    let v = git_version();

    let run = p.forge(["status"]);

    run.success().stdout_has(&format!(
        "gg {v} cannot lint (it needs gg 99.0.0 or later): t/no-todo not enforced"
    ));
}

#[test]
fn s06_42_d_the_hooks_say_nothing_about_versions() {
    let tool = ranged(json!([{"from": "99.0.0", "source": "a", "ops": {"lint": TODO}}]));
    let p = with(tool, run_rule("gg", "lint"));
    p.forge(["apply", "--yes"]).success();
    let s = p.session();

    let start = s.session_start("startup");

    start
        .context_lacks("no Forge tool file covers")
        .context_lacks("gg ");
}

#[test]
fn s06_144_a_two_part_version_reads_as_its_patch_zero() {
    let v = git_version();
    let parts: Vec<&str> = v.split('.').collect();
    let two = format!("{}.{}", parts[0], parts[1]);
    let tool = ranged(json!([
        {"from": "1.0.0", "to": two, "source": "a", "ops": {"lint": TODO}},
        {"from": two, "source": "b", "ops": {"lint": FIXME}}
    ]));
    let p = with(tool, run_rule("gg", "lint"));

    let run = check_all(&p);

    assert_eq!(
        finding_tuples(&run, RULE),
        vec![("app.txt".to_string(), 4, "FIXME now".to_string())],
        "git {v} is in the range from {two} ({two}.0)\n{run:?}"
    );
}
