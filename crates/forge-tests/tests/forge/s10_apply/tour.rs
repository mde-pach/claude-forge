//! 10 "At a terminal: the tour": 10.79–10.84. Each test runs `forge apply` under a pseudo-terminal and reads the
//! tour's screen as a person would.

use forge_tests::gg::grep_rule;
use forge_tests::{Key, Pack, Project, Terminal, json};

use super::apply::{undecided, with_a_new_rule};
use super::*;

/// `forge apply` at a terminal, its Rules stage on the screen.
fn tour(p: &Project) -> Terminal {
    let mut t = p.forge_cmd().arg("apply").terminal();
    t.expect_screen("Who should these rules bind?");
    t
}

/// A committed project with pack `t` (`t/no-todo`) and its child `t/child` (`t/child/no-fixme`), both undecided.
fn tree() -> Project {
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .rule("no-todo", grep_rule("TODO"))
            .child(Pack::new("child").rule("no-fixme", grep_rule("FIXME"))),
    );
    p.file("app.txt", "TODO one\nFIXME two\n");
    p.forge_yaml(bundled_off()).commit("init");
    p
}

#[test]
fn s10_79_a_the_tour_takes_the_terminal_and_its_lines_come_after() {
    let p = undecided();
    let mut t = tour(&p);
    t.expect_screen(" Steps ").expect_screen(" forge apply ");
    t.press(&[Key::Tab]).expect_screen("YOUR FILES").press(&[Key::Tab]);
    let run = t.finish();

    run.success().stdout_has("forge: applied ").stdout_has("forge: next: sessions started from now on use these rules");
}

#[test]
fn s10_79_b_esc_ends_apply_and_writes_nothing_more() {
    let p = undecided();
    let mut t = tour(&p);
    t.press(&[Key::Esc]);
    let run = t.finish();

    run.exit(1).stdout_has("forge: cancelled; nothing written");
    p.assert_absent("forge.lock").assert_file_eq("forge.yaml", &bundled_off());
}

#[test]
fn s10_80_a_each_pack_says_why_it_is_active_and_what_it_holds() {
    let p = tree();
    let mut t = tour(&p);
    t.expect_screen(" t ").expect_screen("Here because").expect_screen("1 · space shows them under the pack");
    t.expect_screen("Project (default)").expect_screen(" Me ").expect_screen(" Off ");
    // The child is the next step, its default its parent's answer.
    t.press(&[Key::Right, Key::Enter]).expect_screen(" t › child ");
    t.expect_screen("Written to forge.yaml as personal");
}

#[test]
fn s10_80_b_a_pack_decided_before_is_answered() {
    let p = with_a_new_rule();
    let mut t = tour(&p);
    t.expect_screen(" acme ").expect_screen("1 new since the last apply");
    // acme stands as decided: confirming it ends the stage, recording nothing; nothing else is asked.
    t.press(&[Key::Enter]);
    t.finish().success();
    p.assert_file_lacks("forge.yaml", "acme/no-fixme");
}

// That the stage opens; what an answer replaces in the file is s10_82_a's.
#[test]
fn s10_80_c_the_stage_opens_with_everything_decided() {
    let p = with_a_new_rule();
    let mut t = tour(&p);
    t.expect_screen(" acme ").press(&[Key::Enter]);
    t.finish().success();
    // Nothing undecided nor new now: the stage still opens, so an answer can be changed.
    let mut t = tour(&p);
    t.expect_screen(" acme ").press(&[Key::Right, Key::Enter]);
    t.finish().success();
    p.assert_file_has("forge.yaml", "  acme: personal");
}

#[test]
fn s10_81_space_lists_a_packs_rules_each_with_its_description() {
    let p = tree();
    let mut t = tour(&p);
    t.press(&[Key::Space]).expect_screen("• no-todo");
    t.press(&[Key::Down]).expect_screen("claude-forge explain t/no-todo").expect_screen("Follows t (project).");
    t.press(&[Key::Space]).expect_screen("space shows them under the pack");
    assert!(!t.screen().contains("• no-todo"), "the rules are still listed:\n{}", t.screen());
}

#[test]
fn s10_82_a_an_answer_replaces_the_entry_it_changes() {
    let p = with_a_new_rule();
    let mut t = tour(&p);
    t.press(&[Key::Right, Key::Enter]);
    t.finish().success();
    p.assert_file_has("forge.yaml", "  acme: personal").assert_file_lacks("forge.yaml", "acme: project");
}

