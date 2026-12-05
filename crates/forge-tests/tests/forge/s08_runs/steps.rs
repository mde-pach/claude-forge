//! s08_runs: steps.

#[allow(unused_imports)]
use super::*;
#[allow(unused_imports)]
use crate::s06_tools::support::*;
#[allow(unused_imports)]
use forge_tests::{Pack, Project, Value, json};

// ----- steps and phases -----

#[test]
fn s08_19_a_blocking_pattern_stops_the_commit_check_before_the_phases() {
    let p = grep_project(&[("lint", shell_rule("lint", CLEAN_SHELL))]);
    p.file("app.txt", "x\n").commit("init");
    p.file("app.txt", "TODO\n").stage(&["app.txt"]);

    let run = check_changed(&p);

    run.exit(1).has_finding(RULE);
    assert_not_ran(&run, "t/lint");
}

#[test]
fn s08_20_advice_never_ends_a_step() {
    let p = Project::new();
    let tool = gg_out(
        "printf 'app.txt:1:warning:style\\n'",
        Some(json!({
            "files": "none",
            "lines": [{"pattern": "^(?P<path>[^:]+):(?P<line>[0-9]+):(?P<level>[a-z]+):(?P<message>.*)$"}],
            "severity": {"field": "level", "error": ["error"], "advice": ["warning"]}
        })),
    );
    p.pack(
        &Pack::new("t")
            .tool("gg", tool)
            .rule("no-todo", run_rule("gg", "out"))
            .rule("tests", shell_rule("test", CLEAN_SHELL)),
    );
    p.file("app.txt", "x\n").commit("init");
    p.file("app.txt", "y\n").stage(&["app.txt"]);

    let run = check_changed(&p);

    run.success().ran("t/tests");
}

#[test]
fn s08_22_a_run_is_due_for_a_changed_file_in_scope_or_when_changed() {
    let plain = grep_project(&[("lint", shell_rule("lint", CLEAN_SHELL))]);
    plain
        .file("app.txt", "x\n")
        .file("README.md", "r\n")
        .commit("init");
    plain.file("README.md", "r2\n").stage(&["README.md"]);
    let mut watched = shell_rule("lint", CLEAN_SHELL);
    watched["enforce"][0]["run"]["when_changed"] = json!(["README.md"]);
    let with = grep_project(&[("lint", watched)]);
    with.file("app.txt", "x\n")
        .file("README.md", "r\n")
        .commit("init");
    with.file("README.md", "r2\n").stage(&["README.md"]);

    let not_due = check_changed(&plain);
    let due = check_changed(&with);

    assert_not_ran(&not_due, "t/lint");
    due.ran("t/lint");
}

#[test]
fn s08_23_a_files_action_gets_the_changed_files_in_scope() {
    let p = one_rule(files_rule(
        "lint",
        r#"for f in {files}; do echo "$f:1 judged"; done; exit 1"#,
    ));
    p.file("a.txt", "a\n")
        .file("b.txt", "b\n")
        .file("c.md", "c\n")
        .commit("init");
    p.file("a.txt", "a2\n").file("c.md", "c2\n").stage_all();

    let run = check_changed(&p);

    let paths: Vec<String> = finding_tuples(&run, RULE)
        .into_iter()
        .map(|f| f.0)
        .collect();
    assert_eq!(paths, vec!["a.txt"], "{run:?}");
}

