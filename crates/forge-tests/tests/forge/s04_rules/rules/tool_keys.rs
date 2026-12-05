//! 04.43–04.55, 04.127, 04.128: the `tool` and `keys` enforcements.

use forge_tests::{Pack, Project, Value, json};

use super::{applied, base, push_enforce};
use crate::s02_packs::support::*;

/// A rule switching on ruff's `S307` (`eval`) with this `tool` entry, a `match` case and the code it expects.
fn ruff_rule(tool: Value) -> Value {
    json!({
        "description": "No eval.",
        "enforce": [{"tool": tool}],
        "tests": {"match": [{"code": "S307", "files": {"app.py": "eval('1')\n"}}]},
    })
}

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
fn s04_43_a_tool_enforcement_needs_a_tool_with_an_audit() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "no-eval",
        ruff_rule(json!({"tool": "ast-grep", "codes": ["X1"]})),
    ));
    assert_rejected(&p, "acme/rules/no-eval.yaml", "/enforce/0");

    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "no-eval",
        ruff_rule(json!({"tool": "ruff", "codes": ["S307"]})),
    ));
    p.assert_loads();
}

#[test]
fn s04_44_a_rule_has_one_tool_enforcement_per_tool() {
    let p = Project::new();
    let mut rule = ruff_rule(json!({"tool": "ruff", "codes": ["S307"]}));
    push_enforce(
        &mut rule,
        json!({"tool": {"tool": "ruff", "codes": ["S102"]}}),
    );
    p.pack(&Pack::new("acme").rule("no-eval", rule));
    assert_rejected(&p, "acme/rules/no-eval.yaml", "/enforce");
}

#[test]
fn s04_45_apply_writes_codes_and_settings_into_forges_layer() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "no-eval",
        ruff_rule(json!({"tool": "ruff", "codes": ["S307"], "settings": {"line-length": 100}})),
    ));
    p.file("ruff.toml", "extend = \".forge/tools/ruff.toml\"\n")
        .file("a.py", "x = 1\n")
        .commit("init");

    applied(&p);
    p.assert_file_has(".forge/tools/ruff.toml", "S307")
        .assert_file_has(".forge/tools/ruff.toml", "line-length = 100");
}

#[test]
fn s04_46_codes_are_never_switched_on_through_settings() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "no-eval",
        ruff_rule(json!({"tool": "ruff", "codes": ["S307"], "settings": {"lint": {"extend-select": ["S102"]}}})),
    ));
    assert_rejected(&p, "acme/rules/no-eval.yaml", "/enforce/0/tool/settings");
}

#[test]
fn s04_47_a_tool_enforcement_is_in_effect_where_its_tool_is_configured_and_not_switched_off() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "no-eval",
        ruff_rule(json!({"tool": "ruff", "codes": ["S307"]})),
    ));
    p.file("a.py", "x = 1\n");
    assert!(!first_enforced(&p, "acme/no-eval"));

    // Configured, and including Forge's settings so the audit is satisfied (06.113).
    p.file("ruff.toml", "extend = \".forge/tools/ruff.toml\"\n");
    applied(&p);
    assert!(first_enforced(&p, "acme/no-eval"));

    p.pack(&Pack::new("off").field(
        "tool_off",
        json!([{"tool": "ruff", "code": "S307", "reason": "This project evaluates trusted templates."}]),
    ));
    assert!(!first_enforced(&p, "acme/no-eval"));
}

#[test]
fn s04_48_diagnostics_belong_to_the_rule_that_runs_the_tool() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "no-eval",
        ruff_rule(json!({"tool": "ruff", "codes": ["S307"]})),
    ));
    p.file("ruff.toml", "extend = \".forge/tools/ruff.toml\"\n")
        .file("a.py", "eval('1')\n")
        .commit("init");
    applied(&p);

    let run = check(&p);
    run.no_finding("acme/no-eval");
    assert!(
        run.findings()
            .iter()
            .any(|f| f["code"] == "S307" && f["path"] == "a.py"),
        "{run:?}"
    );
}

