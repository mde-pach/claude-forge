//! 10 "Apply": 10.1–10.14 (10.8: see the chapter's module).

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;

use forge_tests::{Pack, Project};

use super::*;

/// Every path a record names (files, entries' files, includes' and blocks' files, runtime paths).
fn recorded_paths(record: &std::path::Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for table in ["files", "runtime"] {
        out.extend(record_table(record, table).into_iter().filter_map(|e| e.get("path").cloned()));
    }
    for table in ["entries", "includes", "blocks"] {
        out.extend(record_table(record, table).into_iter().filter_map(|e| e.get("file").cloned()));
    }
    out
}

#[test]
fn s10_1_apply_writes_the_change_set_and_the_record_only() {
    let p = fresh();
    let before = tree(p.root(), &[".git"]);
    p.apply();
    let after = tree(p.root(), &[".git"]);

    let mut allowed = recorded_paths(&p.path("forge.lock"));
    allowed.extend(recorded_paths(&p.machine_record()));
    allowed.insert("forge.lock".into());
    for (path, bytes) in &after {
        if before.get(path) != Some(bytes) {
            assert!(
                allowed.iter().any(|a| path == a || path.starts_with(&format!("{a}/"))),
                "apply wrote {path}, which no record lists"
            );
        }
    }
    assert!(p.exists("forge.lock"));
    p.forge(["diff"]).success();
}

#[test]
fn s10_2_a_second_apply_is_up_to_date() {
    let p = fresh();
    p.apply();
    let files = tree(p.root(), &[".git/objects", ".git/logs"]);
    let times = mtimes(p.root(), &[".git/objects", ".git/logs"]);
    let run = p.forge(["apply", "--yes"]);
    run.success().stderr_has("forge: up to date");
    assert_eq!(tree(p.root(), &[".git/objects", ".git/logs"]), files);
    assert_eq!(mtimes(p.root(), &[".git/objects", ".git/logs"]), times, "a file was rewritten");
}

#[test]
fn s10_3_the_same_inputs_give_the_same_change_set() {
    let p = fresh();
    let first = p.forge(["diff", "--json"]);
    let second = p.forge(["diff", "--json"]);
    assert_eq!(first.json(), second.json());
    assert_eq!(p.forge(["apply", "--dry-run"]).stdout, p.forge(["apply", "--dry-run"]).stdout);
}

#[test]
fn s10_4_two_clones_get_byte_identical_shared_artifacts() {
    let a = fresh();
    let b = fresh();
    assert_eq!(a.head(), b.head(), "the two clones are not at the same commit");
    a.apply();
    b.apply();
    let mut shared = recorded_files(&a.path("forge.lock"));
    shared.extend(["forge.lock", ".claude/settings.json", ".mcp.json"].map(String::from));
    let read = |p: &Project, rel: &str| p.exists(rel).then(|| p.read(rel));
    for rel in shared {
        assert_eq!(read(&a, &rel), read(&b, &rel), "{rel} differs between the clones");
    }
}

#[test]
fn s10_5_stuck_changes_stop_apply() {
    let p = fresh();
    p.apply();
    let norms = norms_file(&p);
    p.file(&norms, "edited by hand\n");
    let run = p.forge(["apply", "--yes"]);
    run.exit(1).stderr_has(STOPPED);
    let text = run.output();
    assert!(text.contains(&norms) && text.contains("modified"), "{text}");
    p.assert_file_eq(&norms, "edited by hand\n");
}

#[test]
fn s10_6_force_overwrites_but_never_a_block_without_markers() {
    let p = fresh();
    p.apply();
    let norms = norms_file(&p);
    let want = p.read(&norms);
    p.file(&norms, "edited by hand\n");
    p.forge(["apply", "--yes", "--force"]).success();
    p.assert_file_eq(&norms, &want);

    let p = fresh();
    p.file(".pre-commit-config.yaml", PRE_COMMIT_CONFIG).commit("pre-commit");
    p.forge(["apply", "--yes", "--pre-commit"]).success();
    let config = p.read(".pre-commit-config.yaml");
    let unmarked = unmarked(&config);
    p.file(".pre-commit-config.yaml", &unmarked);
    let run = p.forge(["apply", "--yes", "--force", "--pre-commit"]);
    p.assert_file_eq(".pre-commit-config.yaml", &unmarked);
    assert!(run.output().contains(".pre-commit-config.yaml"), "{run:?}");
}

#[test]
fn s10_7_a_change_needing_consent_fails_without_it() {
    let p = fresh();
    let run = p.forge(["apply"]);
    run.exit(1).stderr_has(RERUN_YES).stderr_has("forge: ");
    assert!(run.stdout.contains(".claude/settings.json"), "no diff shown first:\n{}", run.stdout);
    p.assert_absent("forge.lock").assert_absent(".claude/settings.json");
}

