//! 10 "Apply": 10.1–10.14 (10.8: see the chapter's module).

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use forge_tests::{Key, Pack, Project};

use super::*;

/// Every path a record names (files, entries' files, includes' and blocks' files, runtime paths).
fn recorded_paths(record: &std::path::Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for table in ["files", "runtime"] {
        out.extend(record_table(record, table).into_iter().filter_map(|e| text_of(&e, "path").map(str::to_owned)));
    }
    for table in ["entries", "includes", "blocks"] {
        out.extend(record_table(record, table).into_iter().filter_map(|e| text_of(&e, "file").map(str::to_owned)));
    }
    out
}

#[test]
fn s10_1_apply_writes_the_change_set_and_the_record_only() {
    let p = fresh();
    let before = tree(p.root(), &[".git"]);
    let out = p.forge(["apply", "--yes"]).success().output();
    let after = tree(p.root(), &[".git"]);

    let mut allowed = recorded_paths(&p.path("forge.lock"));
    allowed.extend(recorded_paths(&p.machine_record()));
    allowed.insert("forge.lock".into());
    // what the accepted setups changed is the project's, listed to commit and never recorded (05.76)
    let to_commit = out.lines().find_map(|l| l.split_once("to commit: ")).map(|(_, files)| files.to_owned());
    allowed.extend(to_commit.iter().flat_map(|f| f.split(", ")).map(str::to_owned));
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
    p.file(NORMS, "edited by hand\n");
    let run = p.forge(["apply", "--yes"]);
    run.exit(1).stderr_has(STOPPED);
    let text = run.output();
    assert!(text.contains(NORMS) && text.contains("modified"), "{text}");
    p.assert_file_eq(NORMS, "edited by hand\n");
}

#[test]
fn s10_6_force_overwrites_but_never_a_block_without_markers() {
    let p = fresh();
    p.apply();
    let want = p.read(NORMS);
    p.file(NORMS, "edited by hand\n");
    p.forge(["apply", "--yes", "--force"]).success();
    p.assert_file_eq(NORMS, &want);

    let p = hooked();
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
    // Decided: the Rules stage opens all answered (10.80), then the consent to write.
    p.forge_yaml(format!("{}decisions:\n  acme: project\n", bundled_off())).commit("decide");
    let before = tree(p.root(), &[".git"]);

    // Past the rules, the first step is the consent to write (10.83): its files are listed first; Cancel.
    let mut t = p.forge_cmd().arg("apply").terminal();
    t.expect_screen(" acme ").press(&[Key::Tab]);
    t.expect_screen(".claude/settings.json").press(&[Key::Right, Key::Enter]);
    let run = t.finish();

    run.exit(1).stdout_has("forge: cancelled; nothing written");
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
    let content = p.read(NORMS);
    p.remove(NORMS);
    let mut s = settings(&p);
    let asks = s["permissions"]["ask"].as_array_mut().expect("permissions.ask");
    asks.retain(|v| v != "Edit(forge.yaml)");
    p.file(".claude/settings.json", &serde_json::to_string_pretty(&s).expect("json"));
    p.apply();
    p.assert_file_eq(NORMS, &content);
    assert!(strings_at(&settings(&p), "permissions.ask").contains(&"Edit(forge.yaml)".to_string()));
}

