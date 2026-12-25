//! 04.43–04.55, 04.127, 04.128: the `tool` and `keys` enforcements.

use forge_tests::{LoadIssues, Pack, Project, Value, json};

use forge_tests::fixtures::*;

/// A rule with one `keys` entry and a `match` case.
fn keys_rule(description: &str, keys: Value) -> Value {
    json!({
        "description": description,
        "enforce": [{"keys": keys}],
        "tests": {"match": [{"files": {"app.json": "{}\n"}}]},
    })
}

/// Whether a rule's first enforcement is enforced, per `forge status --json` (Report JSON: `enforced`, 11).
fn first_enforced(p: &Project, rule: &str) -> bool {
    status_entry(p, "rules", rule)["enforcements"][0]["enforced"] == json!(true)
}

// ----- tool -----

#[test]
fn s04_45_apply_writes_codes_and_settings_into_forges_layer() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("no-eval", ruff_rule(&["S307"], json!({"settings": {"line-length": 100}}))));
    p.file("ruff.toml", "extend = \".forge/tools/ruff.settings.toml\"\n").file("a.py", "x = 1\n").commit("init");

    p.apply();
    p.assert_file_has(".forge/tools/ruff.settings.toml", "S307")
        .assert_file_has(".forge/tools/ruff.settings.toml", "line-length = 100");
}

#[test]
fn s04_47_a_tool_enforcement_is_in_effect_where_its_tool_is_configured_and_not_switched_off() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("no-eval", ruff_rule(&["S307"], json!({}))));
    p.file("a.py", "x = 1\n");
    assert!(!first_enforced(&p, "acme/no-eval"));

    // Configured, and including Forge's settings so the audit is satisfied (06.113).
    p.file("ruff.toml", "extend = \".forge/tools/ruff.settings.toml\"\n");
    p.apply();
    assert!(first_enforced(&p, "acme/no-eval"));

    p.pack(&Pack::new("off").field(
        "tool_off",
        json!([{"tool": "ruff", "code": "S307", "reason": "This project evaluates trusted templates."}]),
    ));
    assert!(!first_enforced(&p, "acme/no-eval"));
}

#[test]
fn s04_47_b_a_code_switched_off_stays_out_of_the_layer_of_a_tool_the_project_does_not_configure() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("no-eval", ruff_rule(&["S307", "S102"], json!({}))));
    p.pack(
        &Pack::new("off").field("tool_off", json!([{"tool": "ruff", "code": "S307", "reason": "Trusted templates."}])),
    );
    p.file("a.py", "x = 1\n").commit("init");

    // the first apply's own change set, before the layer it writes makes the tool configured
    let run = p.forge(["diff"]);
    assert!(run.stdout.contains("S102") && !run.stdout.contains("S307"), "{run:?}");
}

#[test]
fn s04_48_a_diagnostics_belong_to_the_rule_that_runs_the_tool() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("no-eval", ruff_rule(&["S307"], json!({}))));
    p.file("ruff.toml", "extend = \".forge/tools/ruff.settings.toml\"\n").file("a.py", "eval('1')\n").commit("init");
    p.apply();

    let run = p.check();
    run.no_finding("acme/no-eval");
    assert!(run.findings().iter().any(|f| f["code"] == "S307" && f["path"] == "a.py"), "{run:?}");
}

#[test]
fn s04_48_b_a_tool_rule_run_alone_runs_its_tool() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("no-eval", ruff_rule(&["S307"], json!({}))));
    p.file("ruff.toml", "extend = \".forge/tools/ruff.settings.toml\"\n")
        .file("a.py", "eval('1')\nimport os\n")
        .commit("init");
    p.apply();

    // The rule that runs ruff is not taken: the tool runs for the rule, and only its codes are its findings.
    let run = p.forge(["check", "--all", "--json", "--rules", "acme/no-eval"]);
    assert_eq!(run.finding_paths("acme/no-eval"), ["a.py"], "{run:?}");
    assert!(run.findings().iter().all(|f| f["code"] == "S307"), "{run:?}");
}

