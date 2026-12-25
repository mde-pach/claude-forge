//! 06.104–06.113: the tool-config audit, with the real pinned ruff.

use forge_tests::{Pack, Project, Value, json};

use super::support::*;

/// The rule `t/eval`: ruff's S307 on, with `tests`.
fn eval_rule(tests: Value) -> Value {
    forge_tests::merge(ruff_rule(&["S307"], json!({})), json!({"tests": tests}))
}

/// A Python project with `t/eval` and these tests, its ruff config `ruff_toml`.
fn audited(tests: Value, ruff_toml: &str) -> Project {
    let p = Project::new();
    p.pack(&Pack::new("t").rule("eval", eval_rule(tests)));
    p.file("app.py", "x = 1\n");
    p.file("ruff.toml", ruff_toml);
    p
}

/// The `audits` section of `forge status --json`, as text, after `forge apply --yes`.
fn audits_after_apply(p: &Project) -> Value {
    p.apply();
    p.status_json()
}

/// Asserts `t/eval`'s audit has `status` and a `why` starting with `why` (11 Formats: `status` and `why` apart).
#[track_caller]
fn eval_audit_is(status: &Value, want: &str, why: &str) {
    let entry = status["audits"]
        .as_array()
        .and_then(|a| a.iter().find(|e| e["rule"] == "t/eval"))
        .unwrap_or_else(|| panic!("no audit of t/eval: {}", status["audits"]));
    assert_eq!(entry["status"], want, "{entry}");
    assert!(entry["why"].as_str().is_some_and(|w| w.starts_with(why)), "{entry}");
}

fn matching() -> Value {
    json!({"match": [file_case("app.py", "eval('1')\n")], "no_match": [file_case("app.py", "x = 1\n")]})
}

#[test]
fn s06_104_an_audit_is_reported_by_status_for_each_tool_enforcement() {
    let p = audited(matching(), "line-length = 100\n");

    let status = audits_after_apply(&p);

    section_has(&status, "audits", "t/eval");
    section_has(&status, "audits", "satisfied");
}

#[test]
fn s06_105_a_unit_where_the_tool_does_not_apply_is_not_audited() {
    let p = Project::new();
    p.pack(&Pack::new("t").rule("eval", eval_rule(matching())));
    p.file("README.md", "# no Python here\n");

    let status = audits_after_apply(&p);

    section_lacks(&status, "audits", "t/eval");
}

#[test]
fn s06_106_an_audit_of_an_unavailable_tool_is_skipped_with_its_reason() {
    let p = audited(matching(), "line-length = 100\n");
    let pin = bundled_pin(RUFF);

    let status = p.cold(["status", "--json"]).env("FORGE_NO_DOWNLOAD", "1").run();

    status.success();
    section_has(&status.json(), "audits", "skipped");
    section_has(&status.json(), "audits", &format!("skipped: Forge's ruff {pin} is not installed"));
}

#[test]
fn s06_107_an_audit_refused_as_code_too_new_is_unavailable() {
    let p = audited(matching(), "line-length = 100\n");
    p.pack(&Pack::new("u").tool("ruff", ruff_s307_too_new()));

    let status = audits_after_apply(&p);

    section_has(&status, "audits", "unavailable");
}

#[test]
fn s06_108_a_code_the_config_switches_off_is_unsatisfied() {
    let p = audited(matching(), "extend = \".forge/tools/ruff.toml\"\n\n[lint]\nignore = [\"S307\"]\n");

    let status = audits_after_apply(&p);

    eval_audit_is(
        &status,
        "unsatisfied",
        "S307 not on at a level that blocks in the config ruff runs with here: the project's config switches it off, or does not include Forge's settings (claude-forge apply says what to change)",
    );
}

#[test]
fn s06_109_audit_examples_are_removed_afterwards() {
    let p = audited(matching(), "line-length = 100\n");
    p.apply();
    p.commit("applied");
    let before = p.git(["status", "--porcelain", "--ignored"]);

    p.forge(["status"]).success();

    assert_eq!(p.git(["status", "--porcelain", "--ignored"]), before);
}

