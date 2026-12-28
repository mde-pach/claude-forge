//! 06.43–06.55: invocation, usage errors and codes.

use forge_tests::{LoadIssues, Pack, Project, Value, json};

use super::support::*;

#[test]
fn s06_44_an_invocation_gets_no_color_and_the_tools_env() {
    let p = Project::new();
    let mut tool = gg_out(r#"printf '%s|%s\n' "$NO_COLOR" "$GG_SET""#, Some(message_findings()));
    tool["env"] = json!({"GG_SET": "yes"});
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "out")));

    let run = p.check_all();

    assert_eq!(finding_tuples(&run, RULE), vec![(String::new(), 0, "1|yes".to_string())], "{run:?}");
}

#[test]
fn s06_44_b_a_variable_is_the_machines_or_is_taken_away() {
    let p = Project::new();
    let shown = "env | grep ^GG_ | grep -v -e ^GG_SECRET -e ^GG_EMPTY | sort | tr '\\n' ' '; echo";
    let mut tool = gg_out(shown, Some(message_findings()));
    tool["env"] = json!({"GG_TOKEN": "t-${GG_SECRET}", "GG_LESS": "x${GG_ABSENT}", "GG_VOID": "x${GG_EMPTY}", "GG_GONE": null, "GG_TEXT": "{a} $b"});
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "out")));
    p.env("GG_SECRET", "s3").env("GG_EMPTY", "").env("GG_LESS", "inherited").env("GG_GONE", "inherited");

    let run = p.check_all();

    assert_eq!(
        finding_tuples(&run, RULE),
        vec![(String::new(), 0, "GG_TEXT={a} $b GG_TOKEN=t-s3".to_string())],
        "{run:?}"
    );
}

#[test]
fn s06_45_an_invocation_passes_the_personal_layer_argument() {
    let p = Project::new();
    let mut tool =
        gg_out(r"printf 'arg:%s\n'", Some(json!({"lines": ["^arg:(?P<message>.*)$"], "exits": {"ok": [0]}})));
    tool["config"] = json!({"files": ["gg.toml"], "flag": "--gg-config"});
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "out")));
    p.file("gg.toml", "# gg\n");
    p.file(".forge/personal/tools/gg.settings.toml", "# mine\n");

    let run = p.check_all();

    let messages = run.finding_messages(RULE);
    assert_eq!(messages.len(), 2, "{run:?}");
    assert_eq!(messages[0], "--gg-config", "{run:?}");
    assert!(messages[1].ends_with(".forge/personal/tools/gg.settings.toml"), "{run:?}");
}

#[test]
fn s06_38_b_dir_is_the_absolute_directory_an_operation_runs_in() {
    let p = Project::new();
    let mut tool = gg_out(r"cd / && test -f '{dir}/app.txt' && echo found", Some(message_findings()));
    tool["operations"]["out"]["in_each"] = json!("directory");
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "out")));
    p.file("svc/app.txt", "x\n");

    let run = p.check_all();

    assert_eq!(run.finding_messages(RULE), ["svc: found"], "{run:?}");
}

#[test]
fn s06_46_terminal_escapes_are_removed_from_tool_output() {
    let p = out_project(
        r"printf '\033[31mapp.txt\033[0m:1:\033]8;;https://x.invalid\007red\033]8;;\007 \033[2Kword\n'",
        Some(out_findings()),
    );

    let run = p.check_all();

    assert_eq!(finding_tuples(&run, RULE), vec![("app.txt".to_string(), 1, "red word".to_string())], "{run:?}");
}

#[test]
fn s06_47_a_usage_error_is_a_note_and_no_finding() {
    let p = Project::new();
    let mut tool = gg();
    tool["operations"]["lint"]["args"] = json!(["grep", "--bogus-flag", "{files}"]);
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "lint")));
    p.file("app.txt", "TODO\n");
    let v = git_version();

    let run = p.check_all();

    run.success().no_finding(RULE);
    let notes = note_texts(&run, "not-enforced");
    assert!(
        notes.iter().any(|n| n.starts_with(&format!("skipped: gg {v} rejected the command (gg grep --bogus-flag"))
            && n.ends_with("): error: unknown option `bogus-flag'")),
        "{run:?}"
    );
}