// ----- keys -----

#[test]
fn s04_49_a_keys_assert_values_by_format() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "named",
        keys_rule(
            "Configs are named.",
            json!({
                "files": [{"file": "app.json", "format": "json"}, {"file": "tool.toml"}],
                "assert": [{"key": "name", "present": "required", "says": "{key} is missing"}],
            }),
        ),
    ));
    p.file("app.json", "{}\n").file("tool.toml", "other = 1\n");

    let run = p.check();
    assert_eq!(run.finding_paths("acme/named"), ["app.json", "tool.toml"]);
    assert!(run.finding_messages("acme/named").iter().all(|m| m == "name is missing"));
}

/// pytest reads `pytest.ini` even without its section: the file is one place, whatever it holds.
#[test]
fn s04_50_f_a_config_that_counts_without_its_section_is_judged_once() {
    let rule = |config: &str| {
        json!({
            "description": "pytest's options are written.",
            "enforce": [{"keys": {
                "config": "pytest",
                "assert": [{"key": "addopts", "present": "required", "says": "{key} is missing"}],
            }}],
            "tests": {"match": [{"files": {"pytest.ini": config}}]},
        })
    };
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("options", rule("[pytest]\n")));
    for config in ["", "[pytest]\n", "[other]\nx = 1\n"] {
        p.file("pytest.ini", config);

        let run = p.check_all();

        assert_eq!(run.finding_paths("acme/options"), ["pytest.ini"], "{config:?}: {run:?}");
    }
}

#[test]
fn s04_49_b_a_quoted_segment_names_one_key_holding_a_dot() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "named",
        keys_rule(
            "Lint is named.",
            json!({
                "files": [{"file": "tool.toml", "table": "tool.\"acme.lint\"", "always": true}],
                "assert": [{"key": "name", "present": "required", "says": "{key} is missing"},
                           {"key": "\"a.b\"", "present": "forbidden", "says": "{key} is forbidden"}],
            }),
        ),
    ));
    p.file("tool.toml", "[tool.\"acme.lint\"]\nname = \"x\"\n\"a.b\" = 1\n\n[tool.acme.lint]\nother = 1\n");

    let run = p.check();
    assert_eq!(run.finding_messages("acme/named"), ["tool.\"acme.lint\".\"a.b\" is forbidden"], "{run:?}");
}

#[test]
fn s04_49_c_a_key_path_that_does_not_parse_is_a_load_issue() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "named",
        keys_rule(
            "Named.",
            json!({"files": [{"file": "app.json"}], "assert": [{"key": "a..b", "present": "required", "says": "{key}"}]}),
        ),
    ));
    let issue = p.assert_refused_at(".forge/packs/acme/rules/named.yaml", "");
    assert!(issue["message"].as_str().is_some_and(|m| m.contains("a..b")), "{issue}");
}

#[test]
fn s04_50_pick_first_asserts_only_the_first_place_that_holds() {
    let places = json!([{"file": "a.toml", "always": true}, {"file": "b.toml", "always": true}]);
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule(
                "first",
                keys_rule(
                    "First.",
                    json!({"files": places, "pick": "first",
                        "assert": [{"key": "name", "present": "required", "says": "{key} is missing"}]}),
                ),
            )
            .rule(
                "each",
                keys_rule(
                    "Each.",
                    json!({"files": places,
                        "assert": [{"key": "name", "present": "required", "says": "{key} is missing"}]}),
                ),
            ),
    );
    p.file("a.toml", "x = 1\n").file("b.toml", "y = 1\n");

    let run = p.check();
    assert_eq!(run.finding_paths("acme/first"), ["a.toml"]);
    assert_eq!(run.finding_paths("acme/each"), ["a.toml", "b.toml"]);
}

