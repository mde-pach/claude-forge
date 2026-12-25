//! The personal file, `accept`, roles and pack settings.

use forge_tests::{Key, Value, json};

use super::*;

// ----- the personal file -----

#[test]
fn s07_20_the_personal_file_decides_only_personal_and_off() {
    let p = project();
    p.personal_yaml("decisions:\n  t/no-todo: project\n");

    let run = p.forge(["check", "--all"]);

    run.exit(2)
        .stderr_has("forge: .forge/personal/forge.yaml: /decisions/")
        .stderr_has("only personal and off are decided here");
}

#[test]
fn s07_21_a_personal_entry_takes_an_item_the_project_left_off() {
    let p = project();
    p.forge_yaml("decisions:\n  t: {off: \"not for everyone\"}\n");
    p.personal_yaml("decisions:\n  t/no-todo: personal\n");

    let run = p.check_all();

    run.exit(1).has_finding(RULE).no_finding(CHILD);
}

#[test]
fn s07_22_the_personal_file_never_changes_what_the_project_binds() {
    let p = project();
    p.forge_yaml("decisions:\n  t: project\n");
    p.personal_yaml("decisions:\n  t/child: personal\n");

    let run = p.check_all();

    run.exit(1).has_finding(RULE).has_finding(CHILD);
}

#[test]
fn s07_21_b_a_personal_entry_of_off_leaves_an_item_out_of_a_pack_taken() {
    let p = project();
    p.forge_yaml("decisions:\n  t: personal\n");
    p.personal_yaml("decisions:\n  t: personal\n  t/child: {off: \"not for me\"}\n");

    let run = p.check_all();

    run.exit(1).has_finding(RULE).no_finding(CHILD);
    p.forge(["explain", CHILD]).success().stdout_has("not for me");
}

#[test]
fn s07_23_apply_keeps_the_personal_directory_out_of_git() {
    let p = project();

    p.apply();

    assert_eq!(p.read(".forge/personal/.gitignore").trim(), "*");
}

#[test]
fn s07_24_status_lists_the_items_this_person_takes() {
    let p = project();
    p.forge_yaml("decisions:\n  t/no-todo: personal\n");
    p.personal_yaml("decisions:\n  t/no-todo: personal\n");

    let status = p.status_json();

    let personal = status["personal"].to_string();
    assert!(personal.contains(RULE) && personal.contains("taken"), "{personal}");
}

/// `forge apply` at a terminal in the committed [`project`], its tour on the screen (10.79).
fn apply_at_terminal(p: &Project) -> forge_tests::Terminal {
    p.commit("init");
    let mut t = p.forge_cmd().arg("apply").terminal();
    t.expect_screen("Who should these rules bind?");
    t
}

/// Ends the tour: every remaining step of the Your files stage with its default, then the end of apply.
fn finish(mut t: forge_tests::Terminal) -> Run {
    t.expect_screen("YOUR FILES").press(&[Key::Tab]);
    t.finish()
}

#[test]
fn s07_25_a_apply_asks_a_pack_at_a_time_the_parent_before_its_children() {
    let p = project();
    p.forge_yaml(bundled_off());
    let mut t = apply_at_terminal(&p);

    t.expect_screen(" t ").press(&[Key::Enter]);
    t.expect_screen(" t › child ").press(&[Key::Right, Key::Right, Key::Enter]);
    t.expect_screen("Why off?").send("not used here").press(&[Key::Enter]);
    let run = finish(t);

    run.success();
    let status = p.status_json();
    section_lacks(&status, "undecided", RULE);
    section_lacks(&status, "undecided", CHILD);
    section_has(&status, "off", "not used here");
}

#[test]
fn s07_25_b_a_rule_is_answered_alone() {
    let p = project();
    p.forge_yaml(bundled_off());
    let mut t = apply_at_terminal(&p);

    // t's rules, then its one rule off; the focus comes back to t.
    t.press(&[Key::Space]).expect_screen("no-todo").press(&[Key::Down, Key::Right, Key::Right, Key::Enter]);
    t.expect_screen("Why off?").press(&[Key::Enter]);
    t.expect_screen("Who should these rules bind?").press(&[Key::Enter, Key::Enter]);
    let run = finish(t);

    run.success();
    p.assert_file_has("forge.yaml", &format!("{RULE}: {{off: \"off at forge apply\"}}"))
        .assert_file_has("forge.yaml", "  t: project");
}

