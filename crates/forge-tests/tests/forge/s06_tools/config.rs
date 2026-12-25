//! 06.56–06.69 and 06.145–06.147: config locations, dialects and layers.

use forge_tests::{Pack, Project, Value, json};

use super::support::*;

/// A Python project with the rules of pack `t`.
fn python_with(pack: Pack) -> Project {
    let p = Project::new();
    p.pack(&pack);
    p.file("app.py", "x = 1\n");
    p
}

/// A project whose pack `t` switches on ty's `unresolved-reference`: Forge writes it into ty's config location
/// (`ty.toml`, else `pyproject.toml`'s `[tool.ty]`), or creates `ty.toml` where none is found.
fn ty_rule_project() -> Project {
    let p = Project::new();
    p.pack(&Pack::new("t").rule(
        "ty",
        json!({
            "description": "ty's unresolved references block.",
            "enforce": [{"tool": {"tool": "ty", "codes": ["unresolved-reference"]}}]
        }),
    ));
    p
}

const OWNED: &str = "unresolved-reference = \"error\"";

#[test]
fn s06_56_a_config_location_is_a_file_or_a_key_of_a_shared_one_here_or_above() {
    let table = ty_rule_project();
    table.file("pyproject.toml", &format!("{PYPROJECT}\n[tool.ty]\n"));
    table.file("app.py", "x = 1\n");
    let file = ty_rule_project();
    file.file("pyproject.toml", PYPROJECT);
    file.file("ty.toml", "");
    file.file("app.py", "x = 1\n");
    // sub's pyproject.toml says nothing of ty: ty itself reads the root's ty.toml there
    let above = ty_rule_project();
    above.file("ty.toml", "");
    // sub uses ty itself (06.61): with no config above, its own would be created there
    above.file("sub/pyproject.toml", &format!("{PYPROJECT}\n[project.optional-dependencies]\ndev = [\"ty\"]\n"));
    above.file("sub/app.py", "x = 1\n");

    table.apply();
    file.apply();
    above.apply();

    table.assert_file_has("pyproject.toml", OWNED).assert_absent("ty.toml");
    file.assert_file_has("ty.toml", OWNED);
    above.assert_file_has("ty.toml", OWNED).assert_absent("sub/ty.toml");
}

#[test]
fn s06_58_a_tool_without_config_is_configured_wherever_it_runs() {
    let p = Project::new();
    p.pack(&Pack::new("t").tool("gg", gg()).rule("no-todo", run_rule("gg", "lint")));
    p.file("pyproject.toml", PYPROJECT);
    p.file("app.txt", "TODO\n");

    let run = p.check_all();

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

    p.apply();

    let layer = p.read(".forge/tools/ruff.toml");
    assert!(layer.starts_with("[lint]\nselect = [\"E4\", \"E7\", \"E9\", \"F\"]"), "{layer}");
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
    p.apply();
    p.remove(".forge/tools/ruff.toml");

    p.forge(["check", "--all", "--json"]);
    p.session().write_through("app.py", "x = 2\n");

    p.assert_absent(".forge/tools/ruff.toml");
}

#[test]
fn s06_61_a_the_include_line_is_added_to_the_projects_config() {
    let p = python_with(Pack::new("t").rule("eval", ruff_rule(&["S307"], json!({}))));
    p.file("ruff.toml", "line-length = 100\n");

    p.apply();

    p.assert_file_has("ruff.toml", "line-length = 100")
        .assert_file_has("ruff.toml", "extend = \".forge/tools/ruff.toml\"");
}

#[test]
fn s06_61_b_a_unit_without_config_gets_the_created_file_with_only_the_include() {
    let p = python_with(Pack::new("t").rule("eval", ruff_rule(&["S307"], json!({}))));
    // the project uses ruff itself: it depends on it
    p.file("pyproject.toml", &format!("{PYPROJECT}\n[project.optional-dependencies]\ndev = [\"ruff\"]\n"));

    p.apply();

    let created = p.read("ruff.toml");
    let lines: Vec<&str> =
        created.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')).collect();
    assert_eq!(lines, vec!["extend = \".forge/tools/ruff.toml\""], "{created}");
}