#[test]
fn s04_50_d_pick_first_reads_the_config_the_tool_reads_for_the_unit() {
    let p = Project::new();
    p.pack(&units_pack());
    p.pack(&Pack::new("acme").rule(
        "wide",
        keys_rule(
            "Ruff's lines are bounded.",
            json!({"config": "ruff", "pick": "first",
                "assert": [{"key": "line-length", "present": "required", "says": "{key} is missing"}]}),
        ),
    ));
    unit(&p, "own");
    unit(&p, "under");
    // `under` has no config of its own, so ruff reads the root's there
    p.file("ruff.toml", "preview = true\n")
        .file("own/pyproject.toml", "[tool.ruff]\npreview = true\n")
        .file("under/pyproject.toml", "[project]\nname = \"x\"\nversion = \"0\"\n");

    assert_eq!(p.check().finding_paths("acme/wide"), ["own/pyproject.toml", "ruff.toml"]);
}

#[test]
fn s04_50_e_a_changed_config_above_the_unit_is_checked() {
    let p = Project::new();
    p.pack(&units_pack());
    p.pack(&Pack::new("acme").rule("wide", {
        let mut rule = keys_rule(
            "Ruff's lines are bounded.",
            json!({"config": "ruff", "pick": "first",
                "assert": [{"key": "line-length", "present": "required", "says": "{key} is missing"}]}),
        );
        rule["when"] = json!({"files": ["unit.toml"]});
        rule
    }));
    unit(&p, "under");
    p.file("ruff.toml", "line-length = 100\n");
    p.commit("base");
    p.file("ruff.toml", "preview = true\n").stage_all();

    assert_eq!(p.check_changed().finding_paths("acme/wide"), ["ruff.toml"]);
}

#[test]
fn s04_51_comparisons_pair_each_file_with_its_base_copy() {
    let assert = json!([{"key": "deps", "op": "no-new-entries", "says": "{entry} is new"}]);
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule("strict", keys_rule("No new deps.", json!({"files": [{"file": "conf/*.json"}], "assert": assert})))
            .rule(
                "empty",
                keys_rule(
                    "No new deps, new files too.",
                    json!({"files": [{"file": "conf/*.json"}], "absent": "empty", "assert": assert}),
                ),
            ),
    );
    p.file("conf/a.json", "{\"deps\": [\"one\"]}\n");
    p.commit("base");
    p.file("conf/a.json", "{\"deps\": [\"one\", \"two\"]}\n")
        .file("conf/b.json", "{\"deps\": [\"three\"]}\n")
        .stage_all();

    let run = p.check_changed();
    assert_eq!(run.finding_paths("acme/strict"), ["conf/a.json"]);
    assert_eq!(run.finding_paths("acme/empty"), ["conf/a.json", "conf/b.json"]);
}

/// 08.22: the change only deletes, and what the deleted file held is compared all the same.
#[test]
fn s04_51_b_the_jobs_of_a_deleted_workflow_are_removed_jobs() {
    let p = Project::new();
    let workflow = |job: &str| format!("on: [push]\njobs:\n  {job}:\n    runs-on: ubuntu-latest\n    steps: []\n");
    p.file(".github/workflows/build.yml", &workflow("build")).file(".github/workflows/test.yml", &workflow("test"));
    p.commit("base");
    p.remove(".github/workflows/test.yml").stage_all();

    let run = p.check_changed();
    let paths = run.finding_paths("github-actions/no-removed-jobs");
    assert_eq!(paths, [".github/workflows/test.yml"], "{run:?}");
}

#[test]
fn s04_52_a_config_ratchet_refuses_loosening_only() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "level",
        keys_rule(
            "The level never loosens.",
            json!({"files": [{"file": "app.json"}], "assert": [
                {"key": "level", "op": "no-loosen", "levels": ["off", "warn", "error"], "says": "{key} loosened"},
            ]}),
        ),
    ));
    p.file("app.json", "{\"level\": \"warn\"}\n");
    p.commit("base");

    p.file("app.json", "{\"level\": \"error\"}\n").stage_all();
    p.check_changed().no_finding("acme/level");

    p.file("app.json", "{\"level\": \"off\"}\n").stage_all();
    p.check_changed().has_finding_at("acme/level", "app.json");
}

