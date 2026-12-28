//! Entries on files and tools (04.94–04.97).

use forge_tests::fixtures::{json_at, ready, strings_at};
use forge_tests::{LoadIssues, Pack, Project, Value, json, merge};
use rstest::rstest;

#[test]
fn s04_94_an_entry_via_settings_is_a_settings_entry_judged_by_command_position() {
    let p = ready(&[Pack::new("acme").policy(
        "no-deploy",
        json!({
            "description": "Deploys go through the pipeline.",
            "deny": {"tool": "Bash(make deploy:*)", "via": "settings"},
            "tests": {
                "match": ["Bash(make deploy)", "Bash(cd app && sudo make deploy prod)"],
                "no_match": ["Bash(make deployment)", "Bash(echo make deploy)"],
            },
        }),
    )]);

    let settings = json_at(&p, ".claude/settings.json");
    assert!(strings_at(&settings, "permissions.deny").contains(&"Bash(make deploy:*)".to_string()), "{settings:#}");
    // Claude Code's settings decide it: the hook gives no reason of its own.
    let s = p.session();
    s.pre_tool(&s.bash("make deploy")).no_opinion();
    // Where Forge judges it (its tests), the prefix holds at any command position.
    let run = p.pack_test(&["acme/no-deploy"]);
    run.success();
    run.assert_cases_pass("acme/no-deploy");
}

/// 04.136: what stands beside `command` is of that command; two entries say either.
#[test]
fn s04_136_b_a_command_beside_files_is_that_command_on_them() {
    let policy =
        |deny: Value| json!({"description": "No.", "deny": deny, "tests": {"match": ["cat .env"], "no_match": ["ls"]}});
    let p = ready(&[
        Pack::new("acme").policy("both", policy(json!({"command": "cat", "read": "**/.env", "says": "Both."})))
    ]);
    let s = p.session();
    s.pre_tool(&s.bash("cat .env")).denies("Both.");
    s.pre_tool(&s.bash("cat a.txt")).no_opinion();
    s.pre_tool(&s.read(".env")).no_opinion();

    let either = json!([{"command": "cat", "says": "The command."}, {"read": "**/.env", "says": "The file."}]);
    let p = ready(&[Pack::new("acme").policy("either", policy(either))]);
    let s = p.session();
    s.pre_tool(&s.bash("cat a.txt")).denies("The command.");
    s.pre_tool(&s.read(".env")).denies("The file.");
}

#[test]
fn s04_95_the_hook_gives_the_reason_on_file_tools_only() {
    let p = ready(&[Pack::new("acme").policy(
        "secrets",
        json!({
            "description": "Ask the user to change secrets.cfg.",
            "deny": {"edit": "**/secrets.cfg"},
            "tests": {"match": ["Edit(conf/secrets.cfg)"], "no_match": ["Edit(conf/app.cfg)"]},
        }),
    )]);
    let s = p.session();
    s.pre_tool(&s.edit("conf/secrets.cfg", "a", "b")).denies("Ask the user to change secrets.cfg.");
    let settings = json_at(&p, ".claude/settings.json");
    assert!(!strings_at(&settings, "permissions.deny").contains(&"Edit(**/secrets.cfg)".to_string()), "{settings:#}");

    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "bash-hook",
        json!({
            "description": "No make.",
            "deny": {"tool": "Bash(make:*)"},
            "tests": {"match": ["Bash(make)"], "no_match": ["Bash(ls)"]},
        }),
    ));
    p.assert_refused_at("acme/policies/bash-hook.yaml", "/deny/tool");

    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "as-a-tool",
        json!({
            "description": "Secrets stay out.",
            "deny": {"tool": "Read(**/secrets.cfg)"},
            "tests": {"match": ["Read(secrets.cfg)"], "no_match": ["Read(app.cfg)"]},
        }),
    ));
    let refused = p.assert_refused_at("acme/policies/as-a-tool.yaml", "/deny/tool");
    assert!(refused.to_string().contains("`read: <path>`"), "{refused}");
}

#[test]
fn s04_95_b_the_hook_gives_the_reason_on_the_tools_of_a_server_a_pack_describes() {
    let policy = |tool: &str| {
        Pack::new("acme").policy(
            "no-memories",
            json!({
                "description": "Notes go in docs/.",
                "deny": {"tool": tool},
                "tests": {"match": [format!("{tool}({{}})")], "no_match": ["mcp__serena__read_memory({})"]},
            }),
        )
    };
    let p = ready(&[policy("mcp__serena__write_memory")]);
    let s = p.session();
    s.pre_tool(&s.call("mcp__serena__write_memory", json!({"content": "x"}))).denies("Notes go in docs/.");
    s.pre_tool(&s.call("mcp__serena__read_memory", json!({"name": "x"}))).not_refused();
    let run = p.pack_test(&["acme/no-memories"]);
    run.success();
    run.assert_cases_pass("acme/no-memories");
}

