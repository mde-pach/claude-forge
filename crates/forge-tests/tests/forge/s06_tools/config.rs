//! 06.56–06.69 and 06.145–06.147: config locations, dialects and layers.

use forge_tests::{Pack, Project, Value, json};

use super::support::*;

/// A rule of pack `t` switching on `codes` of ruff, with `extra` fields merged into its `tool` enforcement.
fn ruff_rule(codes: &[&str], extra: Value) -> Value {
    let mut tool = json!({"tool": "ruff", "codes": codes});
    if let Value::Object(fields) = extra {
        for (k, v) in fields {
            tool[k] = v;
        }
    }
    json!({
        "description": "ruff's security checks hold.",
        // Scoped to Python: unscoped, ruff would count as the formatter of every file apply writes (10.13).
        "scope": {"files": ["**/*.py"]},
        "enforce": [{"tool": tool}],
        "tests": {"match": [{"code": codes[0], "files": {"app.py": "eval('1')\n"}}]}
    })
}

/// A Python project with the rules of pack `t`.
fn python_with(pack: Pack) -> Project {
    let p = Project::new();
    p.pack(&pack);
    p.file("app.py", "x = 1\n");
    p
}

/// A project whose gg is the repository's own copy (`.venv/bin/gg`), found only where it is configured.
fn configured_gg(locations: Value) -> Project {
    let p = Project::new();
    let mut tool = gg();
    tool["source"] = json!([{"project": {"configured": true}}]);
    if !locations.is_null() {
        tool["config"] = json!({"locations": locations, "dialect": "toml"});
    }
    p.pack(
        &Pack::new("t")
            .tool("gg", tool)
            .rule("no-todo", run_rule("gg", "lint")),
    );
    p.file(".venv/pyvenv.cfg", "home = /usr/bin\n");
    copy_exe(&p, &real_git(), ".venv/bin/gg");
    p.file("app.txt", "TODO\n");
    p
}

