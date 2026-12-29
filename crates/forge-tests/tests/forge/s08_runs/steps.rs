//! Steps and phases, rule runs, writes and fixes, attribution, disposition, exit code.

use super::*;

// ----- steps and phases -----

#[test]
fn s08_19_a_blocking_pattern_stops_the_commit_check_before_the_phases() {
    let p = grep_project(&[("lint", shell_rule("lint", CLEAN_SHELL))]);
    let run = p.check_edit("app.txt", "x\n", "TODO\n");

    run.exit(1).has_finding(RULE);
    run.not_ran("t/lint");
}

#[test]
fn s08_20_advice_never_ends_a_step() {
    let p = Project::new();
    let tool = gg_out("printf 'app.txt:1:warning:style\\n'", Some(findings_by_level()));
    p.pack(
        &Pack::new("t")
            .tool("gg", tool)
            .rule("no-todo", run_rule("gg", "out"))
            .rule("tests", shell_rule("test", CLEAN_SHELL)),
    );
    let run = p.check_edit("app.txt", "x\n", "y\n");

    run.success().ran("t/tests");
}

#[test]
fn s08_20_b_a_run_that_ends_at_a_failing_step_names_the_steps_it_did_not_reach() {
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .rule("lint", shell_rule("lint", "echo bad; exit 1"))
            .rule("tests", shell_rule("test", CLEAN_SHELL)),
    );
    p.file("app.txt", "x\n").commit("init");
    p.file("app.txt", "y\n").stage_all();
    let not_checked = "not checked: test (the check ends at the first step that fails)";

    p.forge(["check", "--changed"]).exit(1).stdout_has(not_checked);
    // the full report goes on
    p.forge(["check", "--all"]).exit(1).stdout_lacks("not checked: test");
}

#[test]
fn s08_20_c_a_tool_enforcement_s_step_is_the_one_its_tool_would_run_in() {
    // checked without the rule that runs ruff, t/ruff runs it itself (04.48), in the lint step
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .rule("ruff", forge_tests::fixtures::ruff_rule(&["S307"], json!({})))
            .rule("no-todo", grep_rule_at("No TODO is left.", "TODO", &["**/*.py"], "a.py", "TODO\n")),
    );
    p.file("ruff.toml", "extend = \".forge/tools/ruff.settings.toml\"\n").file("a.py", "x = 1\n").commit("init");
    p.apply();
    p.file("a.py", "x = 1  # TODO\n").stage(&["a.py"]);

    let run = p.forge(["check", "--changed", "--rules", "t/no-todo,t/ruff"]);

    run.exit(1).stdout_has("not checked: lint (the check ends at the first step that fails)");
}

#[test]
fn s08_20_d_a_step_the_change_gave_nothing_to_do_is_not_named() {
    let on_code = json!({
        "description": "The code passes.",
        "scope": {"files": ["**/*.py"]},
        "enforce": [{"shell": "! grep -rqs BROKEN --include='*.py' .", "phase": "test"}],
        "tests": {"match": [file_case("a.py", "BROKEN\n")]}
    });
    let p = Project::new();
    p.pack(&Pack::new("t").rule("lint", shell_rule("lint", "echo bad; exit 1")).rule("tests", on_code));
    p.file("README.txt", "x\n").file("a.py", "x = 1\n").commit("init");

    p.file("README.txt", "y\n").stage_all();
    p.forge(["check", "--changed"]).exit(1).stdout_lacks("not checked");

    p.file("a.py", "x = 2\n").stage_all();
    p.forge(["check", "--changed"]).exit(1).stdout_has("not checked: test (");
}

#[test]
fn s08_21_the_rules_of_a_phase_run_at_once_and_report_in_rule_id_order() {
    // `a-waits` goes on only once `b-ends`, the later rule, has run beside it
    let waits = "n=0; until [ -e .git/b-ended ] || [ $n -ge 200 ]; do sleep 0.05; n=$((n+1)); done; \
                 [ -e .git/b-ended ] && echo 'a saw b end' || echo 'a ran alone'; exit 1";
    let ends = "touch .git/b-ended; echo 'b ended'; exit 1";
    let p = Project::new();
    p.pack(&Pack::new("t").rule("a-waits", shell_rule("lint", waits)).rule("b-ends", shell_rule("lint", ends)));
    p.file("app.txt", "x\n").commit("init");

    let run = p.check_all();

    run.exit(1);
    let report = run.json();
    let findings = report["findings"].as_array().expect("findings");
    let said: Vec<_> = findings.iter().map(|f| (f["rule"].as_str(), f["message"].as_str())).collect();
    assert_eq!(said, [(Some("t/a-waits"), Some("a saw b end")), (Some("t/b-ends"), Some("b ended"))], "{run:?}");
}

#[test]
fn s08_22_a_run_is_due_for_a_changed_file_in_scope_or_when_changed() {
    let plain = grep_project(&[("lint", shell_rule("lint", CLEAN_SHELL))]);
    plain.file("app.txt", "x\n").file("README.md", "r\n").commit("init");
    plain.file("README.md", "r2\n").stage(&["README.md"]);
    let mut watched = shell_rule("lint", CLEAN_SHELL);
    watched["enforce"][0]["when_changed"] = json!(["README.md"]);
    let with = grep_project(&[("lint", watched)]);
    with.file("app.txt", "x\n").file("README.md", "r\n").commit("init");
    with.file("README.md", "r2\n").stage(&["README.md"]);

    let not_due = plain.check_changed();
    let due = with.check_changed();

    not_due.not_ran("t/lint");
    due.ran("t/lint");
}

/// A rule with no scope that runs when `legacy.cfg` changes, and reports it whenever it is there (the shape of
/// typescript/eslint/flat-config-only).
fn legacy_config_rule() -> Value {
    json!({
        "description": "No legacy.cfg.",
        "enforce": [{"shell": "[ ! -f legacy.cfg ] || { printf 'legacy.cfg: legacy config, move what it sets\\n'; false; }", "phase": "lint", "files": "legacy.cfg"}],
        "tests": {"match": [file_case("legacy.cfg", "x\n")]},
    })
}

#[test]
fn s08_22_d_an_entry_with_files_is_due_only_when_one_changes() {
    let p = grep_project(&[("legacy", legacy_config_rule())]);
    p.file("app.txt", "x\n").file("legacy.cfg", "x\n").commit("init");
    p.file("app.txt", "y\n").stage(&["app.txt"]);
    p.check_changed().not_ran("t/legacy");

    p.file("legacy.cfg", "y\n").stage(&["legacy.cfg"]);
    p.check_changed().ran("t/legacy");
}

#[test]
fn s08_22_e_an_edit_elsewhere_does_not_repeat_a_finding_about_an_untouched_file() {
    let p = grep_project(&[("legacy", legacy_config_rule())]);
    p.file("app.txt", "x\n").file("legacy.cfg", "x\n").commit("init");
    p.apply();

    let s = p.session().prompted("edit");
    for text in ["y\n", "z\n"] {
        let cycle = s.write_through("app.txt", text);
        cycle.batch.context_lacks("legacy config");
    }
}

