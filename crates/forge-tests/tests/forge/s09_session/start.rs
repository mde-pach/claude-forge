//! 09 "SessionStart": 09.23–09.31.

use std::fs;

use forge_tests::{Pack, Project, json};

use super::support::*;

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
    assert_eq!(context.lines().next(), Some("Git branch main, 12 changed files:"), "{context}");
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
    empty.apply();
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

// Which tools are exposed: s06_101. Here, how each reaches the shell.
#[test]
fn s09_26_each_exposed_tool_dir_is_added_to_the_path_in_the_env_file() {
    // the project configures ruff: its launcher is on the agent's PATH (06.101)
    let p = python_shop(&[("ruff.toml", "line-length = 100\n")]);
    p.session().session_start("startup");
    let env = fs::read_to_string(p.env_file()).unwrap_or_default();
    let prefix = format!("export PATH={}/launch/", p.cache_root().display());
    let path_lines: Vec<&str> = env.lines().filter(|l| l.starts_with("export PATH=")).collect();
    assert!(!path_lines.is_empty(), "no PATH line in the env file:\n{env}");
    for line in &path_lines {
        assert!(line.starts_with(&prefix) && line.ends_with(":$PATH"), "unexpected PATH line {line}");
    }
    assert!(path_lines.iter().any(|l| l.contains("/launch/ruff:")), "ruff is not exposed:\n{env}");

    // a cache whose path the shell would split
    let spaced = p.sandbox().join("it's a cache");
    std::os::unix::fs::symlink(p.cache_root().parent().expect("cache"), &spaced).expect("link");
    p.env("XDG_CACHE_HOME", &spaced.display().to_string());
    p.session().session_start("startup");
    let path = printed(&p, "echo \"$PATH\"");
    assert!(path.contains(&format!("{}/forge/launch/ruff:", spaced.display())), "{path}");
}

// What a personal layer holds and which tools take which way: s06_69.
#[test]
fn s09_27_personal_layers_are_given_by_variable_or_by_option() {
    let p = Project::new();
    p.file("pyproject.toml", "[project]\nname = \"shop\"\nversion = \"0\"\nrequires-python = \">=3.12\"\n");
    p.file("shop.py", "def total(xs: list[int]) -> int:\n    return sum(xs)\n");
    // ty is configured, so its personal rule is in effect and has a layer (04.86, 06.68).
    p.file("ty.toml", "[rules]\n");
    p.forge_yaml("decisions:\n  python/ruff: personal\n  python/ty: personal\n");
    p.personal_yaml("decisions:\n  python/ruff: personal\n  python/ty: personal\n");
    p.commit("init");
    p.apply();

    let context = p.session().session_start("startup").context().unwrap_or_default();
    let env = fs::read_to_string(p.env_file()).unwrap_or_default();
    let ty = env
        .lines()
        .find(|l| l.starts_with("export TY_CONFIG_FILE="))
        .unwrap_or_else(|| panic!("no TY_CONFIG_FILE line:\n{env}"));
    assert!(ty.ends_with(".forge/personal/tools/ty.settings.toml"), "{ty}");
    assert!(
        context.contains("run ruff with --config .forge/personal/tools/ruff.settings.toml"),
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
    p.apply();

    let r = p.session().env_remove("CLAUDE_ENV_FILE").session_start("startup");
    let context = r.context().unwrap_or_default();
    assert!(context.contains("TY_CONFIG_FILE"), "{context}");
    assert!(context.contains(&format!("{}/launch/", p.cache_root().display())), "{context}");
}

// What `forge status` says with servers off: s06_119.
#[test]
fn s09_29_the_type_service_is_started_once_and_never_with_servers_off() {
    let p = python_shop(&[]);
    // The socket is where 06.124 puts it: under the cache, or `$TMPDIR` when that path is too long.
    let socket_exists = || p.types_socket().is_some();

    let off = p.session().env("FORGE_SERVERS", "off");
    off.session_start("startup");
    assert!(!wait_until(3, socket_exists), "a type service started with FORGE_SERVERS=off");

    let s = p.session();
    s.session_start("startup");
    s.session_start("resume");
    assert!(wait_until(120, socket_exists), "the type service did not start");
    s.session_end("other");
}

// Commands run the launcher too: s11_35.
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
    // a run that was killed left its scratch directory, and rules since taken out their states
    let runs = old.parent().and_then(|s| s.parent()).expect("the state").join("runs");
    let (killed, running) = (runs.join("killed"), runs.join("running"));
    let (gone, used, kept) = (p.rule_state("gone/rule"), p.rule_state("used/rule"), p.rule_state("acme/no-todo"));
    for dir in [&killed, &running, &gone, &used, &kept] {
        fs::create_dir_all(dir).expect("a directory");
        fs::write(dir.join("left"), "x").expect("a file");
    }
    // all years old, but a file of `used`
    for path in [&old.join("turn"), &old, &killed.join("left"), &killed, &gone.join("left"), &gone, &used, &kept] {
        age(path);
    }
    for pack in [&gone, &used, &kept] {
        age(pack.parent().expect("the pack's"));
    }
    age(&kept.join("left"));

    p.session().session_start("startup");
    assert!(!killed.exists() && running.exists(), "the runs' directories were not swept by age");
    assert!(!gone.exists() && kept.exists(), "the rules' states were not swept by rule");
    assert!(used.exists(), "a state written since was removed");
    assert!(!old.exists(), "a store untouched for years was kept");
    assert!(fresh.exists(), "a fresh store was removed");
}