#[test]
fn s07_26_answers_are_recorded_and_each_person_is_taken_in_the_personal_file() {
    let p = project();
    p.forge_yaml(bundled_off());
    let mut t = apply_at_terminal(&p);

    t.press(&[Key::Enter]);
    t.expect_screen(" t › child ").press(&[Key::Right, Key::Enter]);
    let run = finish(t);

    run.success();
    p.assert_file_has("forge.yaml", "decisions")
        .assert_file_has("forge.yaml", "  t/child: personal")
        .assert_file_has("forge.yaml", "  t: project")
        .assert_file_has(".forge/personal/forge.yaml", "t/child: personal");
    // Apply planned again with the new decisions: nothing is left undecided.
    let status = p.status_json();
    section_lacks(&status, "undecided", RULE);
    section_lacks(&status, "undecided", CHILD);
    section_has(&status, "personal", CHILD);
}

#[test]
fn s07_27_a_decisions_mapping_on_one_line_is_added_to_in_place() {
    let p = project();
    let file = |own: &str| format!("{}decisions: {{t/child: project{own}}}  # ours\n", bundled_off());
    p.forge_yaml(file("").as_str());
    let mut t = apply_at_terminal(&p);

    t.press(&[Key::Right, Key::Enter]);
    finish(t).success();

    p.assert_file_eq("forge.yaml", &file(", t: personal"));
    p.assert_file_has(".forge/personal/forge.yaml", "t: personal");
}

#[test]
fn s07_27_b_decisions_forge_cannot_add_to_get_nothing_in_either_file() {
    let p = project();
    let file = format!("all: &all {{t/child: project}}\n{}decisions: *all\n", bundled_off());
    p.forge_yaml(file.as_str());
    let mut t = p.commit("init").forge_cmd().arg("apply").terminal();
    t.expect("forge.yaml");
    t.finish();
    p.assert_file_eq("forge.yaml", &file).assert_absent(".forge/personal/forge.yaml");
}

#[test]
fn s07_28_with_yes_nothing_is_asked_and_items_stay_undecided() {
    let p = project();

    p.apply();
    let status = p.status_json();

    p.assert_absent("forge.yaml");
    section_has(&status, "undecided", RULE);
}

// ----- accept -----

#[test]
fn s07_29_a_an_accept_entry_needs_a_file_or_a_text() {
    let p = project();
    p.forge_yaml("accept:\n  - rule: t/no-todo\n    reason: \"kept\"\n");

    let run = p.forge(["check", "--all"]);

    run.exit(2).stderr_has("forge: forge.yaml: /accept/0").stderr_has("give file, text or both");
}

#[test]
fn s07_29_b_an_accept_entry_names_a_rule_never_a_pack() {
    let p = project();
    p.forge_yaml("accept:\n  - rule: t\n    file: \"app.txt\"\n    reason: \"kept\"\n");

    let run = p.forge(["check", "--all"]);

    run.exit(2).stderr_has("forge: forge.yaml: /accept/0/rule");
}

/// A project whose `t/no-todo` says `TODO <word> is left` for each TODO, over two files, with this `accept` list.
fn accepted(accept: Value) -> Project {
    let p = Project::new();
    p.pack(&Pack::new("t").rule(
        "no-todo",
        json!({
            "description": "No TODO is left in the text files.",
            "scope": {"files": ["**/*.txt"]},
            "enforce": [{"grep": {"patterns": [{"pattern": "TODO ([a-z]+)", "says": "TODO {1} is left"}]}}],
            "tests": {"match": [file_case("a.txt", "TODO one\n")], "no_match": [file_case("a.txt", "TODO\n")]}
        }),
    ));
    p.file("app.txt", "x\nTODO one\nTODO two\n");
    p.file("notes/b.txt", "TODO three\n");
    p.forge_yaml(json!({"accept": accept}));
    p
}

#[test]
fn s07_30_a_a_file_glob_holds_the_findings_of_its_rule() {
    let p = accepted(json!([{"rule": RULE, "file": "notes/**", "reason": "notes are drafts"}]));

    let run = p.check_all();

    assert_eq!(run.finding_messages(RULE), vec!["TODO one is left", "TODO two is left"], "{run:?}");
}

#[test]
fn s07_30_b_a_text_holds_the_finding_whose_message_it_equals() {
    let p = accepted(json!([{"rule": RULE, "text": "  TODO one is left ", "reason": "known"}]));

    let run = p.check_all();

    assert_eq!(run.finding_messages(RULE), vec!["TODO two is left", "TODO three is left"], "{run:?}");
}

