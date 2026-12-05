//! 09 "SessionStart": 09.23–09.31.

use std::fs;

use forge_tests::Project;

use super::support::*;

/// A Python project (ruff and ty run there), applied and committed.
fn python_project() -> Project {
    let p = Project::new();
    p.file("pyproject.toml", "[project]\nname = \"shop\"\nversion = \"0\"\nrequires-python = \">=3.12\"\n");
    p.file("shop.py", "def total(xs: list[int]) -> int:\n    return sum(xs)\n");
    p.commit("init");
    apply(&p);
    p.commit("apply");
    p
}

#[test]
fn s09_23_the_agent_gets_at_most_20_lines_of_repository_facts() {
    let p = ready(&[todo_pack()]);
    for i in 1..=6 {
        p.file("log.txt", &format!("{i}\n")).commit(&format!("change number {i}"));
    }
    let long = format!("a subject longer than seventy-two characters {}", "x".repeat(60));
    p.file("log.txt", "7\n").commit(&long);
    for i in 1..=12 {
        p.file(&format!("f{i:02}.txt"), "new\n");
    }

    let context = p.session().session_start("startup").context().unwrap_or_default();
    assert!(context.lines().count() <= 20, "more than 20 lines:\n{context}");
    assert!(context.contains("main"), "no branch:\n{context}");
    assert!(context.contains("12"), "no count of changed files:\n{context}");
    assert!(context.contains("f01.txt") && context.contains("f10.txt"), "first paths missing:\n{context}");
    assert!(!context.contains("f11.txt"), "more than 10 paths:\n{context}");
    let head = p.head();
    assert!(context.contains(&head[..7]), "no short hash of HEAD:\n{context}");
    assert!(context.contains("change number 6"), "no recent subject:\n{context}");
    assert!(!context.contains("change number 2"), "more than 5 commits:\n{context}");
    assert!(context.contains(&long[..60]) && !context.contains(&long), "the subject is not cut at 72:\n{context}");
}

#[test]
fn s09_24_branch_line_on_detached_head_empty_repo_and_clean_tree() {
    let p = ready(&[todo_pack()]);
    let first = p.session().session_start("startup").context().unwrap_or_default();
    assert!(first.lines().next().unwrap_or_default().ends_with('.'), "clean tree line:\n{first}");

    let head = p.head();
    p.git(["checkout", "-q", "--detach"]);
    let detached = p.session().session_start("startup").context().unwrap_or_default();
    assert!(detached.contains(&format!("(detached at {})", &head[..7])), "{detached}");

    let empty = Project::new();
    empty.pack(&todo_pack());
    apply(&empty);
    let context = empty.session().session_start("startup").context().unwrap_or_default();
    assert!(context.contains("(no commits yet)"), "{context}");
}

#[test]
fn s09_25_the_start_context_holds_repository_facts_only() {
    let p = ready(&[todo_pack()]);
    p.file("app.txt", "x\n");
    let context = p.session().session_start("startup").context().unwrap_or_default().to_lowercase();
    assert!(context.contains("app.txt"), "{context}");
    for word in ["acme", "no-todo", "forge", "rule", "pack"] {
        assert!(!context.contains(word), "the context names {word}:\n{context}");
    }
}

#[test]
fn s09_26_each_exposed_tool_dir_is_added_to_the_path_in_the_env_file() {
    let p = python_project();
    p.session().session_start("startup");
    let env = fs::read_to_string(p.env_file()).unwrap_or_default();
    let prefix = format!("export PATH={}/path/", p.cache_root().display());
    let path_lines: Vec<&str> = env.lines().filter(|l| l.starts_with("export PATH=")).collect();
    assert!(!path_lines.is_empty(), "no PATH line in the env file:\n{env}");
    for line in &path_lines {
        assert!(line.starts_with(&prefix) && line.ends_with(":$PATH"), "unexpected PATH line {line}");
    }
    assert!(path_lines.iter().any(|l| l.contains("/path/ruff:")), "ruff is not exposed:\n{env}");
}

