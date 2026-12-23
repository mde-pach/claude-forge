//! `forge.yaml`, pack selection and the decisions on items.

use forge_tests::json;

use super::*;

// ----- the file -----

#[test]
fn s07_1_without_forge_yaml_every_active_item_is_undecided() {
    let p = project();

    let status = p.status_json();
    let run = p.check_all();

    section_has(&status, "undecided", RULE);
    section_has(&status, "undecided", CHILD);
    run.exit(1).has_finding(RULE).has_finding(CHILD);
}

#[rstest::rstest]
#[case::comments("# nothing decided yet\n# see the docs\n")]
#[case::empty_keys("decisions:\naccept:\n")]
fn s07_2_a_comment_only_file_and_empty_keys_read_as_absent(#[case] text: &str) {
    let p = project();
    p.forge_yaml(text);

    section_has(&p.status_json(), "undecided", RULE);
    p.check_all().exit(1).has_finding(RULE);
}

#[test]
fn s07_3_a_a_refused_key_stops_every_command_with_its_path() {
    let p = project();
    p.forge_yaml("bogus: 1\n");

    for args in [vec!["check", "--all"], vec!["status"], vec!["apply", "--yes"]] {
        let run = p.forge(args);
        run.exit(2).stderr_has("forge: forge.yaml: /bogus: ");
    }
}

#[test]
fn s07_3_b_a_hook_stays_silent_and_records_a_config_note() {
    let p = project();
    p.apply();
    p.forge_yaml("bogus: 1\n");
    let s = p.session();

    let answer = s.pre_tool(&s.bash("ls"));

    answer.no_opinion();
    p.remove("forge.yaml");
    let notes = p.take_notes_of("config");
    assert!(
        notes.iter().any(|n| n["text"].as_str().is_some_and(|t| t.starts_with("forge.yaml: /bogus"))),
        "{notes:#?}"
    );
}

#[test]
fn s07_4_apply_keeps_forge_yaml_as_written() {
    let p = project();
    let text = "# our decisions\ndecisions:\n  t: project   # everyone\n\n# accepted findings\naccept: []\n";
    p.forge_yaml(text);

    p.apply();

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

    let run = p.check_all();
    let status = p.forge(["status"]);

    run.exit(1).has_finding(CHILD).has_finding(RULE);
    status.success().stdout_has("added in forge.yaml");
}

#[test]
fn s07_7_packs_remove_deactivates_a_pack_its_children_and_what_needs_it() {
    let p = project();
    p.pack(&Pack::new("w").when(json!({"packs": ["t"]})).rule("no-xxx", grep_rule("TODO")));
    p.forge_yaml("packs:\n  remove: [t]\n");

    let run = p.check_all();
    let status = p.forge(["status"]);

    run.success();
    run.not_ran(RULE);
    run.not_ran(CHILD);
    run.not_ran("w/no-xxx");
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
    let run = given.check_all();

    refused.exit(2).stderr_has("forge: forge.yaml: /decisions");
    run.not_ran(RULE);
}

#[test]
fn s07_10_the_nearest_entry_decides() {
    let p = project();
    p.forge_yaml("decisions:\n  t: {off: \"not here\"}\n  t/child: project\n  t/no-todo: project\n");

    let run = p.check_all();

    run.exit(1).has_finding(RULE).has_finding(CHILD);
    let q = project();
    q.forge_yaml("decisions:\n  t: {off: \"not here\"}\n  t/child/no-fixme: project\n");
    let run = q.check_all();
    run.ran(CHILD);
    run.not_ran(RULE);
}

#[test]
fn s07_11_a_pack_decided_off_keeps_its_norms() {
    let p = Project::new();
    p.pack(&tree().norm("Notes live in the notes directory."));
    p.file("app.txt", "TODO\n");
    p.forge_yaml("decisions:\n  t: {off: \"we keep TODOs\"}\n");

    p.apply();
    let run = p.check_all();

    assert!(
        some_file_has(&p.path(".claude/rules"), "Notes live in the notes directory."),
        "the pack's norms file is written"
    );
    run.not_ran(RULE);
}

#[test]
fn s07_12_an_undecided_item_binds_as_project_and_is_listed() {
    let p = project();
    p.forge_yaml("decisions:\n  t/child: project\n");

    let status = p.status_json();
    let run = p.check_all();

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
    p.pack(&Pack::new("t").policy("no-rm", no_rm_policy()));
    p.apply();
    p.forge_yaml("decisions:\n  t/no-such-rule: {off: \"gone\"}\n");
    let s = p.session();

    let answer = s.pre_tool(&s.bash("rm -rf build"));

    answer.denies("rm is not used here");
    p.remove("forge.yaml");
    let notes = p.take_notes_of("config");
    assert!(notes.iter().any(|n| n.to_string().contains("t/no-such-rule")), "{notes:#?}");
}

