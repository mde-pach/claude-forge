//! 10 "Settings entries" and "Hook entries": 10.15–10.29.

use std::process::Command;

use forge_tests::paths::{find_in, machine_path};
use forge_tests::{Pack, Project, Value, json};

use super::*;

const NO_RM_BUILD: &str = r#"
description: The build directory is not removed by force.
permissions:
  - {decision: deny, rule: "Bash(rm -rf build:*)"}
tests:
  match: ["Bash(rm -rf build/x)"]
  no_match: ["Bash(ls)"]
"#;

fn project_with(pack: Pack) -> Project {
    let p = Project::new();
    p.file("README.txt", "x\n");
    p.pack(&pack);
    p.commit("init");
    p
}

#[test]
fn s10_15_arrays_get_items_appended_scalars_and_objects_are_set_when_absent() {
    let p = fresh();
    p.file(".claude/settings.json", "{\"permissions\": {\"ask\": [\"Bash(make deploy:*)\"]}}\n");
    p.file(".mcp.json", "{\"mcpServers\": {\"serena\": {\"command\": \"my-serena\"}}}\n");
    p.commit("settings");
    p.apply();
    let ask = strings_at(&settings(&p), "permissions.ask");
    assert!(
        ask.contains(&"Bash(make deploy:*)".to_string()) && ask.contains(&"Edit(forge.yaml)".to_string()),
        "{ask:?}"
    );
    assert_eq!(json_at(&p, ".mcp.json")["mcpServers"]["serena"]["command"], "my-serena");
}

#[test]
fn s10_16_entries_are_edited_in_place() {
    let p = fresh();
    p.file(
        ".claude/settings.json",
        "{\n  // the team's settings\n  \"zeta\": 1,\n  \"alpha\": {\"b\": 2, \"a\": 1}\n}\n",
    );
    p.commit("settings");
    p.apply();
    let text = p.read(".claude/settings.json");
    assert!(text.contains("// the team's settings"), "{text}");
    let at = |s: &str| text.find(s).unwrap_or(usize::MAX);
    assert!(at("\"zeta\"") < at("\"alpha\"") && at("\"b\"") < at("\"a\""), "key order changed:\n{text}");

    let p = fresh();
    p.file(".claude/settings.json", "[1, 2]\n").commit("settings");
    let run = p.forge(["apply", "--yes"]);
    assert_ne!(run.code, 0, "{run:?}");
    run.stderr_has(".claude/settings.json");
    p.assert_file_eq(".claude/settings.json", "[1, 2]\n");
}

#[test]
fn s10_17_an_entry_present_before_forge_is_never_recorded_or_removed() {
    let p = fresh();
    p.file(".claude/settings.json", "{\"permissions\": {\"ask\": [\"Edit(forge.yaml)\"]}}\n");
    p.commit("settings");
    p.apply();
    let recorded = record_table(&p.path("forge.lock"), "entries");
    assert!(!recorded.iter().any(|e| text_of(e, "value") == Some("Edit(forge.yaml)")), "{recorded:?}");
    p.forge(["remove", "--yes"]).success();
    assert_eq!(strings_at(&settings(&p), "permissions.ask"), vec!["Edit(forge.yaml)".to_string()]);
}

#[test]
fn s10_18_apply_never_touches_an_entry_it_did_not_record() {
    let p = fresh();
    p.apply();
    let mut s = settings(&p);
    s["permissions"]["allow"] = serde_json::json!(["Bash(ls:*)"]);
    s["permissions"]["ask"].as_array_mut().expect("ask").push("Bash(git push:*)".into());
    p.file(".claude/settings.json", &serde_json::to_string_pretty(&s).expect("json"));
    p.apply();
    assert!(strings_at(&settings(&p), "permissions.allow").contains(&"Bash(ls:*)".to_string()));
    p.forge(["remove", "--yes"]).success();
    let left = settings(&p);
    assert_eq!(strings_at(&left, "permissions.allow"), vec!["Bash(ls:*)".to_string()]);
    assert_eq!(strings_at(&left, "permissions.ask"), vec!["Bash(git push:*)".to_string()]);
}