/// The pack `t` with `gg` as `tool` says, configured in `gg.toml` and audited by its operation `out`, and a rule
/// `t/no-todo` of its code `TODO` tried on two files.
fn audited_gg(mut tool: Value) -> Pack {
    tool["config"] = json!({
        "locations": [{"file": "gg.toml"}],
        "layering": {"include": {"file": "gg.toml", "key": "extend"}},
        "create": "gg.toml",
    });
    tool["audit"] = json!({
        "op": "out",
        "example": "file",
        "effective": {"at": [{"code": "^(?P<rule>.+)$", "pointers": ["/rules/{rule}"]}], "on": ["error"]},
        "applies": {"files": ["gg.toml"]},
    });
    let rule = json!({
        "description": "No TODO.",
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"tool": {"tool": "gg", "codes": ["TODO"]}}],
        "tests": {"match": [{"files": {"notes/a.txt": "TODO\n", "notes/b.txt": "x\n"}}]},
    });
    Pack::new("t").tool("gg", tool).rule("no-todo", rule)
}

/// A `status` stopped while an audit's tool runs leaves none of the audit's files.
#[test]
fn s06_109_b_a_stopped_audit_leaves_no_file() {
    let p = Project::new();
    let sleeper = p.sleeper();
    let slow = gg_out(&sleeper.action, Some(json!({"lines": ["^(?P<code>[A-Z]+)"]})));
    p.pack(&audited_gg(slow)).file("gg.toml", "").file("app.txt", "x\n");
    p.commit("init");
    let before = p.git(["status", "--porcelain", "--ignored"]);

    let mut running = p.forge_cmd().args(["status"]).spawn();
    running.wait_for_file(&sleeper.started, 120);
    assert_ne!(p.git(["status", "--porcelain", "--ignored"]), before, "the audit wrote its files");
    running.signal(forge_tests::Signal::Term);
    let run = running.finish_within(std::time::Duration::from_secs(60));

    assert_eq!(p.git(["status", "--porcelain", "--ignored"]), before, "{run:?}");
    sleeper.assert_stopped();
}

#[test]
fn s06_111_a_every_match_reported_and_no_no_match_is_satisfied() {
    let p = audited(matching(), "line-length = 100\n");

    let status = audits_after_apply(&p);

    section_has(&status, "audits", "satisfied");
    section_lacks(&status, "audits", "unsatisfied");
}

#[test]
fn s06_111_b_a_match_test_without_the_code_is_unsatisfied() {
    let p = audited(json!({"match": [file_case("app.py", "x = 1\n")]}), "line-length = 100\n");

    let status = audits_after_apply(&p);

    eval_audit_is(&status, "unsatisfied", "S307 not reported for: x = 1");
}

#[test]
fn s06_111_c_a_no_match_test_with_the_code_is_unsatisfied_and_long_texts_are_cut() {
    let long = format!("eval('{}')\n", "a".repeat(80));
    let p = audited(
        json!({"match": [file_case("app.py", "eval('1')\n")], "no_match": [file_case("app.py", &long)]}),
        "line-length = 100\n",
    );

    let status = audits_after_apply(&p);

    let cut: String = long.chars().take(57).collect();
    eval_audit_is(&status, "unsatisfied", &format!("S307 reported for a no_match test: {cut}..."));
}

#[test]
fn s06_112_a_rule_without_match_tests_or_effective_is_skipped() {
    let p = audited(json!({"no_match": [file_case("app.py", "x = 1\n")]}), "line-length = 100\n");
    let mut ruff = bundled_for_a_project(RUFF);
    // Without its reading (`effective.op`); `effective.at` stays: rules switch ruff's codes on (06.145).
    let effective = ruff["audit"]["effective"].as_object_mut().expect("ruff's audit reads the effective config");
    effective.remove("op");
    effective.remove("text");
    p.pack(&Pack::new("u").tool("ruff", ruff));

    let status = audits_after_apply(&p);

    section_has(&status, "audits", "skipped");
}