#[test]
fn s04_127_options_go_with_codes_of_tools_that_place_them() {
    // A code in `options` that is not in `codes`.
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "no-console",
        ruff_rule(
            json!({"tool": "eslint", "codes": ["no-console"], "options": {"eqeqeq": ["always"]}}),
        ),
    ));
    assert_rejected(&p, "acme/rules/no-console.yaml", "/enforce/0/tool/options");

    // Options for a tool without `config.options_at`.
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "no-eval",
        ruff_rule(json!({"tool": "ruff", "codes": ["S307"], "options": {"S307": true}})),
    ));
    assert_rejected(&p, "acme/rules/no-eval.yaml", "/enforce/0/tool/options");
}

// ----- keys -----

#[test]
fn s04_49_keys_assert_values_by_format() {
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

    let run = check(&p);
    assert_eq!(finding_paths(&run, "acme/named"), ["app.json", "tool.toml"]);
    assert!(
        finding_messages(&run, "acme/named")
            .iter()
            .all(|m| m == "name is missing")
    );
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

    let run = check(&p);
    assert_eq!(finding_paths(&run, "acme/first"), ["a.toml"]);
    assert_eq!(finding_paths(&run, "acme/each"), ["a.toml", "b.toml"]);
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
    base(&p);
    p.file("conf/a.json", "{\"deps\": [\"one\", \"two\"]}\n")
        .file("conf/b.json", "{\"deps\": [\"three\"]}\n")
        .stage_all();

    let run = check_changed(&p);
    assert_eq!(finding_paths(&run, "acme/strict"), ["conf/a.json"]);
    assert_eq!(
        finding_paths(&run, "acme/empty"),
        ["conf/a.json", "conf/b.json"]
    );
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
    base(&p);

    p.file("app.json", "{\"level\": \"error\"}\n").stage_all();
    check_changed(&p).no_finding("acme/level");

    p.file("app.json", "{\"level\": \"off\"}\n").stage_all();
    check_changed(&p).has_finding_at("acme/level", "app.json");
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
    base(&p);
    p.file("conf/old.json", "{\"tags\": [\"dev\"], \"x\": 1}\n")
        .file("conf/new.json", "{\"tags\": [\"dev\"]}\n")
        .stage_all();

    assert_eq!(
        finding_paths(&check_changed(&p), "acme/tagged"),
        ["conf/new.json"]
    );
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
    applied(&p);

    let cycle = p
        .session()
        .write_through("tool.toml", "[tool]\nother = 1\n");
    cycle.batch.has_context("tool.toml: added ");
    p.assert_file_has("tool.toml", "mode = \"strict\"");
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
    p.file("conf/a.json", "{\n  \"name\": \"a\"\n}\n")
        .file("conf/broken.json", "{\n  \"name\": \"b\"\n}\n");
    base(&p);
    p.file("conf/a.json", "{\n  \"debug\": true\n}\n")
        .file("conf/broken.json", "{\n")
        .stage_all();

    let run = check_changed(&p);
    let mut texts: Vec<String> = run
        .findings_of("acme/debug")
        .iter()
        .map(|f| f["agent_text"].as_str().unwrap_or_default().to_string())
        .collect();
    texts.sort();
    assert_eq!(texts.len(), 3, "{run:?}");
    assert_eq!(texts[0], "conf/a.json name is missing");
    assert_eq!(texts[1], "conf/a.json:2 debug is forbidden");
    assert!(
        texts[2].starts_with("conf/broken.json cannot be parsed ("),
        "{texts:?}"
    );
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
    p.file("conf/old.json", "{\"debug\": true}\n")
        .file("conf/b.json", "{}\n");
    base(&p);
    p.file("conf/old.json", "{\"debug\": true, \"x\": 1}\n")
        .file("conf/b.json", "{\"debug\": false}\n")
        .stage_all();
    assert_eq!(
        finding_paths(&check_changed(&p), "acme/debug"),
        ["conf/b.json"]
    );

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
    assert_rejected(&p, "acme/rules/both.yaml", "/enforce/0/keys/assert/0");
}