#[test]
fn s08_22_f_a_whole_file_finding_about_an_untouched_file_is_dropped_after_an_edit() {
    // due on any text file (its scope), it reports a file the edit did not touch, as `path: message` (04.74)
    let mut rule = legacy_config_rule();
    rule["scope"] = json!({"files": ["**/*.txt", "legacy.cfg"]});
    rule["enforce"][0].as_object_mut().map(|r| r.remove("files"));
    let p = grep_project(&[("legacy", rule)]);
    p.file("app.txt", "x\n").file("legacy.cfg", "x\n").commit("init");
    p.apply();

    let s = p.session().prompted("edit");
    let cycle = s.write_through("app.txt", "y\n");
    cycle.batch.context_lacks("legacy config");
}

#[test]
fn s08_22_b_a_deleted_file_in_scope_makes_a_run_due() {
    let p = grep_project(&[("lint", shell_rule("lint", CLEAN_SHELL))]);
    p.file("app.txt", "x\n").file("old.txt", "o\n").commit("init");
    p.remove("old.txt").stage(&["old.txt"]);

    let run = p.check_changed();

    run.ran("t/lint");
}

#[test]
fn s08_22_c_a_files_action_given_no_file_there_does_not_run() {
    let p = one_rule(files_rule("lint", r#"for f in {files}; do echo "$f:1 judged"; done; exit 1"#));
    p.file("a.txt", "a\n").file("b.txt", "b\n").commit("init");
    p.remove("b.txt").stage(&["b.txt"]);

    let run = p.check_changed();

    run.success().not_ran(RULE);
}

#[test]
fn s08_22_g_in_the_full_report_a_pattern_with_no_file_to_read_passed_nothing() {
    // no text file: the pattern reads nothing, the tool still runs on the project
    let p = grep_project(&[("lint", shell_rule("lint", CLEAN_SHELL))]);
    p.file("README.md", "r\n").commit("init");

    p.check_all().ran("t/lint").not_ran(RULE);

    p.file("app.txt", "x\n").commit("a text file");
    p.check_all().ran("t/lint").ran(RULE);
}

/// The rule `t/no-todo`, due for text files and `gg.cfg`, whose operation reads the text files alone.
fn reads_the_texts() -> Project {
    reads("*.txt")
}

fn reads(what: &str) -> Project {
    let mut tool = gg_out("printf 'app.txt:1:found\\n'", Some(out_findings()));
    tool["operations"]["out"]["reads"] = json!([what]);
    tool["operations"]["out"]["in_each"] = json!("directory");
    let mut rule = run_rule("gg", "out");
    rule["enforce"][0]["when_changed"] = json!(["**/*.txt", "gg.cfg"]);
    let p = Project::new();
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", rule));
    p.file("README.md", "r\n").commit("init");
    p
}

#[test]
fn s08_22_h_an_operation_with_nothing_to_read_has_not_run_and_a_change_that_wanted_it_says_so() {
    // it reads none of the rule's files
    let p = reads("*.md");

    let all = p.check_all();
    p.file("app.txt", "x\n").stage(&["app.txt"]);
    let changed = p.check_changed();

    all.success().not_ran(RULE);
    assert_eq!(note_texts(&all, "not-enforced"), Vec::<String>::new(), "{all:?}");
    changed.success().not_ran(RULE);
    assert_note_starts(&changed, "not-enforced", "not checked: gg/out reads *.md, and the change holds none");
}

#[test]
fn s08_22_i_a_deleted_file_leaves_nothing_to_check() {
    let p = reads_the_texts();
    p.file("a/one.txt", "x\n").commit("a text file");
    p.remove("a/one.txt").stage(&["a/one.txt"]);

    let run = p.check_changed();

    run.success().not_ran(RULE);
    assert_eq!(note_texts(&run, "not-enforced"), Vec::<String>::new(), "{run:?}");
}

#[test]
fn s08_23_b_a_changed_config_file_has_every_file_of_the_rule_read() {
    let p = reads_the_texts();
    let mut rule = run_rule("gg", "out");
    rule["scope"] = json!({"files": ["**/*.txt"]});
    rule["enforce"][0]["phase"] = json!("lint");
    rule["enforce"][0]["on_files"] = json!({"run": "gg/out"});
    rule["enforce"][0]["when_changed"] = json!(["gg.cfg"]);
    p.rule("reads", rule);
    p.file("app.txt", "x\n").commit("a text file");
    p.file("gg.cfg", "x\n").stage(&["gg.cfg"]);

    p.check_changed().ran("reads");
}

#[test]
fn s08_23_c_a_changed_config_file_says_nothing_where_the_rule_has_no_file() {
    let p = Project::new();
    let pyproject = |dialect: &str| {
        format!(
            "[project]\nname = \"app\"\nversion = \"0\"\ndependencies = [\"sqlfluff\"]\n\n[tool.sqlfluff.core]\ndialect = \"{dialect}\"\n"
        )
    };
    p.file("pyproject.toml", &pyproject("postgres")).commit("init");
    p.file("pyproject.toml", &pyproject("sqlite")).stage(&["pyproject.toml"]);
    // sqlfluff is not installed: a run that is due says so
    let said = || {
        let run = p.check_changed();
        run.notes().iter().any(|n| n["about"] == "sql/sqlfluff")
    };

    assert!(!said(), "{:?}", p.check_changed());

    p.file("queries/orders.sql", "SELECT 1\n").commit("a query");
    p.file("pyproject.toml", &pyproject("postgres")).stage(&["pyproject.toml"]);
    assert!(said(), "{:?}", p.check_changed());
}

#[test]
fn s08_23_a_files_action_gets_the_changed_files_in_scope() {
    let p = one_rule(files_rule("lint", r#"for f in {files}; do echo "$f:1 judged"; done; exit 1"#));
    p.file("a.txt", "a\n").file("b.txt", "b\n").file("c.md", "c\n").commit("init");
    p.file("a.txt", "a2\n").file("c.md", "c2\n").stage_all();

    let run = p.check_changed();

    assert_eq!(run.finding_paths(RULE), ["a.txt"], "{run:?}");
}

#[rstest::rstest]
#[case::test_phase("test", "echo boom; exit 1", "Tests failed:", "boom")]
#[case::codegen_phase("codegen", "echo stale; exit 1", "The generated code is not up to date:", "stale")]
fn s08_24_a_failing_phase_has_its_header(
    #[case] phase: &str,
    #[case] script: &str,
    #[case] header: &str,
    #[case] output: &str,
) {
    let p = one_rule(shell_rule(phase, script));
    let run = p.check_edit("a.txt", "a\n", "a2\n");

    run.exit(1);
    let message = run.finding_messages(RULE).remove(0);
    assert!(message.starts_with(header) && message.contains(output), "{run:?}");
}

#[test]
fn s08_25_a_rule_runs_in_each_unit_and_its_paths_are_repository_relative() {
    let p = one_rule(json!({
        "description": "Each unit has its note.",
        "enforce": [{"shell": "echo \"note.txt:1 found\"; exit 1", "phase": "lint"}],
        "tests": {"match": [file_case("note.txt", "x\n")]}
    }));
    p.file("pyproject.toml", PYPROJECT);
    p.file("pkg/pyproject.toml", &pyproject("pkg"));
    p.file("note.txt", "x\n").file("pkg/note.txt", "x\n");

    let run = p.check_all();

    run.has_finding_at(RULE, "note.txt").has_finding_at(RULE, "pkg/note.txt");
}

/// A project of three Python units (the root, `pkgs/a`, `pkgs/b`), each with a TODO, and the rule `t/no-todo` whose
/// whole action is gg's `out`: it greps TODO under its directory (absolute paths) and writes that directory to
/// `runs.log`, one line a run.
/// `apart`: the units with `gg.toml`, a config location of gg's (06.56) the others do not read; `files`: the rule
/// also has gg's `lint` as its files action.
fn units_project(apart: &[&str], files: bool) -> (Project, std::path::PathBuf) {
    let p = Project::new();
    let log = p.sandbox().join("runs.log");
    let script = format!("cd \"./$GIT_PREFIX\" && pwd >> {} && grep -rn --include=*.txt TODO \"$PWD\"", log.display());
    let mut tool = gg_out(&script, Some(grep_findings()));
    tool["config"] = json!({"files": ["gg.toml"]});
    let mut run = json!({"run": "gg/out", "phase": "lint"});
    if files {
        run["on_files"] = json!({"run": "gg/lint"});
    }
    p.pack(&Pack::new("t").tool("gg", tool).rule(
        "no-todo",
        json!({
            "description": SAYS,
            "scope": {"files": ["**/*.txt"]},
            "enforce": [run],
            "tests": {"match": [file_case("a.txt", "TODO\n")]}
        }),
    ));
    for dir in ["", "pkgs/a/", "pkgs/b/"] {
        p.file(&format!("{dir}pyproject.toml"), PYPROJECT);
        p.file(&format!("{dir}note.txt"), "TODO\n");
    }
    for dir in apart {
        p.file(&format!("{dir}/gg.toml"), "\n");
    }
    p.commit("init");
    (p, log)
}

/// The findings of `git grep -n`, which are those of gg's own `lint`.
fn grep_findings() -> forge_tests::Value {
    forge_tests::gg::gg()["operations"]["lint"]["findings"].clone()
}

/// The directories the logged runs went from, repository-relative.
fn runs_from(p: &Project, log: &std::path::Path) -> Vec<String> {
    let root = fs::canonicalize(p.root()).unwrap_or_else(|_| p.root().to_path_buf());
    let mut dirs: Vec<String> = fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(|l| {
            let at = fs::canonicalize(l).unwrap_or_else(|_| l.into());
            at.strip_prefix(&root).map(|r| r.to_string_lossy().into_owned()).unwrap_or_else(|_| l.to_owned())
        })
        .collect();
    dirs.sort();
    dirs
}

#[test]
fn s08_67_a_units_that_would_run_the_same_share_one_run_and_each_keeps_its_findings() {
    let (p, log) = units_project(&[], false);

    let run = p.check_all();

    assert_eq!(runs_from(&p, &log), vec![String::new()], "one run, from the root: {run:?}");
    run.has_finding_at(RULE, "note.txt")
        .has_finding_at(RULE, "pkgs/a/note.txt")
        .has_finding_at(RULE, "pkgs/b/note.txt");
    let at = |path: &str| run.findings_of(RULE).iter().filter(|f| f["path"] == path).count();
    assert_eq!((at("note.txt"), at("pkgs/a/note.txt"), at("pkgs/b/note.txt")), (1, 1, 1), "{run:?}");
}

#[test]
fn s08_67_b_a_unit_that_runs_apart_is_left_out_of_the_shared_run() {
    let (p, log) = units_project(&["pkgs/b"], true);

    let run = p.check_all();

    // the root and pkgs/a are one run of the files action, given their own files; pkgs/b runs its whole action alone
    assert_eq!(runs_from(&p, &log), vec!["pkgs/b".to_owned()], "{run:?}");
    let at = |path: &str| run.findings_of(RULE).iter().filter(|f| f["path"] == path).count();
    // pkgs/b's own run reports its note once: the shared run left it out
    assert_eq!((at("note.txt"), at("pkgs/a/note.txt"), at("pkgs/b/note.txt")), (1, 1, 1), "{run:?}");
    assert_eq!(run.findings_of(RULE).len(), 3, "{run:?}");
}

#[test]
fn s08_67_e_a_shared_run_reading_the_rules_files_is_given_every_units() {
    // gg's `out` takes the rule's files and greps TODO in the ones it is given
    let p = Project::new();
    let mut tool = gg_out("grep -n TODO /dev/null", Some(grep_findings()));
    tool["operations"]["out"]["args"].as_array_mut().expect("its words").push(json!("{files}"));
    p.pack(&Pack::new("t").tool("gg", tool).rule(
        "no-todo",
        json!({
            "description": SAYS,
            "scope": {"files": ["**/*.txt"]},
            "enforce": [{"run": "gg/out", "phase": "lint"}],
            "tests": {"match": [file_case("a.txt", "TODO\n")]}
        }),
    ));
    for dir in ["", "pkgs/a/", "pkgs/b/"] {
        p.file(&format!("{dir}pyproject.toml"), PYPROJECT);
        p.file(&format!("{dir}note.txt"), "TODO\n");
    }
    p.commit("init");

    let run = p.check_all();

    assert_eq!(run.finding_paths(RULE), ["note.txt", "pkgs/a/note.txt", "pkgs/b/note.txt"], "{run:?}");
}

#[test]
fn s08_67_d_an_extensions_tool_runs_once_for_the_units_that_would_run_it_the_same() {
    // python/no-dead-code is the condor extension: each unit's call runs from the highest unit that runs it the same
    let p = Project::new();
    let log = p.debug_log();
    for dir in ["", "pkgs/a/", "pkgs/b/"] {
        p.file(&format!("{dir}pyproject.toml"), PYPROJECT);
        p.file(&format!("{dir}app.py"), "def main():\n    return 1\n\n\ndef _helper():\n    return 2\n\n\nmain()\n");
    }
    p.commit("init");

    let run = p.check_all();

    let condor = log.take_runs(&["condor"]);
    assert_eq!(condor.len(), 1, "{condor:#?}");
    assert_eq!(run.finding_paths("python/no-dead-code"), ["app.py", "pkgs/a/app.py", "pkgs/b/app.py"], "{run:?}");

    // a change in two units: one run of the tree as it is, one of it as it was
    for dir in ["pkgs/a/", "pkgs/b/"] {
        p.file(&format!("{dir}app.py"), "def main():\n    return 1\n\n\ndef _other():\n    return 3\n\n\nmain()\n");
    }
    let run = p.stage_all().check_changed();

    let condor = log.take_runs(&["condor"]);
    assert_eq!(condor.len(), 2, "{condor:#?}");
    assert_eq!(run.finding_paths("python/no-dead-code"), ["pkgs/a/app.py", "pkgs/b/app.py"], "{run:?}");
}

#[test]
fn s06_168_b_an_operation_runs_once_in_each_directory_that_holds_a_folder() {
    let p = Project::new();
    let mut tool = gg_out("grep -rn TODO \"$PWD/$GIT_PREFIX\"", Some(grep_findings()));
    tool["operations"]["out"]["in_each"] = json!("app/");
    let rule = json!({
        "description": SAYS,
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"run": "gg/out"}],
        "tests": {"match": [{"files": {"app/a.txt": "TODO\n"}}]}
    });
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", rule));
    p.file("one/app/a.txt", "TODO\n").file("two/app/b.txt", "TODO\n").file("three/c.txt", "TODO\n");

    let run = p.check();
    assert_eq!(run.finding_paths("t/no-todo"), ["one/app/a.txt", "two/app/b.txt"], "{run:?}");
}

/// Packages with a `mod.toml`, and the rule `t/no-todo` whose whole action, gg's `out`, runs in each project: it writes
/// the directory it runs from to `runs.log` and greps TODO there. `a` is a member of the root's workspace; `tools`,
/// which it does not name, and `old`, which it excludes, are projects of their own.
fn projects_project() -> (Project, std::path::PathBuf) {
    let p = Project::new();
    let log = p.sandbox().join("runs.log");
    let script = format!("cd \"./$GIT_PREFIX\" && pwd >> {} && grep -rn --include=*.txt TODO \"$PWD\"", log.display());
    let mut tool = gg_out(&script, Some(grep_findings()));
    tool["operations"]["out"]["in_each"] = json!("mod.toml");
    let members = json!([
        {"files": "mod.toml", "key": "members"},
        {"files": "mod.toml", "key": "exclude", "exclude": true},
    ]);
    p.pack(
        &Pack::new("t")
            .ecosystem(json!({"workspaces": {"units": ["mod.toml"], "members": members}}))
            .tool("gg", tool)
            .rule(
                "no-todo",
                json!({
                    "description": SAYS,
                    "scope": {"files": ["**/*.cfg"]},
                    "enforce": [{"run": "gg/out", "phase": "codegen", "when_changed": ["**/*.txt"]}],
                    "tests": {"match": [file_case("a.txt", "TODO\n")]}
                }),
            ),
    );
    p.file("mod.toml", "members = [\"a\"]\nexclude = [\"old\"]\n");
    for dir in ["a", "tools", "old"] {
        p.file(&format!("{dir}/mod.toml"), "").file(&format!("{dir}/note.txt"), "x\n");
    }
    p.commit("init");
    (p, log)
}

#[test]
fn s08_72_a_an_operation_in_each_project_runs_once_in_each_and_a_member_is_its_workspaces() {
    let (p, log) = projects_project();

    let run = p.check_all();

    run.success().ran(RULE);
    assert_eq!(runs_from(&p, &log), ["", "old", "tools"], "{run:?}");
}

#[rstest::rstest]
#[case::a_nested_project("tools/note.txt", "tools")]
#[case::one_the_workspace_excludes("old/note.txt", "old")]
#[case::a_member("a/note.txt", "")]
fn s08_72_b_on_a_change_it_runs_in_the_projects_of_the_changed_files(#[case] path: &str, #[case] ran_in: &str) {
    let (p, log) = projects_project();
    p.file(path, "y\n").stage(&[path]);

    let run = p.check_changed();

    run.success().ran(RULE);
    assert_eq!(runs_from(&p, &log), [ran_in], "{run:?}");
}

// ----- rule runs -----

#[test]
fn s08_27_a_rule_run_that_is_not_due_says_nothing() {
    let p = grep_project(&[("lint", shell_rule("lint", CLEAN_SHELL))]);
    p.file("app.txt", "x\n").file("README.md", "r\n").commit("init");
    p.file("README.md", "r2\n").stage(&["README.md"]);

    let run = p.check_changed();

    run.success();
    run.not_ran("t/lint");
    assert!(!run.notes().iter().any(|n| n["about"] == "t/lint"), "{run:?}");
}

#[test]
fn s08_28_the_full_report_says_a_base_relative_rule_is_not_applicable() {
    let p = one_rule(json!({
        "description": SAYS,
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"grep": "TODO", "mode": "no-decrease"}],
        "tests": {
            "match": [{"head": {"a.txt": "TODO\nTODO\n"}, "files": {"a.txt": "TODO\n"}}],
            "no_match": [{"head": {"a.txt": "TODO\n"}, "files": {"a.txt": "TODO\nTODO\n"}}]
        }
    }));
    p.file("app.txt", "x\n");

    let run = p.check_all();

    assert_one_note(
        &run,
        "not-applicable",
        RULE,
        "not applicable to the whole project: it holds what a change does, against what was there before",
    );
}