#[test]
fn s07_30_c_a_text_with_its_path_line_prefix_holds_the_finding() {
    let p = accepted(json!([{"rule": RULE, "text": "app.txt:2 TODO one is left", "reason": "known"}]));

    let run = p.check_all();

    assert_eq!(run.finding_messages(RULE), vec!["TODO two is left", "TODO three is left"], "{run:?}");
}

#[test]
fn s07_31_a_finding_about_no_file_is_never_held_by_a_file_entry() {
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .tool("gg", gg_out("printf 'the whole project is wrong\\n'", Some(message_findings())))
            .rule("no-todo", run_rule("gg", "out")),
    );
    p.file("app.txt", "x\n");
    p.forge_yaml(json!({"accept": [{"rule": RULE, "file": "**", "reason": "everything"}]}));

    let run = p.check_all();

    run.exit(1).has_finding(RULE);
}

/// A project whose `t/no-todo` is a `no-increase` TODO count over the text files, both files gaining one in the
/// staged change: one finding about both paths, with this `accept` list.
fn counted(accept: Value) -> Project {
    let p = Project::new();
    p.pack(&Pack::new("t").rule(
        "no-todo",
        json!({
            "description": "No TODO is added.",
            "scope": {"files": ["**/*.txt"]},
            "enforce": [{"grep": {"pattern": "TODO", "mode": "no-increase"}}],
            "tests": {
                "match": [{"head": {"a.txt": "TODO\n"}, "files": {"a.txt": "TODO\nTODO\n"}}],
                "no_match": [{"head": {"a.txt": "TODO\n"}, "files": {"a.txt": "TODO\nfine\n"}}]
            }
        }),
    ));
    p.file("app.txt", "x\n").file("notes/b.txt", "x\n").commit("init");
    p.file("app.txt", "x\nTODO\n").file("notes/b.txt", "x\nTODO\n").stage(&["app.txt", "notes/b.txt"]);
    p.forge_yaml(forge_tests::Doc::from(json!({"accept": accept})));
    p
}

#[test]
fn s07_31_b_a_count_is_held_only_when_every_one_of_its_paths_matches() {
    let one = counted(json!([{"rule": RULE, "file": "app.txt", "reason": "kept"}]));
    let both = counted(json!([{"rule": RULE, "file": "**/*.txt", "reason": "kept"}]));

    let (one, both) = (one.check_changed(), both.check_changed());

    one.exit(1).has_finding(RULE);
    both.success().no_finding(RULE);
}

#[test]
fn s07_32_a_held_finding_is_dropped_and_later_phases_run() {
    let p = Project::new();
    p.pack(&Pack::new("t").rule("no-todo", grep_rule("TODO")).rule("tests", shell_rule("test", CLEAN_SHELL)));
    p.file("app.txt", "x\n").commit("init");
    p.file("app.txt", "x\nTODO\n").stage(&["app.txt"]);
    p.forge_yaml(json!({"accept": [{"rule": RULE, "file": "app.txt", "reason": "kept"}]}));

    let run = p.check_changed();

    run.success().no_finding(RULE);
    run.ran("t/tests");
}

#[test]
fn s07_33_a_file_entry_holds_every_finding_of_its_rule_in_those_files_only() {
    let p = accepted(json!([{"rule": RULE, "file": "app.txt", "reason": "kept"}]));

    let run = p.check_all();

    assert_eq!(
        finding_tuples(&run, RULE),
        vec![("notes/b.txt".to_string(), 1, "TODO three is left".to_string())],
        "{run:?}"
    );
}

#[test]
fn s07_32_b_explain_and_status_show_each_accept_entry_with_its_reason() {
    let p = accepted(json!([
        {"rule": RULE, "file": "notes/**", "reason": "notes are drafts"},
        {"rule": RULE, "file": "app.txt", "text": "TODO one is left", "reason": "kept for the demo"},
    ]));
    let entries = json!([
        {"rule": RULE, "file": "notes/**", "reason": "notes are drafts"},
        {"rule": RULE, "file": "app.txt", "text": "TODO one is left", "reason": "kept for the demo"},
    ]);
    let shown = format!(
        "Accepted:\n  {RULE} (notes/**): notes are drafts\n  {RULE} (app.txt, TODO one is left): kept for the demo\n"
    );

    for command in [&["explain", RULE][..], &["status"]] {
        assert!(p.forge(command).success().stdout.contains(&shown), "{command:?}");
        assert_eq!(p.forge(command.iter().chain(&["--json"])).success().json()["accepted"], entries, "{command:?}");
    }
}

// ----- roles and pack settings -----

