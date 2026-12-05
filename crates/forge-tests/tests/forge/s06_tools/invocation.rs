//! 06.43–06.55: invocation, usage errors and codes.

use forge_tests::{Pack, Project, Value, json};

use super::support::*;

/// A project whose pack `t` has `gg` with the operation `out` running `script`, read by `reader`, and the rule
/// `t/no-todo` calling it.
fn out_project(script: &str, reader: Option<Value>) -> Project {
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .tool("gg", gg_out(script, reader))
            .rule("no-todo", run_rule("gg", "out")),
    );
    p.file("app.txt", "x\n");
    p
}

#[test]
fn s06_44_an_invocation_gets_no_color_and_the_tools_env_and_unset() {
    let p = Project::new();
    let mut tool = gg_out(
        r#"printf '%s|%s|%s\n' "$NO_COLOR" "$GG_SET" "$GG_GONE""#,
        Some(message_reader()),
    );
    tool["env"] = json!({"GG_SET": "yes"});
    tool["unset"] = json!(["GG_GONE"]);
    p.pack(
        &Pack::new("t")
            .tool("gg", tool)
            .rule("no-todo", run_rule("gg", "out")),
    );
    p.env("GG_GONE", "still here");

    let run = check_all(&p);

    assert_eq!(
        finding_tuples(&run, RULE),
        vec![(String::new(), 0, "1|yes|".to_string())],
        "{run:?}"
    );
}

#[test]
fn s06_45_an_invocation_passes_the_personal_layer_argument() {
    let p = Project::new();
    let mut tool = gg_out(
        r"printf 'arg:%s\n'",
        Some(json!({
            "files": "none",
            "lines": [{"pattern": "^arg:(?P<message>.*)$"}]
        })),
    );
    tool["config"] = json!({
        "locations": [{"file": "gg.toml"}],
        "dialect": "toml",
        "personal": {"arg": "--gg-config"}
    });
    p.pack(
        &Pack::new("t")
            .tool("gg", tool)
            .rule("no-todo", run_rule("gg", "out")),
    );
    p.file("gg.toml", "# gg\n");
    p.file(".forge/personal/tools/gg.toml", "# mine\n");

    let run = check_all(&p);

    let messages: Vec<String> = finding_tuples(&run, RULE)
        .into_iter()
        .map(|f| f.2)
        .collect();
    assert_eq!(messages.len(), 2, "{run:?}");
    assert_eq!(messages[0], "--gg-config", "{run:?}");
    assert!(
        messages[1].ends_with(".forge/personal/tools/gg.toml"),
        "{run:?}"
    );
}

#[test]
fn s06_46_terminal_escapes_are_removed_from_tool_output() {
    let p = out_project(
        r"printf '\033[31mapp.txt\033[0m:1:\033]8;;https://x.invalid\007red\033]8;;\007 \033[2Kword\n'",
        Some(out_reader()),
    );

    let run = check_all(&p);

    assert_eq!(
        finding_tuples(&run, RULE),
        vec![("app.txt".to_string(), 1, "red word".to_string())],
        "{run:?}"
    );
}

#[test]
fn s06_47_a_usage_error_is_a_note_and_no_finding() {
    let p = Project::new();
    let mut tool = gg();
    tool["versions"]["ranges"][0]["ops"]["lint"] = json!(["grep", "--bogus-flag", "{files}"]);
    p.pack(
        &Pack::new("t")
            .tool("gg", tool)
            .rule("no-todo", run_rule("gg", "lint")),
    );
    p.file("app.txt", "TODO\n");
    let v = git_version();

    let run = check_all(&p);

    run.success().no_finding(RULE);
    let notes = note_texts(&run, "not-enforced");
    assert!(
        notes.iter().any(|n| n.starts_with(&format!(
            "skipped: gg {v} rejected the command (gg grep --bogus-flag"
        )) && n.ends_with("): error: unknown option `bogus-flag'")),
        "{run:?}"
    );
}

#[test]
fn s06_48_a_stdin_operation_is_never_a_usage_error() {
    let p = Project::new();
    let mut tool = gg();
    // `files: one` declares `{file}`, which the template must use (06.38).
    tool["versions"]["ranges"][0]["ops"]["lint"] = json!(["grep", "--bogus-flag", "{file}"]);
    tool["operations"]["lint"] = json!({"stdin": true, "files": "one"});
    tool["read"]["lint"]["files"] = json!("scope");
    tool["read"]["lint"]["each"] = json!("file");
    p.pack(
        &Pack::new("t")
            .tool("gg", tool)
            .rule("no-todo", run_rule("gg", "lint")),
    );
    p.file("app.txt", "TODO\n");

    let run = check_all(&p);

    assert!(
        !run.notes().iter().any(|n| n["text"]
            .as_str()
            .is_some_and(|t| t.contains("rejected the command"))),
        "{run:?}"
    );
}