#[test]
fn s06_113_an_unsatisfied_audit_leaves_the_rule_not_enforced_by_the_tool_and_says_why() {
    let p = audited(matching(), "extend = \".forge/tools/ruff.toml\"\n\n[lint]\nignore = [\"S307\"]\n");
    p.apply();

    let run = p.forge(["status"]);

    run.success()
        .stdout_has("tool ruff: not enforced (S307 not on at a level that blocks in the config ruff runs with");
}

#[test]
fn s06_110_b_an_audit_asks_the_running_server_its_cases() {
    // a session keeps ruff's server running, prepared by a check; the audit's cases are asked of it, no
    // `ruff check` reads them on stdin
    let p = audited(matching(), "line-length = 100\n");
    p.apply();
    p.session().session_start("startup");
    p.check_all();
    let log = p.debug_log();

    let status = p.status_json();

    section_has(&status, "audits", "satisfied");
    let cases = log.take_runs(&["--stdin-filename"]);
    assert!(cases.is_empty(), "ruff check read a case beside its server: {cases:?}");
}

/// A rule of `tool`'s `codes` for `files`, tested by files that lack them alone: only the config says they are on.
fn stated_rule(tool: &str, codes: &[&str], files: Value, good: Value) -> Value {
    json!({
        "description": "Checked by the project's tool.",
        "scope": {"files": files},
        "enforce": [{"tool": {"tool": tool, "codes": codes}}],
        "tests": {"no_match": [{"files": good}]},
    })
}

/// The project's own `installed` npm packages, one JavaScript file in `src/` and one beside it.
fn npm_project(installed: Value, pack: &Pack) -> Project {
    let p = Project::new();
    p.pack(pack).file(".gitignore", "node_modules\n");
    p.file("package.json", &json!({"name": "a", "type": "module", "devDependencies": installed}).to_string());
    p.install_npm_tools();
    p.file("src/a.js", "export const a = 1;\n").file("tool.js", "export const b = 1;\n");
    p
}

/// The audit of the rule `t/<name>`.
#[track_caller]
fn audit_of(status: &Value, name: &str) -> (String, String) {
    let id = format!("t/{name}");
    let entry = status["audits"].as_array().and_then(|a| a.iter().find(|e| e["rule"] == id.as_str()));
    let entry = entry.unwrap_or_else(|| panic!("no audit of {id}: {}", status["audits"]));
    let text = |key: &str| entry[key].as_str().unwrap_or_default().to_owned();
    (text("status"), text("why"))
}

#[track_caller]
fn assert_on(status: &Value, name: &str) {
    assert_eq!(audit_of(status, name), ("satisfied".to_owned(), String::new()));
}

#[track_caller]
fn assert_not_on(status: &Value, name: &str, code: &str) {
    let (word, why) = audit_of(status, name);
    assert_eq!(word, "unsatisfied", "{why}");
    assert!(why.starts_with(&format!("{code} not on at a level that blocks in the config")), "{why}");
}

#[test]
fn s06_108_b_eslint_says_which_codes_are_on_for_the_files_of_the_rule() {
    let clean = json!({"src/a.js": "export const a = 1;\n"});
    let rule = |code: &str| stated_rule("eslint", &[code], json!(["src/**/*.js"]), clean.clone());
    let pack = Pack::new("t")
        .rule("equality", rule("eqeqeq"))
        .rule("no-eval", rule("no-eval"))
        .rule("no-var", rule("no-var"))
        .rule("inferrable", rule("@typescript-eslint/no-inferrable-types"));
    let p = npm_project(json!({"eslint": "10.13.0", "typescript-eslint": "8.77.0", "typescript": "6.0.3"}), &pack);
    // the plugin under a name of the project's; one code off where the rule holds, another beside it, one a warning
    p.file(
        "eslint.config.js",
        "import tseslint from \"typescript-eslint\";\nimport { forge } from \"./.forge/tools/eslint.config.mjs\";\n\n\
         export default [\n  ...forge([{ plugins: { ts: tseslint.plugin } }]),\n  \
         { files: [\"src/**\"], rules: { eqeqeq: \"off\", \"no-var\": \"warn\" } },\n  \
         { files: [\"tool.js\"], rules: { \"no-eval\": \"off\" } },\n];\n",
    );
    p.apply();
    let log = p.debug_log();

    let status = p.status_json();

    assert_not_on(&status, "equality", "eqeqeq");
    assert_on(&status, "no-eval");
    // Forge's run of ESLint blocks on a warning too
    assert_on(&status, "no-var");
    assert_on(&status, "inferrable");
    let printed = log.take_runs(&["--print-config"]).into_iter().filter(|run| run.to_string().contains("a.js"));
    assert_eq!(printed.count(), 1, "the rules whose tests are written at one place share a printed config");
}