/// A check that reads only what a change does is one of these by itself: its rule says nothing of it.
#[test]
fn s08_28_b_a_check_of_the_change_alone_is_not_applicable_to_the_whole_project() {
    let p = Project::new();
    p.pack(&deps_ecosystem(json!({})));
    let rule = |enforce: Value| {
        json!({
            "description": "What the change adds.",
            "scope": {"files": ["**/*.toml"]},
            "enforce": enforce,
            "tests": {"match": [{"head": {"deps.lock": ""}, "files": {"deps.toml": "deps = [\"left-pad\"]\n"}}]},
        })
    };
    p.pack(&Pack::new("t").rule(
        "locked",
        rule(json!([{"run": "forge/lock-updated", "with": {"ecosystem": "acmedeps"}, "phase": "lint"}])),
    ));
    p.file("deps.toml", "deps = []\n").file("deps.lock", "").file("package.json", "{\"name\": \"a\"}\n");
    p.file("pyproject.toml", "[project]\nname = \"a\"\nversion = \"0\"\ndependencies = []\n");
    p.file("README.md", "x\n").file("tsconfig.json", "{}\n");

    let run = p.check_all();

    let notes = of_kind(&run.notes(), "not-applicable");
    let named = |rule: &str| notes.iter().any(|n| n.to_string().contains(rule));
    for rule in [
        "t/locked",
        "supply-chain/new-npm-dep-exists",
        "supply-chain/new-pypi-dep-exists",
        "typescript/lockfile-updated",
    ] {
        assert!(named(rule), "{rule} reads only a change: {notes:#?}");
        run.not_ran(rule);
    }
}