#[test]
fn s06_47_b_what_a_failing_playwright_test_prints_is_no_usage_error() {
    let p = Project::new();
    let rule = |args: Value| {
        json!({
            "description": "End-to-end tests pass.",
            "enforce": [{"run": "playwright/test", "args": args, "phase": "test"}],
            "tests": {"match": [{"files": {"a.txt": "x\n"}}]}
        })
    };
    p.pack(
        &Pack::new("t")
            .rule("e2e", rule(json!([])))
            .rule("bad-option", rule(json!(["--quie"])))
            .rule("no-value", rule(json!(["--workers"]))),
    );
    p.file("package.json", "{\"name\": \"app\", \"devDependencies\": {\"@playwright/test\": \"1.64.1\"}}\n");
    p.file(".gitignore", "node_modules/\n").install_npm_tools();
    p.file("playwright.config.ts", "export default { testDir: \"e2e\" };\n");
    p.file(
        "e2e/cli.spec.ts",
        "import { expect, test } from \"@playwright/test\";\n\n\
         console.log(\"error: unknown option '--\" + \"yaml'\");\n\ntest(\"the program takes --json\", () => {\n  \
         console.error(\"error: unknown option '--\" + \"json'\");\n  expect(1).toBe(0);\n});\n",
    );

    let run = p.check_all();

    run.has_finding("t/e2e").no_finding("t/bad-option").no_finding("t/no-value");
    let rejected: Vec<String> =
        note_texts(&run, "not-enforced").into_iter().filter(|n| n.contains("rejected the command")).collect();
    assert_eq!(rejected.len(), 2, "{run:?}");
    let refused = |with: &str| rejected.iter().any(|n| n.ends_with(with));
    // commander adds a line of its own to a near miss: `(Did you mean --quiet?)`
    assert!(refused("error: unknown option '--quie'"), "{run:?}");
    assert!(refused("error: option '-j, --workers <workers>' argument missing"), "{run:?}");
    // what the test printed is there to read (its source, which the report quotes, has it in two pieces)
    let said = run.finding_messages("t/e2e").join("\n");
    assert!(said.contains("error: unknown option '--json'"), "{run:?}");
}

#[test]
fn s06_47_c_a_file_black_does_not_find_is_no_usage_error() {
    let p = Project::new();
    let rule = |args: Value| {
        json!({
            "description": "black passes.",
            "enforce": [{"run": "black/ask", "args": args, "phase": "lint"}],
            "tests": {"match": [{"files": {"a.py": "x=1\n"}}]}
        })
    };
    // the bundled file, with an operation that says what a call gives it
    let mut black = bundled_for_a_project("black");
    black["operations"]["ask"] = json!({"args": ["--check", "{args}"]});
    p.pack(
        &Pack::new("t")
            .tool("black", black)
            .rule("missing", rule(json!(["missing.py"])))
            .rule("option", rule(json!(["--no-such-option"])))
            .rule("value", rule(json!(["--line-length", "wide"]))),
    );
    p.file("a.py", "x = 1\n");

    let run = p.check_all();

    let of = |rule: &str| {
        let notes = run.notes();
        let said = notes.iter().find(|n| n["about"] == rule).and_then(|n| n["text"].as_str()).unwrap_or_default();
        said.to_owned()
    };
    assert!(of("t/option").contains("rejected the command"), "{run:?}");
    assert!(of("t/value").contains("rejected the command"), "{run:?}");
    assert!(!of("t/missing").contains("rejected the command"), "{run:?}");
    assert!(run.output().contains("Path 'missing.py' does not exist"), "{run:?}");
}

