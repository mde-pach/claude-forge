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

/// `gg`, installed by the npm package `gg-lint`.
fn packaged_gg() -> Value {
    let mut tool = gg();
    tool["packages"] = json!({"npm": "gg-lint"});
    tool
}

/// A `package.json` depending on `gg-lint` at `version`.
fn gg_lint_at(version: &str) -> String {
    format!("{{\"name\": \"app\", \"devDependencies\": {{\"gg-lint\": \"{version}\"}}}}\n")
}

const FIXME: &[&str] = &["grep", "--no-index", "-n", "-e", "FIXME", "--", "{files}"];

#[test]
fn s06_34_an_operation_call_takes_the_range_covering_the_version() {
    let tool = ranged(json!([
        {"from": "1.0.0", "to": "99.0.0", "source": "a", "ops": {"lint": LINT_TODO}},
        {"from": "99.0.0", "source": "b", "ops": {"lint": FIXME}}
    ]));
    let p = with(tool, run_rule("gg", "lint"));

    let run = p.check_all();

    assert_eq!(finding_tuples(&run, RULE), vec![("app.txt".to_string(), 2, "TODO here".to_string())], "{run:?}");
}

#[test]
fn s06_35_a_null_template_is_refused_with_cannot() {
    let tool = ranged(json!([
        {"from": "1.0.0", "to": "99.0.0", "source": "a", "ops": {"lint": null}},
        {"from": "99.0.0", "source": "b", "ops": {"lint": LINT_TODO}}
    ]));
    let p = with(tool, run_rule("gg", "lint"));
    let v = git_version();

    let run = p.check_all();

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
    let tool = ranged(json!([{"from": "99.0.0", "source": "a", "ops": {"lint": LINT_TODO}}]));
    let p = with(tool, run_rule("gg", "lint"));
    let v = git_version();

    let run = p.check_all();

    run.success().no_finding(RULE);
    assert_one_note(
        &run,
        "not-enforced",
        RULE,
        &format!("not enforced: no Forge tool file covers gg {v} (Forge drives gg 99.0.0 and later)"),
    );
}

#[test]
fn s06_37_a_version_newer_than_verified_is_driven_by_the_newest_range() {
    let mut tool = gg();
    tool["versions"]["verified"] = json!("1.0.0");
    let p = with(tool, run_rule("gg", "lint"));
    let v = git_version();

    let checked = p.check_all();
    let status = p.forge(["status"]);

    checked.exit(1).has_finding_at(RULE, "app.txt");
    status.success().stdout_has(&format!(
        "gg {v} is newer than the releases Forge's tool file was proven on (up to 1.0.0): driven as 1.0.0"
    ));
}

#[test]
fn s06_38_b_a_double_braced_span_is_literal_text() {
    let p = Project::new();
    let tool = gg_out(r"printf '%s\n' '{{.File}}'", Some(message_reader()));
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "out")));

    let run = p.check_all();

    assert_eq!(finding_tuples(&run, RULE), vec![(String::new(), 0, "{{.File}}".to_string())], "{run:?}");
}

#[test]
fn s06_39_a_arguments_fill_the_positional_placeholders_then_args() {
    let mut tool = gg();
    tool["versions"]["ranges"][0]["ops"]["lint"] =
        json!(["grep", "--no-index", "-n", "-e", "{1}", "{args}", "--", "{files}"]);
    tool["operations"]["lint"] = json!({"params": 1, "rest": true, "files": "many"});
    let rule = json!({
        "description": "No FIXME is left.",
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"run": {"phase": "lint", "whole": {"tool": "gg", "op": "lint", "args": ["FIXME", "-i"]}}}],
        "tests": {"match": [file_case("a.txt", "fixme\n")], "no_match": [file_case("a.txt", "fine\n")]}
    });
    let p = with(tool, rule);

    let run = p.check_all();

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

    let run = p.check_all();

    assert_eq!(finding_tuples(&run, RULE), vec![("app.txt".to_string(), 4, "FIXME now".to_string())], "{run:?}");
}

#[test]
fn s06_42_a_status_says_a_version_could_not_be_read() {
    let mut tool = gg();
    tool["version"] = json!({"args": ["rev-parse", "--is-inside-work-tree"]});
    let p = with(tool, run_rule("gg", "lint"));

    let run = p.forge(["status"]);

    run.success().stdout_has("gg: its version could not be read");
}