// What apply does with it; how the drift is found: s10_48.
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
fn s10_85_a_linked_file_is_edited_where_it_is_and_stays_linked() {
    // a person's settings kept elsewhere (dotfiles)
    let p = Project::without_git();
    let (link, kept) = (p.user_claude_dir().join("settings.json"), p.home().join("dotfiles/claude.json"));
    fs::create_dir_all(p.user_claude_dir()).expect("the configuration directory");
    fs::create_dir_all(p.home().join("dotfiles")).expect("the dotfiles");
    fs::write(&kept, "{\"model\": \"opus\"}\n").expect("the settings");
    symlink(&kept, &link).expect("a link");
    p.apply_user();
    assert_eq!(fs::read_link(&link).ok(), Some(kept.clone()), "the link is gone");
    let text = fs::read_to_string(&kept).expect("the settings");
    assert!(text.contains("\"model\": \"opus\"") && text.contains("claude-forge"), "{text}");

    // a link to nothing yet, in a project: what it names is made, and removed with what Forge wrote
    let p = fresh();
    fs::create_dir_all(p.path(".claude")).expect(".claude");
    let (link, to) = (p.path(".claude/settings.json"), Path::new("../shared/settings.json"));
    symlink(to, &link).expect("a link");
    p.apply();
    assert_eq!(fs::read_link(&link).ok().as_deref(), Some(to), "the link is gone");
    p.assert_file_has("shared/settings.json", "Edit(forge.yaml)");
    p.forge(["remove", "--yes"]).success();
    assert_eq!(fs::read_link(&link).ok().as_deref(), Some(to), "the link is gone");
    p.assert_absent("shared/settings.json");
}

#[test]
fn s10_86_nothing_is_written_through_a_link_out_of_the_project_or_a_loop() {
    let p = fresh();
    fs::create_dir_all(p.path(".claude")).expect(".claude");
    let outside = p.home().join("settings.json");
    fs::write(&outside, "{}\n").expect("a file outside the project");
    let link = p.path(".claude/settings.json");
    // a loop cannot be read either, so apply cannot plan (exit 2)
    for (to, code) in [(outside.as_path(), 1), (Path::new("settings.json"), 2)] {
        symlink(to, &link).expect("a link");
        let before = tree(p.root(), &[".git"]);
        let run = p.forge(["apply", "--yes"]);
        run.exit(code).stderr_has(".claude/settings.json").stderr_has("link");
        assert_eq!(tree(p.root(), &[".git"]), before, "something was written");
        assert_eq!(fs::read_link(&link).ok().as_deref(), Some(to), "the link is gone");
        fs::remove_file(&link).expect("the link");
    }
    assert_eq!(fs::read_to_string(&outside).ok().as_deref(), Some("{}\n"));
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
        let path = text_of(&file, "path").expect("path");
        assert_eq!(text_of(&file, "hash"), Some(file_sha256(&p.path(path)).as_str()), "the hash of {path}");
    }
}

#[test]
fn s10_13_b_a_workspace_package_s_json_follows_the_formatter_installed_above_it() {
    // a Bun workspace, hoisted: the package web/ declares Biome, installed once, at the root; web/'s own biome.json
    // and tsconfig.json are edited, and that Biome formats them as it formats web/'s other files. web/node_modules
    // holds only Vite's cache: no install, so the root's is web/'s (03.67)
    let p = Project::new();
    p.file("package.json", "{\n\t\"name\": \"shop\",\n\t\"workspaces\": [\"web\"]\n}\n");
    p.file("bunfig.toml", "[install]\nlinker = \"hoisted\"\n");
    p.file(
        "web/package.json",
        "{\n\t\"name\": \"web\",\n\t\"devDependencies\": {\"@biomejs/biome\": \"2.6.9\", \"typescript\": \"5.9.2\"}\n}\n",
    );
    p.file("web/tsconfig.json", "{\n\t\"compilerOptions\": {\"strict\": true}\n}\n");
    p.file("web/biome.json", "{\n\t\"formatter\": {\"indentStyle\": \"tab\"}\n}\n");
    p.file("web/src/index.ts", "export const x = 1;\n");
    p.file(".gitignore", "node_modules/\n");
    p.install_npm_tools();
    p.file("web/node_modules/.vite/deps/_metadata.json", "{}\n");
    p.commit("init");

    p.apply();

    for file in ["web/biome.json", "web/tsconfig.json"] {
        let text = p.read(file);
        // Biome writes a short array on one line; Forge's own writer puts each item on a line of its own
        assert!(text.contains("\t\"extends\": [\"../.forge/tools/"), "{file} not formatted by Biome:\n{text}");
    }
}

