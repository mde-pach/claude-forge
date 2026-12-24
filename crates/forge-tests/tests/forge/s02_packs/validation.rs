//! 02.48–02.68: validation, `forge pack validate`, `forge pack test`.

use forge_tests::{LoadIssues, Pack, Project, Value, json};

use forge_tests::fixtures::*;

/// A rule that runs a shell command flagging each `.txt` line holding `MARK` (`path:line message` lines, exit 1).
fn shell_marker_rule(cases: Value) -> Value {
    json!({
        "description": "No MARK in text files, by a shell command.",
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"run": {
            "phase": "lint",
            "whole": {"shell": "if grep -rn --include='*.txt' MARK . | sed 's|^[.]/||; s|^\\([^:]*:[0-9]*\\):.*|\\1 MARK found|' | grep .; then exit 1; fi"},
        }}],
        "tests": cases,
    })
}

// ----- Validation -----

#[test]
fn s02_70_packs_whose_norms_files_would_share_a_name_are_refused() {
    let p = Project::new();
    p.pack(&Pack::new("a").child(Pack::new("b"))).pack(&Pack::new("a-b"));
    p.assert_refused("pack.yaml", "forge-a-b.md");

    // `<pack>-<8 hex digits>` is the file of a pack's norms for some of its units
    let p = Project::new();
    p.pack(&Pack::new("a")).pack(&Pack::new("a-deadbeef"));
    p.assert_refused("pack.yaml", "forge-a-deadbeef.md");
}

#[test]
fn s02_51_every_load_issue_is_collected() {
    let p = Project::new();
    let mut named = marker_rule();
    named["name"] = json!("x");
    let mut tooled = marker_rule();
    tooled["tool"] = json!("x");
    p.pack(&Pack::new("acme").rule("one", named).rule("two", tooled).field("colour", json!("red")));

    let run = p.pack_validate();

    run.exit(1);
    let files: Vec<String> =
        run.load_issues().iter().map(|i| i["file"].as_str().unwrap_or_default().to_string()).collect();
    for file in [".forge/packs/acme/rules/one.yaml", ".forge/packs/acme/rules/two.yaml", ".forge/packs/acme/pack.yaml"]
    {
        assert!(files.iter().any(|f| f == file), "no issue in {file}: {files:?}");
    }
}

#[test]
fn s02_52_a_load_issue_reads_file_pointer_message() {
    let p = Project::new();
    let mut rule = marker_rule();
    rule["name"] = json!("x");
    p.pack(&Pack::new("acme").rule("marker", rule));

    let run = p.forge(["pack", "validate"]);

    run.exit(1);
    let all = run.output();
    assert!(all.contains(".forge/packs/acme/rules/marker.yaml: /name: "), "{run:?}");
    assert!(!all.contains(&p.root().display().to_string()), "an absolute path is shown\n{run:?}");
}

#[test]
fn s02_53_a_load_issue_stops_every_other_command() {
    let p = Project::new();
    let mut rule = marker_rule();
    rule["name"] = json!("x");
    p.pack(&Pack::new("acme").rule("marker", rule));
    p.file("a.txt", "MARK\n").commit("init");

    p.forge(["check", "--json"]).exit(2).stdout_empty().stderr_has(".forge/packs/acme/rules/marker.yaml");
    p.forge(["apply", "--yes"]).exit(2);
    p.assert_absent(".claude");
    p.assert_absent("forge.lock");
}

#[test]
fn s02_57_the_bundled_packs_load_clean() {
    let p = Project::new();

    let run = p.pack_validate();

    run.success().stdout_empty();
}

// ----- `forge pack validate` -----

/// A project whose one pack gives a warning and no load issue (a description starting with `Advice:`, 04.17), and
/// whose `a.txt` breaks its rule.
fn warned() -> Project {
    let p = Project::new();
    let mut advice = marker_rule();
    advice["description"] = json!("Advice: no MARK left in text files.");
    p.pack(&Pack::new("acme").rule("marker", advice)).file("a.txt", "MARK\n");
    p
}