#[test]
fn s06_42_b_status_names_the_rules_an_uncovered_version_leaves_unenforced() {
    let tool = ranged(json!([{"from": "99.0.0", "source": "a", "ops": {"lint": LINT_TODO}}]));
    let p = with(tool, run_rule("gg", "lint"));
    let v = git_version();

    let run = p.forge(["status"]);

    run.success().stdout_has(&format!(
        "no Forge tool file covers gg {v} (Forge drives gg 99.0.0 and later): t/no-todo not enforced"
    ));
}

#[test]
fn s06_42_c_status_names_the_rules_a_release_that_cannot_leaves_unenforced() {
    let tool = ranged(json!([
        {"from": "1.0.0", "to": "99.0.0", "source": "a", "ops": {"lint": null}},
        {"from": "99.0.0", "source": "b", "ops": {"lint": LINT_TODO}}
    ]));
    let p = with(tool, run_rule("gg", "lint"));
    let v = git_version();

    let run = p.forge(["status"]);

    run.success().stdout_has(&format!("gg {v} cannot lint (it needs gg 99.0.0 or later): t/no-todo not enforced"));
}

#[test]
fn s06_42_d_the_hooks_say_nothing_about_versions() {
    let tool = ranged(json!([{"from": "99.0.0", "source": "a", "ops": {"lint": LINT_TODO}}]));
    let p = with(tool, run_rule("gg", "lint"));
    p.apply();
    let s = p.session();

    let start = s.session_start("startup");

    start.context_lacks("no Forge tool file covers").context_lacks("gg ");
}

#[rstest::rstest]
#[case::two_parts("2.16")]
#[case::v_prefix("v2.16.0")]
fn s06_144_a_tool_file_version_that_is_not_exact_semver_is_a_load_issue(#[case] version: &str) {
    let tool = ranged(json!([{"from": version, "source": "a", "ops": {"lint": LINT_TODO}}]));
    let p = with(tool, run_rule("gg", "lint"));

    let run = p.forge(["pack", "validate"]);

    run.exit(1);
    assert!(run.output().contains(&format!("the version {version:?} does not parse")), "{run:?}");
}

#[test]
fn s06_158_a_rule_about_a_tool_the_project_has_outside_its_span_is_set_aside() {
    // gg's tool file covers 1.0.0 and later; the project depends on its package at 0.9.0
    let project = |version: &str| {
        let p = Project::new();
        let mut rule = run_rule("gg", "lint");
        rule["tools"] = json!(["gg"]);
        p.pack(&Pack::new("t").tool("gg", packaged_gg()).rule("no-todo", rule));
        p.file("package.json", &gg_lint_at(version));
        p.file("app.txt", "TODO\n");
        p
    };

    let old = project("0.9.0");
    old.check_all().success().no_finding("t/no-todo");
    old.forge(["status"]).stdout_has("the project's gg is 0.9.0; Forge covers 1.0.0 and later");

    let covered = project("1.2.0");
    covered.check_all().has_finding("t/no-todo");

    // a range that allows a covered version installs the newest: inside, although its lowest is 0.5.0
    project(">=0.5.0").check_all().has_finding("t/no-todo");
    project("<1.0.0").check_all().success().no_finding("t/no-todo");
}

#[test]
fn s06_158_g_a_workspace_member_that_declares_nothing_has_its_roots_version() {
    let project = |root: &str| {
        let p = Project::new();
        p.pack(&Pack::new("t").tool("gg", packaged_gg()).rule("no-todo", run_rule("gg", "lint")));
        let mut manifest: Value = serde_json::from_str(&gg_lint_at(root)).expect("a manifest");
        manifest["workspaces"] = json!(["pkgs/*"]);
        p.file("package.json", &manifest.to_string());
        p.file("pkgs/plain/package.json", "{\"name\": \"plain\"}\n").file("pkgs/plain/a.txt", "TODO\n");
        p.file("pkgs/own/package.json", &gg_lint_at("1.2.0").replace("app", "own")).file("pkgs/own/a.txt", "TODO\n");
        p
    };

    // gg covers 1.0.0 and later: the member with its own version keeps the rule, the other follows the root
    assert_eq!(project("0.9.0").check_all().finding_paths("t/no-todo"), ["pkgs/own/a.txt"]);
    assert_eq!(project("1.2.0").check_all().finding_paths("t/no-todo"), ["pkgs/own/a.txt", "pkgs/plain/a.txt"]);
}