#[test]
fn s06_56_a_config_location_is_a_file_a_table_or_ends_the_search() {
    let locations = json!([
        {"file": "gg.toml"},
        {"file": "pyproject.toml", "table": "tool.gg", "ends_search": true}
    ]);
    let table = configured_gg(locations.clone());
    table.file(
        "pyproject.toml",
        "[project]\nname = \"a\"\nversion = \"0\"\n\n[tool.gg]\nx = 1\n",
    );
    let ended = configured_gg(locations.clone());
    ended.file(
        "pyproject.toml",
        "[project]\nname = \"a\"\nversion = \"0\"\n",
    );
    let file = configured_gg(locations);
    file.file(
        "pyproject.toml",
        "[project]\nname = \"a\"\nversion = \"0\"\n",
    );
    file.file("gg.toml", "x = 1\n");

    let by_table = check_all(&table);
    let by_end = check_all(&ended);
    let by_file = check_all(&file);

    by_table.exit(1).has_finding_at(RULE, "app.txt");
    // The bundled python pack is active here too (pyproject.toml, .venv), and its type check fails on this
    // made-up environment: only pack `t`'s rule is judged.
    by_end.no_finding(RULE);
    assert_note_starts(&by_end, "missing-tool", "skipped: gg is not installed");
    by_file.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s06_58_a_tool_without_config_is_configured_wherever_it_runs() {
    let p = configured_gg(Value::Null);
    p.file(
        "pyproject.toml",
        "[project]\nname = \"a\"\nversion = \"0\"\n",
    );

    let run = check_all(&p);

    run.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s06_59_forges_layer_is_the_base_then_the_merged_snippets() {
    let p = python_with(
        Pack::new("t")
            .rule(
                "eval",
                ruff_rule(
                    &["S307"],
                    json!({"settings": {"lint": {"flake8-bandit": {"hardcoded-tmp-directory": ["/scratch"]}}}}),
                ),
            )
            .rule("print", ruff_rule(&["T201", "S307"], json!({}))),
    );
    p.file("ruff.toml", "line-length = 100\n");

    p.forge(["apply", "--yes"]).success();

    let layer = p.read(".forge/tools/ruff.toml");
    assert!(
        layer.starts_with("[lint]\nselect = [\"E4\", \"E7\", \"E9\", \"F\"]"),
        "{layer}"
    );
    // Counted in `extend-select` alone: the bundled python pack also names T201 elsewhere (its per-file ignores).
    let selected = layer.lines().find(|l| l.starts_with("extend-select")).unwrap_or_default();
    assert_eq!(selected.matches("\"S307\"").count(), 1, "{layer}");
    assert_eq!(selected.matches("\"T201\"").count(), 1, "{layer}");
    assert!(layer.contains("hardcoded-tmp-directory"), "{layer}");
}

#[test]
fn s06_60_no_run_or_hook_writes_forges_layer() {
    let p = python_with(Pack::new("t").rule("eval", ruff_rule(&["S307"], json!({}))));
    p.file("ruff.toml", "line-length = 100\n");
    p.forge(["apply", "--yes"]).success();
    p.remove(".forge/tools/ruff.toml");

    p.forge(["check", "--all", "--json"]);
    p.session().write_through("app.py", "x = 2\n");

    p.assert_absent(".forge/tools/ruff.toml");
}

#[test]
fn s06_61_a_the_include_line_is_added_to_the_projects_config() {
    let p = python_with(Pack::new("t").rule("eval", ruff_rule(&["S307"], json!({}))));
    p.file("ruff.toml", "line-length = 100\n");

    p.forge(["apply", "--yes"]).success();

    p.assert_file_has("ruff.toml", "line-length = 100")
        .assert_file_has("ruff.toml", "extend = \".forge/tools/ruff.toml\"");
}

#[test]
fn s06_61_b_a_unit_without_config_gets_the_created_file_with_only_the_include() {
    let p = python_with(Pack::new("t").rule("eval", ruff_rule(&["S307"], json!({}))));

    p.forge(["apply", "--yes"]).success();

    let created = p.read("ruff.toml");
    let lines: Vec<&str> = created
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .collect();
    assert_eq!(
        lines,
        vec!["extend = \".forge/tools/ruff.toml\""],
        "{created}"
    );
}

#[test]
fn s06_62_an_already_included_config_is_left_as_it_is() {
    let p = python_with(Pack::new("t").rule("eval", ruff_rule(&["S307"], json!({}))));
    p.file("ruff.toml", "line-length = 100\n");
    p.forge(["apply", "--yes"]).success();
    let once = p.read("ruff.toml");

    p.forge(["apply", "--yes"]).success();

    p.assert_file_eq("ruff.toml", &once);
}

#[test]
fn s06_63_an_include_written_with_dot_slash_is_detected() {
    let p = python_with(Pack::new("t").rule("eval", ruff_rule(&["S307"], json!({}))));
    let config = "extend = \"./.forge/tools/ruff.toml\"\nline-length = 100\n";
    p.file("ruff.toml", config);

    p.forge(["apply", "--yes"]).success();

    p.assert_file_eq("ruff.toml", config);
}

#[test]
fn s06_64_owned_keys_are_written_into_the_projects_config_and_nothing_else_changes() {
    let p = python_with(Pack::new("t").rule(
        "ty",
        json!({
            "description": "ty's unresolved references block.",
            "enforce": [{"tool": {"tool": "ty", "codes": ["unresolved-reference"]}}]
        }),
    ));
    p.file("ty.toml", "[environment]\npython-version = \"3.12\"\n");

    p.forge(["apply", "--yes"]).success();

    p.assert_file_has("ty.toml", "[environment]\npython-version = \"3.12\"")
        .assert_file_has("ty.toml", "[rules]")
        .assert_file_has("ty.toml", "unresolved-reference = \"error\"");
}

#[test]
fn s06_65_a_project_key_that_replaces_forges_settings_is_named() {
    let p = python_with(Pack::new("t").rule("eval", ruff_rule(&["S307"], json!({}))));
    p.file(
        "ruff.toml",
        "extend = \".forge/tools/ruff.toml\"\n\n[lint]\nselect = [\"E\"]\n",
    );

    let run = p.forge(["apply", "--yes"]);

    assert!(
        out(&run).contains(
            "ruff.toml: lint.select replaces the settings of .forge/tools/ruff.toml, which it includes, so the project's rules are not enforced: make it lint.extend-select"
        ),
        "{run:?}"
    );
}

#[test]
fn s06_145_a_a_code_goes_once_into_the_list_its_pointer_names() {
    let p = python_with(
        Pack::new("t")
            .rule("eval", ruff_rule(&["S307"], json!({})))
            .rule("eval-again", ruff_rule(&["S307"], json!({}))),
    );
    p.file("ruff.toml", "line-length = 100\n");

    p.forge(["apply", "--yes"]).success();

    let layer = p.read(".forge/tools/ruff.toml");
    assert!(layer.contains("extend-select"), "{layer}");
    assert_eq!(layer.matches("\"S307\"").count(), 1, "{layer}");
}

#[test]
fn s06_145_b_codes_for_a_tool_without_effective_at_are_refused() {
    let p = Project::new();
    let mut tool = gg();
    // A complete audit (op, example, report, applies, unsatisfied) with no `effective`: the tool file loads.
    tool["audit"] = json!({
        "op": "lint",
        "example": "stdin",
        "report": {},
        "applies": {"files": ["gg.toml"]},
        "unsatisfied": "gg codes not on"
    });
    p.pack(&Pack::new("t").tool("gg", tool).rule(
        "codes",
        json!({"description": "X1 is on.", "enforce": [{"tool": {"tool": "gg", "codes": ["X1"]}}]}),
    ));

    let issues = p.load_errors();

    assert!(
        issues.iter().any(|i| i["file"]
            .as_str()
            .is_some_and(|f| f.ends_with("rules/codes.yaml"))),
        "{issues:#?}"
    );
}

#[test]
fn s06_146_options_for_a_tool_without_options_at_are_refused() {
    let p = Project::new();
    p.pack(&Pack::new("t").rule(
        "eval",
        ruff_rule(&["S307"], json!({"options": {"S307": {"strict": true}}})),
    ));

    let issues = p.load_errors();

    assert!(
        issues.iter().any(|i| i["file"]
            .as_str()
            .is_some_and(|f| f.ends_with("rules/eval.yaml"))),
        "{issues:#?}"
    );
}

#[test]
fn s06_147_values_keep_their_types_in_the_dialect() {
    let p = python_with(Pack::new("t").rule(
        "args",
        ruff_rule(
            &["S307"],
            json!({"settings": {"lint": {"pylint": {"max-args": 7, "allow-dunder-method-names": ["__x__"]}}}}),
        ),
    ));
    p.file("ruff.toml", "line-length = 100\n");

    p.forge(["apply", "--yes"]).success();

    p.assert_file_has(".forge/tools/ruff.toml", "max-args = 7")
        .assert_file_lacks(".forge/tools/ruff.toml", "max-args = \"7\"");
}

/// A Python project whose rule `t/eval` is decided `personal` and taken by this person.
fn personal_ruff() -> Project {
    let p = python_with(Pack::new("t").rule("eval", ruff_rule(&["S307"], json!({}))));
    p.file("ruff.toml", "line-length = 100\n");
    p.forge_yaml("decisions:\n  t/eval: personal\n");
    p.personal_yaml("decisions:\n  t/eval: personal\n");
    p
}

#[test]
fn s06_66_the_root_personal_layer_is_under_forge_personal_tools() {
    let p = personal_ruff();

    p.forge(["apply", "--yes"]).success();

    p.assert_exists(".forge/personal/tools/ruff.toml");
}

#[test]
fn s06_67_the_personal_layer_includes_the_projects_config() {
    let p = personal_ruff();

    p.forge(["apply", "--yes"]).success();

    p.assert_file_has(".forge/personal/tools/ruff.toml", "../../../ruff.toml")
        .assert_file_has(".forge/personal/tools/ruff.toml", "\"S307\"");
}

#[test]
fn s06_68_the_personal_layer_is_removed_when_no_rule_needs_it() {
    let p = personal_ruff();
    p.forge(["apply", "--yes"]).success();
    p.personal_yaml("decisions: {}\n");

    p.forge(["apply", "--yes"]).success();

    p.assert_absent(".forge/personal/tools/ruff.toml");
}

#[test]
fn s06_69_a_a_personal_arg_is_told_to_the_agent_at_session_start() {
    let p = personal_ruff();
    p.forge(["apply", "--yes"]).success();

    let start = p.session().session_start("startup");

    start.has_context("--config .forge/personal/tools/ruff.toml");
}

#[test]
fn s06_69_b_a_personal_variable_is_exported_to_the_session() {
    let p = python_with(Pack::new("t").rule(
        "ty",
        json!({
            "description": "ty's unresolved references block.",
            "enforce": [{"tool": {"tool": "ty", "codes": ["unresolved-reference"]}}]
        }),
    ));
    p.file("ty.toml", "[environment]\npython-version = \"3.12\"\n");
    p.forge_yaml("decisions:\n  t/ty: personal\n");
    p.personal_yaml("decisions:\n  t/ty: personal\n");
    p.forge(["apply", "--yes"]).success();

    p.session().session_start("startup");

    let env = std::fs::read_to_string(p.env_file()).unwrap_or_default();
    assert!(
        env.lines().any(|l| l.starts_with("export TY_CONFIG_FILE='")
            && l.ends_with(".forge/personal/tools/ty.toml'")),
        "{env}"
    );
}