#[test]
fn s10_19_an_unwanted_recorded_entry_is_removed_with_what_it_leaves_empty() {
    let p = project_with(Pack::new("acme").policy("no-rm", NO_RM_BUILD).policy("sandbox", SANDBOX_ON));
    // the bundled safety pack writes entries of its own
    p.forge_yaml("packs:\n  remove: [safety]\n");
    p.apply();
    assert!(strings_at(&settings(&p), "permissions.deny").contains(&"Bash(rm -rf build:*)".to_string()));
    p.assert_exists(".claude/settings.local.json");
    p.remove(".forge/packs/acme/policies/no-rm.yaml");
    p.remove(".forge/packs/acme/policies/sandbox.yaml");
    p.file(".forge/packs/acme/rules/no-todo.yaml", TODO_RULE);
    p.apply();
    assert!(settings(&p)["permissions"].get("deny").is_none(), "the emptied deny list was kept");
    p.assert_absent(".claude/settings.local.json");
}

#[test]
fn s10_20_settings_local_moves_the_shared_entries_to_the_machine() {
    let p = fresh();
    p.forge(["apply", "--yes", "--settings-local"]).success();
    p.assert_absent(".claude/settings.json");
    let local = json_at(&p, ".claude/settings.local.json");
    assert!(strings_at(&local, "permissions.ask").contains(&"Edit(forge.yaml)".to_string()));
    assert!(local["hooks"].is_object());
    assert!(record_table(&p.path("forge.lock"), "entries").is_empty(), "shared entries recorded");
    assert!(!record_table(&p.machine_record(), "entries").is_empty(), "the machine record lists no entry");
}

#[test]
fn s10_21_the_always_written_asks() {
    let p = fresh();
    p.apply();
    let ask = strings_at(&settings(&p), "permissions.ask");
    for want in ["Edit(forge.yaml)", "Edit(forge.lock)", "Edit(.forge/**)", "Edit(.claude/rules/forge-*.md)"] {
        assert!(ask.contains(&want.to_string()), "permissions.ask lacks {want}: {ask:?}");
    }
    p.apply_user();
    assert!(strings_at(&user_settings(&p), "permissions.ask").contains(&"Edit(~/.claude/forge-user.lock)".to_string()));

    let elsewhere = p.sandbox().join("claude-config");
    std::fs::create_dir_all(&elsewhere).expect("config dir");
    p.forge_cmd()
        .args(["apply", "--user", "--yes"])
        .env("CLAUDE_CONFIG_DIR", elsewhere.display().to_string())
        .run()
        .success();
    let s = read_json(&elsewhere.join("settings.json"));
    let want = format!("Edit(/{}/forge-user.lock)", elsewhere.display());
    assert!(strings_at(&s, "permissions.ask").contains(&want), "{want} not in {s}");
}

#[test]
fn s10_22_settings_permissions_add_entries_hook_permissions_none() {
    let p = project_with(Pack::new("acme").policy("no-rm", NO_RM_BUILD).policy("secrets", READ_SECRETS));
    p.apply();
    assert!(strings_at(&settings(&p), "permissions.deny").contains(&"Bash(rm -rf build:*)".to_string()));
    let all = format!("{}{}", p.read(".claude/settings.json"), p.read_or_empty(".claude/settings.local.json"));
    assert!(!all.contains("secrets/"), "a hook permission was written to settings");
}

#[test]
fn s10_23_sandbox_entries_go_to_the_machine_settings() {
    let p = project_with(Pack::new("acme").policy("sandbox", SANDBOX_ON));
    p.apply();
    assert_eq!(json_at(&p, ".claude/settings.local.json")["sandbox"][SANDBOX_KEY], true);
    assert!(settings(&p).get("sandbox").is_none(), "a sandbox entry went to the shared settings");
    let key = format!("sandbox.{SANDBOX_KEY}");
    assert!(record_table(&p.machine_record(), "entries").iter().any(|e| key_path(e).as_deref() == Some(key.as_str())));
}

#[test]
fn s10_24_an_active_capability_allows_claude_forge_use() {
    let p = project_with(Pack::new("acme").capability("web-check", WEB_CHECK));
    p.apply();
    assert!(strings_at(&settings(&p), "permissions.allow").contains(&"Bash(claude-forge use *)".to_string()));
}