#[test]
fn s02_58_validate_exits_1_only_on_a_load_issue() {
    let run = warned().pack_validate();
    run.success();
    let issues = run.json_lines();
    assert!(
        issues.iter().any(|i| i["severity"] == "warning" && i["file"] == ".forge/packs/acme/rules/marker.yaml"),
        "{run:?}"
    );

    let refused = Project::new();
    let mut rule = marker_rule();
    rule["name"] = json!("x");
    refused.pack(&Pack::new("acme").rule("marker", rule));
    refused.pack_validate().exit(1);
}

#[test]
fn s02_58_b_outside_a_repository_the_pack_commands_read_the_bundled_packs() {
    let p = Project::without_git();
    let mut rule = marker_rule();
    rule["name"] = json!("x");
    p.pack(&Pack::new("acme").rule("marker", rule));

    p.pack_validate().success().stdout_empty();
    let dump = p.forge(["pack", "dump"]);
    dump.success();
    let packs = dump.json()["packs"].clone();
    assert!(packs.get("python").is_some() && packs.get("acme").is_none(), "{dump:?}");
}

#[test]
fn s02_59_validate_a_packs_directory() {
    let p = Project::new();
    let mut rule = marker_rule();
    rule["name"] = json!("x");
    p.pack_in("elsewhere", &Pack::new("acme").rule("marker", rule));
    p.pack_in("fine", &marked("good"));

    let run = p.forge(["pack", "validate", "elsewhere", "--json"]);
    run.exit(1);
    assert!(
        run.load_issues().iter().any(|i| i["file"].as_str().is_some_and(|f| f.contains("acme/rules/marker.yaml"))),
        "{run:?}"
    );
    p.forge(["pack", "validate", "fine", "--json"]).success();
}

#[test]
fn s02_60_a_warning_never_stops_a_command() {
    let p = warned();

    p.check().has_finding_at("acme/marker", "a.txt");
    p.status_json();
    p.apply();
}

#[test]
fn s02_61_validate_json_is_one_object_per_issue() {
    let p = Project::new();
    let mut rule = marker_rule();
    rule["name"] = json!("x");
    p.pack(&Pack::new("acme").rule("marker", rule));

    let run = p.pack_validate();

    run.exit(1);
    let issues = run.json_lines();
    assert!(!issues.is_empty());
    for issue in &issues {
        for key in ["file", "pointer", "severity", "message"] {
            assert!(issue[key].is_string(), "{key} missing in {issue:#}");
        }
    }
    assert!(issues.iter().any(|i| i["file"] == ".forge/packs/acme/rules/marker.yaml" && i["pointer"] == "/name"));
}

// ----- `forge pack test` -----

#[test]
fn s02_62_pack_test_runs_the_cases_of_the_named_packs_and_items() {
    let p = Project::new();
    p.pack(&marked("acme").rule("other", marker_rule()).child(marked("sub")));
    p.pack(&marked("unrelated"));

    let tested = |ids: &[&str]| {
        let run = p.pack_test(ids);
        run.success();
        let items = run.json_lines().into_iter().map(|c| c["item"].as_str().unwrap_or_default().to_owned());
        items.collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>()
    };

    assert_eq!(tested(&["acme"]), ["acme/marker", "acme/other", "acme/sub/marker"]);
    assert_eq!(tested(&["acme/other", "unrelated"]), ["acme/other", "unrelated/marker"]);
}

#[test]
fn s02_63_cases_run_the_rule_and_the_policy_for_real() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule(
                "shell-marker",
                shell_marker_rule(
                    json!({"match": [{"files": {"a.txt": "MARK\n"}}], "no_match": [{"files": {"a.txt": "fine\n"}}]}),
                ),
            )
            .policy("no-rm", no_rm_policy()),
    );

    let run = p.pack_test(&["acme"]);
    let cases = run.json_lines();

    run.success();
    assert_eq!(cases.len(), 4, "{run:?}");
    assert!(cases.iter().all(|c| c["outcome"] == "pass"), "{run:?}");
}

