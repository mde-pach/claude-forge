//! s07_decisions: file_and_decisions.

#[allow(unused_imports)]
use super::*;
#[allow(unused_imports)]
use crate::s06_tools::support::*;
#[allow(unused_imports)]
use forge_tests::{Pack, Project, Value, json};

// ----- the file -----

#[test]
fn s07_1_without_forge_yaml_every_active_item_is_undecided() {
    let p = project();

    let status = p.status_json();
    let run = check_all(&p);

    section_has(&status, "undecided", RULE);
    section_has(&status, "undecided", CHILD);
    run.exit(1).has_finding(RULE).has_finding(CHILD);
}

#[test]
fn s07_2_a_comment_only_file_and_empty_keys_read_as_absent() {
    let comments = project();
    comments.forge_yaml("# nothing decided yet\n# see the docs\n");
    let empty = project();
    empty.forge_yaml("decisions:\naccept:\n");

    for p in [&comments, &empty] {
        let status = p.status_json();
        section_has(&status, "undecided", RULE);
        check_all(p).exit(1).has_finding(RULE);
    }
}

#[test]
fn s07_3_a_a_refused_key_stops_every_command_with_its_path() {
    let p = project();
    p.forge_yaml("bogus: 1\n");

    for args in [
        vec!["check", "--all"],
        vec!["status"],
        vec!["apply", "--yes"],
    ] {
        let run = p.forge(args);
        run.exit(2).stderr_has("forge: forge.yaml: /bogus: ");
    }
}

#[test]
fn s07_3_b_a_hook_stays_silent_and_records_a_config_note() {
    let p = project();
    p.forge(["apply", "--yes"]).success();
    p.forge_yaml("bogus: 1\n");
    let s = p.session();

    let answer = s.pre_tool(&s.bash("ls"));

    answer.no_opinion();
    assert!(
        some_file_has(&p.repo_state().join("notes"), "forge.yaml"),
        "a config note about forge.yaml is recorded"
    );
}

#[test]
fn s07_4_apply_keeps_forge_yaml_as_written() {
    let p = project();
    let text = "# our decisions\ndecisions:\n  t: project   # everyone\n\n# accepted findings\naccept: []\n";
    p.forge_yaml(text);

    p.forge(["apply", "--yes"]).success();

    p.assert_file_eq("forge.yaml", text);
}

#[test]
fn s07_5_the_user_level_reads_no_forge_yaml() {
    let p = project();
    p.forge_yaml("bogus: 1\n");

    let run = p.forge(["status", "--user"]);

    run.success();
}

// ----- pack selection -----

#[test]
fn s07_6_packs_add_activates_a_pack_and_its_ancestors() {
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .when(json!({"files": ["never-here/**"]}))
            .rule("no-todo", grep_rule("TODO"))
            .child(Pack::new("child").rule("no-fixme", grep_rule("FIXME"))),
    );
    p.file("app.txt", "TODO one\nFIXME two\n");
    p.forge_yaml("packs:\n  add: [t/child]\n");

    let run = check_all(&p);
    let status = p.forge(["status"]);

    run.exit(1).has_finding(CHILD).has_finding(RULE);
    status.success().stdout_has("added in forge.yaml");
}

#[test]
fn s07_7_packs_remove_deactivates_a_pack_its_children_and_what_needs_it() {
    let p = project();
    p.pack(
        &Pack::new("w")
            .when(json!({"packs": ["t"]}))
            .rule("no-xxx", grep_rule("TODO")),
    );
    p.forge_yaml("packs:\n  remove: [t]\n");

    let run = check_all(&p);
    let status = p.forge(["status"]);

    run.success();
    assert_not_ran(&run, RULE);
    assert_not_ran(&run, CHILD);
    assert_not_ran(&run, "w/no-xxx");
    status.success().stdout_has("removed in forge.yaml");
}

#[test]
fn s07_8_a_pack_both_added_and_removed_is_refused() {
    let p = project();
    p.forge_yaml("packs:\n  add: [t]\n  remove: [t]\n");

    let run = p.forge(["check", "--all"]);

    run.exit(2).stderr_has("forge: forge.yaml: /packs");
}

// ----- decisions -----

#[test]
fn s07_9_off_needs_a_non_empty_reason() {
    let empty = project();
    empty.forge_yaml("decisions:\n  t/no-todo: {off: \"\"}\n");
    let given = project();
    given.forge_yaml("decisions:\n  t/no-todo: {off: \"kept as notes\"}\n");

    let refused = empty.forge(["check", "--all"]);
    let run = check_all(&given);

    refused.exit(2).stderr_has("forge: forge.yaml: /decisions");
    assert_not_ran(&run, RULE);
}

#[test]
fn s07_10_the_nearest_entry_decides() {
    let p = project();
    p.forge_yaml(
        "decisions:\n  t: {off: \"not here\"}\n  t/child: project\n  t/no-todo: project\n",
    );

    let run = check_all(&p);

    run.exit(1).has_finding(RULE).has_finding(CHILD);
    let q = project();
    q.forge_yaml("decisions:\n  t: {off: \"not here\"}\n  t/child/no-fixme: project\n");
    let run = check_all(&q);
    assert_ran(&run, CHILD);
    assert_not_ran(&run, RULE);
}