#[test]
fn s10_24_b_an_active_catalogue_alone_allows_claude_forge_use() {
    let catalogue = json!({
        "description": "The helpers here.",
        "scope": {"language": "python", "files": ["**/shared.py"]},
        "entry": {"rule": {"kind": "function_definition", "has": {"field": "name", "pattern": "$NAME"}}, "name": "NAME"},
        "reach": "project",
        "tests": [{"files": {"shared.py": "def a():\n    pass\n"}, "at": "shared.py", "lists": ["a"]}],
    });
    let p = project_with(Pack::new("acme").catalogue("shared", catalogue));
    p.forge_yaml(forge_tests::fixtures::bundled_off());
    p.apply();
    assert!(strings_at(&settings(&p), "permissions.allow").contains(&"Bash(claude-forge use *)".to_string()));
}

#[test]
fn s10_25_personal_rules_write_machine_entries_off_rules_none() {
    let p = project_with(Pack::new("acme").policy("no-rm", NO_RM_BUILD));
    p.forge_yaml("decisions:\n  acme/no-rm: personal\n");
    p.personal_yaml("decisions:\n  acme/no-rm: personal\n");
    p.apply();
    assert!(!strings_at(&settings(&p), "permissions.deny").contains(&"Bash(rm -rf build:*)".to_string()));
    assert!(
        strings_at(&json_at(&p, ".claude/settings.local.json"), "permissions.deny")
            .contains(&"Bash(rm -rf build:*)".to_string())
    );

    let p = project_with(Pack::new("acme").policy("no-rm", NO_RM_BUILD));
    p.forge_yaml("decisions:\n  acme/no-rm: {off: not wanted here}\n");
    p.apply();
    let all = format!("{}{}", p.read(".claude/settings.json"), p.read_or_empty(".claude/settings.local.json"));
    assert!(!all.contains("rm -rf build"), "an off rule wrote its entry");
}

#[test]
fn s10_26_each_hook_row_is_one_recorded_matcher_group() {
    let p = fresh();
    p.apply();
    let s = settings(&p);
    let recorded = record_table(&p.path("forge.lock"), "entries");
    for (event, groups) in s["hooks"].as_object().expect("hooks") {
        let forge_groups = groups
            .as_array()
            .into_iter()
            .flatten()
            .filter(|g| {
                g["hooks"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|h| h["command"].as_str().unwrap_or_default().contains("claude-forge hook"))
            })
            .count();
        let path = format!("hooks.{event}");
        let entries = recorded.iter().filter(|e| key_path(e).as_ref() == Some(&path)).count();
        assert_eq!(entries, forge_groups, "{path}: {forge_groups} groups, {entries} recorded entries");
    }
}

/// The exact wrapper of a hook event other than session-start (10 Formats).
fn wrapper(event: &str, user: bool) -> String {
    let flag = if user { "--user " } else { "" };
    format!("sh -c 'command -v claude-forge >/dev/null 2>&1 || exit 0; exec claude-forge hook {flag}{event}'")
}

/// The exact wrapper of session-start (10 Formats): it says so where Forge is not installed.
const SESSION_START: &str = r#"sh -c 'command -v claude-forge >/dev/null 2>&1 || { printf "{\"systemMessage\":\"Forge is not installed, so this project\047s checks are off. Install it with: curl -LsSf https://github.com/mde-pach/claude-forge/releases/latest/download/install.sh | sh\"}\n"; exit 0; }; exec claude-forge hook session-start'"#;

const NOT_INSTALLED: &str = "Forge is not installed, so this project's checks are off. Install it with: curl -LsSf https://github.com/mde-pach/claude-forge/releases/latest/download/install.sh | sh";

#[test]
fn s10_27_each_command_is_the_hook_wrapper() {
    let p = fresh();
    p.apply();
    p.apply_user();
    for (s, user) in [(settings(&p), false), (user_settings(&p), true)] {
        for e in forge_entries(&s) {
            if e.hook_event == "session-start" {
                assert_eq!(e.command, SESSION_START);
            } else {
                assert_eq!(e.command, wrapper(&e.hook_event, user));
            }
            assert!(e.timeout.is_some(), "{e:?}");
            let spinner = match e.hook_event.as_str() {
                "session-start" => Some("forge: preparing the session"),
                "pre-tool" => Some("forge: checking the call"),
                "post-tool" => Some("forge: checking the change"),
                "stop" => Some("forge: checking the turn's change"),
                _ => None,
            };
            assert_eq!(e.status_message.as_deref(), spinner, "{e:?}");
        }
    }
}