/// A project whose role `drafts` (files `drafts/**`) scopes `t/no-todo`, with `forge_yaml`.
fn roles_project(forge_yaml: &str) -> Project {
    let p = Project::new();
    p.pack(&Pack::new("t").role("drafts", json!({"description": "Drafts.", "files": ["drafts/**"]})).rule(
        "no-todo",
        json!({
            "description": "No TODO in drafts.",
            "scope": {"files": ["@drafts"]},
            "enforce": [{"grep": {"pattern": "TODO"}}],
            "tests": {
                "match": [file_case("drafts/a.txt", "TODO a\n")],
                "no_match": [file_case("drafts/a.txt", "fine\n")]
            }
        }),
    ));
    p.file("drafts/a.txt", "TODO a\n");
    p.file("notes/b.txt", "TODO b\n");
    p.forge_yaml(forge_yaml);
    p
}

#[test]
fn s07_34_a_roles_add_adds_patterns() {
    let p = roles_project("roles:\n  drafts: {add: [\"notes/**\"]}\n");

    let run = p.check_all();

    run.has_finding_at(RULE, "drafts/a.txt").has_finding_at(RULE, "notes/b.txt");
}

#[test]
fn s07_34_b_roles_set_replaces_them() {
    let p = roles_project("roles:\n  drafts: {set: [\"notes/**\"]}\n");

    let run = p.check_all();

    assert_eq!(run.finding_paths(RULE), ["notes/b.txt"], "{run:?}");
}

#[test]
fn s07_34_c_add_and_set_together_are_refused() {
    let p = roles_project("roles:\n  drafts: {add: [\"a/**\"], set: [\"b/**\"]}\n");

    let run = p.forge(["check", "--all"]);

    run.exit(2).stderr_has("forge: forge.yaml: /roles/drafts");
}

/// Pack `t` declaring a setting `word` (a string), its rule passing only when the setting is `hello`.
fn settings_pack() -> Pack {
    Pack::new("t")
        .field("settings", json!({"properties": {"word": {"type": "string"}}}))
        .rule("word", shell_rule("lint", r#"[ "{setting.word}" = hello ] || exit 1"#))
}

#[test]
fn s07_35_a_section_is_validated_against_the_packs_shape() {
    let p = Project::new();
    p.pack(&settings_pack());
    p.file("app.txt", "x\n");
    p.forge_yaml("settings:\n  t: {word: 5}\n");

    let run = p.forge(["check", "--all"]);

    run.exit(2).stderr_has("forge: forge.yaml: /settings/t/word: ");
}

#[test]
fn s07_36_a_a_section_for_a_pack_without_settings_is_refused() {
    let p = project();
    p.forge_yaml("settings:\n  t: {word: hello}\n");

    let run = p.forge(["check", "--all"]);

    run.exit(2).stderr_has("forge: forge.yaml: /settings/t");
}

#[test]
fn s07_36_b_a_section_is_read_whether_its_pack_is_active_or_not() {
    let p = Project::new();
    p.pack(&settings_pack().when(json!({"files": ["never-here/**"]})));
    p.file("app.txt", "x\n");
    p.forge_yaml("settings:\n  t: {word: 5}\n");

    let run = p.forge(["check", "--all"]);

    run.exit(2).stderr_has("forge: forge.yaml: /settings/t/word: ");
}

#[test]
fn s07_37_a_packs_settings_reach_its_rules_shell_actions() {
    let hello = Project::new();
    hello.pack(&settings_pack());
    hello.file("app.txt", "x\n");
    hello.forge_yaml("settings:\n  t: {word: hello}\n");
    let other = Project::new();
    other.pack(&settings_pack());
    other.file("app.txt", "x\n");
    other.forge_yaml("settings:\n  t: {word: goodbye}\n");

    let passes = hello.check_all();
    let fails = other.check_all();

    passes.success().ran("t/word");
    fails.exit(1).has_finding("t/word");
}

#[test]
fn s07_24_b_an_item_the_project_left_off_and_this_person_takes_is_reported_as_it_binds() {
    let p = project();
    p.forge_yaml("decisions:\n  t: {off: \"not for everyone\"}\n");
    p.personal_yaml("decisions:\n  t/no-todo: personal\n");

    let status = p.status_json();
    section_has(&status, "personal", RULE);
    section_lacks(&status, "off", RULE);
    section_has(&status, "off", CHILD);
    p.forge(["status"]).success().stdout_has("off, taken: not for everyone");
    p.forge(["explain", RULE]).success().stdout_has("off, taken: not for everyone");
}