#[test]
fn s10_8_answering_no_cancels_and_writes_nothing() {
    let p = fresh();
    // Decided, so the only question is the consent to write.
    p.forge_yaml(format!("{}decisions:\n  acme: project\n", bundled_off())).commit("decide");
    let before = tree(p.root(), &[".git"]);

    // No to every question: the commit check's proposal (10.40) comes before the consent to write.
    let run = p.forge_cmd().arg("apply").terminal().answer_each("[y/N]", "n");

    run.exit(1).stdout_has("forge: cancelled; nothing written");
    assert!(run.stdout.contains(".claude/settings.json"), "no diff shown first:\n{}", run.stdout);
    assert!(tree(p.root(), &[".git"]) == before, "apply wrote something");
    p.assert_absent("forge.lock");
}

#[test]
fn s10_9_machine_changes_need_no_consent() {
    let p = fresh();
    let dry = p.forge(["apply", "--dry-run", "--settings-local"]);
    dry.success().stdout_has("(this machine, not committed)");
    p.forge(["apply", "--settings-local"]).success();
    p.assert_exists(".claude/settings.local.json");
}

#[test]
fn s10_10_missing_recorded_files_and_entries_are_written_again() {
    let p = fresh();
    p.apply();
    let norms = norms_file(&p);
    let content = p.read(&norms);
    p.remove(&norms);
    let mut s = settings(&p);
    let asks = s["permissions"]["ask"].as_array_mut().expect("permissions.ask");
    asks.retain(|v| v != "Edit(forge.yaml)");
    p.file(".claude/settings.json", &serde_json::to_string_pretty(&s).expect("json"));
    p.apply();
    p.assert_file_eq(&norms, &content);
    assert!(strings_at(&settings(&p), "permissions.ask").contains(&"Edit(forge.yaml)".to_string()));
}

#[test]
fn s10_11_an_overridden_entry_is_left_and_reported() {
    let p = Project::new();
    p.pack(&Pack::new("acme").policy("sandbox", SANDBOX_ON));
    p.commit("init");
    p.apply();
    let mut local = json_at(&p, ".claude/settings.local.json");
    assert_eq!(local["sandbox"][SANDBOX_KEY], true);
    local["sandbox"][SANDBOX_KEY] = false.into();
    p.file(".claude/settings.local.json", &local.to_string());
    let run = p.forge(["apply", "--yes"]);
    run.success();
    assert_eq!(json_at(&p, ".claude/settings.local.json")["sandbox"][SANDBOX_KEY], false);
    assert!(run.output().contains(&format!("sandbox.{SANDBOX_KEY}")), "{run:?}");
}

#[test]
fn s10_12_a_failed_write_is_recorded_so_remove_undoes_it() {
    let p = fresh();
    let before = tree(p.root(), &[".git"]);
    fs::create_dir_all(p.path(".claude")).expect(".claude");
    fs::set_permissions(p.path(".claude"), fs::Permissions::from_mode(0o555)).expect("chmod");
    let run = p.forge(["apply", "--yes"]);
    fs::set_permissions(p.path(".claude"), fs::Permissions::from_mode(0o755)).expect("chmod");
    run.exit(1);
    assert!(run.stderr.contains(".claude"), "the failure is not reported: {run:?}");
    p.forge(["remove", "--yes"]);
    assert_eq!(
        tree(p.root(), &[".git", ".claude"]),
        before.into_iter().filter(|(k, _)| !k.starts_with(".claude")).collect()
    );
    assert!(!p.user_claude_dir().join("agents/quality-reviewer.md").exists());
}

#[test]
fn s10_13_written_json_follows_the_formatter_and_hashes_its_bytes() {
    let p = Project::new();
    // A TypeScript project (typescript's `when`: a tsconfig or the typescript package) formatted by Biome.
    p.file("package.json", "{\n\t\"name\": \"shop\",\n\t\"devDependencies\": {\"@biomejs/biome\": \"2.2.0\", \"typescript\": \"5.9.2\"}\n}\n");
    p.file("tsconfig.json", "{\n\t\"compilerOptions\": {\"strict\": true}\n}\n");
    p.file("biome.json", "{\n\t\"formatter\": {\"indentStyle\": \"tab\"}\n}\n");
    p.file("src/index.ts", "export const x = 1;\n");
    p.file(".gitignore", "node_modules/\n");
    p.install_npm_tools();
    p.commit("init");
    p.apply();
    // The include lines are setups' edits of files in Biome's scope: written as Biome leaves them.
    for file in ["biome.json", "tsconfig.json"] {
        let text = p.read(file);
        assert!(
            text.lines().any(|l| l.starts_with("\t\"extends\"")),
            "{file}'s include not formatted with tabs:\n{text}"
        );
        assert!(!text.lines().any(|l| l.starts_with("  ")), "{file}: space indentation left:\n{text}");
    }
    // `.claude/` is in no scope (03.52): its JSON is written as Forge writes it.
    let text = p.read(".claude/settings.json");
    assert!(text.lines().any(|l| l.starts_with("  \"")), "not Forge's own format:\n{text}");
    for file in record_table(&p.path("forge.lock"), "files") {
        let path = file.get("path").expect("path");
        assert_eq!(file.get("hash"), Some(&file_sha256(&p.path(path))), "the hash of {path}");
    }
}

