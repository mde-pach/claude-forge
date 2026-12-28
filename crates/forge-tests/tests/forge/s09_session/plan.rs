//! 09 "The session plan": 09.18–09.22.

use forge_tests::{Pack, Project, Value, json};

use super::support::*;

#[test]
fn s09_17_a_hook_resolves_its_project_and_lists_it_once() {
    let p = ready(&[acme()]);
    let s = p.session().started().prompted("tidy the notes");
    let log = p.debug_log();
    // where the project is, and its files
    let resolved_once = |hook: &str| {
        let runs = log.take_runs(&["git"]);
        for asked in ["--show-toplevel", "--stage"] {
            let has = |r: &&Value| r["args"].as_array().is_some_and(|args| args.iter().any(|a| a == asked));
            assert_eq!(runs.iter().filter(has).count(), 1, "git {asked} in {hook}: {runs:#?}");
        }
    };

    let call = s.write("notes.txt", "x\n");
    s.pre_tool(&call).not_refused();
    resolved_once("PreToolUse");
    p.file("notes.txt", "x\n");
    s.post_tool(&call, json!({}));
    resolved_once("PostToolUse");
    s.stop().no_opinion();
    resolved_once("Stop");
}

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
    for (path, text) in UV_PROJECT {
        p.file(path, text);
    }
    p.file("shop.py", "print(1)\n");
    // the bundled safety pack asks before any package is added
    p.forge_yaml(json!({"packs": {"remove": ["safety"]}}));
    p.commit_applied();
    let s = p.session();
    s.pre_tool(&s.bash("poetry add httpx")).denies("");
    s.pre_tool(&s.bash("uv add httpx")).not_refused();

    p.remove("uv.lock");
    p.file("pyproject.toml", "[tool.poetry]\nname = \"shop\"\n");
    p.file("poetry.lock", "");
    s.pre_tool(&s.bash("poetry add httpx")).not_refused();
    s.pre_tool(&s.bash("uv add httpx")).denies("");
}