#[test]
fn s10_82_b_a_child_with_its_parents_answer_gets_no_entry() {
    let p = tree();
    let mut t = tour(&p);
    t.press(&[Key::Enter]).expect_screen(" t › child ").press(&[Key::Enter]);
    t.expect_screen("YOUR FILES").press(&[Key::Tab]);
    t.finish().success();
    p.assert_file_has("forge.yaml", "  t: project").assert_file_lacks("forge.yaml", "t/child");
}

#[test]
fn s10_82_c_the_answer_given_is_what_holds_after_whatever_was_decided_before() {
    // the child had an entry of its own, and is answered as its parent is
    let p = tree();
    p.forge_yaml(format!("{}decisions:\n  t: project\n  t/child: {{off: \"not yet\"}}\n", bundled_off()));
    let mut t = tour(&p);
    t.press(&[Key::Down]).expect_screen(" t › child ").press(&[Key::Left, Key::Left, Key::Enter]);
    t.expect_screen(" Forge's files ").press(&[Key::Tab]);
    t.finish().success();
    assert!(!p.status_json()["off"].to_string().contains("t/child"), "{}", p.read("forge.yaml"));

    // a person who took the pack answers off
    let p = tree();
    p.forge_yaml(format!("{}decisions:\n  t: personal\n", bundled_off()));
    p.personal_yaml("decisions:\n  t: personal\n");
    let mut t = tour(&p);
    t.press(&[Key::Right, Key::Enter]).expect_screen("Why").press(&[Key::Enter]);
    t.expect_screen(" Forge's files ").press(&[Key::Tab]);
    t.finish().success();
    assert!(!p.status_json()["personal"].to_string().contains("t/no-todo"), "{}", p.read("forge.yaml"));
}

#[test]
fn s10_82_e_a_child_answered_off_is_off_for_a_person_who_took_its_parent() {
    let p = tree();
    p.forge_yaml(format!("{}decisions:\n  t: personal\n", bundled_off()));
    p.personal_yaml("decisions:\n  t: personal\n");
    let mut t = tour(&p);
    t.press(&[Key::Down]).expect_screen(" t › child ").press(&[Key::Right, Key::Enter]);
    t.expect_screen("Why").send("not for me").press(&[Key::Enter]);
    t.expect_screen(" Forge's files ").press(&[Key::Tab]);
    t.finish().success();

    p.assert_file_has(".forge/personal/forge.yaml", "  t/child: {off: \"not for me\"}");
    let personal = p.status_json()["personal"].to_string();
    assert!(personal.contains("t/no-todo") && !personal.contains("t/child/no-fixme"), "{personal}");

    // and taken again
    let mut t = tour(&p);
    t.press(&[Key::Down]).expect_screen(" t › child ").press(&[Key::Left, Key::Enter]);
    t.finish().success();
    let line = json!({"id": "t/child/no-fixme", "taken": true});
    let personal = &p.status_json()["personal"];
    assert!(personal.as_array().is_some_and(|l| l.contains(&line)), "{}", p.read(".forge/personal/forge.yaml"));
}

#[test]
fn s10_82_d_an_entry_is_replaced_in_the_file_as_it_is_written() {
    let p = with_a_new_rule();
    let off = bundled_off().replace('\n', "\r\n");
    p.file(
        "forge.yaml",
        &format!("{off}\"decisions\" : # ours\r\n    acme:   project   # agreed in May\r\n# the end\r\n"),
    );
    let mut t = tour(&p);
    t.press(&[Key::Right, Key::Enter]);
    t.finish().success();
    p.assert_file_eq(
        "forge.yaml",
        &format!("{off}\"decisions\" : # ours\r\n    acme: personal   # agreed in May\r\n# the end\r\n"),
    );
}

#[test]
fn s10_83_a_forges_files_come_first_then_the_proposals() {
    let p = undecided();
    let mut t = tour(&p);
    t.press(&[Key::Enter]).expect_screen(" Forge's files ").expect_screen("Write them");
    t.press(&[Key::Enter]).expect_screen(" Commit check ").press(&[Key::Right, Key::Enter]);
    t.finish().success();
    p.assert_absent(".git/hooks/pre-commit");
}