#[test]
fn s06_50_a_tool_killed_by_a_signal_is_a_forge_failure_note() {
    let p = out_project("kill -9 $PPID", Some(out_reader()));

    let run = check_all(&p);

    run.success().no_finding(RULE);
    let notes = note_texts(&run, "forge-failure");
    assert!(
        notes
            .iter()
            .any(|n| n.contains("signal") || n.contains("KILL")),
        "the note names the signal\n{run:?}"
    );
}

#[test]
fn s06_51_an_operation_without_a_reader_passes_its_output_through_unchanged() {
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .tool("gg", gg_out(r"printf 'hello\n'", None))
            .rule(
                "no-todo",
                shell_rule("lint", &or_broken(r#"test "$({op:gg/out})" = hello || exit 1"#)),
            ),
    );
    p.file("app.txt", "x\n");

    let run = check_all(&p);

    run.success().ran(RULE).no_finding(RULE);
}

/// ruff's tool file, replaced by a project pack, with `edit` applied to its text.
fn ruff_edited(edit: impl Fn(String) -> String) -> String {
    edit(bundled_without_provision(RUFF))
}

/// A Python project whose pack `u` replaces ruff with `ruff_text` and whose pack `t` switches on `codes`.
fn ruff_project(ruff_text: String, codes: &[&str]) -> Project {
    let p = Project::new();
    p.pack(&Pack::new("u").tool("ruff", ruff_text));
    p.pack(&Pack::new("t").rule(
        "ruff",
        json!({
            "description": "No eval.",
            // Scoped to Python: unscoped, ruff would count as the formatter of every file apply writes (10.13).
            "scope": {"files": ["**/*.py"]},
            "enforce": [{"tool": {"tool": "ruff", "codes": codes}}],
            "tests": {"match": [{"files": {"app.py": "eval('1')\n"}}], "no_match": [{"files": {"app.py": "x = 1\n"}}]}
        }),
    ));
    p.file("ruff.toml", "line-length = 100\n");
    p.file("app.py", "x = 1\n");
    p
}

#[test]
fn s06_52_a_code_newer_than_the_installed_release_is_code_too_new() {
    let ruff = ruff_edited(|t| t.replace("  S307: {since: 0.1.4}", "  S307: {since: 99.0.0}"));
    let p = ruff_project(ruff, &["S307"]);
    let pin = bundled_pin(RUFF);
    p.forge(["apply", "--yes"]).success();

    let status = p.status_json();

    section_has(
        &status,
        "audits",
        &format!("S307 needs ruff ≥ 99.0.0; this project has {pin}"),
    );
}

#[test]
fn s06_53_an_audit_refused_as_code_too_new_prints_no_snippet() {
    let ruff = ruff_edited(|t| t.replace("  S307: {since: 0.1.4}", "  S307: {since: 99.0.0}"));
    let p = ruff_project(ruff, &["S307"]);
    p.forge(["apply", "--yes"]).success();

    let run = p.forge(["status"]);

    run.success()
        .stdout_has("S307 needs ruff")
        .stdout_lacks("extend-select");
}

#[test]
fn s06_54_a_renamed_code_is_written_under_the_name_the_installed_release_uses() {
    let ruff = ruff_edited(|t| {
        t.replace(
            "  renames:\n",
            "  renames:\n    - {code: S307, since: 99.0.0, earlier: [\"S999\"]}\n",
        )
    });
    let p = ruff_project(ruff, &["S307"]);

    p.forge(["apply", "--yes"]).success();

    p.assert_file_has(".forge/tools/ruff.toml", "\"S999\"")
        .assert_file_lacks(".forge/tools/ruff.toml", "\"S307\"");
}

#[test]
fn s06_55_a_code_the_tool_does_not_list_is_available_everywhere() {
    let p = ruff_project(bundled_without_provision(RUFF), &["F401"]);
    p.assert_loads();

    p.forge(["apply", "--yes"]).success();

    p.assert_file_has(".forge/tools/ruff.toml", "\"F401\"");
}