#[test]
fn s02_64_match_needs_a_finding_and_no_match_none() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("marker", grep_rule_in("No MARK in text files.", "MARK", &["**/*.txt"], "fine\n")));

    let run = p.pack_test(&["acme/marker"]);
    let cases = run.json_lines();

    run.exit(1);
    let outcome =
        |expect: &str| cases.iter().find(|c| c["expect"] == expect).map(|c| c["outcome"].clone()).unwrap_or_default();
    // the match case "fine" gives no finding: it fails; the no_match case gives none: it passes
    assert_eq!(outcome("match"), json!("fail"));
    assert_eq!(outcome("no_match"), json!("pass"));
}

#[test]
fn s02_65_a_case_whose_tool_is_unavailable_fails() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "no-eval",
        // ruff is a pinned tool, run through the tool table; ast-grep patterns run inside Forge and never lack a tool
        json!({
            "description": "Python files pass ruff check.",
            "scope": {"language": "python"},
            "enforce": [{"run": {
                "phase": "lint",
                "whole": {"tool": "ruff", "op": "lint", "args": ["."]},
                "files": {"tool": "ruff", "op": "lint"},
            }}],
            "tests": {"match": [{"files": {"app.py": "import os\n"}}]},
        }),
    ));

    let run = p.cold(["pack", "test", "acme/no-eval", "--json"]).env("FORGE_NO_DOWNLOAD", "1").run();

    run.exit(1);
    let cases = run.json_lines();
    assert_eq!(cases.len(), 1, "{run:?}");
    assert_eq!(cases[0]["outcome"], "fail");
    assert!(cases[0]["detail"].as_str().is_some_and(|d| d.contains("ruff")), "{run:?}");
}

#[test]
fn s02_66_failing_cases_are_printed_and_exit_1() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("marker", grep_rule_in("No MARK.", "MARK", &["**/*.txt"], "fine\n")));
    p.pack(&marked("good"));

    let failing = p.forge(["pack", "test", "acme/marker"]);
    failing.exit(1).stdout_has("FAIL acme/marker match[0]: ").stdout_has("1 passed, 1 failed in ");

    p.forge(["pack", "test", "good"]).success().stdout_has("2 passed, 0 failed in ").stdout_lacks("FAIL");
}

#[test]
fn s02_67_pack_test_json_is_one_object_per_case() {
    let p = Project::new();
    // cases of a thousand files, which nothing writes within a millisecond
    let mut files: serde_json::Map<String, Value> =
        (0..1000).map(|i| (format!("notes/{i}.txt"), json!("x\n"))).collect();
    let mut policy = no_rm_policy();
    policy["tests"]["match"] = json!([{"command": "rm -rf build", "files": files}]);
    files.insert("shared.py".to_owned(), json!("def a():\n    pass\n"));
    let catalogue = json!({
        "description": "The helpers here.",
        "scope": {"language": "python", "files": ["**/shared.py"]},
        "entry": {"rule": {"kind": "function_definition", "has": {"field": "name", "pattern": "$NAME"}}, "name": "NAME"},
        "reach": "project",
        "tests": [{"files": files, "at": "shared.py", "lists": ["a"]}],
    });
    p.pack(&marked("acme").policy("no-rm", policy).catalogue("shared", catalogue));

    let run = p.pack_test(&["acme"]);
    let cases = run.json_lines();

    run.success();
    let mut seen: Vec<(String, String)> = cases
        .iter()
        .map(|c| {
            for key in ["item", "case", "expect", "outcome", "detail"] {
                assert!(!c[key].is_null(), "{key} missing in {c:#}");
            }
            (c["item"].as_str().unwrap_or_default().to_string(), c["expect"].as_str().unwrap_or_default().to_string())
        })
        .collect();
    seen.sort();
    assert_eq!(
        seen,
        [
            ("acme/marker", "match"),
            ("acme/marker", "no_match"),
            ("acme/no-rm", "match"),
            ("acme/no-rm", "no_match"),
            ("acme/shared", "match"),
        ]
        .map(|(item, expect)| (item.to_string(), expect.to_string()))
    );
    // each case says how long it took
    assert!(cases.iter().all(|c| c["ms"].is_u64()), "{cases:#?}");
    for item in ["acme/no-rm", "acme/shared"] {
        let took = |c: &Value| c["item"] == item && c["expect"] == "match" && c["ms"].as_u64() > Some(0);
        assert!(cases.iter().any(took), "{item}: {cases:#?}");
    }
}