#[test]
fn s10_14_apply_deletes_the_directories_it_emptied() {
    let p = Project::new();
    p.file("pyproject.toml", "[project]\nname = \"shop\"\nversion = \"0\"\n");
    p.file("shop.py", "print(1)\n");
    p.commit("init");
    p.apply();
    p.assert_exists(".forge/tools");
    p.remove("pyproject.toml").remove("shop.py").commit("no more python");
    p.forge(["apply", "--yes", "--force"]).success();
    p.assert_absent(".forge/tools");
}

/// `fresh()` with forge.yaml leaving `acme` undecided (bundled packs off), committed.
fn undecided() -> Project {
    let p = fresh();
    p.forge_yaml(bundled_off()).commit("bundled off");
    p
}

#[test]
fn s10_75_at_a_terminal_apply_names_its_stages() {
    let p = undecided();
    let mut t = p.forge_cmd().arg("apply").terminal();
    t.expect("forge: ▸ Who the rules bind");
    t.answer("rules undecided. Enforce them?", "p");
    t.expect("forge: ▸ Changes to your files");
    let run = t.answer_each("[y/N]", "y");
    run.success();

    // Without a terminal, no stage is named.
    let p = undecided();
    let run = p.forge(["apply", "--yes"]);
    run.success();
    assert!(!run.stdout.contains('▸') && !run.stderr.contains('▸'), "{run:?}");
}

#[test]
fn s10_76_at_a_terminal_apply_ends_with_what_comes_next() {
    let p = undecided();
    let mut t = p.forge_cmd().arg("apply").terminal();
    t.answer("rules undecided. Enforce them?", "p");
    let run = t.answer_each("[y/N]", "y");
    run.success().stdout_has("forge: next: sessions started from now on use these rules");

    let p = undecided();
    let run = p.forge(["apply", "--yes"]);
    run.success();
    assert!(!run.stderr.contains("forge: next:"), "{run:?}");
}

/// `fresh()` applied with `acme` decided `project` by its pack entry, then a rule added to `acme`.
fn with_a_new_rule() -> Project {
    let p = fresh();
    p.forge_yaml(format!("{}decisions:\n  acme: project\n", bundled_off())).commit("decide");
    p.forge(["apply", "--yes"]).success();
    p.pack(&normed().rule("no-fixme", forge_tests::gg::grep_rule("FIXME")));
    p.commit("a new rule");
    p
}

#[test]
fn s10_77_rules_new_since_the_last_apply_are_listed() {
    let p = with_a_new_rule();
    let run = p.forge(["apply", "--yes"]);
    run.success()
        .stderr_has("forge: 1 rules new since the last apply, bound by their pack's decision:")
        .stderr_has("  acme/no-fixme (acme: project): No TODO is left in the text files.")
        .stderr_has("forge: forge check --all --rules acme/no-fixme shows what they find");
    // Recorded now: the next apply lists nothing.
    let again = p.forge(["apply", "--yes"]);
    assert!(!again.stderr.contains("new since the last apply"), "{again:?}");

    // A first apply has no record to compare with.
    let p = fresh();
    p.forge_yaml(format!("{}decisions:\n  acme: project\n", bundled_off())).commit("decide");
    let first = p.forge(["apply", "--yes"]);
    assert!(!first.stderr.contains("new since the last apply"), "{first:?}");
}

#[test]
fn s10_78_at_a_terminal_each_new_rule_can_be_decided() {
    let p = with_a_new_rule();
    let mut t = p.forge_cmd().arg("apply").terminal();
    t.expect("forge: ▸ Rules new since the last apply");
    t.answer("forge: Keep their pack's decision? [y]es / [c]hoose per rule", "c");
    t.answer("acme/no-fixme: Enforce it? [p]roject / [e]ach person / [o]ff", "o");
    t.answer("Why off?", "FIXME is how we plan");
    let run = t.answer_each("[y/N]", "y");
    run.success();
    p.assert_file_has("forge.yaml", "acme/no-fixme").assert_file_has("forge.yaml", "FIXME is how we plan");
}