#[test]
fn s10_14_apply_deletes_the_directories_it_emptied() {
    let p = Project::new();
    p.file("pyproject.toml", PYPROJECT);
    p.file("shop.py", "print(1)\n");
    p.commit("init");
    p.apply();
    p.assert_exists(".forge/tools");
    p.remove("pyproject.toml").remove("shop.py").commit("no more python");
    p.forge(["apply", "--yes", "--force"]).success();
    p.assert_absent(".forge/tools");
}

/// The line an apply ends with (10.74).
fn applied_line(run: &forge_tests::Run) -> Option<String> {
    run.stderr.lines().find(|l| l.starts_with("forge: applied ")).map(str::to_owned)
}

#[test]
fn s10_74_apply_ends_with_how_much_it_wrote_and_what_to_commit() {
    let p = Project::new();
    p.pack(
        &normed()
            .role(ANY_FILE, any_file_role())
            .setup("ignore-build", ignore_setup("Build", "build/"))
            .setup("ignore-dist", ignore_setup("Dist", "dist/")),
    );
    p.file("README.txt", "A test project.\n").forge_yaml(bundled_off()).commit("init");
    let planned = p.forge(["diff", "--json"]).json()["changes"].as_array().map_or(0, Vec::len);
    assert!(planned > 0, "nothing to apply");

    let first = applied_line(&p.forge(["apply", "--yes"])).unwrap_or_default();
    let again = p.forge(["apply", "--yes"]);

    let (count, files) = first.split_once("; to commit: ").unwrap_or_else(|| panic!("nothing to commit: {first:?}"));
    assert_eq!(count, format!("forge: applied {planned} change(s)"));
    // two setups edited .gitignore: it is listed once
    assert_eq!(files, uncommitted(&p).join(", "), "{first}");
    assert!([".gitignore", NORMS, "forge.lock"].iter().all(|f| files.split(", ").any(|l| l == *f)), "{first}");
    assert_eq!(applied_line(&again), None, "{again:?}");

    // a norms file taken away, and what git ignores
    p.pack(&Pack::new("acme").rule("no-todo", TODO_RULE).role(ANY_FILE, any_file_role()));
    p.file(".gitignore", ".claude/settings.json\n").commit("no more norms");
    p.remove(".claude/settings.json");
    let line = applied_line(&p.forge(["apply", "--yes"])).unwrap_or_default();
    p.assert_absent(NORMS).assert_exists(".claude/settings.json");
    assert_eq!(line.split_once("; to commit: "), Some(("forge: applied 2 change(s)", &*uncommitted(&p).join(", "))));
}

/// The files git has to commit, sorted.
fn uncommitted(p: &Project) -> Vec<String> {
    let mut files: Vec<String> = p.git(["status", "--porcelain", "-uall"]).lines().map(|l| l[3..].to_owned()).collect();
    files.sort();
    files
}

#[test]
fn s10_74_b_the_decisions_apply_records_are_to_commit() {
    let p = undecided();
    let mut t = p.forge_cmd().arg("apply").terminal();
    t.expect_screen("Who should these rules bind?").press(&[Key::Enter]);
    t.expect_screen("YOUR FILES").press(&[Key::Tab]);

    let run = t.finish();

    let files = uncommitted(&p).join(", ");
    assert!(files.contains("forge.yaml"), "{files}");
    run.success().stdout_has(&format!("; to commit: {files}"));
}

/// `fresh()` with forge.yaml leaving `acme` undecided (bundled packs off), committed.
pub(super) fn undecided() -> Project {
    let p = fresh();
    p.forge_yaml(bundled_off()).commit("bundled off");
    p
}

// The tour itself is s10_79_a's; here, the line after it, and that no other apply prints it.
#[test]
fn s10_76_at_a_terminal_apply_ends_with_what_comes_next() {
    let p = undecided();
    let mut t = p.forge_cmd().arg("apply").terminal();
    t.expect_screen("Who should these rules bind?").press(&[Key::Tab]);
    t.expect_screen("YOUR FILES").press(&[Key::Tab]);
    let run = t.finish();
    run.success().stdout_has("forge: next: sessions started from now on use these rules");

    let p = undecided();
    let run = p.forge(["apply", "--yes"]);
    run.success();
    assert!(!run.stderr.contains("forge: next:"), "{run:?}");
}