#[test]
fn s06_108_c_oxlint_and_biome_say_which_codes_are_on() {
    let rule = |tool: &str, code: &str| {
        stated_rule(tool, &[code], json!(["src/**/*.js"]), json!({"src/a.js": "export const a = 1;\n"}))
    };
    // oxlint prints this plugin under another name
    let mut hooks = rule("oxlint", "react-hooks(rules-of-hooks)");
    hooks["enforce"][0]["tool"]["settings"] = json!({"plugins": ["react"]});
    hooks["tests"]["match"] = json!([{"files": {
        "src/a.js": "import { useState } from \"react\";\nexport function List(on) {\n  if (on) useState(1);\n}\n",
    }}]);
    let pack = Pack::new("t")
        .rule("ox-eval", rule("oxlint", "eslint(no-eval)"))
        .rule("ox-debugger", rule("oxlint", "eslint(no-debugger)"))
        .rule("ox-hooks", hooks)
        .rule("biome-eval", rule("biome", "lint/security/noGlobalEval"))
        .rule("biome-debugger", rule("biome", "lint/suspicious/noDebugger"))
        .rule("biome-var", rule("biome", "lint/suspicious/noVar"));
    let p = npm_project(json!({"oxlint": "1.90.0", "oxlint-tsgolint": "7.0.2009", "@biomejs/biome": "2.6.3"}), &pack);
    // the project's own code has what a rule forbids: an audit judges its tests alone
    p.file("tool.js", "debugger;\n");
    p.file(".oxlintrc.json", r#"{"extends": ["./.forge/tools/oxlintrc.json"], "rules": {"no-eval": "off"}}"#);
    p.file(
        "biome.json",
        r#"{
  "extends": ["./.forge/tools/biome.settings.json"],
  "linter": {"rules": {"suspicious": {"noVar": "warn"}}},
  "overrides": [{"includes": ["src/**"], "linter": {"rules": {"security": {"noGlobalEval": "off"}}}}]
}
"#,
    );
    p.apply();

    let status = p.status_json();

    assert_not_on(&status, "ox-eval", "eslint(no-eval)");
    assert_on(&status, "ox-debugger");
    assert_on(&status, "ox-hooks");
    assert_not_on(&status, "biome-eval", "lint/security/noGlobalEval");
    assert_on(&status, "biome-debugger");
    assert_not_on(&status, "biome-var", "lint/suspicious/noVar");
}

#[test]
fn s06_108_d_a_config_no_operation_prints_is_read_with_the_files_it_includes() {
    let scoped = |tool: &str, code: &str, file: &str, text: &str| {
        stated_rule(tool, &[code], json!([format!("**/{file}")]), json!({file: text}))
    };
    let pack = Pack::new("t")
        .rule("ty-operator", scoped("ty", "unsupported-operator", "a.py", "x = 1\n"))
        .rule("ty-call", scoped("ty", "call-non-callable", "a.py", "x = 1\n"));
    let p = Project::new();
    p.pack(&pack).file("a.py", "x = 1\n").file("ty.toml", "");
    p.apply();
    p.file("ty.toml", &p.read("ty.toml").replace("call-non-callable = \"error\"", "call-non-callable = \"warn\""));

    let status = p.status_json();

    assert_on(&status, "ty-operator");
    assert_not_on(&status, "ty-call", "call-non-callable");

    // with no config of the project's, ty is given Forge's layer
    let p = Project::new();
    p.pack(&pack).file("a.py", "x = 1\n");
    p.apply();
    assert_on(&p.status_json(), "ty-call");

    // a Biome that prints no config: the project's, over the layer it extends
    let mut biome = bundled_for_a_project("biome");
    biome["operations"]["settings"]["args"] = json!({"1.1.0": null});
    let rule = |name: &str| scoped("biome", &format!("lint/suspicious/{name}"), "a.js", "export const a = 1;\n");
    let pack = Pack::new("t")
        .rule("debugger", rule("noDebugger"))
        .rule("var", rule("noVar"))
        .rule("unsaid", rule("noDoubleEquals"));
    let p = npm_project(json!({"@biomejs/biome": "2.6.3"}), &pack.tool("biome", biome));
    p.file(
        "biome.json",
        r#"{"extends": ["./.forge/tools/biome.settings.json"], "linter": {"rules": {"suspicious": {"noVar": "off", "noDoubleEquals": "on"}}}}"#,
    );
    p.apply();

    let status = p.status_json();

    assert_on(&status, "debugger");
    assert_not_on(&status, "var", "lint/suspicious/noVar");
    // `on` is the rule's own level, which the config does not say
    assert_eq!(audit_of(&status, "unsaid").0, "skipped");
}