#[test]
fn s08_29_a_rule_run_of_an_unavailable_tool_is_skipped_not_failed() {
    let p = Project::new();
    let tool = unavailable();
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "lint")));
    p.file("app.txt", "TODO\n");

    let run = p.check_all();

    run.success();
    run.not_ran(RULE);
    assert!(run.notes().iter().any(|n| n["about"] == RULE), "{run:?}");
}

#[test]
fn s08_30_a_run_with_only_warnings_passes_with_its_note() {
    let p = Project::new();
    // no `exits`: any status but 0 is its failure (06.80), so what it says at 0 only warns
    let tool = gg_out("printf 'app.txt:1: style\\n'", Some(json!({"gnu": true})));
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "out")));
    let run = p.check_edit("app.txt", "x\n", "y\n");

    run.success();
    // it ran and passed: nothing is missing here (11.6)
    assert_one_note(&run, "not-applicable", RULE, "ok: only warnings");
}

#[test]
fn s08_31_a_run_past_its_timeout_is_stopped_and_is_a_finding() {
    let mut rule = shell_rule("lint", "echo started; sleep 30");
    rule["enforce"][0]["timeout"] = json!("1s");
    let p = one_rule(rule);
    p.file("app.txt", "x\n");

    let run = p.check_all();

    run.exit(1);
    let message = run.finding_messages(RULE).remove(0);
    assert!(
        message.starts_with(
            "timed out after 1s and was stopped (a hung test, or a service that never answers?); its output until then:"
        ) && message.contains("started"),
        "{run:?}"
    );
}

