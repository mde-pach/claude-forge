//! s08_runs: change.

#[allow(unused_imports)]
use super::*;
#[allow(unused_imports)]
use crate::s06_tools::support::*;
#[allow(unused_imports)]
use forge_tests::{Pack, Project, Value, json};

// ----- triggers -----

#[test]
fn s08_1_a_two_coverage_options_together_are_refused() {
    let p = grep_project(&[]);
    p.commit("init");

    let run = p.forge(["check", "--changed", "--all"]);

    run.exit(2).stderr_lines_prefixed();
}

#[test]
fn s08_1_b_check_alone_is_the_full_report() {
    let p = grep_project(&[]);
    p.file("app.txt", "TODO\n").commit("init");

    let run = p.forge(["check"]);

    run.exit(1);
    assert!(run.stdout.starts_with("Full report: "), "{run:?}");
}

#[test]
fn s08_2_a_an_edit_before_the_first_prompt_runs_against_head() {
    let p = grep_project(&[]);
    p.file("app.txt", "x\n").commit("init");
    p.forge(["apply", "--yes"]).success();
    let s = p.session();

    let cycle = s.write_through("app.txt", "x\nTODO\n");

    cycle.batch.has_context(&format!("app.txt:2 {SAYS}"));
}

#[test]
fn s08_2_b_stopping_runs_the_turn_end_run() {
    let p = grep_project(&[]);
    p.file("app.txt", "x\n").commit("init");
    let s = turn(&p);
    p.file("app.txt", "x\nTODO\n");

    let stop = s.stop();

    stop.blocks(&format!("app.txt:2 {SAYS}"));
}

#[test]
fn s08_3_a_check_outside_a_git_repository_does_not_run() {
    let p = Project::without_git();
    p.pack(&Pack::new("t").rule("no-todo", grep_rule("TODO")));

    let run = p.forge(["check", "--all", "--json"]);

    run.exit(2);
}

#[test]
fn s08_3_b_check_with_packs_that_do_not_load_does_not_run() {
    let p = Project::new();
    p.pack(&Pack::new("t").rule("no-todo", json!({"description": "No enforcement."})));

    let run = p.forge(["check", "--all", "--json"]);

    run.exit(2);
}

#[test]
fn s08_4_check_needs_no_record() {
    let p = grep_project(&[]);
    p.file("app.txt", "TODO\n");

    let run = check_all(&p);

    p.assert_absent("forge.lock");
    run.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s08_5_a_forge_and_worktree_paths_are_never_judged() {
    let p = grep_project(&[]);
    p.file(".forge/notes.txt", "TODO\n");
    p.file(".claude/worktrees/w/app.txt", "TODO\n");
    p.file("app.txt", "x\n");

    let run = check_all(&p);

    run.success().no_finding(RULE);
}

#[test]
fn s08_5_b_files_of_an_excluded_role_are_never_judged() {
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .role(
                "generated",
                json!({"description": "Generated files.", "files": ["gen/**"], "excluded": true}),
            )
            .rule("no-todo", grep_rule("TODO")),
    );
    p.file("gen/out.txt", "TODO\n");
    p.file("app.txt", "TODO\n");

    let run = check_all(&p);

    let paths: Vec<String> = finding_tuples(&run, RULE)
        .into_iter()
        .map(|f| f.0)
        .collect();
    assert_eq!(paths, vec!["app.txt"], "{run:?}");
}

#[test]
fn s08_5_c_any_file_name_is_taken_as_it_is() {
    let p = grep_project(&[]);
    p.file("odd name.txt", "TODO\n");
    p.file("tab\tname.txt", "TODO\n");

    let run = check_all(&p);

    run.has_finding_at(RULE, "odd name.txt")
        .has_finding_at(RULE, "tab\tname.txt");
}

// ----- the run policy (08.6), one test per cell -----

#[test]
fn s08_6_a_the_commit_check_runs_no_advice_rule() {
    let p = one_rule(grep_with_severity("advice"));
    p.file("app.txt", "x\n").commit("init");
    p.file("app.txt", "x\nTODO\n").stage(&["app.txt"]);

    let run = check_changed(&p);

    run.success().no_finding(RULE);
    assert_not_ran(&run, RULE);
}

