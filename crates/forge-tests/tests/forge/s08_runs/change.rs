//! Triggers, the run policy, the change and its base.

use super::*;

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
    p.apply();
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
    assert!(run.output().contains("git"), "it does not say why: {run:?}");
}

#[test]
fn s08_3_b_check_with_packs_that_do_not_load_does_not_run() {
    let p = Project::new();
    p.pack(&Pack::new("t").rule("no-todo", json!({"description": "No enforcement."})));

    let run = p.forge(["check", "--all", "--json"]);

    run.exit(2);
    assert!(run.output().contains("no-todo.yaml"), "it does not name the file: {run:?}");
}

#[test]
fn s08_4_check_needs_no_record() {
    let p = grep_project(&[]);
    p.file("app.txt", "TODO\n");

    let run = p.check_all();

    p.assert_absent("forge.lock");
    run.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s08_5_a_forge_and_claude_paths_at_any_depth_are_never_judged() {
    let p = grep_project(&[]);
    p.file(".forge/notes.txt", "TODO\n");
    p.file(".claude/worktrees/w/app.txt", "TODO\n");
    p.file("pkg/.claude/notes.txt", "TODO\n");
    p.file("app.txt", "x\n");

    let run = p.check_all();

    run.success().no_finding(RULE);
}

#[test]
fn s08_5_b_files_of_an_excluded_role_are_never_judged() {
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .role("generated", json!({"description": "Generated files.", "files": ["gen/**"], "marks": ["excluded"]}))
            .rule("no-todo", grep_rule("TODO")),
    );
    p.file("gen/out.txt", "TODO\n");
    p.file("app.txt", "TODO\n");

    let run = p.check_all();

    assert_eq!(run.finding_paths(RULE), ["app.txt"], "{run:?}");
}

#[test]
fn s08_5_c_any_file_name_is_taken_as_it_is() {
    let p = grep_project(&[]);
    p.file("odd name.txt", "TODO\n");
    p.file("tab\tname.txt", "TODO\n");

    let run = p.check_all();

    run.has_finding_at(RULE, "odd name.txt").has_finding_at(RULE, "tab\tname.txt");
}

/// A rule on every text file, which holds no more `HACK` than before.
fn no_more_hacks() -> Value {
    json!({
        "description": "No more HACK than before.",
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"grep": {"pattern": "HACK", "mode": "no-increase"}}],
        "tests": {"match": [{"head": {"a.txt": "HACK\n"}, "files": {"a.txt": "HACK\nHACK\n"}}]}
    })
}

/// A repository of its own at `dir`, one file committed in it.
fn repository_at(p: &Project, dir: &str) {
    p.file(&format!("{dir}/v.txt"), "HACK vendor\n");
    p.git(["-C", dir, "init", "-q"]);
    p.git(["-C", dir, "add", "-A"]);
    p.git(["-C", dir, "commit", "-q", "-m", "vendor"]);
}

#[test]
fn s08_5_d_an_edit_inside_an_inner_repository_is_never_judged() {
    let from = Project::new();
    from.file("v.txt", "HACK vendor\n").commit("lib");
    let p = one_rule(no_more_hacks());
    let url = from.root().display().to_string();
    p.git(["-c", "protocol.file.allow=always", "submodule", "add", "-q", &url, "lib"]);
    p.file("app.txt", "x\n").commit("init");
    repository_at(&p, "vendor/one");
    let s = turn(&p);

    // the second appears once the session's snapshot is made
    s.write_through("app.txt", "y\n").batch.no_opinion();
    repository_at(&p, "vendor/two");
    for dir in ["lib", "vendor/one", "vendor/two"] {
        s.write_through(&format!("{dir}/v.txt"), "HACK vendor\nmore\n").batch.no_opinion();
    }

    s.stop().no_opinion();
    s.write_through("app.txt", "HACK\n").batch.has_context("No more HACK than before. (0 -> 1)");
}