/// The config is that of the place the rule's own test is written at, whatever other files the unit holds.
#[test]
fn s06_108_e_the_config_read_is_the_one_of_the_place_the_test_is_written_at() {
    let rule =
        |code: &str, at: &str| stated_rule("eslint", &[code], json!(["**/*.js"]), json!({at: "export const a = 1;\n"}));
    let pack = Pack::new("t")
        .rule("equality", rule("eqeqeq", "src/a.js"))
        .rule("in-tests", rule("eqeqeq", "__tests__/a.js"))
        .rule("no-var", rule("no-var", "src/a.js"));
    let p = npm_project(json!({"eslint": "10.13.0"}), &pack);
    p.file("__tests__/a.js", "export const c = 1;\n");
    p.file(
        "eslint.config.js",
        "import { forge } from \"./.forge/tools/eslint.config.mjs\";\n\n\
         export default [\n  ...forge([]),\n  { files: [\"__tests__/**\"], rules: { eqeqeq: \"off\" } },\n];\n",
    );
    p.apply();
    let log = p.debug_log();

    let status = p.status_json();

    assert_on(&status, "equality");
    assert_not_on(&status, "in-tests", "eqeqeq");
    assert_on(&status, "no-var");
    assert_eq!(log.take_runs(&["--print-config"]).len(), 2, "one printed config per place");
}