#[test]
fn s06_48_a_stdin_operation_is_never_a_usage_error() {
    let p = Project::new();
    let mut tool = gg();
    tool["operations"]["lint"]["args"] = json!(["grep", "--bogus-flag", "{file}"]);
    tool["operations"]["lint"]["stdin"] = json!(true);
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "lint")));
    p.file("app.txt", "TODO\n");

    let run = p.check_all();

    // it failed all the same: the note is any failure's, not a usage error's
    run.no_finding(RULE).has_note_with("forge-failure", "gg");
    let notes = run.notes();
    assert!(!notes.iter().any(|n| n["text"].as_str().is_some_and(|t| t.contains("rejected the command"))), "{run:?}");
}

#[test]
fn s06_50_a_tool_killed_by_a_signal_is_a_forge_failure_note() {
    let p = out_project("kill -9 $PPID", Some(out_findings()));

    let run = p.check_all();

    run.success().no_finding(RULE);
    let notes = note_texts(&run, "forge-failure");
    assert!(notes.iter().any(|n| n.contains("signal") || n.contains("KILL")), "the note names the signal\n{run:?}");
}

#[test]
fn s06_51_an_operation_without_findings_passes_its_output_through_unchanged() {
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .tool("gg", gg_out(r"printf 'hello\n'", None))
            .rule("no-todo", shell_rule("lint", &or_broken(r#"test "$({op:gg/out})" = hello || exit 1"#))),
    );
    p.file("app.txt", "x\n");

    let run = p.check_all();

    run.success().ran(RULE).no_finding(RULE);
}

/// A Python project whose pack `u` replaces ruff with `ruff` and whose pack `t` switches on `codes`.
fn ruff_project(ruff: Value, codes: &[&str]) -> Project {
    let p = Project::new();
    p.pack(&Pack::new("u").tool("ruff", ruff));
    p.pack(&Pack::new("t").rule("ruff", ruff_rule(codes, json!({}))));
    p.file("ruff.toml", "line-length = 100\n");
    p.file("app.py", "x = 1\n");
    p
}

#[test]
fn s06_52_a_code_newer_than_the_installed_release_is_code_too_new() {
    let p = ruff_project(ruff_s307_too_new(), &["S307"]);
    let pin = bundled_pin(RUFF);
    p.apply();

    let status = p.status_json();

    section_has(&status, "audits", &format!("S307 needs ruff ≥ 99.0.0; this project has {pin}"));
}

#[test]
fn s06_53_an_audit_refused_as_code_too_new_prints_no_snippet() {
    let p = ruff_project(ruff_s307_too_new(), &["S307"]);
    p.apply();

    let run = p.forge(["status"]);

    run.success().stdout_has("S307 needs ruff").stdout_lacks("extend-select");
}

#[test]
fn s06_54_a_renamed_code_is_written_under_the_name_the_installed_release_uses() {
    let mut ruff = bundled_for_a_project(RUFF);
    ruff["renamed"]["99.0.0"] = json!({"S999": "S307"});
    let p = ruff_project(ruff, &["S307"]);

    p.apply();

    p.assert_file_has(".forge/tools/ruff.settings.toml", "\"S999\"")
        .assert_file_lacks(".forge/tools/ruff.settings.toml", "\"S307\"");
}

#[test]
fn s06_54_b_a_renamed_codes_options_go_with_it() {
    let mut ruff = bundled_for_a_project(RUFF);
    ruff["renamed"]["99.0.0"] = json!({"C999": "C901"});
    ruff["config"]["codes"]["options_at"] = json!("lint.mccabe");
    let p = ruff_project(ruff, &["F401"]);
    p.pack(
        &Pack::new("limits").rule("simple", ruff_rule(&["C901"], json!({"options": {"C901": {"max-complexity": 7}}}))),
    );

    p.apply();

    p.assert_file_has(".forge/tools/ruff.settings.toml", "\"C999\"")
        .assert_file_has(".forge/tools/ruff.settings.toml", "max-complexity = 7");
}

#[test]
fn s06_55_a_code_the_tool_does_not_list_is_available_everywhere() {
    let p = ruff_project(bundled_for_a_project(RUFF), &["F401"]);
    p.assert_loads();

    p.apply();

    p.assert_file_has(".forge/tools/ruff.settings.toml", "\"F401\"");
}

#[test]
fn s06_52_b_a_code_newer_than_the_installed_release_is_left_out_of_forges_layer() {
    let p = ruff_project(ruff_s307_too_new(), &["S307", "F401"]);
    let pin = bundled_pin(RUFF);

    p.forge(["apply", "--yes"]).success().stderr_has(&format!(
        "ruff {pin}: 1 of Forge's codes need a newer ruff, left out of its config: S307 ≥ 99.0.0"
    ));

    p.assert_file_has(".forge/tools/ruff.settings.toml", "\"F401\"")
        .assert_file_lacks(".forge/tools/ruff.settings.toml", "S307");
}

#[test]
fn s06_52_c_a_rule_whose_codes_are_all_newer_than_the_projects_release_is_inactive() {
    let p = ruff_project(ruff_s307_too_new(), &["S307"]);
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependency-groups]\ndev = [\"ruff==0.6.2\"]\n",
    );

    p.forge(["status"]).success().stdout_has("the project's ruff is 0.6.2; S307 needs ruff 99.0.0 or later");

    // a range that allows a release with the code installs the newest: the rule stays
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependency-groups]\ndev = [\"ruff>=0.6.2\"]\n",
    );
    p.forge(["status"]).success().stdout_lacks("S307 needs ruff 99.0.0 or later");
}