// More notes than the line names: s11_42.
#[test]
fn s09_113_the_session_start_message_holds_the_session_line() {
    let p = ready(&[unchecked(1)]);
    p.session().write_through("app.txt", "TODO\n");

    let r = p.session().session_start("startup");
    r.has_message("Forge: t/r1: skipped: g1 is not installed (looked in ");
    r.has_message("  next: tell Claude: \"install this project's development dependencies (g1 is missing here)\"");
    // Reading clears nothing: the next session shows it again.
    p.session().session_start("startup").has_message("Forge: t/r1: skipped: g1 is not installed");
}

/// A Python project (`app`, setup.py) whose dependencies are not installed anywhere yet.
fn python_app() -> Project {
    let p = Project::new();
    p.file("setup.py", "from setuptools import setup\n\nsetup(name=\"app\", py_modules=[\"app\"])\n");
    p.file("app.py", "def total(xs: list[int]) -> int:\n    return sum(xs)\n");
    p.file(".gitignore", ".venv/\n");
    p.commit("init");
    p.apply();
    p
}

/// What `line` prints in the agent's shell.
#[track_caller]
fn printed(p: &Project, line: &str) -> String {
    p.session().agent_bash(line).success().stdout.trim().to_owned()
}

#[test]
fn s09_114_a_the_projects_environment_is_activated_in_the_shell() {
    let p = python_app();
    p.venv_with_project(".venv");

    let context = p.session().session_start("startup").context().unwrap_or_default();

    assert!(context.contains("The project's environment `.venv` is activated in the shell"), "{context}");
    let venv = p.path(".venv");
    assert_eq!(printed(&p, "echo \"$VIRTUAL_ENV\""), venv.display().to_string());
    assert_eq!(printed(&p, "command -v python"), venv.join("bin/python").display().to_string());
}

#[test]
fn s09_114_b_without_an_environment_the_agent_asks_before_making_one() {
    let p = python_app();

    let context = p.session().session_start("startup").context().unwrap_or_default();

    assert_eq!(printed(&p, "echo \"$VIRTUAL_ENV\""), "");
    assert!(
        context.contains(
            "No environment with this project's pypi packages installed was found: ask the user before creating one \
             or installing into one. Once one holds the project, the shell activates it before the next command."
        ),
        "{context}"
    );
}

#[test]
fn s09_114_c_an_environment_without_the_file_that_activation_asks_for_is_never_activated() {
    let shell = |marked: bool| {
        let p = Project::new();
        p.pack(&Pack::new("t").ecosystem(json!({
            "ecosystems": {"acmeeco": {
                "manager": "acme.pm",
                "environment": {
                    "find": [{"dir": "acme-env"}],
                    "bin": "bin",
                    "activate": {"var": "$ACME_ENV", "holds": "acme.cfg"},
                },
            }},
            "facts": {"acme.pm": "none"},
            "signals": {"acme.pm": [{"rank": 10, "value": "acmepm", "when": {"files": ["acme.lock"]}}]},
            "managers": {"acmepm": {"ecosystem": "acmeeco", "says": "This project uses acmepm."}},
        })));
        p.file("acme.lock", "").file("acme-env/bin/acme", "");
        if marked {
            p.file("acme-env/acme.cfg", "");
        }
        p.commit("init");
        p.apply();
        let context = p.session().session_start("startup").context().unwrap_or_default();
        let set = printed(&p, "echo \"$ACME_ENV\"") == p.path("acme-env").display().to_string();
        assert_eq!(context.contains("`acme-env` is activated in the shell (PATH and ACME_ENV)"), marked, "{context}");
        assert!(!context.contains("No environment"), "one is there: {context}");
        set
    };

    assert!(shell(true));
    assert!(!shell(false));
}

#[test]
fn s09_115_an_environment_made_during_the_session_is_activated_before_the_next_command_whatever_its_name() {
    let p = python_app();
    p.session().session_start("startup");
    let venv = p.path("env-a");

    // an environment the project is not installed in yet is not it
    p.venv("env-a");
    assert_eq!(printed(&p, "echo \"$VIRTUAL_ENV\""), "");
    // installed: the next command runs in it, under whatever name it was given
    p.uv(["pip", "install", "--quiet", "--python", "env-a", "-e", "."]).run().success();
    assert_eq!(printed(&p, "echo \"$VIRTUAL_ENV\""), venv.display().to_string());
    assert_eq!(printed(&p, "command -v python"), venv.join("bin/python").display().to_string());
    // the shell's own variable naming it changes nothing: once, not twice, on PATH
    let path = printed(&p, "export VIRTUAL_ENV=\"$VIRTUAL_ENV\"; . \"$CLAUDE_ENV_FILE\"; echo \"$PATH\"");
    assert_eq!(path.matches("env-a/bin").count(), 1, "{path}");
    // removed: the next command no longer runs in it
    fs::remove_dir_all(&venv).expect("test setup");
    let gone = printed(&p, "echo \"$VIRTUAL_ENV|$PATH\"");
    assert!(!gone.contains("env-a"), "{gone}");
}
