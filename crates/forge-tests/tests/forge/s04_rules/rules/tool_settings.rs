//! 04.43–04.55, 04.127, 04.128: the `tool` and `settings` enforcements.

use forge_tests::{LoadIssues, Pack, Project, Value, json};

use forge_tests::fixtures::*;

/// A rule with one `settings` enforcement and a `match` case.
fn settings_rule(description: &str, settings: Value) -> Value {
    json!({
        "description": description,
        "enforce": [settings],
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
fn s04_49_a_settings_are_checked_by_format() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "named",
        settings_rule(
            "Configs are named.",
            json!({
                "files": ["app.json", "tool.toml"],
                "check": [{"key": "name", "must": "be_set", "says": "{key} is missing"}],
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
            "enforce": [{
                "settings": "pytest",
                "check": [{"key": "addopts", "must": "be_set", "says": "{key} is missing"}],
            }],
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
        settings_rule(
            "Lint is named.",
            json!({
                "settings": [{"files": "tool.toml", "key": "tool.\"acme.lint\""}],
                "check": [{"key": "name", "must": "be_set", "says": "{key} is missing"},
                          {"key": "\"a.b\"", "must": {"matches": "^2$"}, "missing": "allowed", "says": "{key} is {value}"}],
            }),
        ),
    ));
    p.file("tool.toml", "[tool.\"acme.lint\"]\nname = \"x\"\n\"a.b\" = 1\n\n[tool.acme.lint]\nother = 1\n");

    let run = p.check();
    assert_eq!(run.finding_messages("acme/named"), ["tool.\"acme.lint\".\"a.b\" is 1"], "{run:?}");
}

#[test]
fn s04_49_c_a_key_path_that_does_not_parse_is_a_load_issue() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "named",
        settings_rule(
            "Named.",
            json!({"files": ["app.json"], "check": [{"key": "a..b", "must": "be_set", "says": "{key}"}]}),
        ),
    ));
    let issue = p.assert_refused_at(".forge/packs/acme/rules/named.yaml", "");
    assert!(issue["message"].as_str().is_some_and(|m| m.contains("a..b")), "{issue}");
}

#[test]
fn s04_50_first_checks_only_the_first_file_that_exists() {
    let check = json!([{"key": "name", "must": "be_set", "says": "{key} is missing"}]);
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule(
                "first",
                settings_rule("First.", json!({"settings": {"first": ["a.toml", "b.toml"]}, "check": check})),
            )
            .rule("each", settings_rule("Each.", json!({"files": ["a.toml", "b.toml"], "check": check}))),
    );
    p.file("a.toml", "x = 1\n").file("b.toml", "y = 1\n");

    let run = p.check();
    assert_eq!(run.finding_paths("acme/first"), ["a.toml"]);
    assert_eq!(run.finding_paths("acme/each"), ["a.toml", "b.toml"]);
}

/// The settings that count move from one file to another: what was in force before is compared with what is now.
#[test]
fn s04_50_g_the_first_file_is_chosen_on_each_side() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "level",
        settings_rule(
            "The level never falls.",
            json!({"settings": {"first": ["a.toml", "b.toml"]}, "check": [
                {"key": "level", "never": "lower_or_remove", "says": "{key} {before} -> {after}"},
            ]}),
        ),
    ));
    p.file("b.toml", "level = 5\n").commit("base");

    p.file("a.toml", "level = 7\n").stage_all();
    p.check_changed().no_finding("acme/level");

    p.file("a.toml", "level = 3\n").stage_all();
    let run = p.check_changed();
    assert_eq!(run.finding_messages("acme/level"), ["level 5 -> 3"], "{run:?}");
    assert_eq!(run.finding_paths("acme/level"), ["a.toml"]);
}