#[test]
fn s08_70_a_symbolic_link_holds_its_link_text() {
    let p = one_rule(no_more_hacks());
    p.file("b.txt", "HACK one\nHACK two\n");
    std::os::unix::fs::symlink("b.txt", p.path("l.txt")).expect("a link");
    p.commit("init");
    let s = turn(&p);

    s.write_through("l.txt", "HACK one\nHACK two\nmore\n").batch.no_opinion();
    s.stop().no_opinion();

    // an edit made through the link is one of the file it points to
    let batch = s.write_through("l.txt", "HACK one\nHACK two\nHACK three\n").batch;
    batch.has_context("(2 -> 3)").has_context("b.txt").context_lacks("l.txt");
    // a link the turn makes adds its link text, not the lines of what it points to
    p.file("b.txt", "HACK one\nHACK two\n");
    std::os::unix::fs::symlink("b.txt", p.path("new.txt")).expect("a link");
    s.stop().no_opinion();
}

/// 08.70: a program is given the file a link outside the repository leads to, never the link; and a file is what the
/// run's tree holds: a link put in a file's place and not staged is not what a commit commits.
#[test]
fn s08_70_c_a_link_is_told_from_the_tree_the_run_judges() {
    let p = Project::new();
    let given = "for f in {files}; do printf '%s:1 given\\n' \"$f\"; done; exit 1";
    p.pack(&Pack::new("t").rule("no-todo", files_rule("lint", given)));
    p.file("app.txt", "x\n").commit("init");
    let (own, link) = (p.home().join("notes/own.txt"), p.home().join("notes/link.txt"));
    fs::create_dir_all(p.home().join("notes")).expect("test setup");
    fs::write(&own, "x\n").expect("test setup");
    std::os::unix::fs::symlink(&own, &link).expect("a link");

    let batch = turn(&p).write_through(&link.display().to_string(), "TODO\n").batch;

    batch.has_context(&format!("{}:1 Advice: given", own.display())).context_lacks("link.txt");

    p.file("app.txt", "TODO\n").stage(&["app.txt"]);
    p.remove("app.txt");
    std::os::unix::fs::symlink(&own, p.path("app.txt")).expect("a link");
    p.check_changed().has_finding_at(RULE, "app.txt");
    assert!(p.path("app.txt").is_symlink(), "the unstaged link is back");
}

/// 01.7: what a rule finds depends on the repository, the change and the decisions, not on who runs it, nor where.
#[test]
fn s01_7_the_same_project_gives_the_same_findings_whatever_the_machine() {
    let p = Project::new();
    let lint = shell_rule("lint", "grep -Hn FIXME *.txt && exit 1; exit 0");
    p.pack(&Pack::new("t").rule("no-todo", grep_rule("TODO")).rule("no-fixme", lint));
    p.file("app.txt", "TODO one\n").file("sub/notes.txt", "FIXME two\nTODO three\n").file("top.txt", "FIXME\n");
    p.commit("init");
    let findings = |run: forge_tests::Run| {
        run.exit(1).has_finding(RULE).has_finding("t/no-fixme");
        run.findings()
    };
    let check = || p.forge_cmd().args(["check", "--all", "--json"]);
    let home = p.sandbox().join("another-home");
    fs::create_dir_all(&home).expect("test setup");

    let here = findings(check().run());

    let other_home =
        check().env("HOME", home.display().to_string()).env_remove("XDG_STATE_HOME").env_remove("XDG_CONFIG_HOME");
    assert_eq!(findings(other_home.run()), here, "with another HOME");
    let variables =
        check().env("LANG", "fr_FR.UTF-8").env("TZ", "Asia/Tokyo").env("GREP_COLORS", "mt=01;31").env("CI", "1");
    assert_eq!(findings(variables.run()), here, "with other variables");
    assert_eq!(findings(check().cwd("sub").run()), here, "from a subdirectory");
}

// ----- the run policy (08.6), one test per cell -----