#[test]
fn s07_11_a_pack_decided_off_keeps_its_norms() {
    let p = Project::new();
    p.pack(&tree().norm("Notes live in the notes directory."));
    p.file("app.txt", "TODO\n");
    p.forge_yaml("decisions:\n  t: {off: \"we keep TODOs\"}\n");

    p.forge(["apply", "--yes"]).success();
    let run = check_all(&p);

    assert!(
        some_file_has(
            &p.path(".claude/rules"),
            "Notes live in the notes directory."
        ),
        "the pack's norms file is written"
    );
    assert_not_ran(&run, RULE);
}

#[test]
fn s07_12_an_undecided_item_binds_as_project_and_is_listed() {
    let p = project();
    p.forge_yaml("decisions:\n  t/child: project\n");

    let status = p.status_json();
    let run = check_all(&p);

    section_has(&status, "undecided", RULE);
    section_lacks(&status, "undecided", CHILD);
    run.exit(1).has_finding(RULE);
}

#[test]
fn s07_13_a_an_unknown_id_stops_check_apply_and_diff() {
    let p = project();
    p.forge_yaml("decisions:\n  t/no-such-rule: project\n");

    for args in [vec!["check", "--all"], vec!["apply", "--yes"], vec!["diff"]] {
        let run = p.forge(args);
        run.exit(2).stderr_has("t/no-such-rule");
    }
    p.assert_absent("forge.lock");
}

#[test]
fn s07_13_b_status_reports_an_unknown_id() {
    let p = project();
    p.forge_yaml("decisions:\n  t/no-such-rule: project\n");

    let status = p.status_json();

    assert!(
        status["notes"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|n| n["kind"] == "config" && n.to_string().contains("t/no-such-rule")),
        "{status:#}"
    );
}

#[test]
fn s07_13_c_a_hook_records_it_and_reads_the_file_without_the_entry() {
    let p = Project::new();
    p.pack(&Pack::new("t").policy(
        "no-rm",
        json!({
            "description": "No rm.",
            "guards": [{"decision": "deny", "command": {"name": ["rm"]}, "reason": "rm is not used here"}],
            "tests": {"match": ["rm -rf build"], "no_match": ["ls"]}
        }),
    ));
    p.forge(["apply", "--yes"]).success();
    p.forge_yaml("decisions:\n  t/no-such-rule: {off: \"gone\"}\n");
    let s = p.session();

    let answer = s.pre_tool(&s.bash("rm -rf build"));

    answer.denies("rm is not used here");
    assert!(some_file_has(
        &p.repo_state().join("notes"),
        "t/no-such-rule"
    ));
}

#[test]
fn s07_13_d_a_known_item_that_is_not_active_says_nothing() {
    let p = Project::new();
    p.pack(
        &Pack::new("t").rule("no-todo", grep_rule("TODO")).child(
            Pack::new("child")
                .when(json!({"files": ["never-here/**"]}))
                .rule("no-fixme", grep_rule("FIXME")),
        ),
    );
    p.file("app.txt", "x\n");
    p.forge_yaml("decisions:\n  t/child/no-fixme: project\n");

    let run = check_all(&p);

    run.success();
    assert!(note_texts(&run, "config").is_empty(), "{run:?}");
}

// ----- what each decision means -----