#[test]
fn s06_158_f_status_names_a_packs_rule_set_aside_by_its_tools_span() {
    // Forge's isort covers 5.7.0 and later; the project pins isort 5.0.0
    let project = |isort: &str| {
        let p = Project::new();
        p.file(
            "pyproject.toml",
            &format!(
                "[project]\nname = \"app\"\nversion = \"1\"\n\n[project.optional-dependencies]\ndev = [\"{isort}\"]\n\n[tool.isort]\nprofile = \"black\"\n"
            ),
        );
        p.file("app.py", "import os\n\nprint(os)\n");
        p
    };

    let pinned = project("isort==5.0.0").forge(["status"]);
    pinned.success().stdout_has("python/isort/format: the project's isort is 5.0.0; Forge covers 5.7.0 and later");

    // a range that allows 5.7.0 or later installs it
    for inside in ["isort>=5", "isort~=5.0", "isort>=5,<10"] {
        project(inside).forge(["status"]).success().stdout_lacks("python/isort/format: the project's isort");
    }
}

#[test]
fn s06_158_b_a_norm_about_a_tool_outside_its_span_does_not_hold() {
    let p = Project::new();
    let norm = json!({"text": "gg 1 reads only gg.toml.", "tools": ["gg"]});
    p.pack(&Pack::new("t").tool("gg", packaged_gg()).norm("Text files end with a newline.").norm_with(norm));
    p.file("package.json", &gg_lint_at("0.9.0"));

    p.apply();

    p.assert_file_has(".claude/rules/forge-t.md", "Text files end with a newline.");
    p.assert_file_lacks(".claude/rules/forge-t.md", "gg 1 reads only gg.toml.");
}

#[test]
fn s06_158_c_a_tool_that_needs_a_newer_language_than_the_project_s_is_set_aside() {
    let project = |pyproject: &str| {
        let p = Project::new();
        let mut tool = gg();
        tool["needs"] = json!([{"ecosystem": "pypi", "name": "python", "from": "3.0.0"}]);
        p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "lint")));
        p.file("pyproject.toml", pyproject);
        p.file("app.txt", "TODO\n");
        p
    };

    let old = project("[project]\nname = \"app\"\nversion = \"1\"\nrequires-python = \">=2.7,<3\"\n");
    old.check_all().success().no_finding("t/no-todo");
    old.forge(["status"]).stdout_has("the project's python is >=2.7.0 <3.0.0; Forge's gg needs 3.0.0 and later");

    // classifiers name 2.7 and 3.6: the range reaches Python 3, so gg applies (03.25); 2.7 alone does not
    let classifiers = "[project]\nname = \"app\"\nversion = \"1\"\nclassifiers = [\"Programming Language :: Python :: 2.7\", \"Programming Language :: Python :: 3.6\"]\n";
    project(classifiers).check_all().has_finding("t/no-todo");
    let python_2 =
        "[project]\nname = \"app\"\nversion = \"1\"\nclassifiers = [\"Programming Language :: Python :: 2.7\"]\n";
    project(python_2).check_all().no_finding("t/no-todo");
    // a requires-python that allows Python 3 too is not below gg's floor
    project("[project]\nname = \"app\"\nversion = \"1\"\nrequires-python = \">=2.7\"\n")
        .check_all()
        .has_finding("t/no-todo");

    project("[project]\nname = \"app\"\nversion = \"1\"\nrequires-python = \">=3.10\"\n")
        .check_all()
        .has_finding("t/no-todo");
}

#[test]
fn s06_158_d_an_item_of_a_tool_s_pack_that_talks_about_it_names_it() {
    let p = Project::new();
    let mut rule = forge_tests::gg::grep_rule("TODO");
    rule["description"] = json!("No TODO lines, as gg would report them.");
    p.pack(&Pack::new("t").tool("gg", packaged_gg()).rule("no-todo", rule));

    p.forge(["status"]).exit(2).stderr_has("/tools: it talks about gg: it names them in `tools`");
}

#[test]
fn s06_158_e_a_setup_that_runs_a_tool_outside_its_span_is_not_proposed() {
    let project = |version: &str| {
        let p = Project::new();
        let setup = json!({"title": "gg", "actions": [{"operation": {"tool": "gg", "op": "lint"}, "what": "run gg"}]});
        p.pack(&Pack::new("t").tool("gg", packaged_gg()).setup("run-gg", setup));
        p.file("package.json", &gg_lint_at(version));
        p
    };

    assert!(!project("0.9.0").status_json()["setups"].to_string().contains("t/run-gg"));
    assert!(project("1.2.0").status_json()["setups"].to_string().contains("t/run-gg"));
}
