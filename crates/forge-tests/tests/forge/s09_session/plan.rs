//! 09 "The session plan": 09.18–09.22.

use std::path::Path;

use forge_tests::{Pack, Project, Value, json};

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

/// The session plan's snapshot as built: its directories' times left out, which a hook that found every answer the
/// same keeps up to date.
fn built(p: &Project) -> Value {
    let path = p.repo_state().join("snapshot.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("no snapshot at {}: {e}", path.display()));
    let mut snapshot: Value = serde_json::from_str(&text).expect("the snapshot is JSON");
    snapshot["built"].as_object_mut().expect("what it was built from").remove("dirs");
    snapshot
}

/// Whether the hooks that wrote `log` (`FORGE_DEBUG`) listed the repository's files (`git ls-files`); the log is
/// emptied.
fn listed(log: &Path) -> bool {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let _ = std::fs::remove_file(log);
    text.lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .any(|l| l["args"].as_array().is_some_and(|a| a.iter().any(|x| x == "ls-files")))
}

#[test]
fn s09_20_the_plan_is_rebuilt_only_when_an_input_changed() {
    let p = ready(&[acme()]);
    let s = p.session();
    s.pre_tool(&s.bash("shipit now")).denies(SHIPIT_REASON);
    let first = built(&p);

    p.file("notes.txt", "an unrelated file\n");
    s.pre_tool(&s.bash("shipit now")).denies(SHIPIT_REASON);
    assert_eq!(built(&p), first, "the plan was rebuilt with no input changed");

    p.forge_yaml("decisions:\n  acme/shipit: {off: shipping is manual here}\n");
    s.pre_tool(&s.bash("shipit now")).no_opinion();
    assert_ne!(built(&p), first, "the plan was not rebuilt after forge.yaml changed");
}

#[test]
fn s09_20_b_an_edit_that_changes_no_answer_leaves_the_plan() {
    // acme is active where a `.cfg` file says `channel = stable`: a content condition over a broad glob.
    let acme = acme().when(json!({"content": {"files": ["**/*.cfg"], "pattern": "^channel = stable"}}));
    let p = ready(&[acme]);
    p.file("release.cfg", "channel = stable\n").file("other.cfg", "colour = blue\n").commit("cfg");
    let s = p.session();
    s.pre_tool(&s.bash("shipit now")).denies(SHIPIT_REASON);
    let first = built(&p);

    // other.cfg is read by the condition, but its answer stays "no line".
    p.file("other.cfg", "colour = green\n");
    s.pre_tool(&s.bash("shipit now")).denies(SHIPIT_REASON);
    assert_eq!(built(&p), first, "the plan was rebuilt though no answer changed");

    // release.cfg's answer changes: the plan is rebuilt and the pack is no longer active.
    p.file("release.cfg", "channel = beta\n");
    s.pre_tool(&s.bash("shipit now")).no_opinion();
    assert_ne!(built(&p), first, "the plan was not rebuilt after an answer changed");
}

#[test]
fn s09_20_c_a_snapshot_found_unchanged_is_read_without_listing_the_repository() {
    let p = ready(&[acme()]);
    p.session().pre_tool(&p.session().bash("shipit now")).denies(SHIPIT_REASON);
    let log = p.tmp().join("debug.log");
    let s = p.session().env("FORGE_DEBUG", &log.display().to_string());

    s.pre_tool(&s.bash("shipit now")).denies(SHIPIT_REASON);
    assert!(!listed(&log), "a hook listed the repository though nothing changed");

    // a new file changes its directory: the files are listed once to see whether a condition's glob matches it
    p.file("notes.txt", "an unrelated file\n");
    s.pre_tool(&s.bash("shipit now")).denies(SHIPIT_REASON);
    assert!(listed(&log), "a new file in the repository was never looked at");
    s.pre_tool(&s.bash("shipit now")).denies(SHIPIT_REASON);
    assert!(!listed(&log), "the repository was listed again though nothing changed since");
}

#[test]
fn s09_20_d_a_changed_project_pack_rebuilds_the_plan() {
    let p = ready(&[acme()]);
    let s = p.session();
    s.pre_tool(&s.bash("shipit now")).denies(SHIPIT_REASON);
    p.file(".forge/packs/acme/policies/shipit.yaml", &SHIPIT_DENY.replace("not by hand", "never by hand"));
    s.pre_tool(&s.bash("shipit now")).denies("Shipping is done by the release pipeline, never by hand.");
}

#[test]
fn s09_20_e_the_hook_and_a_command_agree_on_where_a_policy_is_in_effect() {
    // units: the root, `pkg` and `pkg/inner`; acme is active where its unit holds `release.cfg`: `pkg` only, its
    // holding not carried to the unit inside it (03.3)
    let p = Project::new();
    let manifest = |name: &str| format!("[project]\nname = \"{name}\"\nversion = \"0\"\n");
    p.file("pyproject.toml", &manifest("shop")).file("pkg/pyproject.toml", &manifest("pkg"));
    p.file("pkg/inner/pyproject.toml", &manifest("inner")).file("pkg/release.cfg", "channel = stable\n");
    p.file("pkg/src/m.py", "print(1)\n");
    p.pack(&Pack::new("acme").when(json!({"files": ["release.cfg"]})).policy("shipit", SHIPIT_DENY));
    p.commit("init");
    p.apply();
    p.commit("apply");
    let explained = p.forge(["explain", "acme/shipit"]);
    explained.success();
    assert!(explained.stdout.contains("holds in pkg") && !explained.stdout.contains("pkg/inner"), "{explained:?}");
    let s = p.session();
    let from = |dir: &str| {
        let cwd = p.root().join(dir).display().to_string();
        let call =
            json!({"tool_name": "Bash", "tool_input": {"command": "shipit now"}, "tool_use_id": "t", "cwd": cwd});
        s.hook("pre-tool", "PreToolUse", call)
    };
    from("pkg").denies(SHIPIT_REASON);
    from("pkg/src").denies(SHIPIT_REASON);
    from("").no_opinion();
    from("pkg/inner").no_opinion();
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
