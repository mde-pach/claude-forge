//! Permissions (04.94–04.97).

use forge_tests::{Pack, Project, json};

use super::{applied, assert_cases_pass, json_file, pack_test, strings};
use crate::s02_packs::support::assert_rejected;

#[test]
fn s04_94_a_settings_permission_is_a_settings_entry_judged_by_command_position() {
    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "no-deploy",
        json!({
            "description": "Deploys go through the pipeline.",
            "permissions": [{"decision": "deny", "rule": "Bash(make deploy:*)"}],
            "tests": {
                "match": ["Bash(make deploy)", "Bash(cd app && sudo make deploy prod)"],
                "no_match": ["Bash(make deployment)", "Bash(echo make deploy)"],
            },
        }),
    ));
    p.file("app.txt", "x\n").commit("init");
    applied(&p);

    let settings = json_file(&p, ".claude/settings.json");
    assert!(
        strings(&settings["permissions"]["deny"]).contains(&"Bash(make deploy:*)".to_string()),
        "{settings:#}"
    );
    // Claude Code's settings decide it: the hook gives no reason of its own.
    let s = p.session();
    s.pre_tool(&s.bash("make deploy")).no_opinion();
    // Where Forge judges it (its tests), the prefix holds at any command position.
    let run = pack_test(&p, &["acme/no-deploy"]);
    run.success();
    assert_cases_pass(&run, "acme/no-deploy");
}

#[test]
fn s04_95_a_hook_permission_gives_its_reason_on_file_tools_only() {
    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "secrets",
        json!({
            "description": "Secrets files are edited by the person.",
            "permissions": [{"decision": "deny", "rule": "Edit(**/secrets.cfg)", "via": "hook", "reason": "Ask the user to change secrets.cfg."}],
            "tests": {"match": ["Edit(conf/secrets.cfg)"], "no_match": ["Edit(conf/app.cfg)"]},
        }),
    ));
    p.file("app.txt", "x\n").commit("init");
    applied(&p);
    let s = p.session();
    s.pre_tool(&s.edit("conf/secrets.cfg", "a", "b")).denies("Ask the user to change secrets.cfg.");
    let settings = json_file(&p, ".claude/settings.json");
    assert!(
        !strings(&settings["permissions"]["deny"]).contains(&"Edit(**/secrets.cfg)".to_string()),
        "{settings:#}"
    );

    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "bash-hook",
        json!({
            "description": "No make.",
            "permissions": [{"decision": "deny", "rule": "Bash(make:*)", "via": "hook"}],
            "tests": {"match": ["Bash(make)"], "no_match": ["Bash(ls)"]},
        }),
    ));
    assert_rejected(&p, "acme/policies/bash-hook.yaml", "/permissions");

    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "settings-reason",
        json!({
            "description": "No make.",
            "permissions": [{"decision": "deny", "rule": "Bash(make:*)", "reason": "Use the scripts."}],
            "tests": {"match": ["Bash(make)"], "no_match": ["Bash(ls)"]},
        }),
    ));
    assert_rejected(&p, "acme/policies/settings-reason.yaml", "/permissions");
}

#[test]
fn s04_96_a_hook_permission_matches_as_claude_code_reads_the_rule() {
    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "paths",
        json!({
            "description": "These files are the person's.",
            "permissions": [
                {"decision": "deny", "rule": "Read(docs/*.md)", "via": "hook"},
                {"decision": "deny", "rule": "Edit(conf/**)", "via": "hook"},
                {"decision": "deny", "rule": "Read(~/.netrc)", "via": "hook"},
                {"decision": "deny", "rule": "Read(//etc/hosts)", "via": "hook"},
                {"decision": "deny", "rule": "Read(**/private.key)", "via": "hook"},
            ],
            "tests": {"match": ["Read(docs/a.md)"], "no_match": ["Read(docs/sub/a.md)"]},
        }),
    ));
    p.file("app.txt", "x\n").commit("init");
    applied(&p);
    let s = p.session();

    s.pre_tool(&s.read("docs/a.md")).denies("These files are the person's.");
    s.pre_tool(&s.read("docs/sub/a.md")).not_refused();
    s.pre_tool(&s.read("other/docs/a.md")).not_refused();
    s.pre_tool(&s.write("conf/deep/app.toml", "x = 1\n")).denies("These files are the person's.");
    s.pre_tool(&s.edit("conf/app.toml", "1", "2")).denies("These files are the person's.");
    let multi = s.call(
        "MultiEdit",
        json!({"file_path": p.path("conf/app.toml").display().to_string(), "edits": [{"old_string": "1", "new_string": "2"}]}),
    );
    s.pre_tool(&multi).denies("These files are the person's.");
    s.pre_tool(&s.read(&p.home().join(".netrc").display().to_string())).denies("These files are the person's.");
    s.pre_tool(&s.read("/etc/hosts")).denies("These files are the person's.");
    s.pre_tool(&s.read("a/b/private.key")).denies("These files are the person's.");
    s.pre_tool(&s.read("app.txt")).not_refused();
}

#[test]
fn s04_97_a_tool_servers_reads_and_edits_are_matched_on_their_paths() {
    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "paths",
        json!({
            "description": "These files are the person's.",
            "permissions": [
                {"decision": "deny", "rule": "Read(docs/secret.md)", "via": "hook"},
                {"decision": "deny", "rule": "Edit(conf/**)", "via": "hook"},
            ],
            "tests": {"match": ["Read(docs/secret.md)"], "no_match": ["Read(docs/a.md)"]},
        }),
    ));
    p.file("app.txt", "x\n").commit("init");
    applied(&p);
    let s = p.session();

    let read = s.call("mcp__serena__read_file", json!({"relative_path": "docs/secret.md"}));
    s.pre_tool(&read).denies("These files are the person's.");
    let edit = s.call(
        "mcp__serena__replace_content",
        json!({"relative_path": "conf/app.toml", "needle": "1", "repl": "2", "mode": "literal"}),
    );
    s.pre_tool(&edit).denies("These files are the person's.");
    let other = s.call("mcp__serena__read_file", json!({"relative_path": "docs/a.md"}));
    s.pre_tool(&other).not_refused();
}
