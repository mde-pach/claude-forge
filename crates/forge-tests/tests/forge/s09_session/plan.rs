//! 09 "The session plan": 09.18–09.22.

use forge_tests::{Pack, Project, json};

use super::support::*;

#[test]
fn s09_18_a_policy_that_became_active_applies_from_the_next_call() {
    let p = ready(&[Pack::new("acme").when(json!({"files": ["release.cfg"]})).policy("shipit", SHIPIT_DENY)]);
    let s = p.session();
    s.session_start("startup");
    s.pre_tool(&s.bash("shipit now")).no_opinion();
    p.file("release.cfg", "channel = stable\n");
    s.pre_tool(&s.bash("shipit now")).denies(SHIPIT_REASON);
}

#[test]
fn s09_19_a_new_package_manager_brings_its_guard_at_the_next_call() {
    let p = Project::new();
    p.file("pyproject.toml", "[project]\nname = \"shop\"\nversion = \"0\"\n");
    p.file("uv.lock", "version = 1\n");
    p.file("shop.py", "print(1)\n");
    // the bundled safety pack asks before any package is added
    p.forge_yaml(serde_json::json!({"packs": {"remove": ["safety"]}}));
    p.commit("init");
    p.apply();
    p.commit("apply");
    let s = p.session();
    s.pre_tool(&s.bash("poetry add httpx")).denies("");
    s.pre_tool(&s.bash("uv add httpx")).not_refused();

    p.remove("uv.lock");
    p.file("pyproject.toml", "[tool.poetry]\nname = \"shop\"\n");
    p.file("poetry.lock", "");
    s.pre_tool(&s.bash("poetry add httpx")).not_refused();
    s.pre_tool(&s.bash("uv add httpx")).denies("");
}

#[test]
fn s09_20_the_plan_is_rebuilt_only_when_an_input_changed() {
    let p = ready(&[acme()]);
    let s = p.session();
    s.pre_tool(&s.bash("shipit now")).denies(SHIPIT_REASON);
    let cache = p.repo_state().join("plan");
    // Aged, so a rewrite shows in the modification times whatever their resolution.
    forge_tests::files::files_below(&cache).iter().for_each(|f| forge_tests::files::age(f));
    let first = mtimes(&cache, &[]);
    assert!(!first.is_empty(), "no session plan cache under {}", cache.display());

    p.file("notes.txt", "an unrelated file\n");
    s.pre_tool(&s.bash("shipit now")).denies(SHIPIT_REASON);
    assert_eq!(mtimes(&cache, &[]), first, "the plan was rebuilt with no input changed");

    p.forge_yaml("decisions:\n  acme/shipit: {off: shipping is manual here}\n");
    s.pre_tool(&s.bash("shipit now")).no_opinion();
    assert_ne!(mtimes(&cache, &[]), first, "the plan was not rebuilt after forge.yaml changed");
}

#[test]
fn s09_20_b_an_edit_that_changes_no_answer_leaves_the_plan() {
    // acme is active where a `.cfg` file says `channel = stable`: a content condition over a broad glob.
    let acme = acme().when(json!({"content": {"files": ["**/*.cfg"], "pattern": "^channel = stable"}}));
    let p = ready(&[acme]);
    p.file("release.cfg", "channel = stable\n").file("other.cfg", "colour = blue\n").commit("cfg");
    let s = p.session();
    s.pre_tool(&s.bash("shipit now")).denies(SHIPIT_REASON);
    let cache = p.repo_state().join("plan");
    forge_tests::files::files_below(&cache).iter().for_each(|f| forge_tests::files::age(f));
    let first = mtimes(&cache, &[]);

    // other.cfg is read by the condition, but its answer stays "no line".
    p.file("other.cfg", "colour = green\n");
    s.pre_tool(&s.bash("shipit now")).denies(SHIPIT_REASON);
    assert_eq!(mtimes(&cache, &[]), first, "the plan was rebuilt though no answer changed");

    // release.cfg's answer changes: the plan is rebuilt and the pack is no longer active.
    p.file("release.cfg", "channel = beta\n");
    s.pre_tool(&s.bash("shipit now")).no_opinion();
    assert_ne!(mtimes(&cache, &[]), first, "the plan was not rebuilt after an answer changed");
}

#[test]
fn s09_21_without_a_record_no_policy_is_active() {
    let p = Project::new();
    p.pack(&acme());
    p.commit("init");
    let s = p.session();
    s.pre_tool(&s.bash("shipit now")).no_opinion();
    s.pre_tool(&s.bash("deploy prod")).no_opinion();
}

#[test]
fn s09_22_a_plan_that_fails_answers_no_opinion() {
    let p = ready(&[acme()]);
    let before = p.session();
    before.pre_tool(&before.bash("shipit now")).denies(SHIPIT_REASON);
    p.file(".forge/packs/acme/rules/broken.yaml", "description: [unclosed\n");
    let s = p.session();
    // No fallback to the recorded policies: no opinion on every tool call.
    s.pre_tool(&s.bash("shipit now")).no_opinion();
    s.pre_tool(&s.bash("deploy prod")).no_opinion();
    // `forge status` (which reads the notes) refuses packs that do not load: mend them first.
    p.remove(".forge/packs/acme/rules/broken.yaml");
    p.assert_note("forge-failure");
}

#[test]
fn s09_22_b_the_note_names_every_load_issue_a_command_prints() {
    let p = ready(&[acme()]);
    p.file(".forge/packs/acme/rules/broken.yaml", "description: [unclosed\n");
    p.file(".forge/packs/acme/rules/also-broken.yaml", "description: [unclosed too\n");
    let check = p.forge(["check"]);
    check.exit(2);
    let issues: Vec<&str> = check
        .stderr
        .lines()
        .map(|l| l.trim_start_matches("forge: "))
        .filter(|l| l.starts_with(".forge/packs/acme/rules/"))
        .collect();
    assert!(issues.len() >= 2, "every load issue is printed\n{check:?}");
    let s = p.session();
    s.pre_tool(&s.bash("ls")).no_opinion();
    p.remove(".forge/packs/acme/rules/broken.yaml");
    p.remove(".forge/packs/acme/rules/also-broken.yaml");
    let notes: Vec<String> =
        p.take_notes_of("forge-failure").iter().map(|n| n["text"].as_str().unwrap_or_default().to_string()).collect();
    for issue in issues {
        assert!(notes.iter().any(|n| n.contains(issue)), "the hook's note lacks {issue:?}: {notes:#?}");
    }
}