#[test]
fn s10_83_b_a_skipped_setup_asks_its_reason() {
    let p = Project::new();
    p.pack(&Pack::new("acme").role(ANY_FILE, any_file_role()).setup("ignore-build", ignore_setup("Acme", "build/")));
    p.file("README.txt", "A test project.\n");
    p.forge_yaml(format!("{}decisions:\n  acme: project\n", bundled_off())).commit("init");
    let mut t = p.forge_cmd().arg("apply").terminal();
    // Forge's files, then the commit check, then the setup, skipped with a reason.
    t.expect_screen("Write them").press(&[Key::Enter]);
    t.expect_screen(" Commit check ").press(&[Key::Enter]);
    t.expect_screen("Accept").press(&[Key::Right, Key::Enter]).expect_screen("Why skip it?");
    t.send("we keep build").press(&[Key::Enter]);
    t.finish().success();
    p.assert_file_has("forge.yaml", "acme/ignore-build: {off: \"we keep build\"}").assert_absent(".gitignore");
}

#[test]
fn s10_84_the_tools_stage_shows_each_tool_as_it_installs() {
    let p = Project::new();
    p.file("pyproject.toml", "[project]\nname = \"shop\"\nversion = \"0\"\n\n[tool.ruff]\nline-length = 100\n");
    p.file("shop.py", "def total(xs: list[int]) -> int:\n    return sum(xs)\n");
    p.commit("init");
    let mut t = tour(&p);
    t.press(&[Key::Tab]).expect_screen("YOUR FILES").press(&[Key::Tab]);
    t.expect("Forge's checks run these copies").expect("of ").expect("ready").expect("ruff").expect("waiting");
    t.finish().success();
}

/// Two configs of a tool, and a setup that edits one of them.
fn two_configs() -> Project {
    let p = Project::new();
    p.file("pyproject.toml", "[project]\nname = \"shop\"\nversion = \"0\"\n");
    p.file("ruff.toml", "line-length = 100\n").file("pk/ruff.toml", "line-length = 90\n");
    p.file("shop.py", "def total(xs: list[int]) -> int:\n    return sum(xs)\n").file("pk/one.py", "ONE = 1\n");
    p.file("pk/pyproject.toml", "[project]\nname = \"pk\"\nversion = \"0\"\n");
    p.pack(&Pack::new("acme").rule("no-todo", TODO_RULE).setup(
        "level",
        json!({"title": "Acme", "actions": [
            {"toml": {"file": "ruff.toml", "table": "acme", "keys": {"level": "high"}}, "what": "add acme.level"},
        ]}),
    ));
    p.commit("init");
    p
}

/// The tour of `p` at its first step after Forge's files and the commit check, both accepted.
fn past_the_first_files(p: &Project) -> Terminal {
    let mut t = tour(p);
    t.press(&[Key::Tab]).expect_screen("Write them").press(&[Key::Enter]);
    t.expect_screen("Your own commits are checked too").press(&[Key::Enter]);
    t
}

#[test]
fn s10_83_c_a_step_shows_every_file_its_answer_covers() {
    let p = two_configs();
    let mut t = past_the_first_files(&p);
    t.expect_screen("its include is added to pk/ruff.toml, ruff.toml.");
}

#[test]
fn s10_83_d_an_answer_is_kept_when_the_write_changes_what_a_setup_edits() {
    let p = two_configs();
    let mut t = past_the_first_files(&p);
    t.expect_screen("its include is added to").press(&[Key::Enter]);
    t.expect_screen("mark forge.lock and").press(&[Key::Enter]);
    t.expect_screen("add acme.level?").press(&[Key::Right, Key::Enter]).expect_screen("Why skip it?");
    t.send("not our level").press(&[Key::Enter]);
    t.finish().success();
    p.assert_file_has("ruff.toml", ".forge/tools/ruff.settings.toml").assert_file_lacks("ruff.toml", "acme");
    p.assert_file_has("forge.yaml", "acme/level: {off: \"not our level\"}");
}

#[test]
fn s10_83_e_a_no_to_one_tool_leaves_the_other_its_place_in_the_same_file() {
    let p = Project::new();
    p.file(
        "pyproject.toml",
        "[project]\nname = \"shop\"\nversion = \"0\"\n\n[tool.ruff]\nline-length = 100\n\n[tool.ty.rules]\nall = \"warn\"\n",
    );
    p.file("shop.py", "def total(xs: list[int]) -> int:\n    return sum(xs)\n").commit("init");
    let mut t = past_the_first_files(&p);
    t.expect_screen("its include is added to pyproject.toml").press(&[Key::Enter]);
    t.expect_screen("Forge's ty settings").press(&[Key::Right, Key::Enter]);
    t.expect_screen("mark forge.lock and").press(&[Key::Enter]);
    t.finish().success();
    p.assert_file_has("pyproject.toml", ".forge/tools/ruff.settings.toml")
        .assert_file_lacks("pyproject.toml", "forge/tools/ty");
    p.assert_file_has("forge.yaml", "declined at forge apply");
}