/// A config that switches the tool's linter off switches every code off, whatever its level.
#[test]
fn s06_108_f_a_linter_switched_off_reports_no_code() {
    let rule = stated_rule("biome", &["lint/suspicious/noDebugger"], json!(["**/*.js"]), json!({"a.js": "x();\n"}));
    let mut unprinted = bundled_for_a_project("biome");
    unprinted["operations"]["settings"]["args"] = json!({"1.1.0": null});
    let pack = || Pack::new("t").rule("debugger", rule.clone());
    for pack in [pack(), pack().tool("biome", unprinted)] {
        let p = npm_project(json!({"@biomejs/biome": "2.6.3"}), &pack);
        p.file("biome.json", r#"{"extends": ["./.forge/tools/biome.settings.json"], "linter": {"enabled": false}}"#);
        p.apply();

        assert_not_on(&p.status_json(), "debugger", "lint/suspicious/noDebugger");
    }
}

#[test]
fn s06_111_d_a_rule_of_settings_alone_expects_any_error_of_its_tool() {
    let rule = json!({
        "description": "An indexed value may be undefined.",
        "scope": {"language": "typescript"},
        "enforce": [{"tool": {"tool": "tsc", "settings": {"compilerOptions": {"noUncheckedIndexedAccess": true}}}}],
        "tests": {
            "match": [{"files": {"src/a.ts": "export const first = (xs: number[]): number => xs[0];\n"}}],
            "no_match": [{"files": {"src/a.ts": "export const first = (xs: number[]): number => xs[0] ?? 0;\n"}}],
        },
    });
    let p = npm_project(json!({"typescript": "5.9.3"}), &Pack::new("t").rule("indexed", rule));
    p.file("tsconfig.json", "{\"compilerOptions\": {\"strict\": true}, \"include\": [\"src\"]}\n");
    p.file("src/a.ts", "export const a = 1;\n");
    p.apply();

    assert_on(&p.status_json(), "indexed");

    p.file(
        "tsconfig.json",
        &p.read("tsconfig.json").replace("\"strict\": true", "\"noUncheckedIndexedAccess\": false"),
    );
    let (status, why) = audit_of(&p.status_json(), "indexed");
    assert_eq!(status, "unsatisfied", "{why}");
    assert!(why.starts_with("an error not reported for: export const first"), "{why}");
}

/// A rule of one `code` of `tool` for the files of `src/`, tried on these tests.
fn tried_rule(tool: &str, code: &str, tests: Value) -> Value {
    json!({
        "description": "Checked by the project's tool.",
        "scope": {"files": ["src/**/*.js"]},
        "enforce": [{"tool": {"tool": tool, "codes": [code]}}],
        "tests": tests,
    })
}

/// The one file `src/a.js` of a test.
fn in_src(text: &str) -> Value {
    json!([{"files": {"src/a.js": text}}])
}

/// The npm packages of oxlint and what its type-aware rules run.
fn oxlint_packages() -> Value {
    json!({"oxlint": "1.90.0", "oxlint-tsgolint": "7.0.2009"})
}

#[track_caller]
fn assert_not_parsed(status: &Value, name: &str, tool: &str) {
    let (word, why) = audit_of(status, name);
    assert_eq!(word, "skipped", "{why}");
    assert!(why.starts_with(&format!("{tool} could not parse the example")), "{why}");
}

/// A test the tool cannot parse says nothing of the project's config.
#[test]
fn s06_110_c_a_test_eslint_or_oxlint_cannot_parse_is_skipped() {
    let broken = || json!({"match": in_src("export const = eval('1');\n")});
    let pack = Pack::new("t").rule("es", tried_rule("eslint", "no-eval", broken()));
    let p = npm_project(json!({"eslint": "10.13.0"}), &pack);
    p.apply();
    assert_not_parsed(&p.status_json(), "es", "eslint");

    let pack = Pack::new("t").rule("ox", tried_rule("oxlint", "eslint(no-eval)", broken()));
    let p = npm_project(oxlint_packages(), &pack);
    p.apply();
    assert_not_parsed(&p.status_json(), "ox", "oxlint");
}

#[test]
fn s06_110_d_a_test_biome_cannot_parse_is_skipped() {
    let broken = json!({"match": in_src("export const = eval('1');\n")});
    let pack = Pack::new("t").rule("biome", tried_rule("biome", "lint/security/noGlobalEval", broken));
    let p = npm_project(json!({"@biomejs/biome": "2.6.3"}), &pack);
    p.apply();
    assert_not_parsed(&p.status_json(), "biome", "biome");
}

/// ESLint says without a code that a comment switches nothing off: the test it is in is read all the same.
#[test]
fn s06_110_e_a_comment_eslint_finds_useless_does_not_skip_the_test() {
    let tests = json!({
        "match": in_src("eval('1');\n"),
        "no_match": in_src("// eslint-disable-next-line no-var\nexport const a = 1;\n"),
    });
    let pack = Pack::new("t").rule("es", tried_rule("eslint", "no-eval", tests));
    let p = npm_project(json!({"eslint": "10.13.0"}), &pack);
    p.apply();
    assert_on(&p.status_json(), "es");
}

/// Forge's run of oxlint blocks on a warning too (06.108): a code the project makes one is reported.
#[test]
fn s06_111_e_a_code_oxlint_reports_as_a_warning_is_reported() {
    let pack =
        Pack::new("t").rule("ox", tried_rule("oxlint", "eslint(no-eval)", json!({"match": in_src("eval('1');\n")})));
    let p = npm_project(oxlint_packages(), &pack);
    p.apply();
    p.file(".oxlintrc.json", &p.read(".oxlintrc.json").replacen('{', "{\"rules\": {\"no-eval\": \"warn\"},", 1));

    assert_on(&p.status_json(), "ox");
}

/// A tool whose audit runs an operation only a later release has says so.
#[test]
fn s06_107_b_an_audit_whose_operation_the_release_does_not_have_is_unavailable() {
    let mut tool = gg_out("true", Some(message_findings()));
    tool["operations"]["out"]["args"] = json!({"90.0.0": tool["operations"]["out"]["args"]});
    tool["releases"]["sources"]["90.0.0"] = json!("the release notes");
    let p = Project::new();
    p.pack(&audited_gg(tool)).file("gg.toml", "").file("app.txt", "x\n");
    p.apply();

    assert_eq!(audit_of(&p.status_json(), "no-todo").0, "unavailable");
}

/// Oxlint's config as a module is none Forge writes in, and says that the unit uses oxlint.
#[test]
fn s06_105_b_a_unit_with_oxlints_config_as_a_module_is_audited() {
    let audits = |module: bool| {
        let p = Project::new();
        p.pack(
            &Pack::new("t")
                .rule("ox", tried_rule("oxlint", "eslint(no-eval)", json!({"match": in_src("eval('1');\n")}))),
        );
        p.file("package.json", r#"{"name": "a", "type": "module"}"#).file("src/a.js", "export const a = 1;\n");
        if module {
            p.file("oxlint.config.ts", "export default {};\n");
        }
        p.apply();
        p.status_json()["audits"].to_string()
    };

    assert!(audits(true).contains("\"t/ox\""), "{}", audits(true));
    assert!(!audits(false).contains("\"t/ox\""), "{}", audits(false));
}

/// Python files with no manifest are a unit ruff applies in; a project packaged another way, which names no ruff, is not.
#[test]
fn s06_105_c_python_files_alone_are_audited_and_a_packaged_project_without_ruff_is_not() {
    let audits = |manifest: Option<&str>| {
        let p = Project::new();
        p.pack(&Pack::new("t").rule("eval", eval_rule(matching())));
        p.file("app.py", "x = 1\n");
        if let Some(name) = manifest {
            p.file(name, "\n");
        }
        p.apply();
        // what apply adds to a project that has no linter
        std::fs::remove_file(p.path("ruff.toml")).expect("the ruff.toml apply created");
        p.status_json()["audits"].to_string()
    };

    assert!(audits(None).contains("\"t/eval\""), "{}", audits(None));
    for manifest in ["setup.py", "setup.cfg", "Pipfile"] {
        let audits = audits(Some(manifest));
        assert!(!audits.contains("\"t/eval\""), "{manifest}: {audits}");
    }
}

/// Two audits of tsc run at once, their tests' files of one name: each compiles its own.
#[test]
fn s06_109_c_audits_of_one_tool_at_once_read_their_own_tests() {
    let rule = |option: &str, bad: &str, good: &str| {
        json!({
            "description": "The compiler is strict.",
            "scope": {"language": "typescript"},
            "enforce": [{"tool": {"tool": "tsc", "settings": {"compilerOptions": {option: true}}}}],
            "tests": {"match": [{"files": {"src/a.ts": bad}}], "no_match": [{"files": {"src/a.ts": good}}]},
        })
    };
    let pack = Pack::new("t")
        .rule(
            "indexed",
            rule(
                "noUncheckedIndexedAccess",
                "export const first = (xs: number[]): number => xs[0];\n",
                "export const first = (xs: number[]): number => xs[0] ?? 0;\n",
            ),
        )
        .rule(
            "returns",
            rule(
                "noImplicitReturns",
                "export function f(a: boolean) {\n  if (a) {\n    return 1;\n  }\n}\n",
                "export function f(a: boolean) {\n  return a ? 1 : 0;\n}\n",
            ),
        );
    let p = npm_project(json!({"typescript": "5.9.3"}), &pack);
    p.file("tsconfig.json", "{\"compilerOptions\": {\"strict\": true}, \"include\": [\"src\"]}\n");
    p.file("src/a.ts", "export const a = 1;\n");
    p.commit("init");
    p.apply();
    p.commit("applied");

    let status = p.status_json();

    assert_on(&status, "indexed");
    assert_on(&status, "returns");
    assert_eq!(p.git(["status", "--porcelain"]), "", "the audits left files");
}