/// The file created for a tool of the project's that has no config holds the include alone.
#[test]
fn s06_61_g_oxlints_and_typescripts_configs_are_created_where_the_project_has_none() {
    let created = |tool: &str, package: &str, check: Value, file: &str| {
        let p = Project::new();
        let check = forge_tests::merge(json!({"tool": tool}), check);
        let rule = json!({"description": "Checked by the project's tool.", "enforce": [{"tool": check}], "tests": {"match": [{"files": {"a.ts": "eval('1');\n"}}]}});
        p.pack(&Pack::new("t").rule("codes", rule));
        p.file("package.json", &json!({"name": "a", "devDependencies": {package: "*"}}).to_string());
        p.file("a.ts", "export const a = 1;\n");
        p.apply();
        let written: Value = serde_json::from_str(&p.read(file)).expect("a JSON document");
        let extends = written["extends"].as_array().unwrap_or_else(|| panic!("{file}: {written}"));
        assert_eq!((written.as_object().map(serde_json::Map::len), extends.len()), (Some(1), 1), "{file}: {written}");
        assert!(extends[0].as_str().is_some_and(|e| e.starts_with("./.forge/tools/")), "{file}: {written}");
    };

    created("oxlint", "oxlint", json!({"codes": ["eslint(no-eval)"]}), ".oxlintrc.json");
    created("tsc", "typescript", json!({"settings": {"compilerOptions": {"strict": true}}}), "tsconfig.json");
}

#[test]
fn s06_61_c_a_tool_the_project_does_not_use_stays_forges() {
    // Neither ruff nor ty is the project's, which formats with black: no config of theirs is created at its root
    // (ruff is not its linter, python/lint), and Forge's rules that run them still find what they look for,
    // through Forge's own layers.
    let p = python_with(Pack::new("t").rule("eval", ruff_rule(&["S307"], json!({}))).rule(
        "ty",
        json!({
            "description": "ty's unresolved references block.",
            "enforce": [{"tool": {"tool": "ty", "codes": ["unresolved-reference"]}}]
        }),
    ));
    p.file("pyproject.toml", &format!("{PYPROJECT}\n[tool.black]\nline-length = 100\n"));
    p.file("app.py", "def run(text: str) -> object:\n    return eval(text)\n");
    p.commit("init");

    p.apply();

    p.assert_absent("ruff.toml").assert_absent("ty.toml").assert_file_lacks("pyproject.toml", "tool.ty");
    p.assert_file_has(".forge/tools/ruff.toml", "S307").assert_file_has(".forge/tools/ty.toml", OWNED);
    p.forge(["check", "--all"]).stdout_has("app.py:2");
}

#[test]
fn s06_61_d_an_eslint_config_is_given_to_forges_layer_and_comes_back_as_it_was() {
    for ending in ["\n", "\r\n"] {
        an_eslint_config_is_given_and_comes_back(ending);
    }
}