/// No pack describes the server of these tools: Forge's hook is not asked about them.
#[rstest]
#[case::one(json!({"deny": {"tool": "mcp__serna__write_memory"}}), "/deny/tool")]
#[case::one_of_a_list(
    json!({"deny": {"tool": ["mcp__serena__write_memory", "mcp__serna__read_memory"]}}),
    "/deny/tool/1"
)]
#[case::of_the_second_case(json!({"deny": [{"tool": "Read"}, {"tool": ["mcp__serna__x"]}]}), "/deny/1/tool/0")]
#[case::counted(
    json!({"deny": {"repeated": {"times": 2, "of": {"tool": ["Read", "mcp__serna__x"]}}}}),
    "/deny/repeated/of/tool/1"
)]
#[case::restarting_the_count(
    json!({"deny": {"repeated": {"times": 2, "of": {"tool": "Read"}}, "reset_by": {"tool": "mcp__serna__*"}}}),
    "/deny/reset_by/tool"
)]
fn s04_95_c_a_tool_of_a_server_no_pack_describes_is_refused_where_it_is_written(
    #[case] judged: Value,
    #[case] at: &str,
) {
    let p = Project::new();
    let of = json!({"description": "Notes go in docs/.", "tests": {"match": ["Read(a.txt)"]}});
    p.pack(&Pack::new("acme").policy("no-memories", merge(of, judged)));

    let refused = p.assert_refused_at("acme/policies/no-memories.yaml", at).to_string();

    let (known, via) = (refused.find("Forge knows serena"), refused.find("`via: settings`"));
    assert!(refused.contains("`serna`") && known.is_some() && known < via, "{refused}");
}

#[test]
fn s04_95_d_a_tool_the_hook_does_not_decide_is_refused_at_its_place_in_the_list() {
    let p = Project::new();
    let deny = json!({"description": "No.", "deny": {"tool": ["Read", "WebFetch"]}, "tests": {"match": ["Read(a)"]}});
    p.pack(&Pack::new("acme").policy("no", deny));

    p.assert_refused_at("acme/policies/no.yaml", "/deny/tool/1");
}

#[test]
fn s04_96_an_entry_on_files_matches_as_claude_code_reads_the_path() {
    let p = ready(&[Pack::new("acme").policy(
        "paths",
        json!({
            "description": "These files are the person's.",
            "deny": {"read": ["docs/*.md", "~/.netrc", "//etc/hosts", "**/private.key"], "edit": "conf/**"},
            "tests": {"match": ["Read(docs/a.md)"], "no_match": ["Read(docs/sub/a.md)"]},
        }),
    )]);
    // Every form of a path is read in forge-guard's own tests; through the hook, one call.
    let s = p.session();
    s.pre_tool(&s.write("conf/deep/app.toml", "x = 1\n")).denies("These files are the person's.");
}

#[test]
fn s04_96_c_an_entry_on_files_covers_what_a_call_certainly_does_to_the_file() {
    let deny = |entry: Value, reason: &str, covered: &[&str], left: &[&str]| json!({"description": reason, "deny": entry, "tests": {"match": covered, "no_match": left}});
    let (read, edited, written) =
        ("The documents stay out.", "make writes app.lock.", "setup.py is not written whole.");
    let p = ready(&[Pack::new("acme")
        .policy(
            "docs",
            deny(
                json!({"read": "docs/**"}),
                read,
                &["Read(docs/a.md)", "Grep(docs/a.md)", "Edit(docs/a.md)"],
                &["Read(a.md)"],
            ),
        )
        .policy(
            "lock",
            deny(
                json!({"edit": "**/app.lock"}),
                edited,
                &["Bash(make > app.lock)"],
                &["Read(app.lock)", "Bash(cat app.lock)"],
            ),
        )
        .policy("setup", deny(json!({"write": "**/setup.py"}), written, &["Write(setup.py)"], &["Edit(setup.py)"]))]);
    p.file("docs/a.md", "x\n").file("app.lock", "x\n");
    std::os::unix::fs::symlink(p.path("app.lock"), p.path("pins")).expect("link");
    let s = p.session();
    for line in ["wc -l < docs/a.md", "cd docs && wc -l < a.md", "echo x > docs/new.md"] {
        s.pre_tool(&s.bash(line)).denies(read);
    }
    for line in ["make lock > app.lock", "echo x >> sub/app.lock", "echo x > pins", "{ echo x; } > app.lock"] {
        s.pre_tool(&s.bash(line)).denies(edited);
    }
    s.pre_tool(&s.write("pins", "x")).denies(edited);
    s.pre_tool(&s.bash("cat > setup.py <<'EOF'\nx = 1\nEOF")).denies(written);
    // a word is an entry on that command's to judge, an append writes no whole file
    for line in ["cat docs/a.md", "rm app.lock", "echo x >> setup.py", "make < app.lock"] {
        s.pre_tool(&s.bash(line)).not_refused();
    }

    // a search is covered by an entry on reading its path
    for tool in ["Grep(docs/**)", "Glob(docs/**)"] {
        let p = Project::new();
        p.pack(&Pack::new("acme").policy(
            "search",
            json!({
                "description": "The documents stay out.",
                "deny": {"tool": tool},
                "tests": {"match": ["Read(docs/a.md)"], "no_match": ["Read(a.md)"]},
            }),
        ));
        let refused = p.assert_refused_at("acme/policies/search.yaml", "/deny/tool");
        assert!(refused.to_string().contains("Read(docs/**)"), "{refused}");
    }
}