/// Runs a wrapper script under `shell` with a PATH that has no claude-forge.
fn run_without_forge(shell: &[&str], script: &str, path: &str) -> std::process::Output {
    let mut cmd = Command::new(shell[0]);
    cmd.args(&shell[1..]).arg("-c").arg(script).env_clear().env("PATH", path);
    cmd.output().expect("shell")
}

#[test]
fn s10_28_without_forge_the_wrapper_is_silent_but_at_session_start() {
    let p = fresh();
    p.apply();
    let entries = forge_entries(&settings(&p));
    for shell in [&["sh"][..], &["dash"][..], &["bash", "--posix"][..]] {
        let shell_path = find_in(&machine_path(), shell[0])
            .unwrap_or_else(|| panic!("{} is not installed: the wrapper must be checked under it", shell[0]))
            .display()
            .to_string();
        let mut argv = vec![shell_path.as_str()];
        argv.extend(&shell[1..]);
        for e in &entries {
            let out = run_without_forge(&argv, &wrapper_script(&e.command), "/usr/bin:/bin");
            assert_eq!(out.status.code(), Some(0), "{shell:?} {}", e.hook_event);
            let stdout = String::from_utf8_lossy(&out.stdout);
            if e.hook_event == "session-start" {
                let v: Value =
                    serde_json::from_str(stdout.trim()).unwrap_or_else(|err| panic!("{shell:?}: {err}: {stdout}"));
                assert_eq!(v["systemMessage"], NOT_INSTALLED);
            } else {
                assert!(stdout.is_empty() && out.stderr.is_empty(), "{shell:?} {}: {stdout}", e.hook_event);
            }
        }
    }
}

#[test]
fn s10_29_the_wrapper_is_posix_with_no_quote_or_backslash_pair() {
    let p = fresh();
    p.apply();
    for e in forge_entries(&settings(&p)) {
        let script = wrapper_script(&e.command);
        assert!(!script.contains('\''), "a single quote in {script}");
        assert!(!script.contains("\\\\"), "a backslash pair in {script}");
        let out = run_without_forge(&["/bin/sh"], &script, "");
        assert_eq!(out.status.code(), Some(0), "with no PATH at all: {script}");
    }
}

#[test]
fn s10_94_a_value_forge_wants_changed_is_changed_in_place_unless_a_person_changed_it() {
    const LOCAL: &str = ".claude/settings.local.json";
    let sandbox = |value: &str| Pack::new("acme").policy("sandbox", SANDBOX_ON.replace("true", value));
    let value = |p: &Project| json_at(p, LOCAL)["sandbox"][SANDBOX_KEY].clone();
    let before = "{\n  \"model\": \"sonnet\",\n  \"sandbox\": {\n    \"enabled\": true\n  }\n}\n";
    let p = Project::new();
    p.pack(&sandbox("true")).file(LOCAL, before).commit("init");
    p.apply();
    assert_eq!(value(&p), true);

    p.pack(&sandbox("false"));
    p.forge(["diff"]).exit(1).stdout_lacks("forge wrote").stdout_lacks("missing");
    let run = p.forge(["apply", "--yes"]);
    run.success().stderr_has("applied 1 change(s)");
    assert_eq!(value(&p), false, "{run:?}");
    p.forge(["apply", "--yes"]).success().stderr_has("up to date");

    // a person's value stays, said with what Forge wrote, whatever Forge wants now
    let theirs = p.read(LOCAL).replace("false", "\"theirs\"");
    p.file(LOCAL, &theirs).pack(&sandbox("true"));
    for _ in 0..2 {
        p.forge(["apply", "--yes"]).success().stderr_has("theirs").stderr_has("forge wrote false");
        p.assert_file_eq(LOCAL, &theirs);
    }

    // and undone, the file is as it was before Forge
    p.file(LOCAL, &theirs.replace("\"theirs\"", "false"));
    p.forge(["apply", "--yes"]).success();
    assert_eq!(value(&p), true);
    p.forge(["remove", "--yes"]).success();
    p.assert_file_eq(LOCAL, before);
}