#[test]
fn s04_53_a_requirement_the_base_already_failed_is_not_the_changes() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "tagged",
        keys_rule(
            "Configs carry a tag.",
            json!({"files": [{"file": "conf/*.json"}], "assert": [
                {"key": "tags", "op": "contains-any", "values": ["prod"], "says": "{key} lacks prod"},
            ]}),
        ),
    ));
    p.file("conf/old.json", "{\"tags\": [\"dev\"]}\n");
    p.commit("base");
    p.file("conf/old.json", "{\"tags\": [\"dev\"], \"x\": 1}\n")
        .file("conf/new.json", "{\"tags\": [\"dev\"]}\n")
        .stage_all();

    assert_eq!(p.check_changed().finding_paths("acme/tagged"), ["conf/new.json"]);
}

#[test]
fn s04_54_a_created_file_gets_the_setup_edit_before_it_is_asserted() {
    let p = Project::new();
    p.forge_yaml("decisions:\n  acme/cfg: {off: \"proposed by hand in this test\"}\n");
    p.pack(
        &Pack::new("acme")
            .setup(
                "cfg",
                json!({"title": "acme", "actions": [{
                    "id": "defaults",
                    "toml": {"file": "tool.toml", "table": "tool", "keys": {"mode": "strict"}},
                    "what": "set the strict mode",
                }]}),
            )
            .rule(
                "strict",
                json!({
                    "description": "The tool runs in strict mode.",
                    "enforce": [{"keys": {
                        "files": [{"file": "tool.toml", "table": "tool", "always": true}],
                        "setup": {"setup": "acme/cfg", "action": "defaults"},
                        "assert": [{"key": "mode", "present": "required", "says": "set mode = {setup}"}],
                    }}],
                    "tests": {"match": [{"files": {"tool.toml": "[tool]\nother = 1\n"}}]},
                }),
            ),
    );
    p.file("README.md", "x\n").commit("init");
    p.apply();

    let cycle = p.session().write_through("tool.toml", "[tool]\nother = 1\n");
    cycle.batch.has_context("tool.toml: added ");
    p.assert_file_has("tool.toml", "mode = \"strict\"");
}

#[test]
fn s04_54_b_the_setup_edit_fills_a_nested_key_and_a_yaml_value_is_named() {
    let p = Project::new();
    p.forge_yaml("decisions:\n  acme/cfg: {off: \"proposed by hand in this test\"}\n");
    let keys = |file: Value, action: &str, key: &str| {
        json!({
            "description": "The tool is limited.",
            "enforce": [{"keys": {
                "files": [file],
                "setup": {"setup": "acme/cfg", "action": action},
                "assert": [{"key": key, "present": "required", "says": "set {key} = {setup}"}],
            }}],
            "tests": {"match": [{"files": {"README.md": "x\n"}}]},
        })
    };
    p.pack(
        &Pack::new("acme")
            .setup(
                "cfg",
                json!({"title": "acme", "actions": [
                    {"id": "nested", "what": "set the limits",
                     "toml": {"file": "tool.toml", "table": "tool", "keys": {"limits": {"max": 3}}}},
                    {"id": "age", "what": "set the age", "yaml": {"file": "conf.yaml", "key": "age", "value": 7}},
                ]}),
            )
            .rule("limited", keys(json!({"file": "tool.toml", "table": "tool"}), "nested", "limits.max"))
            .rule("aged", keys(json!({"file": "conf.yaml"}), "age", "age")),
    );
    p.file("README.md", "x\n").file("conf.yaml", "other: 1\n").commit("init");
    p.apply();

    // the file has the table the action writes into, not the key
    let cycle = p.session().write_through("tool.toml", "[tool.limits]\nmin = 1\n");
    cycle.batch.has_context("tool.toml: added limits.max = 3.");
    p.assert_file_eq("tool.toml", "[tool.limits]\nmin = 1\nmax = 3\n");

    assert_eq!(p.check().finding_messages("acme/aged"), ["set age = 7"]);
}