#[test]
fn s04_96_e_an_entry_on_a_role_covers_its_files() {
    let reason = "make writes the locks.";
    let p = ready(&[Pack::new("acme")
        .role("lock", json!({"description": "Locks", "files": ["**/*.lock", "gen/**"]}))
        .policy(
            "lock",
            json!({
                "description": reason,
                "deny": {"edit": ["@lock", "**/pins"]},
                "tests": {"match": ["Edit(app.lock)", "Edit(pins)"], "no_match": ["Read(app.lock)", "Edit(app.txt)"]},
            }),
        )]);
    let s = p.session();
    for line in ["echo x > sub/app.lock", "echo x > pins"] {
        s.pre_tool(&s.bash(line)).denies(reason);
    }
    s.pre_tool(&s.write("app.lock", "x")).denies(reason);
    s.pre_tool(&s.write("app.txt", "x")).not_refused();
    // another checkout's: a pattern at any depth holds outside the project, one from its root does not
    s.pre_tool(&s.bash("echo x > /elsewhere/app.lock")).denies(reason);
    s.pre_tool(&s.bash("echo x > /gen/x")).not_refused();
}

/// What a command's model says it writes is a file it edits, as a redirection's target is; the files it reads or moves
/// away are not, nor the name a file takes in the directory it is put in.
#[test]
fn s04_96_d_a_file_a_commands_model_says_is_written_is_edited() {
    let reason = "make writes app.lock.";
    let p = ready(&[Pack::new("acme").policy(
        "lock",
        json!({
            "description": reason,
            "deny": {"edit": "**/app.lock"},
            "tests": {
                "match": ["Bash(curl -so app.lock https://example.com/l)", "Bash(cp new app.lock)"],
                "no_match": ["Bash(cp app.lock /tmp/x)"],
            },
        }),
    )]);
    p.file("app.lock", "x\n").file("new", "y\n");
    let s = p.session();
    for line in [
        "curl -o app.lock https://example.com/l",
        "curl -s --output=sub/app.lock https://example.com/l",
        "cp new app.lock",
        "sudo mv new ./app.lock",
        "install -m 644 new app.lock",
        "rsync -a new app.lock",
        "dd if=new of=app.lock",
        "sort new -o app.lock",
        "sed -i 's/x/y/' app.lock",
        "cd sub && sed -i.bak -e 's/x/y/' app.lock",
        "echo x | tee -a app.lock",
    ] {
        s.pre_tool(&s.bash(line)).denies(reason);
    }
    for line in [
        "sed 's/x/y/' app.lock",
        "cp app.lock /tmp/x",
        "mv app.lock x.bak",
        "rsync -a app.lock host:backup",
        "cat app.lock | sort -o x",
    ] {
        s.pre_tool(&s.bash(line)).not_refused();
    }
}

#[test]
fn s04_97_a_tool_servers_reads_and_edits_are_matched_on_their_paths() {
    let p = ready(&[Pack::new("acme").policy(
        "paths",
        json!({
            "description": "These files are the person's.",
            "deny": {"read": "docs/secret.md", "edit": "conf/**"},
            "tests": {"match": ["Read(docs/secret.md)"], "no_match": ["Read(docs/a.md)"]},
        }),
    )]);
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
fn s04_96_b_a_tool_without_a_path_covers_a_search_that_names_none() {
    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "no-grep",
        json!({
            "description": "Search by symbol.",
            "deny": {"tool": "Grep"},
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
            "deny": {"read": "docs/secret.md", "edit": "conf/**", "write": "**/setup.py"},
            "tests": {
                "match": [r#"mcp__serena__rename_symbol({"relative_path": "conf/app.py"})"#],
                "no_match": [r#"mcp__serena__find_symbol({"relative_path": "conf/app.py"})"#],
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
    // It writes no whole file
    s.pre_tool(&s.call("mcp__serena__rename_symbol", rename("setup.py"))).not_refused();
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

#[test]
fn s04_97_c_a_servers_call_is_held_to_every_entry_on_files_whoever_decides_it() {
    let p = ready(&[]);
    p.file(".env", "KEY=1\n");
    let s = p.session();
    let replace = json!({"relative_path": ".env", "needle": "1", "repl": "2", "mode": "literal"});
    s.pre_tool(&s.call("mcp__serena__replace_content", replace)).denies("Secret files");
    s.pre_tool(&s.call("mcp__serena__read_file", json!({"relative_path": ".env"}))).denies("Secret files");
    // Claude Code's own tools are its settings' to judge
    s.pre_tool(&s.read(".env")).no_opinion();
    // Serena's edit of files named by a pattern names none of them
    let many = json!({"paths_include_glob": "uv.lock", "needle": "1", "repl": "2", "mode": "literal"});
    s.pre_tool(&s.call("mcp__serena__replace_in_files", many)).denies("replace_content");
}