/// The session plan's snapshot as built: the answers it keeps of the repository's listing left out, which a hook
/// that found every other answer the same keeps up to date.
fn built(p: &Project) -> Value {
    let path = p.repo_state().join("snapshot.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("no snapshot at {}: {e}", path.display()));
    let mut snapshot: Value = serde_json::from_str(&text).expect("the snapshot is JSON");
    snapshot["built"].as_object_mut().expect("what it was built from").remove("listing");
    snapshot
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
    let acme = acme().when(json!({"files": ["**/*.cfg"], "content": "^channel = stable"}));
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
fn s09_20_c_a_hook_on_a_snapshot_found_the_same_lists_the_repository_at_most_once() {
    let p = ready(&[acme()]);
    p.session().pre_tool(&p.session().bash("shipit now")).denies(SHIPIT_REASON);
    let first = built(&p);
    let log = p.debug_log();
    let listings = || log.take_runs(&["ls-files"]).len();
    let s = p.session();

    s.pre_tool(&s.bash("shipit now")).denies(SHIPIT_REASON);
    assert!(listings() <= 1, "a Bash call listed the repository more than once");
    s.pre_tool(&s.read("README.txt")).not_refused();
    assert!(listings() <= 1, "a Read listed the repository more than once");
    s.pre_tool(&s.write("notes.txt", "x\n")).not_refused();
    assert!(listings() <= 1, "a Write listed the repository more than once");
    assert_eq!(built(&p), first, "the plan was rebuilt with no input changed");
}

#[test]
fn s09_20_f_a_file_in_a_directory_that_was_empty_rebuilds_the_plan() {
    let p = ready(&[acme().when(json!({"files": ["conf/release.cfg"]}))]);
    std::fs::create_dir(p.root().join("conf")).expect("the directory is made");
    let s = p.session();
    s.pre_tool(&s.bash("shipit now")).no_opinion();
    p.file("conf/release.cfg", "channel = stable\n");
    s.pre_tool(&s.bash("shipit now")).denies(SHIPIT_REASON);
}

#[test]
fn s09_20_g_a_gitignore_edited_in_place_rebuilds_the_plan() {
    let p = ready(&[acme().when(json!({"files": ["release.cfg"]}))]);
    p.file(".gitignore", "release.cfg\n").file("release.cfg", "channel = stable\n");
    let s = p.session();
    s.pre_tool(&s.bash("shipit now")).no_opinion();
    p.file(".gitignore", "other.cfg\n");
    s.pre_tool(&s.bash("shipit now")).denies(SHIPIT_REASON);
}

#[test]
fn s09_20_h_a_file_only_a_fact_signal_names_rebuilds_the_plan() {
    // .yarnrc.yml, a packaging file: a yarn project with it is yarn 2 or later
    let p = Project::new();
    p.file("package.json", "{\"name\": \"web\"}\n").file("yarn.lock", "# yarn lockfile v1\n");
    p.pack(&acme().when(json!({"facts": {"js.yarn": "berry"}})));
    p.commit_applied();
    let s = p.session();
    s.pre_tool(&s.bash("shipit now")).no_opinion();
    p.file(".yarnrc.yml", "nodeLinker: node-modules\n");
    s.pre_tool(&s.bash("shipit now")).denies(SHIPIT_REASON);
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
    p.file("pyproject.toml", &pyproject("shop")).file("pkg/pyproject.toml", &pyproject("pkg"));
    p.file("pkg/inner/pyproject.toml", &pyproject("inner")).file("pkg/release.cfg", "channel = stable\n");
    p.file("pkg/src/m.py", "print(1)\n");
    p.pack(&Pack::new("acme").when(json!({"files": ["release.cfg"]})).policy("shipit", SHIPIT_DENY));
    p.commit_applied();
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

/// Policies and `forge.yaml` alike: the person and the agent are told, at the start and at each prompt, until it is mended.
#[test]
fn s09_22_c_a_project_whose_files_are_refused_says_forge_is_off() {
    let policy = ".forge/packs/acme/policies/broken.yaml";
    for (file, text) in [(policy, "deny: [unclosed\n"), ("forge.yaml", "bogus: 1\n")] {
        let p = ready(&[acme()]);
        let mended = std::fs::read_to_string(p.path(file)).ok();
        p.file(file, text);
        let s = p.session();

        for told in
            [s.session_start("startup"), s.prompt("go"), s.prompt("go on"), p.session().session_start("startup")]
        {
            for says in ["Forge is off in this project", file] {
                told.has_message(says).has_context(says);
            }
            let message = told.system_message().unwrap_or_default();
            assert_eq!(message.matches(file).count(), 1, "said once\n{message}");
        }

        match mended {
            Some(text) => _ = p.file(file, &text),
            None => _ = p.remove(file),
        }
        assert_eq!(s.prompt("again").system_message(), None);
        s.pre_tool(&s.bash("shipit now")).denies(SHIPIT_REASON);
    }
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
    let notes = p.take_note_texts();
    for issue in issues {
        assert!(notes.iter().any(|n| n.contains(issue)), "the hook's note lacks {issue:?}: {notes:#?}");
    }
}

#[test]
fn s06_10_a_hook_on_a_fresh_snapshot_reads_the_packs_from_it() {
    // what the snapshot holds of the packs decides, not the files it was taken from: a text and an alias changed in
    // it alone are the ones a call is judged by
    let p = ready(&[acme().command("shipper", json!({"names": ["shipnow"], "does": "run"}))]);
    let s = p.session();
    s.pre_tool(&s.bash("shipnow shipit now")).denies(SHIPIT_REASON);
    s.pre_tool(&s.bash("sendnow shipit now")).no_opinion();
    let path = p.repo_state().join("snapshot.json");
    let text = std::fs::read_to_string(&path).expect("a snapshot");
    let changed = text.replace("not by hand", "as the snapshot says").replace("shipnow", "sendnow");
    std::fs::write(&path, changed).expect("the snapshot is written");
    s.pre_tool(&s.bash("sendnow shipit now")).denies("as the snapshot says");
    s.pre_tool(&s.bash("shipnow shipit now")).no_opinion();
}

#[test]
fn s06_10_b_an_edit_of_a_manifest_is_judged_by_the_dependency_sources_of_the_snapshot() {
    let adds = json!({
        "description": "Adding a package needs a yes.",
        "ask": {"run": "forge/package-add"},
        "tests": {"match": ["pip install requests"], "no_match": ["true"]},
    });
    let p = ready(&[Pack::new("acme").policy("adds", adds)]);
    p.file("pyproject.toml", "[project]\nname = \"shop\"\nversion = \"0\"\ndependencies = [\"django>=5\"]\n");
    let s = p.session();
    let add = || s.edit("pyproject.toml", "\"django>=5\"", "\"django>=5\", \"httpx\"");
    s.pre_tool(&add()).asks("httpx");
    let path = p.repo_state().join("snapshot.json");
    let text = std::fs::read_to_string(&path).expect("a snapshot");
    std::fs::write(&path, text.replace("project.dependencies", "project.ships")).expect("the snapshot is written");
    s.pre_tool(&add()).not_refused();
}

#[test]
fn s09_20_l_a_plan_that_cannot_be_saved_is_read_and_said() {
    let p = ready(&[acme()]);
    let s = p.session();
    // a directory where the snapshot goes: nothing can be renamed over it
    let at = p.repo_state().join("snapshot.json");
    let _ = std::fs::remove_file(&at);
    std::fs::create_dir_all(at.join("in-the-way")).expect("the directory is made");
    s.pre_tool(&s.bash("shipit now")).denies(SHIPIT_REASON);
    let said = p.take_note_texts();
    assert!(said.iter().any(|t| t.contains("The session plan could not be saved")), "{said:?}");
}