#[test]
fn s07_14_a_a_project_rule_binds_the_commit_check() {
    let p = project();
    p.forge_yaml("decisions:\n  t/no-todo: project\n");
    p.commit("init");
    p.file("app.txt", "TODO one\nFIXME two\nTODO three\n")
        .stage(&["app.txt"]);

    let run = check_changed(&p);

    run.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s07_14_b_a_project_rule_is_in_the_lock() {
    let p = project();
    p.forge_yaml("decisions:\n  t/no-todo: project\n");

    p.forge(["apply", "--yes"]).success();

    p.assert_file_has("forge.lock", RULE);
}

#[test]
fn s07_15_a_a_personal_rule_does_not_run_without_a_personal_file() {
    let p = project();
    p.forge_yaml("decisions:\n  t/no-todo: personal\n");

    let run = check_all(&p);

    assert_not_ran(&run, RULE);
    run.no_finding(RULE);
}

#[test]
fn s07_15_b_a_personal_rule_runs_for_the_person_who_takes_it() {
    let p = project();
    p.forge_yaml("decisions:\n  t/no-todo: personal\n");
    p.personal_yaml("decisions:\n  t/no-todo: personal\n");

    let run = check_all(&p);

    run.exit(1).has_finding(RULE);
}

#[test]
fn s07_15_c_a_personal_rule_is_never_in_the_lock() {
    let p = project();
    p.forge_yaml("decisions:\n  t/no-todo: personal\n");
    p.personal_yaml("decisions:\n  t/no-todo: personal\n");

    p.forge(["apply", "--yes"]).success();

    p.assert_file_lacks("forge.lock", RULE);
}

#[test]
fn s07_16_a_rule_decided_off_is_enforced_by_nothing() {
    let p = project();
    p.forge_yaml("decisions:\n  t/no-todo: {off: \"TODOs are tracked here\"}\n");
    p.forge(["apply", "--yes"]).success();
    let s = p.session();
    s.prompt("add a note");

    let run = check_all(&p);
    let cycle = s.write_through("notes.txt", "TODO later\n");

    assert_not_ran(&run, RULE);
    cycle.batch.context_lacks("TODO later");
}

/// A project whose policy `t/no-curl` denies `Bash(curl:*)` through the settings, decided by `forge_yaml`.
fn curl_policy(forge_yaml: &str) -> Project {
    let p = Project::new();
    p.pack(&Pack::new("t").policy(
        "no-curl",
        json!({
            "description": "No curl.",
            "permissions": [{"decision": "deny", "rule": "Bash(curl:*)"}],
            "tests": {"match": ["Bash(curl https://example.com)"], "no_match": ["Bash(ls)"]}
        }),
    ));
    if !forge_yaml.is_empty() {
        p.forge_yaml(forge_yaml);
    }
    p
}

fn file_or_empty(p: &Project, rel: &str) -> String {
    if p.exists(rel) {
        p.read(rel)
    } else {
        String::new()
    }
}

#[test]
fn s07_17_a_a_project_policy_writes_the_shared_settings() {
    let p = curl_policy("decisions:\n  t/no-curl: project\n");

    p.forge(["apply", "--yes"]).success();

    p.assert_file_has(".claude/settings.json", "Bash(curl:*)");
    assert!(!file_or_empty(&p, ".claude/settings.local.json").contains("Bash(curl:*)"));
}

#[test]
fn s07_17_b_a_personal_policy_writes_the_local_settings_of_who_takes_it() {
    let p = curl_policy("decisions:\n  t/no-curl: personal\n");
    p.personal_yaml("decisions:\n  t/no-curl: personal\n");

    p.forge(["apply", "--yes"]).success();

    p.assert_file_has(".claude/settings.local.json", "Bash(curl:*)");
    assert!(!file_or_empty(&p, ".claude/settings.json").contains("Bash(curl:*)"));
}

#[test]
fn s07_17_c_a_policy_decided_off_writes_and_decides_nothing() {
    let p = curl_policy("decisions:\n  t/no-curl: {off: \"we use curl\"}\n");

    p.forge(["apply", "--yes"]).success();

    assert!(!file_or_empty(&p, ".claude/settings.json").contains("Bash(curl:*)"));
    assert!(!file_or_empty(&p, ".claude/settings.local.json").contains("Bash(curl:*)"));
}

#[test]
fn s07_18_a_capability_decided_off_is_listed_under_off_with_its_reason() {
    let p = Project::new();
    p.pack(&Pack::new("t").capability(
        "notes",
        json!({
            "description": "How notes are written here.",
            "relevant": ["The task writes or edits notes."],
            "deliver": "on-demand",
            "text": "Notes are one line each."
        }),
    ));
    p.forge_yaml("decisions:\n  t/notes: {off: \"we know our notes\"}\n");

    let status = p.status_json();

    section_has(&status, "off", "t/notes");
    section_has(&status, "off", "we know our notes");
}

/// A pack `t` with a setup `t/notes` creating NOTES.md from a template.
fn notes_setup(p: &Project) {
    p.pack(
        &Pack::new("t")
            .setup(
                "notes",
                json!({
                    "title": "notes",
                    "actions": [{"template": {"file": "NOTES.md", "template": "notes.md"}, "what": "creates NOTES.md"}]
                }),
            )
            .file("setups/notes/notes.md", "# Notes\n"),
    );
}

#[test]
fn s07_19_a_a_setup_decided_off_is_never_proposed() {
    let p = Project::new();
    notes_setup(&p);
    p.forge_yaml("decisions:\n  t/notes: {off: \"no notes file\"}\n");

    p.forge(["apply", "--yes"]).success();
    let status = p.status_json();

    p.assert_absent("NOTES.md");
    section_lacks(&status, "setups", "t/notes");
}

#[test]
fn s07_19_b_a_setups_own_personal_entry_is_refused() {
    let p = Project::new();
    notes_setup(&p);
    p.forge_yaml("decisions:\n  t/notes: personal\n");

    let run = p.forge(["apply", "--yes"]);

    run.exit(2).stderr_has("forge: forge.yaml: /decisions");
}

#[test]
fn s07_19_c_a_setup_decided_personal_by_its_pack_is_not_proposed() {
    let p = Project::new();
    notes_setup(&p);
    p.forge_yaml("decisions:\n  t: personal\n");

    p.forge(["apply", "--yes"]).success();

    p.assert_absent("NOTES.md");
}