#[test]
fn s08_6_a_the_commit_check_runs_no_advice_rule() {
    let p = one_rule(grep_with_severity("advice"));
    p.file("app.txt", "x\n").commit("init");
    p.file("app.txt", "x\nTODO\n").stage(&["app.txt"]);

    let run = p.check_changed();

    run.success().no_finding(RULE);
    run.not_ran(RULE);
}

#[test]
fn s08_6_b_the_full_report_lists_advice_and_passes() {
    let p = one_rule(grep_with_severity("advice"));
    p.file("app.txt", "TODO\n");

    let run = p.check_all();

    run.success();
    assert_eq!(run.json()["status"], "pass");
    assert_eq!(run.findings_of(RULE)[0]["severity"], "advice", "{run:?}");
}

#[test]
fn s08_6_c_advice_in_turn_is_an_error_in_the_commit_check() {
    let p = one_rule(grep_with_severity("advice-in-turn"));
    p.file("app.txt", "x\n").commit("init");
    p.file("app.txt", "x\nTODO\n").stage(&["app.txt"]);

    let run = p.check_changed();

    run.exit(1);
    assert_eq!(run.findings_of(RULE)[0]["severity"], "error", "{run:?}");
}

#[test]
fn s08_6_d_advice_in_turn_is_advice_after_an_edit() {
    let p = one_rule(grep_with_severity("advice-in-turn"));
    p.file("app.txt", "x\n").commit("init");
    let s = turn(&p);

    let cycle = s.write_through("app.txt", "x\nTODO\n");

    cycle.batch.has_context(&format!("app.txt:2 Advice: {SAYS}"));
}

#[test]
fn s08_6_e_errors_outside_the_repository_become_advice() {
    let p = grep_project(&[]);
    p.file("app.txt", "x\n").commit("init");
    let s = turn(&p);
    let outside = p.sandbox().join("outside/notes.txt");

    let batch = s.write_through(&outside.display().to_string(), "TODO\n").batch;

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

    let batch = s.write_through(&file.display().to_string(), "TODO\nFIXME\n").batch;

    batch.has_context("No FIXME in scratch files.").context_lacks(SAYS);
}

#[test]
fn s08_6_g_a_pull_request_run_does_not_report_advice() {
    let p = Project::new();
    let tool = gg_out("printf 'app.txt:1:warning:style\\n'", Some(findings_by_level()));
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "out")));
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

    let run = p.check_all();

    assert_eq!(run.findings_of(RULE).len(), 20, "{run:?}");
}

#[test]
fn s08_6_i_advice_in_the_commit_check_is_shown_and_never_blocks() {
    let p = Project::new();
    let tool = gg_out("printf 'app.txt:1:warning:style\\n'", Some(findings_by_level()));
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "out")));
    p.file("app.txt", "x\n").commit("init");
    p.file("app.txt", "y\n").stage(&["app.txt"]);

    let run = p.check_changed();

    run.success();
    assert_eq!(run.json()["status"], "pass", "advice-only ends as pass\n{run:?}");
    assert_eq!(run.findings_of(RULE)[0]["severity"], "advice", "{run:?}");
}

#[test]
fn s08_6_j_the_full_report_lists_no_no_increase_match() {
    let p = one_rule(no_more_todo());
    p.file("app.txt", "TODO\n");

    let run = p.check_all();

    // what the project already has is not a finding: the rule holds what a change does (08.28)
    run.success();
    assert!(run.findings_of(RULE).is_empty(), "{run:?}");
    assert!(run.notes().iter().any(|n| n["about"] == RULE && n["kind"] == "not-applicable"), "{run:?}");
}

/// The cap itself; what the last one shown says is 08.51's.
#[test]
fn s08_6_k_the_commit_check_caps_a_rule_run_at_15() {
    let p = grep_project(&[]);
    p.file("app.txt", "x\n").commit("init");
    p.file("app.txt", &"TODO\n".repeat(20)).stage(&["app.txt"]);

    let run = p.check_changed();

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

    stop.no_opinion();
}