#[test]
fn s08_31_b_a_tools_output_until_its_timeout_is_said() {
    let p = Project::new();
    let mut rule = run_rule("gg", "out");
    rule["enforce"][0]["timeout"] = json!("1s");
    p.pack(&Pack::new("t").tool("gg", gg_out("printf '....F'; sleep 30", None)).rule("no-todo", rule));
    p.file("app.txt", "x\n");

    let run = p.check_all();

    let message = run.exit(1).finding_messages(RULE).remove(0);
    assert!(message.starts_with("timed out after 1s") && message.contains("....F"), "{message}");
}

#[test]
fn s08_55_b_a_run_past_its_time_can_stop_what_it_started() {
    // what a test program does with the services it started, outside its process group (a container)
    let mut rule = shell_rule("lint", "trap 'echo stopped > stopped.txt; exit 130' INT; sleep 30 & wait");
    rule["enforce"][0]["timeout"] = json!("1s");
    let p = one_rule(rule);
    p.file("app.txt", "x\n").file(".gitignore", "stopped.txt\n");

    p.check_all().exit(1);

    p.assert_file_has("stopped.txt", "stopped");
}

#[test]
fn s08_55_what_a_stopped_action_started_is_stopped_with_it() {
    let p = Project::new();
    let sleeper = p.sleeper();
    // the action's own child, in the background: only stopping the whole group reaches it
    let mut rule =
        shell_rule("lint", &format!("({}) & sleep 300", sleeper.action.replace("$$", "$(exec sh -c 'echo $PPID')")));
    rule["enforce"][0]["timeout"] = json!("3s");
    p.pack(&Pack::new("t").rule("no-todo", rule));
    p.file("app.txt", "x\n");

    let run = p.check_all();

    assert!(run.finding_messages(RULE)[0].starts_with("timed out after 3s and was stopped"), "{run:?}");
    sleeper.assert_stopped();
}

#[test]
fn s08_32_skipped_rules_are_not_counted_as_checked() {
    let p = Project::new();
    let tool = unavailable();
    p.pack(
        &Pack::new("t")
            .tool("gg", tool)
            .rule("no-todo", run_rule("gg", "lint"))
            .rule("fine", shell_rule("lint", CLEAN_SHELL)),
    );
    p.file("app.txt", "x\n");

    let run = p.forge(["check", "--all"]);

    // The bundled packs active here run too: the line is read for pack `t`'s two rules.
    run.success();
    let ran = run.stdout.lines().find(|l| l.starts_with("Ran: ")).unwrap_or_default();
    assert!(ran.contains("t/fine") && !ran.contains(RULE), "{run:?}");
}

#[test]
fn s08_33_a_broken_action_is_a_forge_failure_note_and_never_fails_the_run() {
    let p = one_rule(shell_rule("lint", &or_broken("echo broken >&2; exit 3")));
    p.file("app.txt", "x\n");

    let run = p.check_all();

    run.success();
    assert!(!note_texts(&run, "forge-failure").is_empty(), "{run:?}");
}

// ----- writes and fixes -----

#[test]
fn s08_34_after_an_edit_a_formatters_change_stays() {
    let p = one_rule(files_rule("format", FORMATTER));
    p.file("app.txt", "x\n").commit("init");
    let s = turn(&p);

    s.write_through("app.txt", "unformatted\n");

    p.assert_file_eq("app.txt", "formatted\n");
}

#[test]
fn s08_6_l_an_edit_run_leaves_the_type_check_to_the_asynchronous_check() {
    let p = one_rule(shell_rule("typecheck", "echo 'app.txt:1: TYPEBROKEN'; exit 1"));
    p.file("app.txt", "x\n").commit("init");
    let s = turn(&p);

    let cycle = s.write_through("app.txt", "y\n");
    p.stage(&["app.txt"]);
    let commit = p.check_changed();

    cycle.batch.context_lacks("TYPEBROKEN");
    commit.exit(1).ran(RULE);
}

#[test]
fn s08_35_the_commit_check_restores_a_rewritten_file_and_reports_it() {
    let p = one_rule(files_rule("format", FORMATTER));
    let run = p.check_edit("app.txt", "x\n", "unformatted\n");

    run.exit(1);
    p.assert_file_eq("app.txt", "unformatted\n");
    let f = &run.findings_of(RULE)[0];
    assert_eq!(f["path"], "app.txt", "{run:?}");
    let message = f["message"].as_str().unwrap_or_default();
    assert!(
        message.starts_with("This file is not as its formatter or fixer writes it: run `")
            && message.ends_with("`, then add it and commit again."),
        "{run:?}"
    );
}

#[test]
fn s08_36_the_commit_check_judges_staged_content_and_keeps_unstaged_edits() {
    let p = grep_project(&[]);
    p.file("app.txt", "x\n").commit("init");
    p.file("app.txt", "y\n").stage(&["app.txt"]);
    p.file("app.txt", "y\nTODO unstaged\n");

    let run = p.check_changed();

    run.success().no_finding(RULE);
    p.assert_file_eq("app.txt", "y\nTODO unstaged\n").assert_absent(".git/forge-unstaged.patch");
}

#[test]
fn s08_37_a_patch_left_by_an_earlier_run_stops_the_commit_check() {
    let p = grep_project(&[]);
    p.file("app.txt", "x\n").commit("init");
    p.file("app.txt", "y\n").stage(&["app.txt"]);
    p.file(".git/forge-unstaged.patch", "diff --git a/app.txt b/app.txt\n");

    let run = p.forge(["check", "--changed"]);

    run.exit(2);
    assert!(run.output().contains("git apply .git/forge-unstaged.patch"), "{run:?}");
}

