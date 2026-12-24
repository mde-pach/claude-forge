//! 10 "`forge remove`" and "User level": 10.60–10.72.

use std::fs;
use std::os::unix::fs::PermissionsExt;

use forge_tests::{Project, json};

use super::*;

#[test]
fn s10_60_remove_takes_out_everything_recorded_then_the_record() {
    let p = served();
    p.apply();
    fs::create_dir_all(p.path(".serena/cache/python")).expect("runtime");
    fs::write(p.path(".serena/cache/python/index"), "x").expect("runtime file");
    p.forge(["remove", "--yes"]).success();
    p.assert_absent(NORMS)
        .assert_absent(".serena/project.yml")
        .assert_absent(".serena/cache")
        .assert_absent(".claude/settings.json")
        .assert_absent(".mcp.json")
        .assert_absent(".git/hooks/pre-commit")
        .assert_absent("forge.lock");
    assert!(!p.machine_record().exists());
}

#[test]
fn s10_86_b_no_directory_is_deleted_through_a_link_out_of_the_project() {
    let p = served();
    p.apply();
    let outside = p.home().join("serena");
    fs::create_dir_all(outside.join("cache/python")).expect("a directory outside the project");
    fs::write(outside.join("cache/python/index"), "x").expect("a file outside the project");
    fs::remove_dir_all(p.path(".serena")).expect("the server's files");
    std::os::unix::fs::symlink(&outside, p.path(".serena")).expect("a link");
    p.forge(["remove", "--yes"]).exit(1).stderr_has(".serena/cache").stderr_has("link");
    assert!(outside.join("cache/python/index").is_file(), "deleted outside the project");
}

#[test]
fn s10_61_apply_then_remove_leaves_every_file_as_it_was() {
    let p = fresh();
    p.file(".claude/settings.json", "{\n  \"permissions\": {\"allow\": [\"Bash(ls:*)\"]}\n}\n");
    // what an accepted setup writes is the project's, which remove leaves (05.78): this one is declined
    p.forge_yaml(json!({"decisions": {"git/forge-marks": {"off": "declined at forge apply"}}}));
    p.commit("settings");
    let repo = tree(p.root(), &[".git"]);
    let hooks = tree(&p.path(".git/hooks"), &[]);
    let home = tree(&p.home(), &[]);
    p.apply();
    p.forge(["remove", "--yes"]).success();
    assert_eq!(tree(p.root(), &[".git"]), repo);
    assert_eq!(tree(&p.path(".git/hooks"), &[]), hooks);
    assert_eq!(tree(&p.home(), &[]), home);
}

#[test]
fn s10_62_an_include_is_taken_out_or_its_created_config_deleted() {
    let p = Project::new();
    // the project uses ruff (06.61): its config is created
    p.file("requirements.txt", "requests==2.32.5\nruff==0.8.0\n").file("shop.py", "print(1)\n").commit("init");
    p.apply();
    let created: Vec<String> = record_table(&p.path("forge.lock"), "edited")
        .into_iter()
        .filter(|i| i.get("created").and_then(|c| c.as_bool()) == Some(true))
        .filter_map(|i| text_of(&i, "file").map(str::to_owned))
        .collect();
    assert!(!created.is_empty(), "no created config");
    p.forge(["remove", "--yes"]).success();
    for file in created {
        p.assert_absent(&file);
    }

    let pyproject = "[project]\nname = \"shop\"\nversion = \"0\"\n\n[tool.ruff]\nline-length = 100\n";
    let p = Project::new();
    p.file("pyproject.toml", pyproject).file("shop.py", "print(1)\n").commit("init");
    p.apply();
    p.forge(["remove", "--yes"]).success();
    p.assert_file_eq("pyproject.toml", pyproject);
}

#[test]
fn s10_63_remove_never_removes_what_it_did_not_record() {
    let p = served();
    p.apply();
    let mut mcp = json_at(&p, ".mcp.json");
    mcp["mcpServers"]["mine"] = serde_json::json!({"command": "my-server"});
    p.file(".mcp.json", &mcp.to_string());
    let mut s = settings(&p);
    s["model"] = "sonnet".into();
    p.file(".claude/settings.json", &s.to_string());
    p.forge(["remove", "--yes"]).success();
    assert_eq!(json_at(&p, ".mcp.json")["mcpServers"]["mine"]["command"], "my-server");
    assert_eq!(settings(&p)["model"], "sonnet");
}