#[test]
fn s08_11_b_the_base_is_read_as_git_checks_it_out() {
    let p = one_rule(json!({
        "description": SAYS,
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"grep": {"pattern": "Id: ", "mode": "no-increase"}}],
        "tests": {"match": [{"head": {"a.txt": "a\n"}, "files": {"a.txt": "Id: 1\n"}}]}
    }));
    // git keeps `$Id$`, and checks it out as `$Id: <hash> $`
    p.file(".gitattributes", "*.txt ident\n").file("app.txt", "$Id: 1 $\n").commit("init");
    assert_eq!(p.git(["show", "HEAD:app.txt"]).trim(), "$Id$");
    let s = turn(&p);

    p.file("app.txt", "$Id: 1 $\nmore\n");
    s.stop().no_opinion();

    p.file("app.txt", "$Id: 1 $\nId: 2\n");
    s.stop().blocks("(1 -> 2)");
}

#[test]
fn s08_8_a_the_commit_check_judges_only_staged_paths() {
    let p = grep_project(&[]);
    p.file("a.txt", "x\n").commit("init");
    p.file("a.txt", "y\n").stage(&["a.txt"]);
    p.file("b.txt", "TODO\n");

    let run = p.check_changed();

    run.success().no_finding(RULE);
}

#[test]
fn s08_8_b_before_the_first_commit_every_staged_path_is_judged() {
    let p = grep_project(&[]);
    p.file("a.txt", "TODO\n").stage(&["a.txt"]);

    let run = p.check_changed();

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
    assert!(run.output().contains("no merge base for other and HEAD (fetch it: git fetch origin "), "{run:?}");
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

    assert_eq!(run.finding_paths(RULE), ["committed.txt", "untracked.txt"], "{run:?}");
}

#[test]
fn s08_10_the_whole_project_is_tracked_and_untracked_files_not_ignored() {
    let p = grep_project(&[]);
    p.file(".gitignore", "ignored.txt\n");
    p.file("tracked.txt", "TODO\n").commit("init");
    p.file("untracked.txt", "TODO\n");
    p.file("ignored.txt", "TODO\n");

    let run = p.check_all();

    assert_eq!(run.finding_paths(RULE), ["tracked.txt", "untracked.txt"], "{run:?}");
}

#[test]
fn s01_31_a_change_gives_the_same_findings_in_a_session_at_commit_and_in_ci() {
    let p = grep_project(&[("no-fixme", grep_rule("FIXME"))]);
    p.file("app.txt", "old\n").commit_applied();
    p.git(["checkout", "-q", "-b", "work"]);
    let s = p.session();
    s.prompt("tidy the notes");
    p.file("app.txt", "old\nfine\nTODO new\n").file("notes/b.txt", "FIXME b\n");

    let stop = s.stop();
    p.stage_all();
    let commit = p.check_changed();
    p.commit("work");
    let ci = p.forge(["check", "--since", "main", "--json"]);

    let found = |run: &forge_tests::Run| [RULE, "t/no-fixme"].map(|rule| finding_tuples(run, rule));
    let expected =
        [vec![("app.txt".to_owned(), 3, SAYS.to_owned())], vec![("notes/b.txt".to_owned(), 1, SAYS.to_owned())]];
    assert_eq!(found(&commit), expected, "{commit:?}");
    assert_eq!(found(&ci), expected, "{ci:?}");
    stop.blocks("app.txt:3").blocks("notes/b.txt:1").blocks(SAYS);
}

#[test]
fn s08_11_a_ratchet_counts_the_base_copy_from_the_base_commit() {
    let p = one_rule(no_more_todo());
    p.file("app.txt", "TODO one\n").commit("init");
    p.file("app.txt", "TODO one\nTODO two\n").stage(&["app.txt"]);

    let run = p.check_changed();

    run.exit(1);
    assert_eq!(
        finding_tuples(&run, RULE).into_iter().map(|f| (f.0, f.2)).collect::<Vec<_>>(),
        vec![("app.txt".to_string(), format!("{SAYS} (1 -> 2)"))],
        "{run:?}"
    );
}