#[test]
fn s08_37_b_in_a_linked_worktree_the_patch_is_named_where_it_is() {
    let p = grep_project(&[]);
    p.file("app.txt", "x\n").commit("init");
    p.git(["worktree", "add", "-q", "../linked"]);
    let linked = p.sandbox().join("linked");
    fs::write(linked.join("app.txt"), "y\n").expect("an edit");
    let patch = p.git(["-C", "../linked", "rev-parse", "--path-format=absolute", "--git-path", "forge-unstaged.patch"]);
    fs::write(patch.trim(), "diff --git a/app.txt b/app.txt\n").expect("a patch");

    let run = p.forge_cmd().args(["check", "--changed"]).in_dir(&linked).run();

    run.exit(2);
    assert!(run.output().contains(&format!("git apply {}", patch.trim())), "{run:?}");
}

#[rstest::rstest]
fn s08_38_an_interrupt_stops_the_actions_puts_the_edits_back_and_ends_not_run(
    #[values(forge_tests::Signal::INT, forge_tests::Signal::HUP, forge_tests::Signal::TERM)]
    signal: forge_tests::Signal,
) {
    let p = Project::new();
    let sleeper = p.sleeper();
    p.pack(&Pack::new("t").rule("slow", shell_rule("lint", &or_broken(&sleeper.action))));
    p.file("app.txt", "x\n").commit("init");
    p.file("app.txt", "y\n").stage(&["app.txt"]);
    p.file("app.txt", "y\nunstaged\n");

    let mut running = p.forge_cmd().args(["check", "--changed", "--json"]).spawn();
    running.wait_for_file(&sleeper.started, 120).signal(signal);
    let run = running.finish_within(std::time::Duration::from_secs(60));

    run.exit(2);
    assert!(run.stdout.trim().is_empty() || run.json()["status"] == "not-run", "{signal:?}: {run:?}");
    p.assert_file_eq("app.txt", "y\nunstaged\n").assert_absent(".git/forge-unstaged.patch");
    sleeper.assert_stopped();
}

#[test]
fn s08_67_c_a_run_with_no_files_action_drops_the_findings_of_the_units_that_run_apart() {
    let (p, log) = units_project(&["pkgs/a", "pkgs/b"], false);

    let run = p.check_all();

    // the root runs the whole action over the tree; each member runs its own: their notes are theirs, once each
    assert_eq!(runs_from(&p, &log), vec![String::new(), "pkgs/a".to_owned(), "pkgs/b".to_owned()], "{run:?}");
    let at = |path: &str| run.findings_of(RULE).iter().filter(|f| f["path"] == path).count();
    assert_eq!((at("note.txt"), run.findings_of(RULE).len()), (1, 3), "{run:?}");
}

#[test]
fn s08_38_b_an_interrupted_full_report_stops_its_actions_and_ends_not_run() {
    let p = Project::new();
    let sleeper = p.sleeper();
    p.pack(&Pack::new("t").rule("slow", shell_rule("lint", &or_broken(&sleeper.action))));
    p.file("app.txt", "x\n").commit("init");

    let mut running = p.forge_cmd().args(["check", "--all", "--json"]).spawn();
    running.wait_for_file(&sleeper.started, 120).signal(forge_tests::Signal::INT);
    let run = running.finish_within(std::time::Duration::from_secs(60));

    run.exit(2);
    assert!(run.stdout.trim().is_empty() || run.json()["status"] == "not-run", "{run:?}");
    sleeper.assert_stopped();
}

#[test]
fn s08_68_a_forge_killed_outright_still_stops_the_process_groups_it_started() {
    let p = Project::new();
    let sleeper = p.sleeper();
    p.pack(&Pack::new("t").rule("slow", shell_rule("lint", &or_broken(&sleeper.action))));
    p.file("app.txt", "x\n").commit("init");

    let mut running = p.forge_cmd().args(["check", "--all", "--json"]).spawn();
    running.wait_for_file(&sleeper.started, 120).signal(forge_tests::Signal::KILL);
    assert!(running.exited_within(std::time::Duration::from_secs(10)), "Forge outlived SIGKILL");

    sleeper.assert_stopped();
}