#[test]
fn s10_64_stuck_changes_stop_remove() {
    let p = fresh();
    p.apply();
    p.file(NORMS, "edited by hand\n");
    p.forge(["remove", "--yes"]).exit(1).stderr_has(STOPPED);
    p.assert_exists(NORMS).assert_exists("forge.lock");
    p.forge_cmd().args(["remove", "--yes"]).arg("--force").run();
    p.assert_absent(NORMS);

    let p = hooked();
    let unmarked = unmarked(&p.read(".pre-commit-config.yaml"));
    p.file(".pre-commit-config.yaml", &unmarked);
    let run = p.forge(["remove", "--yes", "--force"]);
    run.exit(1);
    p.assert_file_eq(".pre-commit-config.yaml", &unmarked);
    assert!(run.output().contains(".pre-commit-config.yaml"), "{run:?}");
}

#[test]
fn s10_65_remove_asks_consent_for_shared_changes() {
    let p = fresh();
    p.apply();
    p.forge(["remove"]).exit(1).stderr_has(RERUN_YES);
    p.assert_exists("forge.lock").assert_exists(".claude/settings.json");
}

#[test]
fn s10_66_remove_without_a_record_has_nothing_to_remove() {
    let p = fresh();
    let run = p.forge(["remove", "--yes"]);
    run.exit(1).stderr_has("forge: no ").stderr_has("forge.lock; nothing to remove");
}

#[test]
fn s10_67_without_the_machine_record_machine_artifacts_are_left() {
    let p = fresh();
    p.apply();
    fs::remove_file(p.machine_record()).expect("machine record");
    let run = p.forge(["remove", "--yes"]);
    run.success()
        .stderr_has("forge: note: this machine has no record of what forge added here; ")
        .stderr_has(" are left as they are");
    p.assert_exists(".git/hooks/pre-commit");
}

#[test]
fn s10_68_each_level_removes_only_its_own() {
    let p = fresh();
    p.apply();
    p.apply_user();
    p.forge(["remove", "--yes"]).success();
    assert!(!forge_entries(&user_settings(&p)).is_empty(), "the user level's hooks were removed");
    assert!(p.user_claude_dir().join("forge-user.lock").exists());

    let p = fresh();
    p.apply();
    p.apply_user();
    p.forge(["remove", "--user", "--yes"]).success();
    assert!(!forge_entries(&settings(&p)).is_empty(), "the project's hooks were removed");
    p.assert_exists("forge.lock");
}

#[test]
fn s10_69_apply_user_writes_settings_definition_and_user_lock() {
    let p = Project::without_git();
    p.apply_user();
    let s = user_settings(&p);
    assert!(strings_at(&s, "permissions.ask").contains(&"Edit(~/.claude/forge-user.lock)".to_string()));
    assert!(forge_entries(&s).iter().all(|e| e.user), "{s}");
    assert!(!forge_entries(&s).is_empty());
    assert!(p.user_claude_dir().join("agents/quality-reviewer.md").exists());
    assert!(p.user_claude_dir().join("forge-user.lock").exists());
}

#[test]
fn s10_70_the_user_level_writes_no_project_artifact() {
    let p = Project::without_git();
    p.apply_user();
    let home = tree(&p.home(), &[]);
    assert!(
        !home.keys().any(|k| k.contains("rules/forge-") || k.ends_with(".mcp.json") || k.contains("/tools/")),
        "{:?}",
        home.keys()
    );
    let lock = p.user_claude_dir().join("forge-user.lock");
    for table in ["includes", "blocks"] {
        assert!(record_table(&lock, table).is_empty(), "the user record has {table}");
    }
    assert!(!user_settings(&p).as_object().is_some_and(|o| o.contains_key("mcpServers")));
}

#[test]
fn s10_71_the_user_records_paths_are_relative_to_claude() {
    let p = Project::without_git();
    p.apply_user();
    let lock = p.user_claude_dir().join("forge-user.lock");
    let entries = record_entries(&lock);
    let paths: Vec<&str> = entries.iter().flat_map(|e| ["path", "file"].map(|k| text_of(e, k))).flatten().collect();
    for path in &paths {
        assert!(!path.starts_with(['/', '~']) && !path.starts_with(".claude/"), "{path}");
    }
    assert!(paths.contains(&"agents/quality-reviewer.md") && paths.contains(&"settings.json"), "{paths:?}");
}

