//! 02.48–02.68: validation, `forge pack validate`, `forge pack test`.

use forge_tests::{Pack, Project, Value, json};

use super::support::*;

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

/// `forge pack test <ids> --json`'s cases.
#[track_caller]
fn pack_test(p: &Project, ids: &[&str]) -> (forge_tests::Run, Vec<Value>) {
    let mut args = vec!["pack", "test"];
    args.extend_from_slice(ids);
    args.push("--json");
    let run = p.forge(args);
    let cases = run.json_lines();
    (run, cases)
}

// ----- Validation -----

#[test]
fn s02_48_yaml_is_plain_core_schema() {
    let anchors = Project::new();
    anchors.pack(&Pack::new("acme").rule(
        "anchored",
        "description: &d No MARK.\nhint: *d\nenforce:\n  - grep: {pattern: MARK}\ntests: {match: [{files: {a.txt: \"MARK\\n\"}}]}\n",
    ));
    assert_rejected(&anchors, ".forge/packs/acme/rules/anchored.yaml", "");

    let tags = Project::new();
    tags.pack(&Pack::new("acme").rule(
        "tagged",
        "description: !custom No MARK.\nenforce:\n  - grep: {pattern: MARK}\ntests: {match: [{files: {a.txt: \"MARK\\n\"}}]}\n",
    ));
    assert_rejected(&tags, ".forge/packs/acme/rules/tagged.yaml", "");

    let duplicate = Project::new();
    duplicate.pack(&Pack::new("acme").rule(
        "twice",
        "description: No MARK.\ndescription: No MARK again.\nenforce:\n  - grep: {pattern: MARK}\ntests: {match: [{files: {a.txt: \"MARK\\n\"}}]}\n",
    ));
    assert_rejected(&duplicate, ".forge/packs/acme/rules/twice.yaml", "");

    // core schema: `yes` is a string, so it is not the marker value `true`
    let yes = Project::new();
    yes.pack(&Pack::new("acme").rule(
        "yes",
        "description: No MARK.\naccept_hint: yes\nenforce:\n  - grep: {pattern: MARK}\ntests: {match: [{files: {a.txt: \"MARK\\n\"}}]}\n",
    ));
    assert_rejected(&yes, ".forge/packs/acme/rules/yes.yaml", "/accept_hint");
}

#[test]
fn s02_49_an_undefined_field_is_refused() {
    for field in ["id", "name", "tool", "colour"] {
        let p = Project::new();
        let mut rule = marker_rule();
        rule[field] = json!("x");
        p.pack(&Pack::new("acme").rule("marker", rule));
        assert_rejected(&p, ".forge/packs/acme/rules/marker.yaml", &format!("/{field}"));
    }
}

#[test]
fn s02_51_every_load_issue_is_collected() {
    let p = Project::new();
    let mut named = marker_rule();
    named["name"] = json!("x");
    let mut tooled = marker_rule();
    tooled["tool"] = json!("x");
    p.pack(&Pack::new("acme").rule("one", named).rule("two", tooled).field("colour", json!("red")));

    let run = validate(&p);

    run.exit(1);
    let files: Vec<String> =
        load_issues(&run).iter().map(|i| i["file"].as_str().unwrap_or_default().to_string()).collect();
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
    let all = format!("{}{}", run.stdout, run.stderr);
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
fn s02_54_a_reference_to_something_unknown_is_refused() {
    let pack = Project::new();
    pack.pack(&marked("acme").when(json!({"packs": ["nowhere"]})));
    assert_rejected(&pack, ".forge/packs/acme/pack.yaml", "/when");

    let role = Project::new();
    role.pack(
        &Pack::new("acme").rule("in-role", grep_rule_at("No MARK.", "MARK", &["@no-such-role"], "a.txt", "MARK\n")),
    );
    assert_rejected(&role, ".forge/packs/acme/rules/in-role.yaml", "/scope");

    let fact = Project::new();
    fact.pack(&marked("acme").when(json!({"facts": {"no.such.fact": "x"}})));
    assert_rejected(&fact, ".forge/packs/acme/pack.yaml", "/when");

    let tool = Project::new();
    tool.pack(&Pack::new("acme").rule(
        "tooled",
        json!({
            "description": "Runs a tool nobody defines.",
            "enforce": [{"run": {"phase": "lint", "whole": {"tool": "no-such-tool", "op": "lint"}}}],
            "tests": {"match": [{"files": {"a.txt": "x\n"}}]},
        }),
    ));
    assert_rejected(&tool, ".forge/packs/acme/rules/tooled.yaml", "/enforce/0");
}

#[test]
fn s02_55_bad_regexes_and_ranges_are_refused() {
    let regex = Project::new();
    regex.pack(&Pack::new("acme").rule("broken", grep_rule("No MARK.", "MARK(", &["**/*.txt"], "MARK(\n")));
    assert_rejected(&regex, ".forge/packs/acme/rules/broken.yaml", "/enforce/0");

    let range = Project::new();
    range.pack(&marked("acme").when(json!({"dep": {"ecosystem": "npm", "name": "react", "version": ">>>18 nope"}})));
    assert_rejected(&range, ".forge/packs/acme/pack.yaml", "/when");
}

#[test]
fn s02_68_a_marker_is_true_or_absent() {
    let p = Project::new();
    p.pack(&Pack::new("acme").role("notes", json!({"description": "Notes.", "files": ["notes/**"], "prose": false})));
    assert_rejected(&p, ".forge/packs/acme/roles/notes.yaml", "/prose");

    let q = Project::new();
    q.pack(&Pack::new("acme").role("notes", json!({"description": "Notes.", "files": ["notes/**"], "prose": true})));
    q.assert_loads();
}

#[test]
fn s02_56_settings_is_one_shape_of_the_subset() {
    let p = Project::new();
    p.pack(&Pack::new("acme").field(
        "settings",
        // an object with `properties` takes no other key, `type` included
        json!({"properties": {"level": {"type": "string", "enum": ["low", "high"]}}}),
    ));
    p.assert_loads();

    let q = Project::new();
    q.pack(
        &Pack::new("acme").field("settings", json!({"type": "object", "properties": {"ratio": {"type": "number"}}})),
    );
    assert_rejected(&q, ".forge/packs/acme/pack.yaml", "/settings");

    let r = Project::new();
    r.pack(
        &Pack::new("acme")
            .field("settings", json!({"type": "object", "properties": {"a": {"type": "string"}}, "required": ["a"]})),
    );
    assert_rejected(&r, ".forge/packs/acme/pack.yaml", "/settings");
}

#[test]
fn s02_57_the_bundled_packs_load_clean() {
    let p = Project::new();

    let run = validate(&p);

    run.success().stdout_empty();
}

// ----- `forge pack validate` -----

#[test]
fn s02_58_validate_exits_1_only_on_a_load_issue() {
    // a description starting with Advice is a warning (02.60, 04.17)
    let warned = Project::new();
    let mut advice = marker_rule();
    advice["description"] = json!("Advice: no MARK left in text files.");
    warned.pack(&Pack::new("acme").rule("marker", advice));
    let run = validate(&warned);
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
    validate(&refused).exit(1);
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
        load_issues(&run).iter().any(|i| i["file"].as_str().is_some_and(|f| f.contains("acme/rules/marker.yaml"))),
        "{run:?}"
    );
    p.forge(["pack", "validate", "fine", "--json"]).success();
}