#[test]
fn s08_39_after_an_edit_a_fix_applies_before_the_lint_step() {
    let p = Project::new();
    let mut rule = run_rule("gg", "lint");
    rule["fix"] = json!({"shell": r#"for f in {files}; do printf 'clean\n' > "$f"; done"#});
    p.pack(&Pack::new("t").tool("gg", gg()).rule("no-todo", rule));
    p.file("app.txt", "x\n").commit("init");
    let s = turn(&p);

    let cycle = s.write_through("app.txt", "TODO\n");

    p.assert_file_eq("app.txt", "clean\n");
    cycle.batch.context_lacks("app.txt:1");
}

// ----- attribution -----

#[test]
fn s08_41_a_pattern_match_anywhere_in_a_changed_file_counts() {
    let p = grep_project(&[]);
    let run = p.check_edit("app.txt", "TODO old\n", "TODO old\nnew line\n");

    assert_eq!(finding_tuples(&run, RULE), vec![("app.txt".to_string(), 1, SAYS.to_string())], "{run:?}");
}

#[test]
fn s08_42_a_lint_diagnostic_anywhere_in_a_changed_file_counts() {
    let p = gg_project();
    let run = p.check_edit("app.txt", "TODO old\n", "TODO old\nnew line\n");

    run.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s08_43_diagnostics_only_in_unchanged_files_are_compared_with_a_base_run() {
    // A lint whose one diagnostic is always about old.txt, which the change leaves alone.
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .tool("gg", gg_out("printf 'old.txt:1:TODO old\\n'", Some(out_findings())))
            .rule("no-todo", run_rule("gg", "out")),
    );
    p.file("old.txt", "TODO old\n").file("new.txt", "x\n").commit("init");
    p.file("new.txt", "y\n").stage(&["new.txt"]);

    let run = p.check_changed();

    run.success().no_finding(RULE);
    assert!(
        run.notes().iter().any(|n| n["text"]
            .as_str()
            .is_some_and(|t| t.starts_with("ok for this change: what it reports was already there at "))),
        "{run:?}"
    );
}

/// The commit check of a one-line change to `new.txt`, where the lint `t/no-todo` (extra items from `extra`) prints
/// `old.txt:1:<word>`: `there` in a directory where the shell test `at_base` holds, else `here`. What it reports is in
/// an unchanged file, so it runs again on the base tree (08.43): it counts when that run printed the other word.
fn compared_where(at_base: &str, extra: impl FnOnce(Pack) -> Pack, setup: impl FnOnce(&Project)) -> forge_tests::Run {
    let p = Project::new();
    let script = format!("if [ {at_base} ]; then echo old.txt:1:there; else echo old.txt:1:here; fi #");
    let pack = Pack::new("t").tool("gg", gg_out(&script, Some(out_findings()))).rule("no-todo", run_rule("gg", "out"));
    p.pack(&extra(pack));
    setup(&p);
    p.file("old.txt", "old\n").file("new.txt", "x\n").commit("init");
    p.file("new.txt", "y\n").stage(&["new.txt"]);
    p.check_changed()
}

#[test]
fn s08_43_b_a_run_at_the_base_stopped_at_its_timeout_is_no_comparison() {
    // the lint ends on the tree, where the kit's cache is, and hangs on the base tree, which leaves it out (08.44)
    let p = Project::new();
    let cache = json!({"description": "The kit's cache.", "files": [".kitcache"], "marks": ["tool_cache"]});
    let script = "if [ ! -e .kitcache/state ]; then exec sleep 30; fi; echo old.txt:1:old #";
    let mut rule = run_rule("gg", "out");
    rule["enforce"][0]["timeout"] = json!("2s");
    let tool = gg_out(script, Some(out_findings()));
    p.pack(&Pack::new("t").role("kit-cache", cache).tool("gg", tool).rule("no-todo", rule));
    p.file(".gitignore", ".kitcache/\n").file(".kitcache/state", "warm\n");
    p.file("old.txt", "old\n").file("new.txt", "x\n").commit("init");
    p.file("new.txt", "y\n").stage(&["new.txt"]);

    let run = p.check_changed();

    run.exit(1).has_finding_at(RULE, "old.txt");
    let notes = note_texts(&run, "forge-failure");
    assert!(notes.iter().any(|n| n.contains("the run there did not finish in time; all of it counts")), "{notes:#?}");
}

#[test]
fn s08_44_a_the_base_tree_leaves_out_tool_caches_and_copies_other_ignored_files() {
    let ignored = |p: &Project| {
        p.file(".gitignore", ".kitcache/\n").file(".kitcache/state", "warm\n");
    };
    let cache = json!({"description": "The kit's cache.", "files": [".kitcache"], "marks": ["tool_cache"]});

    let left_out = compared_where("! -e .kitcache/state", |t| t.role("kit-cache", cache), ignored);
    let copied = compared_where("! -e .kitcache/state", |t| t, ignored);

    left_out.exit(1).has_finding(RULE);
    copied.success().no_finding(RULE);
}

#[test]
fn s08_44_b_a_repository_environment_is_linked_or_rebuilt_from_its_packages() {
    let env = |p: &Project| {
        p.file(".gitignore", "kit/\n").file("kit/tool/lib.txt", "a package\n").file("kit.lock", "");
    };
    // the ecosystem asks no mark of an environment, so its manager finds `kit`; python's code would not take it for a virtualenv
    let ecosystem = |code: Option<&str>| {
        let mut kiteco = json!({"manager": "kit.pm", "environment": {"bin": "bin"}});
        if let Some(code) = code {
            kiteco["code"] = json!(code);
        }
        json!({
            "ecosystems": {"kiteco": kiteco},
            "facts": {"kit.pm": "none"},
            "signals": {"kit.pm": [{"rank": 10, "value": "kitpm", "when": {"files": ["kit.lock"]}}]},
            "managers": {"kitpm": {
                "ecosystem": "kiteco",
                "says": "This project uses kitpm.",
                "environment": {"find": [{"dir": "kit"}]},
            }},
        })
    };

    // python's code readies a linked environment, so it is linked whole; without such code it is rebuilt
    let linked = compared_where("-L kit", |t| t.ecosystem(ecosystem(Some("python"))), env);
    let rebuilt = compared_where("-L kit/tool -a ! -L kit", |t| t.ecosystem(ecosystem(None)), env);
    let no_environment = compared_where("-L kit -o -L kit/tool", |t| t, env);

    linked.exit(1).has_finding(RULE);
    rebuilt.exit(1).has_finding(RULE);
    no_environment.success().no_finding(RULE);
}

#[test]
fn s08_44_c_without_a_base_tree_all_of_it_counts_with_a_note() {
    let run = compared_where(
        "-e .",
        |t| t,
        |p| {
            p.file(".gitignore", "/huge.bin\n");
            // past what a copy takes; sparse, so it takes no room
            let huge = fs::File::create(p.path("huge.bin")).expect("huge.bin");
            huge.set_len(300 << 20).expect("huge.bin's length");
        },
    );

    run.exit(1).has_finding(RULE);
    let notes = note_texts(&run, "forge-failure");
    assert!(
        notes.iter().any(|n| n.starts_with("could not be compared with HEAD (")
            && n.ends_with(
                "): the files git ignores here (307200 KiB, huge.bin among them) are too large to copy; all of it counts"
            )),
        "{notes:#?}"
    );
}

#[test]
fn s08_45_an_unresolved_import_of_a_declared_dependency_is_the_machines_state() {
    let p = Project::new();
    p.pack(&Pack::new("t").rule("types", ty_rule()));
    // A distribution no machine has installed (a system Python may well have `requests`).
    // Nor has one opencv-contrib-python, whose module is not its name.
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0\"\ndependencies = [\"forge-absent-dist\", \"opencv-contrib-python\"]\n",
    );
    p.file("app.py", "x = 1\n").commit("init");
    // The import is used, so the bundled python pack's lint (F401) passes and the commit run reaches typecheck.
    p.file("app.py", "import cv2\nimport forge_absent_dist\n\nx = forge_absent_dist.get(cv2)\n").stage(&["app.py"]);

    let run = p.check_changed();

    run.success().no_finding("t/types");
    assert!(
        note_texts(&run, "machine").iter().any(|t| t.starts_with(
            "dependencies are not installed in the environment Forge type-checks with: forge-absent-dist (forge_absent_dist), opencv-contrib-python (cv2)"
        )),
        "{run:?}"
    );
}

#[test]
fn s08_45_b_mypys_missing_module_is_the_machines_state_and_its_missing_stubs_are_not() {
    let p = Project::new();
    let mut rule = ty_rule();
    rule["enforce"][0]["run"] = json!("mypy/typecheck");
    p.pack(&Pack::new("t").rule("types", rule));
    // declared and installed nowhere; mypy knows PyYAML has stubs to add, installed or not
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0\"\ndependencies = [\"forge-absent-dist\", \"pyyaml\"]\n",
    );
    p.file("absent.py", "import forge_absent_dist\n\nx = forge_absent_dist\n");
    p.file("undeclared.py", "import forge_undeclared\n\nx = forge_undeclared\n");
    p.file("stubs.py", "import yaml\n\nx = yaml\n").commit("init");

    let run = p.check_all();

    let mut found: Vec<String> = finding_tuples(&run, "t/types").into_iter().map(|(file, _, _)| file).collect();
    found.sort();
    assert_eq!(found, ["stubs.py", "undeclared.py"], "{run:?}");
    assert!(
        note_texts(&run, "machine").iter().any(|t| t.starts_with(
            "dependencies are not installed in the environment Forge type-checks with: forge-absent-dist (forge_absent_dist);"
        )),
        "{run:?}"
    );
}