/// A committed project whose requirements.txt is `head`, formatted on stdin by the shell command `filter`.
fn formatted_requirements(filter: &str, head: &str) -> Project {
    let format = json!({
        "description": "The requirements are formatted.",
        "scope": {"files": ["requirements.txt"]},
        "enforce": [{"run": {
            "phase": "format",
            "whole": {"shell": "! grep -qs BROKEN requirements.txt"},
            "format_stdin": {"shell": format!(": {{file}}; {filter}")}
        }}],
        "tests": {"match": [file_case("requirements.txt", "BROKEN==1\n")]}
    });
    let p = Project::new();
    p.pack(&Pack::new("t").rule("format", format));
    p.file("requirements.txt", head).file("style.txt", "as written\n").commit("init");
    p
}

#[test]
fn s08_13_a_line_is_added_only_against_both_the_base_copy_and_its_formatted_one() {
    // python/pip/pinned-requirements reads the lines the change added
    let added = |filter: &str| {
        let p = formatted_requirements(filter, "flask==3.1.0\n#numpy\n");
        p.file("requirements.txt", "flask==3.1.0\nnumpy\nscipy\n").stage(&["requirements.txt"]);
        let rule = "python/pip/pinned-requirements";
        let run = p.forge(["check", "--changed", "--json", "--rules", rule]);
        finding_tuples(&run, rule).iter().map(|(_, line, _)| *line).collect::<Vec<_>>()
    };

    // `numpy` is what the formatter makes of `#numpy`; `scipy` is new against both
    assert_eq!(added("sed 's/^#//'"), [3]);
    // a filter that fails, or prints nothing: the plain comparison
    assert_eq!(added("sed 's/^#//'; exit 3"), [2, 3]);
    assert_eq!(added("true"), [2, 3]);
}

#[test]
fn s08_14_the_base_copy_is_formatted_as_the_formatter_is_configured_now() {
    // the formatter takes the `#` off each line's start where style.txt says `bare`
    let filter = "if grep -q bare style.txt; then sed 's/^#//'; else cat; fi";
    let p = formatted_requirements(filter, "flask==3.1.0\n#numpy\n");
    let s = turn(&p);
    p.file("requirements.txt", "flask==3.1.0\nnumpy\n");

    // python/pip/pinned-requirements reads the lines the change added: `numpy` is one, then only what the formatter does
    s.stop().blocks("`numpy` has no exact version");
    p.file("style.txt", "bare\n");
    s.stop_again().no_opinion();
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
    p.file("src/a.txt", "a\n").file("src/b.txt", "b\n").file("CHANGELOG.md", "# Changes\n");
    p.commit("init");
    if default != "main" {
        p.git(["branch", "-m", "main", default]);
    }
    p.branch("feature");
    p
}

#[test]
fn s08_15_a_branch_enforcement_judges_the_change_since_the_branch_start() {
    let p = branched("main");
    p.file("CHANGELOG.md", "# Changes\n- a\n").commit("changelog");
    p.file("src/a.txt", "a2\n").stage(&["src/a.txt"]);

    let run = p.check_changed();

    run.success().no_finding(RULE).ran(RULE);
}

#[test]
fn s08_16_without_main_the_default_branch_is_master() {
    let p = branched("master");
    p.file("CHANGELOG.md", "# Changes\n- a\n").commit("changelog");
    p.file("src/a.txt", "a2\n").stage(&["src/a.txt"]);

    let run = p.check_changed();

    run.success().no_finding(RULE);
    assert!(
        !run.notes().iter().any(|n| n["text"].as_str().is_some_and(|t| t.starts_with("compared with "))),
        "{run:?}"
    );
}