#[test]
fn s08_6_b_the_full_report_lists_advice_and_passes() {
    let p = one_rule(grep_with_severity("advice"));
    p.file("app.txt", "TODO\n");

    let run = check_all(&p);

    run.success();
    assert_eq!(run.json()["status"], "pass");
    assert_eq!(run.findings_of(RULE)[0]["severity"], "advice", "{run:?}");
}

#[test]
fn s08_6_c_advice_in_turn_is_an_error_in_the_commit_check() {
    let p = one_rule(grep_with_severity("advice-in-turn"));
    p.file("app.txt", "x\n").commit("init");
    p.file("app.txt", "x\nTODO\n").stage(&["app.txt"]);

    let run = check_changed(&p);

    run.exit(1);
    assert_eq!(run.findings_of(RULE)[0]["severity"], "error", "{run:?}");
}

#[test]
fn s08_6_d_advice_in_turn_is_advice_after_an_edit() {
    let p = one_rule(grep_with_severity("advice-in-turn"));
    p.file("app.txt", "x\n").commit("init");
    let s = turn(&p);

    let cycle = s.write_through("app.txt", "x\nTODO\n");

    cycle
        .batch
        .has_context(&format!("app.txt:2 Advice: {SAYS}"));
}

#[test]
fn s08_6_e_errors_outside_the_repository_become_advice() {
    let p = grep_project(&[]);
    p.file("app.txt", "x\n").commit("init");
    let s = turn(&p);
    let outside = p.sandbox().join("outside/notes.txt");
    fs::create_dir_all(outside.parent().expect("a parent")).expect("outside dir");

    let call = s.write(&outside.display().to_string(), "TODO\n");
    s.pre_tool(&call).not_refused();
    fs::write(&outside, "TODO\n").expect("written");
    s.post_tool(
        &call,
        json!({"type": "create", "filePath": outside.display().to_string()}),
    );
    let batch = s.batch_end(&[&call]);

    batch.has_context(&format!("Advice: {SAYS}"));
}

#[test]
fn s08_6_f_a_scratch_run_judges_only_scratch_rules() {
    let mut scratch = grep_rule("FIXME");
    scratch["description"] = json!("No FIXME in scratch files.");
    scratch["scope"]["scratch"] = json!(true);
    let p = grep_project(&[("scratch-fixme", scratch)]);
    p.file("app.txt", "x\n").commit("init");
    let s = turn(&p);
    let file = p.tmp().join("draft.txt");

    let call = s.write(&file.display().to_string(), "TODO\nFIXME\n");
    s.pre_tool(&call).not_refused();
    fs::write(&file, "TODO\nFIXME\n").expect("written");
    s.post_tool(
        &call,
        json!({"type": "create", "filePath": file.display().to_string()}),
    );
    let batch = s.batch_end(&[&call]);

    batch
        .has_context("No FIXME in scratch files.")
        .context_lacks(SAYS);
}

#[test]
fn s08_6_g_a_pull_request_run_does_not_report_advice() {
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
            .rule("no-todo", run_rule("gg", "out")),
    );
    p.file("README.md", "r\n").commit("init");
    p.branch("feature");
    p.file("app.txt", "x\n").commit("feature");

    let run = p.forge(["check", "--since", "main", "--json"]);

    run.success().no_finding(RULE);
}

#[test]
fn s08_6_h_the_full_report_has_no_cap() {
    let p = grep_project(&[]);
    p.file("app.txt", &"TODO\n".repeat(20));

    let run = check_all(&p);

    assert_eq!(run.findings_of(RULE).len(), 20, "{run:?}");
}

#[test]
fn s08_6_i_advice_in_the_commit_check_is_shown_and_never_blocks() {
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
            .rule("no-todo", run_rule("gg", "out")),
    );
    p.file("app.txt", "x\n").commit("init");
    p.file("app.txt", "y\n").stage(&["app.txt"]);

    let run = check_changed(&p);

    run.success();
    assert_eq!(
        run.json()["status"],
        "pass",
        "advice-only ends as pass\n{run:?}"
    );
    assert_eq!(run.findings_of(RULE)[0]["severity"], "advice", "{run:?}");
}