#[test]
fn s08_46_an_unattributed_failure_counts_whatever_the_base_had() {
    let p = one_rule(shell_rule("test", "echo always broken; exit 1"));
    let run = p.check_edit("a.txt", "a\n", "a2\n");

    run.exit(1).has_finding(RULE);
}

#[test]
fn s08_47_an_empty_failing_output_reads_it_printed_nothing() {
    let p = one_rule(shell_rule("test", "exit 1"));
    let run = p.check_edit("a.txt", "a\n", "a2\n");

    run.exit(1);
    let message = run.finding_messages(RULE).remove(0);
    assert!(message.contains("(it printed nothing)"), "{run:?}");
}

#[test]
fn s08_49_in_the_full_report_every_candidate_counts() {
    let p = grep_project(&[]);
    p.file("app.txt", "TODO\n").commit("init");

    let run = p.check_all();

    run.exit(1).has_finding_at(RULE, "app.txt");
}

// ----- disposition -----

#[test]
fn s08_50_a_candidate_out_of_its_rules_scope_is_dropped() {
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .tool("gg", gg_out("printf 'app.md:1:out of scope\\napp.txt:1:in scope\\n'", Some(out_findings())))
            .rule("no-todo", run_rule("gg", "out")),
    );
    p.file("app.txt", "x\n").file("app.md", "x\n");

    let run = p.check_all();

    assert_eq!(finding_tuples(&run, RULE), vec![("app.txt".to_string(), 1, "in scope".to_string())], "{run:?}");
}

#[test]
fn s08_50_d_what_a_run_finds_twice_at_a_place_is_said_once() {
    let script = "printf 'app.txt:1:found\\napp.txt:1:found\\napp.txt:1:another\\napp.txt:2:found\\n'";
    let p = Project::new();
    p.pack(&Pack::new("t").tool("gg", gg_out(script, Some(out_findings()))).rule("no-todo", run_rule("gg", "out")));
    p.file("app.txt", "x\ny\n");

    let run = p.check_all();

    let at = |line, message: &str| ("app.txt".to_string(), line, message.to_string());
    assert_eq!(finding_tuples(&run, RULE), [at(1, "found"), at(1, "another"), at(2, "found")], "{run:?}");
}

#[test]
fn s08_50_c_a_candidate_in_a_unit_where_its_rule_is_not_active_is_dropped() {
    // the rule runs in api, the one unit holding flag.txt, and names a file of web too
    let mut rule = shell_rule(
        "lint",
        "for f in api web; do echo \"../$f/note.txt:1 found\"; done; echo '/elsewhere/x.txt:1 found'; exit 1",
    );
    rule["when"] = json!({"files": ["flag.txt"]});
    let p = one_rule(rule);
    for unit in ["api", "web"] {
        p.file(&format!("{unit}/pyproject.toml"), &pyproject(unit)).file(&format!("{unit}/note.txt"), "x\n");
    }
    p.file("api/flag.txt", "on\n");

    let run = p.check_all();

    // one outside the repository is of no unit: the rule's wherever it is active (04.8)
    assert_eq!(run.finding_paths(RULE), ["/elsewhere/x.txt", "api/note.txt"], "{run:?}");
}

#[test]
fn s08_51_past_the_cap_the_last_finding_carries_the_count() {
    let p = grep_project(&[]);
    let run = p.check_edit("app.txt", "x\n", &"TODO\n".repeat(20));

    let messages = run.finding_messages(RULE);
    assert_eq!(messages.len(), 15, "{run:?}");
    assert!(messages[14].ends_with("... and 5 more"), "{run:?}");
}

#[test]
fn s08_52_advice_is_shown_once_per_turn() {
    let p = one_rule(grep_with_severity("advice"));
    p.file("app.txt", "x\n").commit("init");
    let s = turn(&p);

    let first = s.write_through("a.txt", "TODO\n");
    let second = s.write_through("b.txt", "TODO\n");

    first.batch.has_context(&format!("Advice: {SAYS}"));
    second.batch.context_lacks(SAYS);
}

/// The status; the exit code it gives is 08.62's.
#[test]
fn s08_53_the_run_status_follows_the_settled_candidates() {
    let failing = grep_project(&[]);
    failing.file("app.txt", "TODO\n");
    let advice = one_rule(grep_with_severity("advice"));
    advice.file("app.txt", "TODO\n");
    let clean = grep_project(&[]);
    clean.file("app.txt", "x\n");

    assert_eq!(failing.check_all().json()["status"], "fail");
    assert_eq!(advice.check_all().json()["status"], "pass");
    assert_eq!(clean.check_all().json()["status"], "pass");
}

// ----- exit code and scratch directory -----

#[test]
fn s08_62_the_exit_code_follows_the_run_status() {
    let pass = grep_project(&[]);
    pass.file("app.txt", "x\n");
    let fail = grep_project(&[]);
    fail.file("app.txt", "TODO\n");
    let not_run = Project::without_git();
    not_run.pack(&Pack::new("t").rule("no-todo", grep_rule("TODO")));

    pass.check_all().exit(0);
    fail.check_all().exit(1);
    not_run.check_all().exit(2);
}

#[test]
fn s08_63_each_run_has_a_scratch_directory_removed_when_it_ends() {
    let p = one_rule(shell_rule(
        "lint",
        &or_broken(
            r#"printf '%s' {scratch} > "$HOME/run-tmp"; test -d {scratch} && ls {scratch} | grep . ; touch {scratch}/left"#,
        ),
    ));
    p.file("app.txt", "x\n");

    let run = p.check_all();

    run.success();
    let tmp =
        std::path::PathBuf::from(fs::read_to_string(p.home().join("run-tmp")).expect("the action wrote {scratch}"));
    assert!(tmp.starts_with(p.repo_state().join("runs")), "{}", tmp.display());
    assert!(!tmp.exists(), "{} is removed", tmp.display());
}

#[test]
fn s08_66_a_check_runs_only_at_the_triggers_its_entry_names() {
    // the check of `typescript/snapshot-stale` names the turn's end alone
    let p = Project::new();
    let test = "import { span } from \"./format.ts\";\n\nit(\"a\", () => {\n  expect(span()).toMatchSnapshot();\n});\n";
    p.file("tsconfig.json", "{}\n").file("src/format.test.ts", test);
    p.file("package.json", "{\"name\": \"a\", \"devDependencies\": {\"jest\": \"30.0.0\"}}\n");
    p.file("src/format.ts", "export function span() {\n  return {};\n}\n").commit("init");
    let s = turn(&p);
    p.file("src/format.ts", "export function span() {\n  return { kind: \"llm\" };\n}\n").stage(&["src/format.ts"]);

    let commit = p.check_changed();
    let stop = s.stop();

    assert_eq!(commit.findings_of("typescript/snapshot-stale"), Vec::<Value>::new(), "{commit:?}");
    assert!(stop.run.output().contains("its snapshots did not"), "the turn's end does not call it: {stop:?}");
}
