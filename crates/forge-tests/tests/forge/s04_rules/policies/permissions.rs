//! Permissions (04.94–04.97).

use forge_tests::{Pack, Project, json};

use super::{json_file, strings};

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
    p.apply();

    let settings = json_file(&p, ".claude/settings.json");
    assert!(strings(&settings["permissions"]["deny"]).contains(&"Bash(make deploy:*)".to_string()), "{settings:#}");
    // Claude Code's settings decide it: the hook gives no reason of its own.
    let s = p.session();
    s.pre_tool(&s.bash("make deploy")).no_opinion();
    // Where Forge judges it (its tests), the prefix holds at any command position.
    let run = p.pack_test(&["acme/no-deploy"]);
    run.success();
    run.assert_cases_pass("acme/no-deploy");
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
    p.apply();
    let s = p.session();
    s.pre_tool(&s.edit("conf/secrets.cfg", "a", "b")).denies("Ask the user to change secrets.cfg.");
    let settings = json_file(&p, ".claude/settings.json");
    assert!(!strings(&settings["permissions"]["deny"]).contains(&"Edit(**/secrets.cfg)".to_string()), "{settings:#}");

    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "bash-hook",
        json!({
            "description": "No make.",
            "permissions": [{"decision": "deny", "rule": "Bash(make:*)", "via": "hook"}],
            "tests": {"match": ["Bash(make)"], "no_match": ["Bash(ls)"]},
        }),
    ));
    p.assert_refused_at("acme/policies/bash-hook.yaml", "/permissions");

    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "settings-reason",
        json!({
            "description": "No make.",
            "permissions": [{"decision": "deny", "rule": "Bash(make:*)", "reason": "Use the scripts."}],
            "tests": {"match": ["Bash(make)"], "no_match": ["Bash(ls)"]},
        }),
    ));
    p.assert_refused_at("acme/policies/settings-reason.yaml", "/permissions");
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
    p.apply();
    // Every form of the rule is read in forge-guard's own tests; through the hook, one call.
    let s = p.session();
    s.pre_tool(&s.write("conf/deep/app.toml", "x = 1\n")).denies("These files are the person's.");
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
    p.apply();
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

#[test]
fn s04_96_b_a_rule_without_a_path_covers_a_search_that_names_none() {
    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "no-grep",
        json!({
            "description": "Search by symbol.",
            "permissions": [{"decision": "deny", "rule": "Grep", "via": "hook"}],
            "tests": {"match": ["Grep(src)"], "no_match": ["Read(src/a.py)"]},
        }),
    ));
    p.file("app.txt", "x\n").commit("init");
    p.apply();
    let s = p.session();
    s.pre_tool(&s.call("Grep", json!({"pattern": "total"}))).denies("Search by symbol.");
}

#[test]
fn s04_97_b_a_server_tool_that_is_neither_read_nor_edit_is_held_to_both_on_the_files_it_names() {
    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "paths",
        json!({
            "description": "These files are the person's.",
            "permissions": [
                {"decision": "deny", "rule": "Read(docs/secret.md)", "via": "hook"},
                {"decision": "deny", "rule": "Edit(conf/**)", "via": "hook"},
                {"decision": "deny", "rule": "Write(**/setup.py)", "via": "hook"},
            ],
            "tests": {
                "match": [[{"tool": "mcp__serena__rename_symbol", "input": {"relative_path": "conf/app.py"}}]],
                "no_match": [[{"tool": "mcp__serena__find_symbol", "input": {"relative_path": "conf/app.py"}}]],
            },
        }),
    ));
    p.file("app.txt", "x\n").file("sub/a.txt", "x\n").commit("init");
    p.apply();
    let s = p.session();
    let rename = |path: &str| json!({"relative_path": path, "name_path": "total", "new_name": "sum"});
    s.pre_tool(&s.call("mcp__serena__rename_symbol", rename("conf/app.py"))).denies("These files are the person's.");
    s.pre_tool(&s.call("mcp__serena__rename_symbol", rename("docs/secret.md"))).denies("These files are the person's.");
    s.pre_tool(&s.call("mcp__serena__rename_symbol", rename("src/app.py"))).not_refused();
    // A tool declared as one that reads is no edit
    s.pre_tool(&s.call("mcp__serena__find_symbol", json!({"relative_path": "conf/app.py"}))).not_refused();
    // One that writes a whole file is a Write, one that replaces a text an Edit
    let write = json!({"relative_path": "setup.py", "content": "x = 1\n"});
    s.pre_tool(&s.call("mcp__serena__create_text_file", write)).denies("These files are the person's.");
    let replace = json!({"relative_path": "setup.py", "needle": "1", "repl": "2", "mode": "literal"});
    s.pre_tool(&s.call("mcp__serena__replace_content", replace)).not_refused();
    // The server runs at the project's root, wherever the session's shell is
    let from_sub = json!({
        "cwd": p.path("sub"), "tool_name": "mcp__serena__rename_symbol", "tool_input": rename("conf/app.py"),
    });
    s.hook("pre-tool", "PreToolUse", from_sub).denies("These files are the person's.");
    // A policy's cases are read as a session's calls are (04.126)
    let run = p.pack_test(&["acme/paths"]);
    run.success();
    run.assert_cases_pass("acme/paths");
}