#[test]
fn s08_24_a_a_failing_test_phase_has_its_header() {
    let p = one_rule(shell_rule("test", "echo boom; exit 1"));
    p.file("a.txt", "a\n").commit("init");
    p.file("a.txt", "a2\n").stage(&["a.txt"]);

    let run = check_changed(&p);

    run.exit(1);
    let message = run.findings_of(RULE)[0]["message"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(
        message.starts_with("Tests failed:") && message.contains("boom"),
        "{run:?}"
    );
}

#[test]
fn s08_24_b_a_failing_codegen_phase_has_its_header() {
    let p = one_rule(shell_rule("codegen", "echo stale; exit 1"));
    p.file("a.txt", "a\n").commit("init");
    p.file("a.txt", "a2\n").stage(&["a.txt"]);

    let run = check_changed(&p);

    run.exit(1);
    let message = run.findings_of(RULE)[0]["message"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(
        message.starts_with("The generated code is not up to date:"),
        "{run:?}"
    );
}

#[test]
fn s08_25_a_rule_runs_in_each_unit_and_its_paths_are_repository_relative() {
    let p = one_rule(json!({
        "description": "Each unit has its note.",
        "enforce": [{"run": {"phase": "lint", "whole": {"shell": "echo \"note.txt:1 found\"; exit 1"}}}],
        "tests": {"match": [file_case("note.txt", "x\n")]}
    }));
    p.file(
        "pyproject.toml",
        "[project]\nname = \"root\"\nversion = \"0\"\n",
    );
    p.file(
        "pkg/pyproject.toml",
        "[project]\nname = \"pkg\"\nversion = \"0\"\n",
    );
    p.file("note.txt", "x\n").file("pkg/note.txt", "x\n");

    let run = check_all(&p);

    run.has_finding_at(RULE, "note.txt")
        .has_finding_at(RULE, "pkg/note.txt");
}

// ----- rule runs -----

#[test]
fn s08_27_a_rule_run_that_is_not_due_says_nothing() {
    let p = grep_project(&[("lint", shell_rule("lint", CLEAN_SHELL))]);
    p.file("app.txt", "x\n")
        .file("README.md", "r\n")
        .commit("init");
    p.file("README.md", "r2\n").stage(&["README.md"]);

    let run = check_changed(&p);

    run.success();
    assert_not_ran(&run, "t/lint");
    assert!(
        !run.notes().iter().any(|n| n["rule"] == "t/lint"),
        "{run:?}"
    );
}

#[test]
fn s08_28_the_full_report_says_a_base_relative_rule_is_not_applicable() {
    let p = one_rule(json!({
        "description": SAYS,
        "scope": {"files": ["**/*.txt"]},
        // `no-decrease`: the full report lists `no-increase` matches as advice (08.6), so it is not the example.
        "enforce": [{"grep": {"pattern": "TODO", "mode": "no-decrease"}}],
        "tests": {
            "match": [{"head": {"a.txt": "TODO\nTODO\n"}, "files": {"a.txt": "TODO\n"}}],
            "no_match": [{"head": {"a.txt": "TODO\n"}, "files": {"a.txt": "TODO\nTODO\n"}}]
        }
    }));
    p.file("app.txt", "x\n");

    let run = check_all(&p);

    assert_one_note(
        &run,
        "not-applicable",
        RULE,
        "not applicable to the whole project: it holds what a change does, against what was there before",
    );
}

#[test]
fn s08_29_a_rule_run_of_an_unavailable_tool_is_skipped_not_failed() {
    let p = Project::new();
    let mut tool = gg();
    tool["source"] = json!(["project"]);
    p.pack(
        &Pack::new("t")
            .tool("gg", tool)
            .rule("no-todo", run_rule("gg", "lint")),
    );
    p.file("app.txt", "TODO\n");

    let run = check_all(&p);

    run.success();
    assert_not_ran(&run, RULE);
    assert!(run.notes().iter().any(|n| n["rule"] == RULE), "{run:?}");
}

#[test]
fn s08_30_a_run_with_only_warnings_passes_with_its_note() {
    let p = Project::new();
    // No reader: 08.30's only-warnings is an action read without one (a reader maps levels itself, 06.79).
    let tool = gg_out("printf 'app.txt:1: style\\n'", None);
    p.pack(
        &Pack::new("t")
            .tool("gg", tool)
            .rule("no-todo", run_rule("gg", "out")),
    );
    p.file("app.txt", "x\n").commit("init");
    p.file("app.txt", "y\n").stage(&["app.txt"]);

    let run = check_changed(&p);

    run.success();
    assert!(
        run.notes().iter().any(|n| n["text"] == "ok: only warnings"),
        "{run:?}"
    );
}

#[test]
fn s08_31_a_run_past_its_timeout_is_stopped_and_is_a_finding() {
    let mut rule = shell_rule("lint", "echo started; sleep 30");
    rule["enforce"][0]["run"]["timeout"] = json!(1);
    let p = one_rule(rule);
    p.file("app.txt", "x\n");

    let run = check_all(&p);

    run.exit(1);
    let message = run.findings_of(RULE)[0]["message"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(
        message.starts_with(
            "timed out after 1s and was stopped (a hung test, or a service that never answers?); its output until then:"
        ) && message.contains("started"),
        "{run:?}"
    );
}

#[test]
fn s08_32_skipped_rules_are_not_counted_as_checked() {
    let p = Project::new();
    let mut tool = gg();
    tool["source"] = json!(["project"]);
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

    let run = check_all(&p);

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
fn s08_35_the_commit_check_restores_a_rewritten_file_and_reports_it() {
    let p = one_rule(files_rule("format", FORMATTER));
    p.file("app.txt", "x\n").commit("init");
    p.file("app.txt", "unformatted\n").stage(&["app.txt"]);

    let run = check_changed(&p);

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

    let run = check_changed(&p);

    run.success().no_finding(RULE);
    p.assert_file_eq("app.txt", "y\nTODO unstaged\n")
        .assert_absent(".git/forge-unstaged.patch");
}

#[test]
fn s08_37_a_patch_left_by_an_earlier_run_stops_the_commit_check() {
    let p = grep_project(&[]);
    p.file("app.txt", "x\n").commit("init");
    p.file("app.txt", "y\n").stage(&["app.txt"]);
    p.file(
        ".git/forge-unstaged.patch",
        "diff --git a/app.txt b/app.txt\n",
    );

    let run = p.forge(["check", "--changed"]);

    run.exit(2);
    assert!(
        out(&run).contains("git apply .git/forge-unstaged.patch"),
        "{run:?}"
    );
}

#[test]
fn s08_38_an_interrupt_stops_the_actions_puts_the_edits_back_and_ends_not_run() {
    use forge_tests::Signal;
    use forge_tests::files::wait_until;
    use forge_tests::process::process_alive;

    for signal in [Signal::Int, Signal::Hup, Signal::Term] {
        let p = Project::new();
        let started = p.sandbox().join("started");
        let writing = p.sandbox().join("started.tmp");
        // The action writes its process id, then becomes a long sleep with that id.
        let action = format!(
            "echo $$ > {w} && mv {w} {s} && exec sleep 300",
            w = writing.display(),
            s = started.display()
        );
        p.pack(&Pack::new("t").rule("slow", shell_rule("lint", &or_broken(&action))));
        p.file("app.txt", "x\n").commit("init");
        p.file("app.txt", "y\n").stage(&["app.txt"]);
        p.file("app.txt", "y\nunstaged\n");

        let mut running = p.forge_cmd().args(["check", "--changed", "--json"]).spawn();
        running.wait_for_file(&started, 120).signal(signal);
        let run = running.finish_within(std::time::Duration::from_secs(60));

        run.exit(2);
        assert!(
            run.stdout.trim().is_empty() || run.json()["status"] == "not-run",
            "SIG{}: {run:?}",
            signal.name()
        );
        p.assert_file_eq("app.txt", "y\nunstaged\n")
            .assert_absent(".git/forge-unstaged.patch");
        let pid: u32 = std::fs::read_to_string(&started)
            .unwrap_or_default()
            .trim()
            .parse()
            .unwrap_or_else(|e| panic!("the action wrote no process id: {e}"));
        assert!(
            wait_until(10, || !process_alive(pid)),
            "SIG{}: the action's process {pid} still runs",
            signal.name()
        );
    }
}

#[test]
fn s08_39_after_an_edit_a_fix_applies_before_the_lint_step() {
    let p = Project::new();
    let mut rule = run_rule("gg", "lint");
    rule["fix"] =
        json!({"apply": {"shell": r#"for f in {files}; do printf 'clean\n' > "$f"; done"#}});
    p.pack(&Pack::new("t").tool("gg", gg()).rule("no-todo", rule));
    p.file("app.txt", "x\n").commit("init");
    let s = turn(&p);

    let cycle = s.write_through("app.txt", "TODO\n");

    p.assert_file_eq("app.txt", "clean\n");
    cycle.batch.context_lacks("app.txt:1");
}

#[test]
fn s08_40_where_fixes_are_not_applied_a_failing_check_is_the_needed_finding() {
    let p = Project::new();
    let mut rule = run_rule("gg", "lint");
    rule["fix"] = json!({
        "check": {"shell": "exit 1"},
        "apply": {"shell": "true"},
        "needed": "the notes need their fix"
    });
    p.pack(&Pack::new("t").tool("gg", gg()).rule("no-todo", rule));
    p.file("app.txt", "x\n").commit("init");
    p.file("app.txt", "TODO\n").stage(&["app.txt"]);

    let run = check_changed(&p);

    run.exit(1);
    let messages: Vec<String> = finding_tuples(&run, RULE)
        .into_iter()
        .map(|f| f.2)
        .collect();
    assert_eq!(
        messages,
        vec!["the notes need their fix: run `true`, then add it and commit again."],
        "{run:?}"
    );
}

// ----- attribution -----

#[test]
fn s08_41_a_pattern_match_anywhere_in_a_changed_file_counts() {
    let p = grep_project(&[]);
    p.file("app.txt", "TODO old\n").commit("init");
    p.file("app.txt", "TODO old\nnew line\n")
        .stage(&["app.txt"]);

    let run = check_changed(&p);

    assert_eq!(
        finding_tuples(&run, RULE),
        vec![("app.txt".to_string(), 1, SAYS.to_string())],
        "{run:?}"
    );
}

#[test]
fn s08_42_a_lint_diagnostic_anywhere_in_a_changed_file_counts() {
    let p = gg_project();
    p.file("app.txt", "TODO old\n").commit("init");
    p.file("app.txt", "TODO old\nnew line\n")
        .stage(&["app.txt"]);

    let run = check_changed(&p);

    run.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s08_43_diagnostics_only_in_unchanged_files_are_compared_with_a_base_run() {
    // A lint whose one diagnostic is always about old.txt, which the change leaves alone.
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .tool("gg", gg_out("printf 'old.txt:1:TODO old\\n'", Some(out_reader())))
            .rule("no-todo", run_rule("gg", "out")),
    );
    p.file("old.txt", "TODO old\n")
        .file("new.txt", "x\n")
        .commit("init");
    p.file("new.txt", "y\n").stage(&["new.txt"]);

    let run = check_changed(&p);

    run.success().no_finding(RULE);
    assert!(
        run.notes().iter().any(|n| n["text"].as_str().is_some_and(
            |t| t.starts_with("ok for this change: what it reports was already there at ")
        )),
        "{run:?}"
    );
}

#[test]
fn s08_45_an_unresolved_import_of_a_declared_dependency_is_the_machines_state() {
    let p = Project::new();
    p.pack(&Pack::new("t").rule(
        "types",
        json!({
            "description": "The code type-checks.",
            "scope": {"files": ["**/*.py"]},
            "enforce": [{"run": {"phase": "typecheck", "whole": {"tool": "ty", "op": "typecheck"}}}],
            "tests": {
                "match": [file_case("app.py", "x: int = \"a\"\n")],
                "no_match": [file_case("app.py", "x: int = 1\n")]
            }
        }),
    ));
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0\"\ndependencies = [\"requests\"]\n",
    );
    p.file("app.py", "x = 1\n").commit("init");
    // `requests` is used, so the bundled python pack's lint (F401) passes and the commit run reaches typecheck.
    p.file("app.py", "import requests\n\nx = requests.get\n")
        .stage(&["app.py"]);

    let run = check_changed(&p);

    run.success().no_finding("t/types");
    assert!(
        note_texts(&run, "machine").iter().any(|t| t.starts_with(
            "dependencies are not installed in the environment Forge type-checks with: requests (requests)"
        )),
        "{run:?}"
    );
}

#[test]
fn s08_46_an_unattributed_failure_counts_whatever_the_base_had() {
    let p = one_rule(shell_rule("test", "echo always broken; exit 1"));
    p.file("a.txt", "a\n").commit("init");
    p.file("a.txt", "a2\n").stage(&["a.txt"]);

    let run = check_changed(&p);

    run.exit(1).has_finding(RULE);
}

#[test]
fn s08_47_an_empty_failing_output_reads_it_printed_nothing() {
    let p = one_rule(shell_rule("test", "exit 1"));
    p.file("a.txt", "a\n").commit("init");
    p.file("a.txt", "a2\n").stage(&["a.txt"]);

    let run = check_changed(&p);

    run.exit(1);
    let message = run.findings_of(RULE)[0]["message"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(message.contains("(it printed nothing)"), "{run:?}");
}

#[test]
fn s08_49_in_the_full_report_every_candidate_counts() {
    let p = grep_project(&[]);
    p.file("app.txt", "TODO\n").commit("init");

    let run = check_all(&p);

    run.exit(1).has_finding_at(RULE, "app.txt");
}

// ----- disposition -----

#[test]
fn s08_50_a_candidate_out_of_its_rules_scope_is_dropped() {
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .tool(
                "gg",
                gg_out(
                    "printf 'app.md:1:out of scope\\napp.txt:1:in scope\\n'",
                    Some(out_reader()),
                ),
            )
            .rule("no-todo", run_rule("gg", "out")),
    );
    p.file("app.txt", "x\n").file("app.md", "x\n");

    let run = check_all(&p);

    assert_eq!(
        finding_tuples(&run, RULE),
        vec![("app.txt".to_string(), 1, "in scope".to_string())],
        "{run:?}"
    );
}

#[test]
fn s08_51_past_the_cap_the_last_finding_carries_the_count() {
    let p = grep_project(&[]);
    p.file("app.txt", "x\n").commit("init");
    p.file("app.txt", &"TODO\n".repeat(20)).stage(&["app.txt"]);

    let run = check_changed(&p);

    let messages: Vec<String> = finding_tuples(&run, RULE)
        .into_iter()
        .map(|f| f.2)
        .collect();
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

#[test]
fn s08_53_the_run_status_follows_the_settled_candidates() {
    let failing = grep_project(&[]);
    failing.file("app.txt", "TODO\n");
    let advice = one_rule(grep_with_severity("advice"));
    advice.file("app.txt", "TODO\n");
    let clean = grep_project(&[]);
    clean.file("app.txt", "x\n");

    assert_eq!(check_all(&failing).json()["status"], "fail");
    assert_eq!(check_all(&advice).json()["status"], "pass");
    assert_eq!(check_all(&clean).json()["status"], "pass");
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

    check_all(&pass).exit(0);
    check_all(&fail).exit(1);
    check_all(&not_run).exit(2);
}

#[test]
fn s08_63_each_run_has_a_scratch_directory_removed_when_it_ends() {
    let p = one_rule(shell_rule(
        "lint",
        &or_broken(r#"printf '%s' "{tmp}" > "$HOME/run-tmp"; test -d "{tmp}""#),
    ));
    p.file("app.txt", "x\n");

    let run = check_all(&p);

    run.success();
    let tmp = std::path::PathBuf::from(
        fs::read_to_string(p.home().join("run-tmp")).expect("the action wrote {tmp}"),
    );
    assert!(
        tmp.starts_with(p.repo_state().join("runs")),
        "{}",
        tmp.display()
    );
    assert!(!tmp.exists(), "{} is removed", tmp.display());
}