#[test]
fn s09_27_personal_layers_are_given_by_variable_or_by_option() {
    let p = Project::new();
    p.file("pyproject.toml", "[project]\nname = \"shop\"\nversion = \"0\"\nrequires-python = \">=3.12\"\n");
    p.file("shop.py", "def total(xs: list[int]) -> int:\n    return sum(xs)\n");
    // ty is configured, so its personal rule is in effect and has a layer (04.86, 06.68; R198).
    p.file("ty.toml", "[rules]\n");
    p.forge_yaml("decisions:\n  python/ruff: personal\n  python/ty: personal\n");
    p.personal_yaml("decisions:\n  python/ruff: personal\n  python/ty: personal\n");
    p.commit("init");
    apply(&p);

    let context = p.session().session_start("startup").context().unwrap_or_default();
    let env = fs::read_to_string(p.env_file()).unwrap_or_default();
    let ty = env
        .lines()
        .find(|l| l.starts_with("export TY_CONFIG_FILE='"))
        .unwrap_or_else(|| panic!("no TY_CONFIG_FILE line:\n{env}"));
    assert!(ty.contains(".forge/personal/tools/") && ty.ends_with('\''), "{ty}");
    assert!(
        context.contains("run ruff with --config .forge/personal/tools/ruff.toml"),
        "no ruff option in the context:\n{context}"
    );
}

#[test]
fn s09_28_without_an_env_file_the_variables_go_in_the_context() {
    let p = Project::new();
    p.file("pyproject.toml", "[project]\nname = \"shop\"\nversion = \"0\"\nrequires-python = \">=3.12\"\n");
    p.file("shop.py", "def total(xs: list[int]) -> int:\n    return sum(xs)\n");
    p.file("ty.toml", "[rules]\n");
    p.forge_yaml("decisions:\n  python/ty: personal\n");
    p.personal_yaml("decisions:\n  python/ty: personal\n");
    p.commit("init");
    apply(&p);

    let r = p.session().env_remove("CLAUDE_ENV_FILE").session_start("startup");
    let context = r.context().unwrap_or_default();
    assert!(context.contains("TY_CONFIG_FILE"), "{context}");
    assert!(context.contains(&format!("{}/path/", p.cache_root().display())), "{context}");
}

#[test]
fn s09_29_the_type_service_is_started_once_and_never_with_servers_off() {
    let p = python_project();
    let types = p.cache_root().join("types");
    let id = p.repo_id();
    // The socket is `<cache>/types/<repo-id>-<unit>.sock`, or `$TMPDIR/forge-<16 hex>.sock` when that path is longer
    // than 103 bytes (06.124), as it is under a deep shared test cache.
    let tmp = p.tmp();
    let socket_exists = || {
        let in_cache = fs::read_dir(&types)
            .map(|d| d.flatten().any(|e| e.file_name().to_string_lossy().starts_with(&id)))
            .unwrap_or(false);
        let in_tmp = fs::read_dir(&tmp)
            .map(|d| {
                d.flatten().any(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    name.starts_with("forge-") && name.ends_with(".sock")
                })
            })
            .unwrap_or(false);
        in_cache || in_tmp
    };

    let off = p.session().env("FORGE_SERVERS", "off");
    off.session_start("startup");
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert!(!socket_exists(), "a type service started with FORGE_SERVERS=off");

    let s = p.session();
    s.session_start("startup");
    s.session_start("resume");
    assert!(wait_until(120, socket_exists), "the type service did not start");
    s.session_end("other");
}

#[test]
fn s09_30_the_launchers_note_reaches_the_person() {
    let p = ready(&[todo_pack()]);
    pin_version(&p, "0.0.1");
    let r = p.session().env("FORGE_NO_DOWNLOAD", "1").session_start("startup");
    r.has_message("This project pins Forge 0.0.1");
    r.has_message("The download did not happen: downloads are turned off.");
}

#[test]
fn s09_31_old_snapshots_and_other_sessions_stores_are_swept() {
    let p = ready(&[todo_pack()]);
    let old = p.session_store("an-old-session");
    let fresh = p.session_store("a-fresh-session");
    for dir in [&old, &fresh] {
        fs::create_dir_all(dir).expect("store");
        fs::write(dir.join("turn"), "{}").expect("item");
    }
    age(&old.join("turn"));
    age(&old);

    p.session().session_start("startup");
    assert!(!old.exists(), "a store untouched for years was kept");
    assert!(fresh.exists(), "a fresh store was removed");
}