#[test]
fn s08_6_j_the_full_report_lists_no_increase_matches_as_advice() {
    let p = one_rule(json!({
        "description": SAYS,
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"grep": {"pattern": "TODO", "mode": "no-increase"}}],
        "tests": {
            "match": [{"head": {"a.txt": "TODO\n"}, "files": {"a.txt": "TODO\nTODO\n"}}],
            "no_match": [{"head": {"a.txt": "TODO\n"}, "files": {"a.txt": "TODO\nfine\n"}}]
        }
    }));
    p.file("app.txt", "TODO\n");

    let run = check_all(&p);

    run.success();
    assert_eq!(run.findings_of(RULE)[0]["severity"], "advice", "{run:?}");
}

#[test]
fn s08_6_k_the_commit_check_caps_a_rule_run_at_15() {
    let p = grep_project(&[]);
    p.file("app.txt", "x\n").commit("init");
    p.file("app.txt", &"TODO\n".repeat(20)).stage(&["app.txt"]);

    let run = check_changed(&p);

    assert_eq!(run.findings_of(RULE).len(), 15, "{run:?}");
}

// ----- change and base -----

#[test]
fn s08_7_the_persons_work_before_the_turn_is_not_the_turns_change() {
    let p = grep_project(&[]);
    p.file("app.txt", "x\n").commit("init");
    p.file("app.txt", "x\nTODO mine\n");
    let s = turn(&p);
    s.write_through("other.txt", "clean\n");

    let stop = s.stop();

    stop.not_refused();
    assert!(stop.block_reason().is_none(), "{stop:?}");
}

#[test]
fn s08_8_a_the_commit_check_judges_only_staged_paths() {
    let p = grep_project(&[]);
    p.file("a.txt", "x\n").commit("init");
    p.file("a.txt", "y\n").stage(&["a.txt"]);
    p.file("b.txt", "TODO\n");

    let run = check_changed(&p);

    run.success().no_finding(RULE);
}

#[test]
fn s08_8_b_before_the_first_commit_every_staged_path_is_judged() {
    let p = grep_project(&[]);
    p.file("a.txt", "TODO\n").stage(&["a.txt"]);

    let run = check_changed(&p);

    run.exit(1).has_finding_at(RULE, "a.txt");
}

#[test]
fn s08_9_a_a_reference_without_a_merge_base_does_not_run() {
    let p = grep_project(&[]);
    p.file("a.txt", "x\n").commit("init");
    p.git(["switch", "-q", "--orphan", "other"]);
    p.file("b.txt", "y\n").commit("other root");
    p.git(["switch", "-q", "main"]);

    let run = p.forge(["check", "--since", "other"]);

    run.exit(2);
    assert!(
        out(&run).contains("no merge base for other and HEAD (fetch it: git fetch origin "),
        "{run:?}"
    );
}

#[test]
fn s08_9_b_a_pull_request_change_holds_the_branch_and_untracked_files() {
    let p = grep_project(&[]);
    p.file(".gitignore", "ignored.txt\n");
    p.file("old.txt", "TODO old\n").commit("init");
    p.branch("feature");
    p.file("committed.txt", "TODO\n").commit("feature");
    p.file("untracked.txt", "TODO\n");
    p.file("ignored.txt", "TODO\n");

    let run = p.forge(["check", "--since", "main", "--json"]);

    let mut paths: Vec<String> = finding_tuples(&run, RULE)
        .into_iter()
        .map(|f| f.0)
        .collect();
    paths.sort();
    assert_eq!(paths, vec!["committed.txt", "untracked.txt"], "{run:?}");
}

#[test]
fn s08_10_the_whole_project_is_tracked_and_untracked_files_not_ignored() {
    let p = grep_project(&[]);
    p.file(".gitignore", "ignored.txt\n");
    p.file("tracked.txt", "TODO\n").commit("init");
    p.file("untracked.txt", "TODO\n");
    p.file("ignored.txt", "TODO\n");

    let run = check_all(&p);

    let mut paths: Vec<String> = finding_tuples(&run, RULE)
        .into_iter()
        .map(|f| f.0)
        .collect();
    paths.sort();
    assert_eq!(paths, vec!["tracked.txt", "untracked.txt"], "{run:?}");
}