#[test]
fn s07_13_d_a_known_item_that_is_not_active_says_nothing() {
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .rule("no-todo", grep_rule("TODO"))
            .child(Pack::new("child").when(json!({"files": ["never-here/**"]})).rule("no-fixme", grep_rule("FIXME"))),
    );
    p.file("app.txt", "x\n");
    p.forge_yaml("decisions:\n  t/child/no-fixme: project\n");

    let run = p.check_all();

    run.success();
    assert!(note_texts(&run, "config").is_empty(), "{run:?}");
}

// ----- what each decision means -----

#[test]
fn s07_14_a_a_project_rule_binds_the_commit_check() {
    let p = project();
    p.forge_yaml("decisions:\n  t/no-todo: project\n");
    p.commit("init");
    p.file("app.txt", "TODO one\nFIXME two\nTODO three\n").stage(&["app.txt"]);

    let run = p.check_changed();

    run.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s07_14_b_a_project_rule_is_in_the_lock() {
    let p = project();
    p.forge_yaml("decisions:\n  t/no-todo: project\n");

    p.apply();

    p.assert_file_has("forge.lock", RULE);
}

#[test]
fn s07_15_a_a_personal_rule_does_not_run_without_a_personal_file() {
    let p = project();
    p.forge_yaml("decisions:\n  t/no-todo: personal\n");

    let run = p.check_all();

    run.not_ran(RULE);
    run.no_finding(RULE);
}

#[test]
fn s07_15_b_a_personal_rule_runs_for_the_person_who_takes_it() {
    let p = project();
    p.forge_yaml("decisions:\n  t/no-todo: personal\n");
    p.personal_yaml("decisions:\n  t/no-todo: personal\n");

    let run = p.check_all();

    run.exit(1).has_finding(RULE);
}

#[test]
fn s07_15_c_a_personal_rule_is_never_in_the_lock() {
    let p = project();
    p.forge_yaml("decisions:\n  t/no-todo: personal\n");
    p.personal_yaml("decisions:\n  t/no-todo: personal\n");

    p.apply();

    p.assert_file_lacks("forge.lock", RULE);
}

#[test]
fn s07_16_a_rule_decided_off_is_enforced_by_nothing() {
    let p = project();
    p.forge_yaml("decisions:\n  t/no-todo: {off: \"TODOs are tracked here\"}\n");
    p.apply();
    let s = p.session();
    s.prompt("add a note");

    let run = p.check_all();
    let cycle = s.write_through("notes.txt", "TODO later\n");

    run.not_ran(RULE);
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
    p.forge_yaml(forge_yaml);
    p
}

#[test]
fn s07_17_a_a_project_policy_writes_the_shared_settings() {
    let p = curl_policy("decisions:\n  t/no-curl: project\n");

    p.apply();

    p.assert_file_has(".claude/settings.json", "Bash(curl:*)");
    assert!(!p.read_or_empty(".claude/settings.local.json").contains("Bash(curl:*)"));
}

#[test]
fn s07_17_b_a_personal_policy_writes_the_local_settings_of_who_takes_it() {
    let p = curl_policy("decisions:\n  t/no-curl: personal\n");
    p.personal_yaml("decisions:\n  t/no-curl: personal\n");

    p.apply();

    p.assert_file_has(".claude/settings.local.json", "Bash(curl:*)");
    assert!(!p.read_or_empty(".claude/settings.json").contains("Bash(curl:*)"));
}

#[test]
fn s07_17_c_a_policy_decided_off_writes_and_decides_nothing() {
    let p = curl_policy("decisions:\n  t/no-curl: {off: \"we use curl\"}\n");

    p.apply();

    assert!(!p.read_or_empty(".claude/settings.json").contains("Bash(curl:*)"));
    assert!(!p.read_or_empty(".claude/settings.local.json").contains("Bash(curl:*)"));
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

    p.apply();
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

/// What the refusal says, word for word, is the same from a command and from a hook; 07.3 is that it is recorded.
#[test]
fn s07_19_d_a_hook_records_that_refusal_as_the_config_note_a_command_prints() {
    let p = Project::new();
    notes_setup(&p);
    p.apply();
    p.forge_yaml("decisions:\n  t/notes: personal\n");
    let check = p.forge(["check", "--all"]);
    check.exit(2);
    let refusal = check.stderr.lines().find_map(|l| l.strip_prefix("forge: ")).unwrap_or_default().to_owned();
    assert!(refusal.starts_with("forge.yaml: /decisions/") && refusal.ends_with("never personal"), "{check:?}");
    let s = p.session();

    s.pre_tool(&s.bash("ls")).no_opinion();

    p.remove("forge.yaml");
    let notes: Vec<String> =
        p.take_notes_of("config").iter().map(|n| n["text"].as_str().unwrap_or_default().to_owned()).collect();
    assert!(notes.contains(&refusal), "the hook's config note is the command's refusal {refusal:?}: {notes:#?}");
}

#[test]
fn s07_19_c_a_setup_decided_personal_by_its_pack_is_not_proposed() {
    let p = Project::new();
    notes_setup(&p);
    p.forge_yaml("decisions:\n  t: personal\n");

    p.apply();

    p.assert_absent("NOTES.md");
}