fn an_eslint_config_is_given_and_comes_back(ending: &str) {
    let config = "import js from \"@eslint/js\";\n\n// ours\nexport default [js.configs.recommended];\n";
    let config = config.replace('\n', ending);
    let commonjs = "module.exports = require(\"./rules.cjs\").config";
    let rule =
        json!({"description": "No loose equality.", "enforce": [{"tool": {"tool": "eslint", "codes": ["eqeqeq"]}}]});
    let p = Project::new();
    p.pack(&Pack::new("t").rule("equality", rule));
    p.file("package.json", r#"{"name": "a", "workspaces": ["b"], "devDependencies": {"eslint": "^10.0.0"}}"#);
    p.file("b/package.json", r#"{"name": "b"}"#);
    p.file("eslint.config.mjs", &config).file("a.ts", "export {};\n");
    p.file("b/eslint.config.cjs", commonjs).file("b/b.ts", "export {};\n");

    p.apply();
    let (given, given_commonjs) = (p.read("eslint.config.mjs"), p.read("b/eslint.config.cjs"));
    p.forge(["remove", "--yes"]).success();

    let import = "import { forge } from \"./.forge/tools/eslint.config.mjs\";";
    let expected = format!(
        "import js from \"@eslint/js\";\n{import}\n\n// ours\nexport default forge([js.configs.recommended]);\n"
    );
    assert_eq!(given, expected.replace('\n', ending));
    let require = "const { forge } = require(\"../.forge/tools/eslint.config.mjs\");";
    assert_eq!(given_commonjs, format!("{require}\n\nmodule.exports = forge(require(\"./rules.cjs\").config)"));
    p.assert_file_eq("eslint.config.mjs", &config).assert_file_eq("b/eslint.config.cjs", commonjs);
}

/// A project with ESLint installed, whose config is `config`, and one rule for `codes` in `files`.
fn eslint_project(config: &str, codes: &[&str], files: Value) -> Project {
    let rule = json!({
        "description": "Checked by ESLint.",
        "scope": {"files": files},
        "enforce": [{"tool": {"tool": "eslint", "codes": codes}}],
    });
    let p = Project::new();
    p.pack(&Pack::new("t").rule("codes", rule));
    // else its one run of the whole project's ESLint answers for the rule
    p.forge_yaml(json!({"decisions": {"typescript/eslint/lint": {"off": "the rule's own run is read"}}}));
    p.file(".gitignore", "node_modules\n");
    let installed = json!({"eslint": "10.13.0", "typescript-eslint": "8.77.0", "typescript": "6.0.3"});
    p.file("package.json", &json!({"name": "a", "type": "module", "devDependencies": installed}).to_string());
    p.install_npm_tools();
    p.file("tsconfig.json", r#"{"include": ["src"]}"#);
    p.file("src/a.ts", "export const a = Promise.resolve(1);\na;\n").file("tool.js", "export const b = 1;\n");
    p.file("eslint.config.js", config);
    p.commit("init");
    p
}

#[test]
fn s06_61_e_the_projects_eslint_runs_as_before_with_forges_layer() {
    // an awaited config, whose plugin is given to every file and whose types to the TypeScript ones only
    let config = "import tseslint from \"typescript-eslint\";\n\nexport default Promise.resolve([\n  \
        { plugins: { \"@typescript-eslint\": tseslint.plugin } },\n  \
        { files: [\"src/**/*.ts\"], languageOptions: { parser: tseslint.parser, \
        parserOptions: { projectService: true, tsconfigRootDir: import.meta.dirname } } },\n]);\n";
    let p = eslint_project(config, &["@typescript-eslint/no-floating-promises"], json!(["src/**/*.ts"]));
    let eslint = || p.program(p.path("node_modules/.bin/eslint")).arg(".").run();
    eslint().success();

    p.apply();

    eslint().exit(1).stdout_has("no-floating-promises").stdout_lacks("requires type information");
    assert_eq!(p.check_all().finding_paths("t/codes"), ["src/a.ts"]);
}

#[test]
fn s06_61_f_a_code_the_projects_eslint_has_no_plugin_for_is_said() {
    let without = "export default [];\n";
    let p = eslint_project(without, &["@typescript-eslint/no-inferrable-types"], json!(["tool.js"]));
    p.apply();
    let run = p.check_all();
    run.not_ran("t/codes").has_note_with("not-enforced", "@typescript-eslint/no-inferrable-types");
    run.has_note_with("not-enforced", "has no plugin @typescript-eslint");

    // the plugin is there, under a name of the project's
    let renamed = "import tseslint from \"typescript-eslint\";\n\n\
        export default [{ plugins: { ts: tseslint.plugin }, languageOptions: { parser: tseslint.parser } }];\n";
    let p = eslint_project(renamed, &["@typescript-eslint/no-inferrable-types"], json!(["tool.js"]));
    p.file("tool.js", "export const b: number = 1;\n");
    p.apply();
    p.check_all().has_finding_at("t/codes", "tool.js").has_note_with("not-enforced", "gives no type information");
}

#[test]
fn s06_62_an_already_included_config_is_left_as_it_is() {
    let p = python_with(Pack::new("t").rule("eval", ruff_rule(&["S307"], json!({}))));
    p.file("ruff.toml", "line-length = 100\n");
    p.apply();
    let once = p.read("ruff.toml");

    p.apply();

    p.assert_file_eq("ruff.toml", &once);
}

#[test]
fn s06_63_an_include_written_with_dot_slash_is_detected() {
    let p = python_with(Pack::new("t").rule("eval", ruff_rule(&["S307"], json!({}))));
    let config = "extend = \"./.forge/tools/ruff.toml\"\nline-length = 100\n";
    p.file("ruff.toml", config);

    p.apply();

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

    p.apply();

    p.assert_file_has("ty.toml", "[environment]\npython-version = \"3.12\"")
        .assert_file_has("ty.toml", "[rules]")
        .assert_file_has("ty.toml", "unresolved-reference = \"error\"");
}

#[test]
fn s06_65_a_project_key_that_replaces_forges_settings_is_named() {
    let p = python_with(Pack::new("t").rule("eval", ruff_rule(&["S307"], json!({}))));
    p.file("ruff.toml", "extend = \".forge/tools/ruff.toml\"\n\n[lint]\nselect = [\"E\"]\n");

    let run = p.forge(["apply", "--yes"]);

    assert!(
        run.output().contains(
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

    p.apply();

    let layer = p.read(".forge/tools/ruff.toml");
    assert!(layer.contains("extend-select"), "{layer}");
    assert_eq!(layer.matches("\"S307\"").count(), 1, "{layer}");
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

    p.apply();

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

    p.apply();

    p.assert_exists(".forge/personal/tools/ruff.toml");
}

#[test]
fn s06_67_the_personal_layer_includes_the_projects_config() {
    let p = personal_ruff();

    p.apply();

    p.assert_file_has(".forge/personal/tools/ruff.toml", "../../../ruff.toml")
        .assert_file_has(".forge/personal/tools/ruff.toml", "\"S307\"");
}

#[test]
fn s06_68_the_personal_layer_is_removed_when_no_rule_needs_it() {
    let p = personal_ruff();
    p.apply();
    p.personal_yaml("decisions: {}\n");

    p.apply();

    p.assert_absent(".forge/personal/tools/ruff.toml");
}

#[test]
fn s06_69_a_a_personal_arg_is_told_to_the_agent_at_session_start() {
    let p = personal_ruff();
    p.apply();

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
    p.apply();

    p.session().session_start("startup");

    let env = std::fs::read_to_string(p.env_file()).unwrap_or_default();
    assert!(
        env.lines().any(|l| l.starts_with("export TY_CONFIG_FILE=") && l.ends_with(".forge/personal/tools/ty.toml")),
        "{env}"
    );
}

#[test]
fn s06_69_c_biomes_variable_is_exported_to_the_session() {
    let p = Project::new();
    let check = json!({"tool": "biome", "codes": ["lint/suspicious/noDebugger"]});
    p.pack(&Pack::new("t").rule("biome", json!({"description": "No debugger.", "enforce": [{"tool": check}]})));
    p.file("package.json", r#"{"name": "a", "devDependencies": {"@biomejs/biome": "2.6.3"}}"#);
    p.file("biome.json", "{}\n").file("a.js", "export const a = 1;\n");
    p.forge_yaml("decisions:\n  t/biome: personal\n");
    p.personal_yaml("decisions:\n  t/biome: personal\n");
    p.apply();

    p.session().session_start("startup");

    let env = std::fs::read_to_string(p.env_file()).unwrap_or_default();
    let layer = ".forge/personal/tools/biome.settings.json";
    assert!(env.lines().any(|l| l.starts_with("export BIOME_CONFIG_PATH=") && l.ends_with(layer)), "{env}");
}

/// `gg` configured in `gg.toml` (created where none is found), Forge's layer reaching it through `extend`, and a
/// rule of pack `t` setting `x` in that layer; `tune` edits the tool.
fn configured_gg(tune: impl FnOnce(&mut forge_tests::Value)) -> Project {
    let mut tool = forge_tests::gg::gg();
    tool["config"] = json!({
        "locations": [{"file": "gg.toml"}],
        "layering": {"include": {"file": "gg.toml", "key": "extend"}},
        "create": "gg.toml"
    });
    tool["audit"] = json!({
        "op": "lint",
        "example": "stdin",
        "applies": {"files": ["gg.toml"], "sources": {"files": ["**/*.txt"], "without": []}}
    });
    tune(&mut tool);
    let mut rule = forge_tests::gg::run_rule("gg", "lint");
    rule["enforce"].as_array_mut().expect("a list").push(json!({"tool": {"tool": "gg", "settings": {"x": 1}}}));
    let p = Project::new();
    p.pack(&Pack::new("t").tool("gg", tool).rule("x", rule));
    p.file("app.txt", "hello\n");
    p
}

#[test]
fn s06_159_a_the_config_of_an_older_release_is_the_projects_and_forge_writes_nothing_to_it() {
    let before = |t: &mut forge_tests::Value| {
        t["releases"]["sources"]["0.0.0"] = json!("gg 0.x reads .ggrc");
        t["config"] = json!({"0.0.0": {"locations": [{"file": ".ggrc"}]}, "1.0.0": t["config"]});
    };
    let p = configured_gg(before);
    p.file(".ggrc", "x = 0\n");

    p.forge(["apply", "--yes"])
        .success()
        .stderr_has("gg: .ggrc is the config of gg before 1.0.0, which Forge does not attach its settings to");
    p.assert_absent("gg.toml").assert_absent(".forge/tools/gg.toml").assert_file_eq(".ggrc", "x = 0\n");

    let fresh = configured_gg(before);
    fresh.apply();
    fresh.assert_file_has("gg.toml", "extend = \".forge/tools/gg.toml\"");
}

#[test]
fn s06_159_b_the_config_of_the_installed_release_is_the_one_written() {
    let p = configured_gg(|t| {
        let mut newer = t["config"].clone();
        newer["create"] = json!("gg2.toml");
        newer["locations"] = json!([{"file": "gg2.toml"}]);
        newer["layering"]["include"]["file"] = json!("gg2.toml");
        t["releases"]["sources"]["2.0.0"] = json!("git 2");
        t["config"] = json!({"1.0.0": t["config"], "2.0.0": newer});
    });

    p.apply();
    p.assert_file_has("gg2.toml", "extend = \".forge/tools/gg2.toml\"").assert_absent("gg.toml");

    // the config apply created counts as the project's config of gg: a second apply keeps it
    p.apply();
    p.assert_file_has("gg2.toml", "extend = \".forge/tools/gg2.toml\"").assert_absent("gg.toml");
}