#[test]
fn s08_11_a_ratchet_counts_the_base_copy_from_the_base_commit() {
    let p = one_rule(json!({
        "description": SAYS,
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"grep": {"pattern": "TODO", "mode": "no-increase"}}],
        "tests": {
            "match": [{"head": {"a.txt": "TODO\n"}, "files": {"a.txt": "TODO\nTODO\n"}}],
            "no_match": [{"head": {"a.txt": "TODO\n"}, "files": {"a.txt": "TODO\nfine\n"}}]
        }
    }));
    p.file("app.txt", "TODO one\n").commit("init");
    p.file("app.txt", "TODO one\nTODO two\n")
        .stage(&["app.txt"]);

    let run = check_changed(&p);

    run.exit(1);
    assert_eq!(
        finding_tuples(&run, RULE)
            .into_iter()
            .map(|f| (f.0, f.2))
            .collect::<Vec<_>>(),
        vec![("app.txt".to_string(), format!("{SAYS} (1 -> 2)"))],
        "{run:?}"
    );
}

/// A rule pairing each changed `src/*.txt` with a CHANGELOG.md change since the branch's start.
fn changelog_rule() -> Value {
    json!({
        "description": "A change to src comes with a CHANGELOG entry.",
        "enforce": [{"files": {
            "says": "{file} changed without a CHANGELOG entry",
            "base": "branch",
            "pair": {
                "changed": {"files": ["src/*.txt"]},
                "needs": [{"files": ["CHANGELOG.md"]}],
                "report": "each"
            }
        }}],
        "tests": {
            "match": [{"head": {"src/a.txt": "a\n", "CHANGELOG.md": "# Changes\n"}, "files": {"src/a.txt": "a2\n"}}],
            "no_match": [{
                "head": {"src/a.txt": "a\n", "CHANGELOG.md": "# Changes\n"},
                "files": {"src/a.txt": "a2\n", "CHANGELOG.md": "# Changes\n- a2\n"}
            }]
        }
    })
}

/// A repository on `main` with src/a.txt, src/b.txt and CHANGELOG.md, then on branch `feature`.
fn branched(default: &str) -> Project {
    let p = one_rule(changelog_rule());
    p.file("src/a.txt", "a\n")
        .file("src/b.txt", "b\n")
        .file("CHANGELOG.md", "# Changes\n");
    p.commit("init");
    if default != "main" {
        p.git(["branch", "-m", "main", default]);
    }
    p.branch("feature");
    p
}

const PAIR: &str = "t/no-todo";

#[test]
fn s08_15_a_branch_enforcement_judges_the_change_since_the_branch_start() {
    let p = branched("main");
    p.file("CHANGELOG.md", "# Changes\n- a\n")
        .commit("changelog");
    p.file("src/a.txt", "a2\n").stage(&["src/a.txt"]);

    let run = check_changed(&p);

    run.success().no_finding(PAIR).ran(PAIR);
}

#[test]
fn s08_16_without_main_the_default_branch_is_master() {
    let p = branched("master");
    p.file("CHANGELOG.md", "# Changes\n- a\n")
        .commit("changelog");
    p.file("src/a.txt", "a2\n").stage(&["src/a.txt"]);

    let run = check_changed(&p);

    run.success().no_finding(PAIR);
    assert!(
        !run.notes().iter().any(|n| n["text"]
            .as_str()
            .is_some_and(|t| t.starts_with("compared with "))),
        "{run:?}"
    );
}

#[test]
fn s08_17_a_branch_finding_about_a_file_the_run_did_not_change_is_dropped() {
    let p = branched("main");
    p.file("src/b.txt", "b2\n").commit("b without changelog");
    p.file("src/a.txt", "a2\n").stage(&["src/a.txt"]);

    let run = check_changed(&p);

    let paths: Vec<String> = finding_tuples(&run, PAIR)
        .into_iter()
        .map(|f| f.0)
        .collect();
    assert_eq!(paths, vec!["src/a.txt"], "{run:?}");
}

#[test]
fn s08_18_without_a_default_branch_the_runs_own_change_is_judged_with_a_note() {
    let p = branched("trunk");
    p.file("CHANGELOG.md", "# Changes\n- a\n")
        .commit("changelog");
    p.file("src/a.txt", "a2\n").stage(&["src/a.txt"]);

    let run = check_changed(&p);

    run.exit(1).has_finding_at(PAIR, "src/a.txt");
    assert!(
        run.notes().iter().any(|n| n["text"]
            .as_str()
            .is_some_and(|t| t.starts_with("compared with ")
                && t.contains(" instead of the branch's start: "))),
        "{run:?}"
    );
}