#[test]
fn s06_52_d_the_config_forge_writes_for_each_bundled_ruff_code_is_one_older_ruff_releases_accept() {
    // 06.52/06.54 on the real tool: whatever release a project has, each dated code Forge writes is a stable rule
    // of that release under that release's name (a preview one would only warn and check nothing), or is left out.
    // Releases around the boundaries the codes are dated by.
    let codes = bundled_dated_codes(RUFF);
    let codes: Vec<&str> = codes.iter().map(String::as_str).collect();
    for version in ["0.1.4", "0.4.10", "0.6.2", "0.7.4", "0.9.10", "0.11.13", "0.12.12", "0.14.10"] {
        let p = Project::new();
        p.pack(&Pack::new("t").rule("ruff", ruff_rule(&codes, json!({}))));
        p.file(".gitignore", ".venv/\n");
        p.file(
            "pyproject.toml",
            &format!(
                "[project]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependency-groups]\ndev = [\"ruff=={version}\"]\n"
            ),
        );
        p.file("ruff.toml", "line-length = 100\n");
        p.file("app.py", "x = 1\n");
        p.venv(".venv")
            .uv(["pip", "install", "--quiet", "--python", ".venv", &format!("ruff=={version}")])
            .run()
            .success();

        p.apply();

        let run = p.program(p.path(".venv/bin/ruff")).args(["check", "--no-cache", "."]).run();
        assert!(
            !run.stderr.contains("error") && !run.stderr.contains("warning:") && matches!(run.code, 0 | 1),
            "ruff {version} does not take Forge's config as it is:\n{}\n{}",
            run.stderr,
            p.read(".forge/tools/ruff.settings.toml"),
        );
    }
}

#[test]
fn s06_52_g_the_config_forge_writes_for_each_bundled_ty_code_is_one_older_ty_releases_accept() {
    // 06.52/06.54 on the real tool: a project's own ty is configured with each dated code under the name its release
    // knows (ty 1.4.0 renamed unused-awaitable to unused-coroutine); an unknown name would only warn and check nothing.
    let codes = bundled_dated_codes("ty");
    for version in ["0.0.86", "1.3.0", "1.4.0"] {
        let p = Project::new();
        p.pack(&Pack::new("t").rule(
            "ty",
            json!({
                "description": "ty's checks hold.",
                "scope": {"language": "python"},
                "enforce": [{"tool": "ty", "codes": codes}],
                "tests": {"match": [{"files": {"a.py": "x: int = 1\n"}}]}
            }),
        ));
        p.file(".gitignore", ".venv/\n");
        p.file(
            "pyproject.toml",
            &format!("[project]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependency-groups]\ndev = [\"ty=={version}\"]\n\n[tool.ty]\n"),
        );
        p.file("app.py", "x = 1\n");
        p.venv(".venv")
            .uv(["pip", "install", "--quiet", "--python", ".venv", &format!("ty=={version}")])
            .run()
            .success();

        p.apply();

        let run = p.program(p.path(".venv/bin/ty")).args(["check", "--output-format", "concise", "app.py"]).run();
        let out = run.output();
        assert!(
            !out.contains("unknown-rule") && !out.contains("Unknown") && run.code == 0,
            "ty {version} does not take Forge's config as it is:\n{out}\n{}",
            p.read("pyproject.toml"),
        );
    }
}