#[test]
fn s10_72_the_launcher_never_reads_the_user_record() {
    let p = Project::without_git();
    p.apply_user();
    forge_tests::record::pin_version_at(&p.user_claude_dir().join("forge-user.lock"), "0.0.1");
    let run = p.forge(["status", "--user"]);
    run.stderr_lacks("pins Forge 0.0.1");
}

/// Refuses changes of what `dir` holds while `act` runs.
fn closed<T>(dir: &std::path::Path, act: impl FnOnce() -> T) -> T {
    fs::set_permissions(dir, fs::Permissions::from_mode(0o555)).expect("chmod");
    let did = act();
    fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).expect("chmod");
    did
}

#[test]
fn s10_12_b_a_write_that_fails_says_what_it_wrote_and_the_next_one_finishes() {
    let p = served();
    fs::create_dir_all(p.path(".serena")).expect(".serena");
    let run = closed(&p.path(".serena"), || p.forge(["apply", "--yes"]));
    run.exit(1).stderr_has("/.serena/").stderr_has("forge: applied ").stderr_lacks("up to date");
    let line = run.stderr.lines().find(|l| l.contains("to commit: ")).unwrap_or_else(|| panic!("{run:?}"));
    for file in [NORMS, ".claude/settings.json", ".mcp.json", "forge.lock"] {
        assert!(line.contains(file), "{line}");
    }
    p.assert_file_has("forge.lock", "\nforge = ");
    let run = p.forge(["apply", "--yes"]);
    run.success().stderr_has(".serena/project.yml").stderr_lacks("new since the last apply");
    p.commit("applied");

    // a remove that fails half way leaves a record every command reads
    let run = closed(&p.path(".serena"), || p.forge(["remove", "--yes"]));
    run.exit(1).stderr_has("/.serena/").stderr_has("forge: removed ");
    p.assert_absent(NORMS).assert_file_has("forge.lock", "\nforge = ");
    p.forge(["status"]).success();
    p.forge(["remove", "--yes"]).success();
    p.assert_absent("forge.lock").assert_absent(".serena/project.yml");
    assert!(!p.machine_record().exists());
}

#[test]
fn s10_66_b_a_remove_goes_on_where_another_one_ended() {
    // the last file refused: the shared record is gone, the machine's is not
    let p = fresh();
    p.apply();
    let agents = p.user_claude_dir().join("agents");
    closed(&agents, || p.forge(["remove", "--yes"])).exit(1).stderr_has("quality-reviewer.md");
    p.assert_absent("forge.lock").assert_absent(NORMS);
    assert!(agents.join("quality-reviewer.md").exists() && p.machine_record().exists());
    p.forge(["remove", "--yes"]).success().stderr_has("forge: removed 1 change(s)");
    assert!(!agents.join("quality-reviewer.md").exists() && !p.machine_record().exists());
    p.forge(["remove", "--yes"]).exit(1).stderr_has("forge.lock; nothing to remove");

    // someone else's remove, pulled
    p.apply().commit("applied");
    p.git(["revert", "--no-edit", "HEAD"]);
    p.assert_absent("forge.lock").assert_exists(".git/hooks/pre-commit");
    p.forge(["remove", "--yes"]).success();
    p.assert_absent(".git/hooks/pre-commit");
    assert!(!agents.join("quality-reviewer.md").exists() && !p.machine_record().exists());
}

#[test]
fn s10_39_b_a_record_that_cannot_be_read_keeps_the_reviewer() {
    let p = fresh();
    p.apply();
    let own = p.machine_record();
    let id = own.parent().and_then(|d| d.file_name()).expect("a state folder").to_string_lossy().into_owned();
    let other = p.state_root().join(id.chars().rev().collect::<String>()).join("record.toml");
    p.file(&other.display().to_string(), "forge = [\n");
    let run = p.forge(["remove", "--yes"]);
    run.success().stderr_has("agents/quality-reviewer.md is left in place").stderr_has(&other.display().to_string());
    assert!(p.user_claude_dir().join("agents/quality-reviewer.md").exists());
    assert!(!own.exists());
}

#[test]
fn s10_64_b_a_block_whose_file_is_gone_is_gone_too() {
    let p = hooked();
    p.remove(".pre-commit-config.yaml");
    p.forge(["remove", "--yes"]).success().stderr_lacks("left in place");
    p.assert_absent("forge.lock").assert_absent(".pre-commit-config.yaml");

    let p = hooked();
    p.remove(".pre-commit-config.yaml");
    p.forge(["apply", "--yes"]).success().stderr_lacks("left in place");
    p.assert_file_lacks("forge.lock", ".pre-commit-config.yaml");
}