#[test]
fn s04_55_key_findings_read_at_the_key_or_the_file() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "debug",
        keys_rule(
            "No debug, a name.",
            json!({"files": [{"file": "conf/*.json"}], "assert": [
                {"key": "debug", "present": "forbidden", "says": "{key} is forbidden"},
                {"key": "name", "present": "required", "says": "{key} is missing"},
            ]}),
        ),
    ));
    p.file("conf/a.json", "{\n  \"name\": \"a\"\n}\n").file("conf/broken.json", "{\n  \"name\": \"b\"\n}\n");
    p.commit("base");
    p.file("conf/a.json", "{\n  \"debug\": true\n}\n").file("conf/broken.json", "{\n").stage_all();

    let run = p.check_changed();
    let mut texts: Vec<String> = run
        .findings_of("acme/debug")
        .iter()
        .map(|f| f["agent_text"].as_str().unwrap_or_default().to_string())
        .collect();
    texts.sort();
    assert_eq!(texts.len(), 3, "{run:?}");
    assert_eq!(texts[0], "conf/a.json name is missing");
    assert_eq!(texts[1], "conf/a.json:2 debug is forbidden");
    assert!(texts[2].starts_with("conf/broken.json cannot be parsed ("), "{texts:?}");
}

#[test]
fn s04_55_b_a_new_entry_is_found_at_its_line_in_every_format() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "ignores",
        keys_rule(
            "No new ignore.",
            json!({
                "files": [{"file": "a.json"}, {"file": "a.yaml"}, {"file": "a.toml"}, {"file": "a.ini"}],
                "assert": [{
                    "key": "lint.ignore", "op": "no-new-entries", "split": "lines", "says": "{entry}: {before} to {after}",
                }],
            }),
        ),
    ));
    let files = |entries: [&str; 4]| {
        let [json, yaml, toml, ini] = entries;
        p.file(
            "a.json",
            &format!(
                "{{\n  \"name\": \"B2\",\n  \"lint\": {{\n    \"ignore\": [\n      \"A1\"{json}\n    ]\n  }}\n}}\n"
            ),
        )
        .file("a.yaml", &format!("name: B2\nlint:\n  ignore:\n    - A1\n{yaml}"))
        .file("a.toml", &format!("name = \"B2\"\n[lint]\nignore = [\n  \"A1\",\n{toml}]\n"))
        .file("a.ini", &format!("[main]\nname = B2\n[lint]\nignore =\n  A1\n{ini}"));
    };
    files(["", "", "", ""]);
    p.commit("base");
    files([",\n      \"B2\"", "    - B2\n", "  \"B2\",\n", "  B2\n"]);
    p.stage_all();

    let run = p.check_changed();
    let texts = run.findings_of("acme/ignores");
    let mut texts: Vec<&str> = texts.iter().filter_map(|f| f["agent_text"].as_str()).collect();
    texts.sort_unstable();
    let at = |place: &str| format!("{place} B2: unset to B2");
    assert_eq!(texts, [at("a.ini:6"), at("a.json:6"), at("a.toml:5"), at("a.yaml:5")], "{run:?}");
}

#[test]
fn s04_128_presence_checks_are_requirements_and_exclude_op() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "debug",
        keys_rule(
            "No debug.",
            json!({"files": [{"file": "conf/*.json"}], "assert": [
                {"key": "debug", "present": "forbidden", "says": "{key} is forbidden"},
            ]}),
        ),
    ));
    p.file("conf/old.json", "{\"debug\": true}\n").file("conf/b.json", "{}\n");
    p.commit("base");
    p.file("conf/old.json", "{\"debug\": true, \"x\": 1}\n").file("conf/b.json", "{\"debug\": false}\n").stage_all();
    assert_eq!(p.check_changed().finding_paths("acme/debug"), ["conf/b.json"]);

    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "both",
        keys_rule(
            "Both.",
            json!({"files": [{"file": "app.json"}], "assert": [
                {"key": "debug", "present": "forbidden", "op": "unchanged", "says": "x"},
            ]}),
        ),
    ));
    p.assert_refused_at("acme/rules/both.yaml", "/enforce/0/keys/assert/0");
}