#[test]
fn s08_17_a_branch_finding_about_a_file_the_run_did_not_change_is_dropped() {
    let p = branched("main");
    p.file("src/b.txt", "b2\n").commit("b without changelog");
    p.file("src/a.txt", "a2\n").stage(&["src/a.txt"]);

    let run = p.check_changed();

    assert_eq!(run.finding_paths(RULE), ["src/a.txt"], "{run:?}");
}

#[test]
fn s08_18_without_a_default_branch_the_runs_own_change_is_judged_with_a_note() {
    let p = branched("trunk");
    p.file("CHANGELOG.md", "# Changes\n- a\n").commit("changelog");
    p.file("src/a.txt", "a2\n").stage(&["src/a.txt"]);

    let run = p.check_changed();

    run.exit(1).has_finding_at(RULE, "src/a.txt");
    assert!(
        run.notes().iter().any(|n| n["text"]
            .as_str()
            .is_some_and(|t| t.starts_with("compared with ") && t.contains(" instead of the branch's start: "))),
        "{run:?}"
    );
}

#[test]
fn s08_26_a_scratch_file_is_linted_for_the_scratch_rules_codes_only() {
    // the project does not configure ruff, so Forge's configuration is given to it: ruff's defaults, which find unused
    // imports, and the S307 of the scratch rule
    let mut scratch = ruff_rule(&["S307"], json!({}));
    scratch["scope"]["scratch"] = json!(true);
    let p = Project::new();
    p.pack(&Pack::new("t").rule("lint", ruff_lint_rule()).rule("no-eval", scratch));
    p.file("pyproject.toml", PYPROJECT);
    p.file("app.py", "X = 1\n").commit_applied();
    let s = p.session();
    s.prompt("try something");
    let text = "import os\n\nprint(eval('1'))\n";

    let outside = s.write_through(&p.tmp().join("try.py").display().to_string(), text).batch;
    let inside = s.write_through("try.py", text).batch;

    outside.has_context("eval").context_lacks("`os` imported but unused");
    inside.has_context("`os` imported but unused");
}

#[test]
fn s08_26_c_a_scratch_file_is_not_linted_for_a_code_a_pack_switches_off() {
    let mut scratch = ruff_rule(&["S307", "S102"], json!({}));
    scratch["scope"]["scratch"] = json!(true);
    let p = Project::new();
    let off = json!([{"tool": "ruff", "code": "S307", "reason": "Trusted templates."}]);
    p.pack(&Pack::new("t").rule("lint", ruff_lint_rule()).rule("no-eval", scratch));
    p.pack(&Pack::new("off").field("tool_off", off));
    p.file("pyproject.toml", PYPROJECT).file("app.py", "X = 1\n").commit_applied();
    let s = p.session();
    s.prompt("try something");
    let text = "print(eval('1'))\nexec('2')\n";

    let batch = s.write_through(&p.tmp().join("try.py").display().to_string(), text).batch;

    batch.has_context("exec").context_lacks("eval");
}

#[test]
fn s08_26_b_a_scratch_file_is_linted_with_the_scratch_rules_alone_whatever_the_project_configures() {
    // the project's configuration selects F401, ignores the scratch rule's code in every file and is the one its own
    // files are linted with
    let mut scratch = ruff_rule(&["S307"], json!({}));
    scratch["scope"]["scratch"] = json!(true);
    let p = Project::new();
    p.pack(&Pack::new("t").rule("lint", ruff_lint_rule()).rule("no-eval", scratch));
    p.file("pyproject.toml", PYPROJECT);
    p.file("ruff.toml", "[lint]\nselect = [\"F401\"]\nignore = [\"S307\"]\n");
    p.file("app.py", "X = 1\n").commit_applied();
    let s = p.session();
    s.prompt("try something");
    let text = "import os\n\nprint(eval('1'))\n";
    let outside = s.write_through(&p.tmp().join("try.py").display().to_string(), text).batch;

    outside.has_context("eval").context_lacks("`os` imported but unused");
}