#[test]
fn s02_60_a_warning_never_stops_a_command() {
    let p = Project::new();
    p.pack(&marked("acme").capability("helper", capability("A helper procedure.", "Do it this way.\n")));
    p.file("a.txt", "MARK\n");

    check(&p).has_finding_at("acme/marker", "a.txt");
    p.forge(["status", "--json"]).success();
}

#[test]
fn s02_61_validate_json_is_one_object_per_issue() {
    let p = Project::new();
    let mut rule = marker_rule();
    rule["name"] = json!("x");
    p.pack(&Pack::new("acme").rule("marker", rule));

    let run = validate(&p);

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

    let (run, cases) = pack_test(&p, &["acme"]);
    run.success();
    let mut items: Vec<&str> = cases.iter().filter_map(|c| c["item"].as_str()).collect();
    items.sort();
    items.dedup();
    assert_eq!(items, ["acme/marker", "acme/other", "acme/sub/marker"]);

    let (run, cases) = pack_test(&p, &["acme/other", "unrelated"]);
    run.success();
    let mut items: Vec<&str> = cases.iter().filter_map(|c| c["item"].as_str()).collect();
    items.sort();
    items.dedup();
    assert_eq!(items, ["acme/other", "unrelated/marker"]);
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
            .policy("no-rm", deny_policy("Recursive deletes are not run here.")),
    );

    let (run, cases) = pack_test(&p, &["acme"]);

    run.success();
    assert_eq!(cases.len(), 4, "{run:?}");
    assert!(cases.iter().all(|c| c["outcome"] == "pass"), "{run:?}");
}

#[test]
fn s02_64_match_needs_a_finding_and_no_match_none() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("marker", grep_rule("No MARK in text files.", "MARK", &["**/*.txt"], "fine\n")));

    let (run, cases) = pack_test(&p, &["acme/marker"]);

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
    p.private_cache();
    p.file("../empty-tool-cache/.keep", "");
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

    let run = p
        .forge_cmd()
        .args(["pack", "test", "acme/no-eval", "--json"])
        .env("FORGE_NO_DOWNLOAD", "1")
        .env("FORGE_TOOL_CACHE", p.sandbox().join("empty-tool-cache").display().to_string())
        .run();

    run.exit(1);
    let cases = run.json_lines();
    assert_eq!(cases.len(), 1, "{run:?}");
    assert_eq!(cases[0]["outcome"], "fail");
    assert!(cases[0]["detail"].as_str().is_some_and(|d| d.contains("ruff")), "{run:?}");
}

#[test]
fn s02_66_failing_cases_are_printed_and_exit_1() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("marker", grep_rule("No MARK.", "MARK", &["**/*.txt"], "fine\n")));
    p.pack(&marked("good"));

    let failing = p.forge(["pack", "test", "acme/marker"]);
    failing.exit(1).stdout_has("acme/marker");
    assert!(failing.stdout.lines().any(|l| l.contains("acme/marker") && l.contains('0')), "{failing:?}");

    p.forge(["pack", "test", "good"]).success();
}

#[test]
fn s02_67_pack_test_json_is_one_object_per_case() {
    let p = Project::new();
    p.pack(&marked("acme"));

    let (run, cases) = pack_test(&p, &["acme"]);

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
        [("acme/marker".to_string(), "match".to_string()), ("acme/marker".to_string(), "no_match".to_string())]
    );
}