/// Every code the bundled tool `id` dates (`codes`, `renamed`), under its name of today.
fn bundled_dated_codes(id: &str) -> Vec<String> {
    let tool = bundled_tool(id);
    let releases = |section: &str| tool[section].as_object().into_iter().flat_map(|m| m.values()).cloned();
    let added = releases("codes").flat_map(|codes| codes.as_array().cloned().unwrap_or_default());
    let renamed = releases("renamed")
        .flat_map(|names| names.as_object().into_iter().flat_map(|m| m.values()).cloned().collect::<Vec<_>>());
    let mut out: Vec<String> = added.chain(renamed).filter_map(|c| c.as_str().map(str::to_owned)).collect();
    out.sort();
    out.dedup();
    out
}

/// A TypeScript project whose npm `package` is at `version`, installed, with a pack rule switching on every code
/// the bundled tool `tool` dates; applied.
fn npm_project_with_dated_codes(tool: &str, package: &str, version: &str) -> Project {
    let codes = bundled_dated_codes(tool);
    let codes: Vec<&str> = codes.iter().map(String::as_str).collect();
    let p = Project::new();
    let rule = json!({
        "description": "the tool's checks hold.",
        "scope": {"files": ["**/*.ts"]},
        "enforce": [{"tool": tool, "codes": codes}],
        "tests": {"match": [{"files": {"a.ts": "eval('1');\n"}}]}
    });
    p.pack(&Pack::new("t").rule("dated", rule));
    p.file(
        "package.json",
        &format!(
            "{{\"name\": \"app\", \"devDependencies\": {{\"{package}\": \"{version}\", \"typescript\": \"5.9.2\"}}}}\n"
        ),
    );
    p.file("tsconfig.json", "{}\n");
    p.file("a.ts", "export const x = 1;\n");
    p.file(".gitignore", "node_modules/\n");
    p.install_npm_tools();
    p.commit("init");
    p.apply();
    p
}

#[test]
fn s06_52_e_the_config_forge_writes_for_each_bundled_biome_code_is_one_older_biome_releases_accept() {
    // Biome refuses a config naming a rule its release does not have ("Found an unknown key"); most rules start in
    // nursery and move to their group (a rename). Releases around those moves.
    for version in ["1.5.3", "1.8.3", "1.9.4", "2.0.0", "2.2.0", "2.3.5", "2.4.11", "2.5.0"] {
        let p = npm_project_with_dated_codes("biome", "@biomejs/biome", version);

        let run = p.program(p.path("node_modules/.bin/biome")).args(["lint", "."]).run();

        let out = run.output();
        assert!(
            !out.contains("unknown key") && !out.contains("deserialize") && matches!(run.code, 0 | 1),
            "biome {version} does not take Forge's config as it is:\n{out}"
        );
    }
}

#[test]
fn s06_52_f_the_config_forge_writes_for_each_bundled_oxlint_code_is_one_older_oxlint_releases_accept() {
    // Before a rule's release oxlint ignores it without a word, and from 1.58.0 refuses the config ("Rule … not
    // found"): releases around the dated codes, where an early date would be refused.
    for version in ["1.58.0", "1.65.0", "1.78.0"] {
        let p = npm_project_with_dated_codes("oxlint", "oxlint", version);

        let run = p.program(p.path("node_modules/.bin/oxlint")).args(["a.ts"]).run();

        let out = run.output();
        assert!(
            !out.contains("not found") && !out.contains("Failed to parse") && matches!(run.code, 0 | 1),
            "oxlint {version} does not take Forge's config as it is:\n{out}"
        );
    }
}