/// `fresh()` applied with `acme` decided `project` by its pack entry, then a rule added to `acme`.
pub(super) fn with_a_new_rule() -> Project {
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
        .stderr_has("forge: claude-forge check --all --rules acme/no-fixme shows what they find");
    // Recorded now: the next apply lists nothing.
    let again = p.forge(["apply", "--yes"]);
    assert!(!again.stderr.contains("new since the last apply"), "{again:?}");

    // Nor does it list what the project turned off, or left to each person, at every apply.
    for says in ["{off: \"not here\"}", "personal"] {
        p.forge_yaml(format!("{}decisions:\n  acme: {says}\n", bundled_off()));
        p.apply();
        p.forge(["apply", "--yes"]).success().stderr_has("up to date").stderr_lacks("new since the last apply");
    }

    // A first apply has no record to compare with.
    let p = fresh();
    p.forge_yaml(format!("{}decisions:\n  acme: project\n", bundled_off())).commit("decide");
    let first = p.forge(["apply", "--yes"]);
    assert!(!first.stderr.contains("new since the last apply"), "{first:?}");
}

// What the list says: s10_77. Here, that nothing is asked nor written for a listed rule.
#[test]
fn s10_78_listed_new_rules_are_not_asked_about() {
    let p = with_a_new_rule();
    let run = p.forge(["apply", "--yes"]);
    run.success().stderr_has("forge: claude-forge check --all --rules acme/no-fixme shows what they find");
    p.assert_file_lacks("forge.yaml", "acme/no-fixme");
}

#[test]
fn s10_74_c_what_to_commit_is_named_as_git_knows_it() {
    // `.claude` and `.mcp.json`'s neighbour are links into the repository, whose `shared/` keeps one file ignored
    let p = fresh();
    std::fs::create_dir_all(p.path("shared/claude")).expect("a directory");
    std::os::unix::fs::symlink("shared/claude", p.path(".claude")).expect("a link");
    p.file("shared/.gitignore", "claude/rules/\n").file("shared/claude/keep", "").forge_yaml(bundled_off());
    p.commit("links");
    let line = applied_line(&p.forge(["apply", "--yes"])).unwrap_or_default();
    let files = line.split_once("; to commit: ").map(|(_, f)| f.to_owned());
    assert_eq!(files, Some(uncommitted(&p).join(", ")), "{line}");
    assert!(uncommitted(&p).contains(&"shared/claude/settings.json".to_owned()));

    // a project nested in the repository: from where it stands
    let p = fresh();
    p.file("app/forge.yaml", bundled_off().as_str()).file("app/.gitignore", ".mcp.json\n").commit("nested");
    let run = p.forge_cmd().args(["apply", "--yes"]).cwd("app").run();
    run.success();
    let line = applied_line(&run).unwrap_or_default();
    let files = line.split_once("; to commit: ").map(|(_, f)| f.to_owned()).unwrap_or_default();
    for file in files.split(", ") {
        assert!(p.exists(&format!("app/{file}")) || p.exists(file), "{file} names no file: {line}");
    }
}

#[test]
fn s10_74_d_what_was_written_is_said_when_a_later_round_fails() {
    let p = fresh();
    let broken = forge_tests::json!({"title": "Acme", "actions": [
        {"template": {"file": ".forge/data/hook-managers.yaml", "template": "bad"}, "what": "create a data file"},
    ]});
    p.pack(&normed().setup("broken", broken).file("setups/broken/bad", "pre-commit: 3\n")).commit("a setup");
    let run = p.forge(["apply", "--yes"]);
    assert_ne!(run.code, 0, "{run:?}");
    let line = applied_line(&run).unwrap_or_else(|| panic!("no summary: {run:?}"));
    assert!(line.contains("forge.lock") && line.contains(".forge/data/hook-managers.yaml"), "{line}");
}