#[test]
fn s04_50_d_a_must_reads_the_config_the_tool_reads_for_the_unit() {
    let p = Project::new();
    p.pack(&units_pack());
    p.pack(&Pack::new("acme").rule(
        "wide",
        settings_rule(
            "Ruff's lines are bounded.",
            json!({"settings": "ruff", "check": [{"key": "line-length", "must": "be_set", "says": "{key} is missing"}]}),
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
        let mut rule = settings_rule(
            "Ruff's lines are bounded.",
            json!({"settings": "ruff", "check": [{"key": "line-length", "must": "be_set", "says": "{key} is missing"}]}),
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
    let check = json!([{"key": "deps", "never": "add", "says": "{entry} is new"}]);
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule("strict", settings_rule("No new deps.", json!({"files": ["conf/*.json"], "check": check})))
            .rule(
                "empty",
                settings_rule(
                    "No new deps, new files too.",
                    json!({"files": ["conf/*.json"], "missing_file": "empty", "check": check}),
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
        settings_rule(
            "The level never loosens.",
            json!({"files": ["app.json"], "check": [
                {"key": "level", "never": "lower", "levels": ["off", "warn", "error"], "says": "{key} loosened"},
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

/// Which codes ruff has on where its config selects none changed in ruff 0.17.0: ignoring one loosens the project's
/// checks where its release had the code on, and only there. A shorter code ignored takes the ones under it.
#[test]
fn s04_52_b_the_codes_on_without_a_selection_are_those_of_the_projects_release() {
    let ignores = |version: &str, code: &str| {
        let p = Project::new();
        let dev = format!("[dependency-groups]\ndev = [\"ruff=={version}\"]\n");
        p.file(".gitignore", ".venv/\n");
        p.file("pyproject.toml", &format!("[project]\nname = \"app\"\nversion = \"0.1.0\"\n\n{dev}"));
        p.file("ruff.toml", "line-length = 100\n").file("app.py", "x = 1\n");
        let ruff = format!("ruff=={version}");
        p.venv(".venv").uv(["pip", "install", "--quiet", "--python", ".venv", &ruff]).run().success();
        p.commit("init");
        p.file("ruff.toml", &format!("line-length = 100\n\n[lint]\nignore = [\"{code}\"]\n")).stage_all();
        !p.check_changed().findings_of("python/config-ratchet").is_empty()
    };
    for (code, before, since) in
        [("B006", false, true), ("E711", true, false), ("F401", true, true), ("F", true, true), ("D100", false, false)]
    {
        assert_eq!((ignores("0.14.10", code), ignores("0.17.1", code)), (before, since), "{code}");
    }
}

#[test]
fn s04_53_a_requirement_the_base_already_failed_is_not_the_changes() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "tagged",
        settings_rule(
            "Configs carry a tag.",
            json!({"files": ["conf/*.json"], "check": [
                {"key": "tags", "must": {"have_one_of": ["prod"]}, "missing": "reported", "says": "{key} lacks prod"},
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
fn s04_54_a_created_file_gets_the_setup_edit_before_it_is_checked() {
    let p = Project::new();
    p.forge_yaml("decisions:\n  acme/cfg: {off: \"proposed by hand in this test\"}\n");
    p.pack(
        &Pack::new("acme")
            .setup(
                "cfg",
                json!({"title": "acme", "actions": [{
                    "id": "defaults",
                    "set": {"tool.toml": {"tool.mode": "strict"}},
                    "what": "set the strict mode",
                }]}),
            )
            .rule(
                "strict",
                json!({
                    "description": "The tool runs in strict mode.",
                    "enforce": [{
                        "settings": [{"files": "tool.toml", "key": "tool"}],
                        "new_file": {"setup": "acme/cfg#defaults"},
                        "check": [{"key": "mode", "must": "be_set", "says": "set mode = strict"}],
                    }],
                    "tests": {"match": [{"files": {"tool.toml": "[tool]\nother = 1\n"}}]},
                }),
            ),
    );
    p.file("README.md", "x\n").commit("init");
    p.apply();

    let cycle = p.session().write_through("tool.toml", "[tool]\nother = 1\n");
    cycle.batch.has_context("tool.toml: added tool.mode = strict.");
    p.assert_file_has("tool.toml", "mode = \"strict\"");
}

#[test]
fn s04_54_b_the_setup_edit_fills_a_nested_key_of_a_created_file_only() {
    let p = Project::new();
    p.forge_yaml("decisions:\n  acme/cfg: {off: \"proposed by hand in this test\"}\n");
    let limited = |file: Value, action: &str, key: &str| {
        json!({
            "description": "The tool is limited.",
            "enforce": [{
                "settings": [file],
                "new_file": {"setup": format!("acme/cfg#{action}")},
                "check": [{"key": key, "must": "be_set", "says": "set {key}"}],
            }],
            "tests": {"match": [{"files": {"README.md": "x\n"}}]},
        })
    };
    p.pack(
        &Pack::new("acme")
            .setup(
                "cfg",
                json!({"title": "acme", "actions": [
                    {"id": "nested", "what": "set the limits",
                     "set": {"tool.toml": {"tool.limits.max": 3}}},
                    {"id": "age", "what": "set the age", "set": {"conf.yaml": {"limits.age": 7, "limits.pages": 9}}},
                ]}),
            )
            .rule("limited", limited(json!({"files": "tool.toml", "key": "tool"}), "nested", "limits.max"))
            .rule("aged", limited(json!({"files": "conf.yaml", "key": "limits"}), "age", "age")),
    );
    p.file("README.md", "x\n").file("conf.yaml", "other: 1\n").commit("init");
    p.apply();

    // the file has the table the action writes into, not the key
    let cycle = p.session().write_through("tool.toml", "[tool.limits]\nmin = 1\n");
    cycle.batch.has_context("tool.toml: added tool.limits.max = 3.");
    p.assert_file_eq("tool.toml", "[tool.limits]\nmin = 1\nmax = 3\n");

    // conf.yaml was there: it is checked as it is
    assert_eq!(p.check().finding_messages("acme/aged"), ["set limits.age"]);
}

#[test]
fn s04_55_settings_findings_read_at_the_key_or_the_file() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "debug",
        settings_rule(
            "No debug, a name.",
            json!({"files": ["conf/*.json"], "check": [
                {"key": "debug", "must": {"matches": "^false$"}, "missing": "allowed", "says": "{key} is {value}"},
                {"key": "name", "must": "be_set", "says": "{key} is missing"},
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
    assert_eq!(texts[1], "conf/a.json:2 debug is true");
    assert!(texts[2].starts_with("conf/broken.json cannot be parsed ("), "{texts:?}");
}

#[test]
fn s04_55_b_a_new_entry_is_found_at_its_line_in_every_format() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "ignores",
        settings_rule(
            "No new ignore.",
            json!({
                "files": ["a.json", "a.yaml", "a.toml", "a.ini"],
                "check": [{
                    "key": "lint.ignore", "never": "add", "entries": "lines", "says": "{entry}: {before} to {after}",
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

/// What the change removes says nothing of a setting that becomes something: it has no value.
#[test]
fn s04_51_c_a_never_become_is_about_the_value_now() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "modes",
        settings_rule(
            "Modes stay safe.",
            json!({"files": ["app.json"], "check": [
                {"key": "mode", "never": {"become": ["off", "re:^un"]}, "says": "{key} {before} -> {after}"},
                {"key": "level", "never": {"become": "re:^[^3]"}, "says": "{key} {before} -> {after}"},
            ]}),
        ),
    ));
    let app = |text: &str| {
        p.file("app.json", text).stage_all();
    };
    app("{\"mode\": \"safe\", \"level\": 3}\n");
    p.commit("base");

    app("{}\n");
    p.check_changed().no_finding("acme/modes");

    app("{\"mode\": \"OFF\", \"level\": \"3\"}\n");
    assert_eq!(p.check_changed().finding_messages("acme/modes"), ["mode safe -> OFF"]);

    app("{\"mode\": \"unsafe\", \"level\": 2}\n");
    let said = p.check_changed().sorted_messages("acme/modes");
    assert_eq!(said, ["level 3 -> 2", "mode safe -> unsafe"]);
}

/// The full report has no base: a `never` has nothing to compare, a `must` beside it is asked all the same.
#[test]
fn s04_53_b_a_must_beside_a_never_is_asked_in_the_full_report() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "both",
        settings_rule(
            "Named, and no new dependency.",
            json!({"files": ["app.json"], "check": [
                {"key": "deps", "never": "add", "says": "{entry} is new"},
                {"key": "name", "must": "be_set", "says": "{key} is missing"},
            ]}),
        ),
    ));
    p.file("app.json", "{\"deps\": [\"one\"]}\n").commit("base");

    assert_eq!(p.check_all().finding_messages("acme/both"), ["name is missing"]);
}

/// A version requirement is read as its tool writes it, whatever the order of its parts.
#[test]
fn s04_53_c_at_least_a_version_reads_what_a_requirement_allows() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "recent",
        settings_rule(
            "The tool is recent.",
            json!({"files": ["conf/*.json"], "check": [
                {"key": "version", "must": {"at_least": "0.9.17"}, "missing": "allowed", "says": "version {value}"},
                {"key": "manager", "must": {"at_least": "npm@11.10.0"}, "missing": "allowed", "says": "npm {value}"},
            ]}),
        ),
    ));
    let fine = [
        r#"{"version": "<1,>=0.9.17"}"#,
        r#"{"version": "==0.10.*"}"#,
        r#"{"version": "0.9.17"}"#,
        r#"{"version": "^0.9.17"}"#,
        r#"{"manager": "npm@11.12.0+sha512.abc"}"#,
        r#"{"manager": "pnpm@9.0.0"}"#,
        r#"{"manager": "npm@latest"}"#,
        "{}",
    ];
    let old = [
        (r#"{"version": "<1"}"#, "version <1"),
        (r#"{"version": ">=0.9.10"}"#, "version >=0.9.10"),
        (r#"{"manager": "npm@11.9.0+sha512.abc"}"#, "npm 11.9.0"),
    ];
    for (i, text) in fine.iter().chain(old.iter().map(|(text, _)| text)).enumerate() {
        p.file(&format!("conf/{i:02}.json"), text);
    }

    let said = p.check().sorted_messages("acme/recent");
    let mut expected: Vec<&str> = old.iter().map(|(_, says)| *says).collect();
    expected.sort_unstable();
    assert_eq!(said, expected);
}

#[test]
fn s04_53_d_a_missing_setting_is_reported_where_the_check_says_so() {
    let p = Project::new();
    let check = |missing: &str| {
        let must = json!({"at_least": "3d"});
        json!({"files": ["app.json"], "check": [
            {"key": "age", "must": must, "numbers_are": "days", "missing": missing, "says": "{value}, not {want}: {duration}"},
        ]})
    };
    p.pack(
        &Pack::new("acme")
            .rule("reported", settings_rule("Aged.", check("reported")))
            .rule("allowed", settings_rule("Aged where it is set.", check("allowed"))),
    );
    p.file("app.json", "{}\n");
    let run = p.check();
    assert_eq!(run.finding_messages("acme/reported"), ["unset, not 3: 3 days"]);
    run.no_finding("acme/allowed");

    for (written, short) in [("2", true), ("3", false), ("\"48 hours\"", true), ("\"P1W\"", false), ("\"soon\"", true)]
    {
        p.file("app.json", &format!("{{\"age\": {written}}}\n"));
        let run = p.check();
        for rule in ["acme/reported", "acme/allowed"] {
            assert_eq!(run.finding_messages(rule).len(), usize::from(short), "{written}: {run:?}");
        }
    }
}

/// The names come from another file, the nearest one.
#[test]
fn s04_128_listed_in_asks_only_of_the_names_another_file_lists() {
    let p = Project::new();
    let mut rule = settings_rule(
        "A shared dependency is written shared.",
        json!({"files": ["app.json"], "check": [{
            "key": "deps.*",
            "must": {"matches": "^shared$"},
            "missing": "allowed",
            "listed_in": {"files": "shared.json", "key": ["pinned.*", "names"]},
            "says": "{1} is {value}, listed at {listed_at}",
        }]}),
    );
    // the tool that reads the list may hold it itself: the rule's own condition says so
    rule["when"] = json!({"not": {"key": "mode", "files": "shared.json", "equals": "strict"}});
    p.pack(&Pack::new("acme").rule("shared", rule));
    p.file("app.json", r#"{"deps": {"a": "1", "b": "shared", "c": "2", "d": "3"}}"#)
        .file("shared.json", r#"{"names": ["b", "c"], "pinned": {"a": "1"}}"#);
    assert_eq!(p.check().finding_messages("acme/shared"), ["a is 1, listed at pinned.a", "c is 2, listed at names"]);

    p.file("shared.json", r#"{"mode": "strict", "names": ["b", "c"]}"#);
    p.check().no_finding("acme/shared");
}

/// `when` is a key test of the same file: a text, a list and a table are asked alike.
#[test]
fn s04_49_d_a_check_is_asked_where_its_when_holds() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "named",
        settings_rule(
            "What runs on push has a name.",
            json!({"files": ["*.json"], "check": [{
                "key": "name", "when": {"key": "on", "matches": "^(push|merge)$"}, "must": "be_set", "says": "{file}",
            }]}),
        ),
    ));
    p.file("text.json", r#"{"on": "push"}"#)
        .file("list.json", r#"{"on": ["tag", "merge"]}"#)
        .file("table.json", r#"{"on": {"push": null}}"#)
        .file("other.json", r#"{"on": "pushed"}"#)
        .file("none.json", "{}");
    assert_eq!(p.check().sorted_messages("acme/named"), ["list.json", "table.json", "text.json"]);
}

/// A requirement's lowest version is read one way: as Python writes it first, then as npm does.
#[test]
fn s04_53_majors_are_of_the_lowest_version_a_requirement_allows() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "together",
        settings_rule(
            "The parts share a major.",
            json!({"files": ["app.json"], "check": [{
                "key": "core", "must": {"same_major_as": ["plugin"]}, "missing": "allowed",
                "says": "core {value} is {major}, plugin {with_value} is {with_major}",
            }]}),
        ),
    ));
    let messages = |core: &str, plugin: &str| {
        p.file("app.json", &json!({"core": core, "plugin": plugin}).to_string());
        p.check().finding_messages("acme/together")
    };
    assert_eq!(messages("~=5.1", ">=5,<6"), [""; 0]);
    assert_eq!(messages("~=5.1", "==6.*"), ["core ~=5.1 is 5, plugin ==6.* is 6"]);
    assert_eq!(messages("^5.1", "~=6.0"), ["core ^5.1 is 5, plugin ~=6.0 is 6"]);
}

/// 04.50: the files checked are the entry's, else the rule's; the entry's other tests narrow them.
#[test]
fn s04_50_h_the_files_checked_are_the_entrys_else_the_rules() {
    let named = json!([{"key": "name", "must": "be_set", "says": "{file}"}]);
    let rule = |entry: Value| {
        let mut rule = settings_rule("Configs are named.", entry);
        rule["scope"] = json!({"files": ["conf/*.json", "app.json"]});
        rule
    };
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule("all", rule(json!({"check": named})))
            .rule("some", rule(json!({"files": "conf/*.json", "check": named})))
            .rule("on", rule(json!({"key": "on", "equals": true, "check": named}))),
    );
    p.file("conf/a.json", r#"{"on": true}"#).file("conf/b.json", "{}").file("other.json", "{}");

    // app.json, named by its path, has none of its settings
    let run = p.check_all();
    assert_eq!(run.sorted_messages("acme/all"), ["app.json", "conf/a.json", "conf/b.json"], "{run:?}");
    assert_eq!(run.sorted_messages("acme/some"), ["conf/a.json", "conf/b.json"]);
    assert_eq!(run.finding_messages("acme/on"), ["conf/a.json"]);
}

/// 04.55: a check with no message of its own says its entry's, and without one the rule's description.
#[test]
fn s04_55_c_a_check_says_its_entrys_message() {
    let p = Project::new();
    let check = json!([{"key": "name", "must": "be_set"}, {"key": "age", "must": "be_set", "says": "no age"}]);
    p.pack(
        &Pack::new("acme")
            .rule(
                "said",
                settings_rule("Named.", json!({"files": "app.json", "says": "{key} is missing", "check": check})),
            )
            .rule("described", settings_rule("Named.", json!({"files": "app.json", "check": check}))),
    );
    p.file("app.json", "{}\n");

    let run = p.check();
    assert_eq!(run.sorted_messages("acme/said"), ["name is missing", "no age"]);
    assert_eq!(run.sorted_messages("acme/described"), ["Named.", "no age"]);
}

/// 04.128: a value of another file is read in the places `in` names; without it in the nearest one above.
#[test]
fn s04_128_b_another_file_is_looked_for_above_or_in_the_places_named() {
    let p = Project::new();
    p.pack(&units_pack());
    let listed = |places: Value| {
        let mut listed = json!({"files": "names.json", "key": "names"});
        if !places.is_null() {
            listed["in"] = places;
        }
        settings_rule(
            "Listed.",
            json!({"files": ["app.json"], "check": [{
                "key": "deps.*", "must": {"matches": "^shared$"}, "missing": "allowed", "listed_in": listed, "says": "{1}",
            }]}),
        )
    };
    let within = settings_rule(
        "Within.",
        json!({"files": ["app.json"], "check": [{
            "key": "version", "must": {"be_in_range_of": {"files": "names.json", "key": "range"}}, "missing": "allowed",
            "says": "{value} is not in {range}",
        }]}),
    );
    p.pack(
        &Pack::new("acme")
            .rule("nearest", listed(Value::Null))
            .rule("own", listed(json!("unit")))
            .rule("root", listed(json!("repository")))
            .rule("within", within),
    );
    unit(&p, "own");
    unit(&p, "under");
    let app = r#"{"version": "3.0.0", "deps": {"a": "1", "b": "1"}}"#;
    p.file("names.json", r#"{"names": ["a"], "range": "^2"}"#)
        .file("own/names.json", r#"{"names": ["b"], "range": "^3"}"#)
        .file("own/app.json", app)
        .file("under/app.json", app);

    let run = p.check();
    let found = |rule: &str| -> Vec<String> {
        let findings = run.findings_of(rule);
        let mut found: Vec<String> = findings
            .iter()
            .map(|f| {
                format!("{} {}", f["path"].as_str().unwrap_or_default(), f["message"].as_str().unwrap_or_default())
            })
            .collect();
        found.sort();
        found
    };
    assert_eq!(found("acme/nearest"), ["own/app.json b", "under/app.json a"], "{run:?}");
    assert_eq!(found("acme/own"), ["own/app.json b"]);
    assert_eq!(found("acme/root"), ["own/app.json a", "under/app.json a"]);
    assert_eq!(found("acme/within"), ["under/app.json 3.0.0 is not in ^2"]);
}
