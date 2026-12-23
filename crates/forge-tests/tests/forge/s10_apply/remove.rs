//! 10 "`forge remove`" and "User level": 10.60–10.72.

use std::fs;

use forge_tests::{Project, json};

use super::*;

#[test]
fn s10_60_remove_takes_out_everything_recorded_then_the_record() {
    let p = served();
    p.apply();
    let norms = norms_file(&p);
    fs::create_dir_all(p.path(".serena/cache/python")).expect("runtime");
    fs::write(p.path(".serena/cache/python/index"), "x").expect("runtime file");
    p.forge(["remove", "--yes"]).success();
    p.assert_absent(&norms)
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
    let created: Vec<String> = record_table(&p.path("forge.lock"), "includes")
        .into_iter()
        .filter(|i| i.get("created").map(String::as_str) == Some("true"))
        .filter_map(|i| i.get("file").cloned())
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
    let norms = norms_file(&p);
    p.file(&norms, "edited by hand\n");
    p.forge(["remove", "--yes"]).exit(1).stderr_has(STOPPED);
    p.assert_exists(&norms).assert_exists("forge.lock");
    p.forge_cmd().args(["remove", "--yes"]).arg("--force").run();
    p.assert_absent(&norms);

    let p = fresh();
    p.file(".pre-commit-config.yaml", PRE_COMMIT_CONFIG).commit("pre-commit");
    p.forge(["apply", "--yes", "--pre-commit"]).success();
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
    let entries = record_entries(&fs::read_to_string(&lock).expect("user lock"));
    assert!(!entries.is_empty());
    for (table, entry) in entries {
        for key in ["path", "file"] {
            if let Some(path) = entry.get(key).filter(|_| key == "file" || table != "entries") {
                assert!(
                    !path.starts_with('/') && !path.starts_with('~') && !path.starts_with(".claude/"),
                    "{table}: {path}"
                );
            }
        }
    }
    assert!(
        record_table(&lock, "files")
            .iter()
            .any(|f| f.get("path").map(String::as_str) == Some("agents/quality-reviewer.md"))
    );
}

#[test]
fn s10_72_the_launcher_never_reads_the_user_record() {
    let p = Project::without_git();
    p.apply_user();
    forge_tests::record::pin_version_at(&p.user_claude_dir().join("forge-user.lock"), "0.0.1");
    let run = p.forge(["status", "--user"]);
    run.stderr_lacks("pins Forge 0.0.1");
}
