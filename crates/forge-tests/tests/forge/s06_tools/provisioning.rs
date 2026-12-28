//! 06.84–06.103: provisioning, the network policy and exposure.

use std::fs;
use std::os::unix::fs::PermissionsExt;

use forge_tests::files::sha256_hex;
use forge_tests::http::{HttpServer, Reply, mirror_url, write_mirror_config};
use forge_tests::{Pack, Project, json};

use super::support::*;

/// The pin's directory in this project's cache root.
fn pin_dir(p: &Project, tool: &str, version: &str) -> std::path::PathBuf {
    p.cache_root().join("tools").join(tool).join(version)
}

/// A release mirror that refuses every connection (12.54): downloads fail as a network failure.
fn dead_mirror(p: &Project) {
    write_mirror_config(&p.config_root(), "http://127.0.0.1:9");
}

/// A [`ty_project`] declaring ty among its development dependencies: the project uses ty itself.
fn ty_declared_project() -> Project {
    let p = ty_project(&[("app.py", "x: int = 1\n")]);
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0\"\n\n[project.optional-dependencies]\ndev = [\"ty\"]\n",
    );
    p
}

/// A project whose pack `t` lints its YAML files with yamllint.
fn yamllint_project() -> Project {
    let p = Project::new();
    p.pack(&Pack::new("t").rule("yaml", yamllint_rule()));
    p.file("app.yaml", "a: 1\n");
    p
}

/// A project whose pack `t` lints Dockerfiles with hadolint (a release that is one bare executable).
fn hadolint_project() -> Project {
    let p = Project::new();
    p.pack(&Pack::new("t").rule(
        "dockerfile",
        json!({
            "description": "Dockerfiles follow hadolint.",
            "scope": {"files": ["**/Dockerfile"]},
            "enforce": [{"run": "hadolint/lint", "phase": "lint"}],
            "tests": {
                "match": [file_case("Dockerfile", "FROM debian:12\nRUN sudo echo hi\n")],
                "no_match": [file_case("Dockerfile", "FROM debian:12\nRUN echo hi\n")]
            }
        }),
    ));
    p.file("Dockerfile", "FROM debian:12\nRUN echo hi\n");
    p
}

#[test]
fn s06_84_nothing_a_repository_holds_adds_a_download() {
    let p = Project::new();
    let mut tool = gg();
    tool["source"] = json!(["pinned"]);
    tool["pin"] = json!({
        "version": "1.0.0",
        "url": "https://example.invalid/",
        "assets": {"Linux-x86_64": {"file": "gg", "sha256": "0".repeat(64)}}
    });
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "lint")));

    let run = p.cold(["check", "--all", "--json"]).run();

    run.exit(2);
    assert!(!p.cache_root().join("tools/gg").exists(), "{run:?}");
}

#[test]
fn s06_85_a_pin_is_installed_under_its_tool_and_version() {
    let p = actionlint_project();
    let pin = bundled_pin(ACTIONLINT);

    p.cold(["check", "--all", "--json"]).run().exit(1);

    assert!(
        find_named(&pin_dir(&p, "actionlint", &pin), "actionlint").is_some(),
        "{} holds actionlint",
        pin_dir(&p, "actionlint", &pin).display()
    );
}

#[test]
fn s06_86_concurrent_processes_install_a_pin_once() {
    let cache = tempfile::Builder::new().prefix("").tempdir_in(forge_tests::paths::run_root()).expect("test setup");
    let cache_dir = cache.path().to_path_buf();
    let pin = bundled_pin(ACTIONLINT);

    let runs: Vec<forge_tests::Run> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..2)
            .map(|_| {
                let cache_dir = cache_dir.clone();
                scope.spawn(move || {
                    let p = actionlint_project();
                    p.env("XDG_CACHE_HOME", &cache_dir.display().to_string());
                    p.forge_cmd().args(["check", "--all", "--json"]).env_remove("FORGE_TOOL_CACHE").run()
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().expect("test setup")).collect()
    });

    for run in &runs {
        run.exit(1).has_finding_at("t/workflows", ".github/workflows/ci.yml");
    }
    let tool_dir = cache_dir.join("forge/tools/actionlint");
    let mut entries: Vec<String> = fs::read_dir(&tool_dir)
        .expect("test setup")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| *n != format!(".{pin}.lock"))
        .collect();
    entries.sort();
    assert_eq!(entries, vec![pin], "one install, no leftovers");
}

#[test]
fn s06_87_a_download_that_is_not_the_pinned_one_installs_nothing_and_says_so() {
    let p = actionlint_project();
    let pin = bundled_pin(ACTIONLINT);
    let mirror = HttpServer::serve(|_| Reply::ok(None, "another file"));
    write_mirror_config(&p.config_root(), &mirror.url);

    let run = p.cold(["check", "--all", "--json"]).run();

    run.success().no_finding("t/workflows");
    let got = sha256_hex("another file");
    let notes = note_texts(&run, "config");
    let said = |n: &String| {
        n.starts_with(&format!("The downloaded actionlint {pin} (https://"))
            && n.contains(") does not match its pinned sha256 ")
            && n.ends_with(&format!(" (got {got}), so it was not installed"))
    };
    assert!(notes.iter().any(said), "{run:?}");
    assert!(!pin_dir(&p, "actionlint", &pin).exists(), "nothing is installed");
}

#[test]
fn s06_88_only_the_complete_pin_directory_is_left() {
    let p = actionlint_project();
    let pin = bundled_pin(ACTIONLINT);

    p.cold(["check", "--all", "--json"]).run().exit(1);

    let tool_dir = p.cache_root().join("tools/actionlint");
    let entries: Vec<String> = fs::read_dir(&tool_dir)
        .expect("test setup")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| *n != format!(".{pin}.lock"))
        .collect();
    assert_eq!(entries, vec![pin.clone()]);
    let archives: Vec<_> = files_below(&pin_dir(&p, "actionlint", &pin))
        .into_iter()
        .filter(|f| {
            let name = f.display().to_string();
            name.ends_with(".tar.gz") || name.ends_with(".zip")
        })
        .collect();
    assert!(archives.is_empty(), "the archive is not kept: {archives:?}");
}

#[test]
fn s06_88_b_a_release_that_is_a_bare_executable_is_installed_and_runs() {
    let p = hadolint_project();
    p.file("Dockerfile", "FROM debian:12\nRUN sudo echo hi\n");

    let run = p.cold(["check", "--all", "--json"]).run();

    run.exit(1).has_finding_at("t/dockerfile", "Dockerfile");
    assert!(pin_dir(&p, "hadolint", &bundled_pin("hadolint")).join("hadolint").is_file(), "{run:?}");
}

#[test]
fn s06_89_a_package_pin_is_installed_by_its_installer_ignoring_the_projects_config() {
    let p = yamllint_project();
    // uv would install nothing with this config (no index); the tests' own index (the mirror) comes from the
    // environment, which a config's `no-index` still turns off.
    p.file("uv.toml", "no-index = true\n");
    let pin = bundled_pin("yamllint");
    let uv = bundled_pin("uv");

    p.cold(["apply", "--yes"]).run().success();

    assert!(pin_dir(&p, "uv", &uv).is_dir(), "the installer is provisioned first");
    assert!(
        find_named(&pin_dir(&p, "yamllint", &pin), "yamllint").is_some(),
        "yamllint is installed despite the project's uv.toml"
    );
}

/// A project whose pack `t` runs lockfile-lint (an npm package Forge installs with Bun) on `package-lock.json`.
fn lockfile_lint_project() -> Project {
    let p = Project::new();
    p.pack(&Pack::new("t").rule(
        "lock",
        json!({
            "description": "The lock file is sound.",
            "scope": {"files": ["package-lock.json"]},
            "enforce": [{"run": "lockfile-lint/lint", "phase": "lint"}],
            "tests": {"match": [file_case("package-lock.json", "{}\n")]}
        }),
    ));
    p.file("package-lock.json", "{\"name\": \"app\", \"lockfileVersion\": 3, \"packages\": {}}\n");
    p
}

#[test]
fn s06_89_b_an_npm_pin_leaves_the_manifest_of_a_folder_above_the_cache_as_it_was() {
    // Bun works in the nearest package.json above the folder it runs in
    let p = lockfile_lint_project();
    p.private_cache();
    let above = p.sandbox().join("package.json");
    let manifest = "{\"name\": \"home\", \"private\": true}\n";
    fs::write(&above, manifest).expect("test setup");

    p.cold(["check", "--all", "--json"]).run();

    let pin = pin_dir(&p, "lockfile-lint", &bundled_pin("lockfile-lint"));
    assert!(pin.join("bin/lockfile-lint").is_file(), "installed in {}", pin.display());
    assert_eq!(fs::read_to_string(&above).expect("the manifest above"), manifest);
    assert!(!p.sandbox().join("node_modules").exists(), "nothing is installed above the cache");
}

#[test]
fn s06_91_an_incomplete_package_install_is_installed_again() {
    let p = yamllint_project();
    let pin = bundled_pin("yamllint");
    p.private_cache();
    fs::create_dir_all(pin_dir(&p, "yamllint", &pin)).expect("test setup");

    p.cold(["apply", "--yes"]).run().success();

    assert!(
        find_named(&pin_dir(&p, "yamllint", &pin), "yamllint").is_some(),
        "the directory without its marker was replaced by a complete install"
    );
}

#[test]
fn s06_92_an_install_that_leaves_no_executable_is_said() {
    // a registry whose lockfile-lint has no `bin`: Bun installs it, and there is nothing to run
    let p = lockfile_lint_project();
    let pin = bundled_pin("lockfile-lint");
    let manifest = json!({"name": "lockfile-lint", "version": pin});
    let package = p.sandbox().join("registry/package");
    fs::create_dir_all(&package).expect("test setup");
    fs::write(package.join("package.json"), manifest.to_string()).expect("test setup");
    let archive = p.sandbox().join("registry/package.tgz");
    p.program("tar")
        .args(["-czf"])
        .arg(&archive)
        .arg("-C")
        .arg(p.sandbox().join("registry"))
        .arg("package")
        .run()
        .success();
    let archive = fs::read(archive).expect("test setup");
    let registry = HttpServer::serve(move |r| {
        if r.path.ends_with(".tgz") {
            return Reply::ok(None, archive.clone());
        }
        let host = r.header("host").unwrap_or_default();
        let mut version = manifest.clone();
        version["dist"] = json!({"tarball": format!("http://{host}/lockfile-lint.tgz")});
        let version_id = version["version"].as_str().unwrap_or_default().to_owned();
        let index =
            json!({"name": "lockfile-lint", "dist-tags": {"latest": version_id}, "versions": {&version_id: version}});
        Reply::ok(Some("application/json"), index.to_string())
    });
    p.env("BUN_CONFIG_REGISTRY", &registry.url);

    let run = p.cold(["check", "--all", "--json"]).run();

    let said = format!("bun installed lockfile-lint {pin} but it has no lockfile-lint executable");
    assert!(note_texts(&run, "config").contains(&said), "{run:?}");
    assert!(!pin_dir(&p, "lockfile-lint", &pin).exists(), "nothing is left of it");
}

#[test]
fn s06_93_a_a_network_failure_is_a_machine_note_and_never_fails_the_check() {
    let p = actionlint_project();
    dead_mirror(&p);

    let run = p.cold(["check", "--all", "--json"]).run();

    run.success().no_finding("t/workflows");
    assert!(!note_texts(&run, "machine").is_empty(), "{run:?}");
}

#[test]
fn s06_93_b_a_cache_that_cannot_be_written_is_a_forge_failure_note() {
    let p = actionlint_project();
    p.private_cache();
    let cache = p.sandbox().join("cache");
    fs::set_permissions(&cache, fs::Permissions::from_mode(0o555)).expect("test setup");

    let run = p.cold(["check", "--all", "--json"]).run();

    fs::set_permissions(&cache, fs::Permissions::from_mode(0o755)).expect("test setup");
    run.success().no_finding("t/workflows");
    assert!(!note_texts(&run, "forge-failure").is_empty(), "{run:?}");
}

#[test]
fn s06_94_a_a_failed_install_is_remembered_by_tool_and_version() {
    let p = actionlint_project();
    let pin = bundled_pin(ACTIONLINT);
    dead_mirror(&p);

    p.cold(["check", "--all", "--json"]).run().success();

    let memory = p.repo_state().join("tools/failures.json");
    let text = fs::read_to_string(&memory).unwrap_or_default();
    assert!(text.contains("actionlint") && text.contains(&pin), "{}: {text}", memory.display());
}

#[test]
fn s06_94_b_without_downloads_the_remembered_error_is_reported() {
    let p = actionlint_project();
    dead_mirror(&p);
    p.cold(["check", "--all", "--json"]).run().success();

    let run = p.cold(["check", "--all", "--json"]).env("FORGE_NO_DOWNLOAD", "1").run();

    run.success();
    assert!(!note_texts(&run, "machine").is_empty(), "the remembered network error\n{run:?}");
}

#[test]
fn s06_94_c_a_later_success_forgets_the_failure() {
    let p = actionlint_project();
    dead_mirror(&p);
    p.cold(["check", "--all", "--json"]).run().success();
    write_mirror_config(&p.config_root(), mirror_url());

    let run = p.cold(["check", "--all", "--json"]).run();

    run.exit(1);
    let text = fs::read_to_string(p.repo_state().join("tools/failures.json")).unwrap_or_default();
    assert!(!text.contains("actionlint"), "{text}");
}

#[test]
fn s06_95_a_download_over_plain_http_follows_no_redirect() {
    // plain HTTP is this machine's own mirror (12.54): what it answers never leads elsewhere
    let p = actionlint_project();
    let elsewhere = HttpServer::serve(|_| Reply::ok(None, "another file"));
    let to = elsewhere.url.clone();
    let mirror = HttpServer::serve(move |r| Reply::redirect(format!("{to}{}", r.path)));
    write_mirror_config(&p.config_root(), &mirror.url);

    let run = p.cold(["check", "--all", "--json"]).run();

    run.success().no_finding("t/workflows");
    assert!(!mirror.paths().is_empty(), "the mirror was asked: {run:?}");
    assert_eq!(elsewhere.paths(), Vec::<String>::new(), "the redirect was followed");
    assert!(!pin_dir(&p, "actionlint", &bundled_pin(ACTIONLINT)).exists(), "nothing is installed");
}

#[test]
fn s06_96_a_forge_no_download_makes_every_command_cache_only() {
    let p = actionlint_project();

    let run = p.cold(["check", "--all", "--json"]).env("FORGE_NO_DOWNLOAD", "1").run();

    run.success();
    assert!(!p.cache_root().join("tools/actionlint").exists(), "{run:?}");
}

#[test]
fn s06_96_b_status_never_downloads() {
    let p = actionlint_project();

    p.cold(["status"]).run().success();

    assert!(!p.cache_root().join("tools/actionlint").exists());
}

#[test]
fn s06_96_c_session_start_never_downloads() {
    let p = actionlint_project();
    let s = p.session().cold();

    s.session_start("startup");

    assert!(!p.cache_root().join("tools/actionlint").exists());
}

#[test]
fn s06_96_d_the_stop_hook_may_download() {
    let p = actionlint_project();
    // applied without downloading, so the Stop hook is the first to install the pin
    p.cold(["apply", "--yes"]).env("FORGE_NO_DOWNLOAD", "1").run().success();
    assert!(!p.cache_root().join("tools/actionlint").exists());
    p.commit("init");
    let s = p.session().cold().started().prompted("fix the workflow");
    s.write_through(".github/workflows/ci.yml", BAD_WORKFLOW.replace("events", "eventz").as_str());

    s.stop();

    assert!(pin_dir(&p, "actionlint", &bundled_pin(ACTIONLINT)).is_dir());
}

#[test]
fn s06_96_e_forge_exec_never_downloads() {
    // 08.69: the launcher's `forge exec`, run on the agent's every call, is on the hot path like every command not
    // named; a pin missing from the cache is not installed inside the agent's command
    let p = actionlint_project();

    p.cold(["exec", "actionlint", "actionlint", "--version"]).run();

    assert!(!p.cache_root().join("tools/actionlint").exists());
}

#[test]
fn s06_97_an_after_edit_hook_never_downloads() {
    let p = actionlint_project();
    p.commit("init");
    let s = p.session().cold().prompted("fix the workflow");

    s.write_through(".github/workflows/ci.yml", BAD_WORKFLOW.replace("events", "eventz").as_str());

    assert!(!p.cache_root().join("tools/actionlint").exists());
}

#[test]
fn s06_98_apply_without_downloads_says_so() {
    let p = actionlint_project();

    let run = p.cold(["apply", "--yes"]).env("FORGE_NO_DOWNLOAD", "1").run();

    run.success();
    assert!(
        run.output().contains("Forge's tools were not installed: downloads are turned off (FORGE_NO_DOWNLOAD)"),
        "{run:?}"
    );
}

#[test]
fn s06_99_apply_installs_the_pins_active_rules_and_mcp_servers_run_on() {
    let installed = |run: &forge_tests::Run, tool: &str| {
        let pin = bundled_pin(tool);
        run.stderr.lines().any(|l| l.starts_with("forge: installed ") && l.contains(&format!("{tool} {pin}")))
    };
    let run = actionlint_project().cold(["apply", "--yes"]).run();
    run.success();
    assert!(installed(&run, ACTIONLINT), "{run:?}");

    // a tool only the rule's fix runs, and one only a shell command's `{op:}` names
    let no_mark = |enforce: forge_tests::Value, fix: forge_tests::Value| {
        let p = Project::new();
        let mut rule = json!({
            "description": "No MARK in the notes.",
            "scope": {"files": ["notes.txt"]},
            "enforce": [enforce],
            "tests": {"match": [file_case("notes.txt", "MARK\n")]}
        });
        if !fix.is_null() {
            rule["fix"] = fix;
        }
        p.pack(&Pack::new("t").rule("marks", rule)).file("notes.txt", "a note\n");
        p.cold(["apply", "--yes"]).run()
    };
    for run in [
        no_mark(json!({"grep": "MARK"}), json!({"run": "actionlint/lint"})),
        no_mark(json!({"shell": "{op:actionlint/lint}", "phase": "lint"}), json!(null)),
    ] {
        run.success();
        assert!(installed(&run, ACTIONLINT), "{run:?}");
    }

    // rules decided off, by their packs here, are in effect nowhere: their tool is not installed
    let p = actionlint_project();
    p.forge_yaml(json!({"decisions": {"t": {"off": "not here"}, "github-actions": {"off": "not here"}}}));
    let run = p.cold(["apply", "--yes"]).run();
    run.success();
    assert!(!installed(&run, ACTIONLINT), "{run:?}");

    // Serena, the MCP server a Python project gets
    let p = Project::new();
    p.file("app.py", "x: int = 1\n");
    let run = p.cold(["apply", "--yes"]).run();
    run.success();
    assert!(installed(&run, "serena"), "{run:?}");
}

#[test]
fn s06_100_the_path_directory_holds_only_the_pins_path_executables() {
    let p = ty_project(&[("app.py", "x: int = 1\n")]);
    p.private_cache();
    fs::create_dir_all(p.cache_root().join("path/junk")).expect("test setup");
    // a link where ty's directory goes
    std::os::unix::fs::symlink("/bin/sh", p.cache_root().join("path/ty")).expect("test setup");

    p.cold(["apply", "--yes"]).run().success();

    let path = p.cache_root().join("path");
    assert!(path.join("ty").is_dir() && !path.join("ty").is_symlink(), "the link gave way to ty's PATH directory");
    assert!(path.join("ty/ty").exists(), "ty is linked into its PATH directory");
    assert!(!path.join("junk").exists(), "any other entry is removed");
}

/// Whether the session's env file puts `tool`'s launchers on PATH (several directories may share a line).
fn launched(p: &Project, tool: &str) -> bool {
    let env = fs::read_to_string(p.env_file()).unwrap_or_default();
    let dir = p.cache_root().join("launch").join(tool).display().to_string();
    env.lines().any(|l| l.starts_with("export PATH=") && l.ends_with(":$PATH") && l.split([':', '=']).any(|d| d == dir))
}

#[test]
fn s06_101_a_a_pinned_tool_the_project_declares_is_on_the_sessions_path() {
    let p = ty_declared_project();
    p.apply();

    p.session().session_start("startup");

    // ty, which the project declares; not uv, which a project that chose no package manager never gets
    assert!(launched(&p, "ty"), "{}", fs::read_to_string(p.env_file()).unwrap_or_default());
    assert!(!launched(&p, "uv"), "{}", fs::read_to_string(p.env_file()).unwrap_or_default());
    assert!(p.cache_root().join("launch/ty/ty").is_file(), "ty's launcher is named as its executable");
}

#[test]
fn s06_101_d_uv_is_on_the_sessions_path_only_where_the_project_chose_it() {
    // uv has no configuration, and its pack is active where the project's package manager is uv
    let p = ty_declared_project();
    p.file("pyproject.toml", "[project]\nname = \"app\"\nversion = \"0\"\n\n[tool.uv]\npackage = false\n");
    p.apply();

    p.session().session_start("startup");

    assert!(launched(&p, "uv"), "{}", fs::read_to_string(p.env_file()).unwrap_or_default());
}

#[test]
fn s06_101_b_a_pinned_tool_only_forges_rules_run_is_not_on_the_sessions_path() {
    // a rule runs ty, but the project neither declares nor configures it
    let p = ty_project(&[("app.py", "x: int = 1\n")]);
    p.apply();

    p.session().session_start("startup");

    assert!(!launched(&p, "ty"), "{}", fs::read_to_string(p.env_file()).unwrap_or_default());
}

#[test]
fn s06_101_c_a_pinned_tool_the_project_configures_is_on_the_sessions_path() {
    // the project has ty's config file
    let p = ty_project(&[("app.py", "x: int = 1\n")]);
    p.file("ty.toml", "[rules]\n");
    p.apply();

    p.session().session_start("startup");

    assert!(launched(&p, "ty"), "{}", fs::read_to_string(p.env_file()).unwrap_or_default());
}

#[test]
fn s06_101_e_a_tools_config_file_no_rule_reads_counts_from_the_next_session() {
    // the project has gitleaks' config file, which no rule and no other condition reads
    let p = ty_project(&[("app.py", "x: int = 1\n")]);
    p.apply();
    p.session().session_start("startup");
    assert!(!launched(&p, "gitleaks"), "{}", fs::read_to_string(p.env_file()).unwrap_or_default());

    p.file(".gitleaks.toml", "title = \"ours\"\n");
    p.session().session_start("startup");

    assert!(launched(&p, "gitleaks"), "{}", fs::read_to_string(p.env_file()).unwrap_or_default());
}

#[test]
fn s06_101_g_only_a_configuration_in_a_units_own_directory_counts() {
    let exposed = |manifest: &[(&str, &str)]| {
        let p = Project::new();
        p.file(".gitleaks.toml", "title = \"ours\"\n");
        // a sample another program is tested with is not the project's
        p.file("tests/fixtures/scan/trivy.yaml", "exit-code: 1\n");
        p.file("web/.jscpd.json", "{}\n");
        for (file, text) in manifest {
            p.file(file, text);
        }
        p.apply();
        p.session().session_start("startup");
        ["gitleaks", "trivy", "jscpd"].map(|tool| launched(&p, tool))
    };

    assert_eq!(exposed(&[]), [true, false, false]);
    // `web` is a unit of its own
    let workspace = [
        ("package.json", "{\"name\": \"app\", \"private\": true, \"workspaces\": [\"web\"]}\n"),
        ("web/package.json", "{\"name\": \"web\"}\n"),
    ];
    assert_eq!(exposed(&workspace), [true, false, true]);
}

#[test]
fn s06_101_f_forges_copy_never_hides_the_one_the_project_declares() {
    // the shell's activated environment comes before the launchers; no shell activates `node_modules`
    let on_path = |file: &str, text: &str, tool: &str| {
        let p = Project::new();
        p.file(file, text);
        p.apply();
        p.session().session_start("startup");
        launched(&p, tool)
    };

    let python = "[project]\nname = \"app\"\nversion = \"0\"\ndependencies = [\"yamllint\"]\n";
    assert!(on_path("pyproject.toml", python, "yamllint"));
    let npm = |package: &str| format!("{{\"name\": \"app\", \"devDependencies\": {{\"{package}\": \"1.0.0\"}}}}\n");
    assert!(!on_path("package.json", &npm("@redocly/cli"), "redocly"));
    assert!(!on_path("package.json", &npm("yarn"), "yarn"));
}

/// `on_path: declared`: a tool that loads plugins, which Forge's copy of it does not have.
#[test]
fn s06_101_h_a_tool_with_plugins_is_on_the_path_only_where_the_project_declares_it() {
    let exposed = |file: &str, text: &str| {
        let p = Project::new();
        p.file(file, text);
        p.apply();
        p.session().session_start("startup");
        launched(&p, "flake8")
    };

    assert!(!exposed(".flake8", "[flake8]\nmax-line-length = 100\n"));
    assert!(exposed("pyproject.toml", "[project]\nname = \"app\"\nversion = \"0\"\ndependencies = [\"flake8\"]\n"));
}

#[test]
fn s06_102_a_a_project_tool_an_active_rule_calls_is_on_the_sessions_path() {
    let p = gg_project();
    p.apply();

    p.session().session_start("startup");

    assert!(launched(&p, "gg"), "{}", fs::read_to_string(p.env_file()).unwrap_or_default());
}

#[test]
fn s06_102_b_the_agents_call_gets_the_value_words_of_the_operation_it_starts_with() {
    let p = editable_project();
    // the project configures ty: its launcher is on the agent's PATH (06.101)
    p.file("ty.toml", "[rules]\n");
    p.apply();
    let s = p.session();
    s.session_start("startup");

    let launched = s.agent_bash("ty check app.py");
    let bare = p.program(p.cache_root().join("path/ty/ty")).args(["check", "app.py"]).run();

    launched.success();
    bare.exit(1).stdout_has("mylib");
}

#[test]
fn s06_102_c_a_flag_the_agent_passes_stays_as_written() {
    let p = editable_project();
    // the project configures ty: its launcher is on the agent's PATH (06.101)
    p.file("ty.toml", "[rules]\n");
    p.apply();
    let s = p.session();
    s.session_start("startup");

    let run = s.agent_bash("ty check --extra-search-path . app.py");

    run.exit(1).stdout_has("mylib");
}

#[test]
fn s06_102_d_a_call_forge_cannot_run_runs_the_next_on_path_as_given() {
    let p = ty_declared_project();
    p.apply();
    let s = p.session();
    s.session_start("startup");
    write_exe(&p.path("elsewhere/ty"), "#!/bin/sh\necho \"machine ty: $*\"\n");
    let outside = p.tmp().join("outside");
    fs::create_dir_all(&outside).expect("test setup");

    // outside any repository, with the machine's ty after Forge's launchers
    let run = s.agent_bash(&format!(
        "export PATH=\"$PATH:{}\"; cd {} && ty check --flag",
        p.path("elsewhere").display(),
        outside.display()
    ));

    run.success().stdout_has("machine ty: check --flag");
}

#[test]
fn s06_103_a_apply_writes_the_pins_into_the_lock() {
    let p = actionlint_project();

    p.apply();

    p.assert_file_has("forge.lock", "actionlint").assert_file_has("forge.lock", &bundled_pin(ACTIONLINT));
}

#[test]
fn s06_103_b_status_says_the_pins_match() {
    let p = actionlint_project();
    p.apply();

    let run = p.forge(["status"]);

    run.success().stdout_has("Tool pins: as this Forge pins them");
}

#[test]
fn s06_103_c_status_names_a_pin_that_differs() {
    let p = actionlint_project();
    p.apply();
    let pin = bundled_pin(ACTIONLINT);
    let lock = p.read("forge.lock").replace(&pin, "0.0.1");
    p.file("forge.lock", &lock);

    let run = p.forge(["status"]);

    run.success().stdout_lacks("Tool pins: as this Forge pins them").stdout_has("0.0.1");
}

/// A Helm chart: `bad` fails `helm lint` (no chart version), so its run never renders nor validates.
fn helm_project(bad: bool) -> Project {
    let p = Project::new();
    let version = if bad { "" } else { "version: 0.1.0\n" };
    p.file("charts/web/Chart.yaml", &format!("apiVersion: v2\nname: web\n{version}"));
    p.file("charts/web/values.yaml", "replicas: 1\n");
    p.file(
        "charts/web/templates/config.yaml",
        "apiVersion: v1\nkind: ConfigMap\nmetadata:\n  name: {{ .Release.Name }}\ndata:\n  replicas: \"{{ .Values.replicas }}\"\n",
    );
    p
}

#[test]
fn s06_96_f_pack_code_is_told_downloads_are_forbidden_under_forge_no_download() {
    // forge check's trigger allows downloads (08.69); FORGE_NO_DOWNLOAD forbids them whatever the trigger, and the
    // action request says so: the helm extension then leaves kubeconform's schema downloads out, with its note
    let helm = |bad| move || helm_project(bad);
    installed_pin("helm", &bundled_pin("helm"), "helm", helm(true));
    installed_pin("kubeconform", &bundled_pin("kubeconform"), "kubeconform", helm(true));
    let p = helm_project(false);

    let run = p
        .forge_cmd()
        .args(["check", "--all", "--rules", "kubernetes/helm/lint", "--json"])
        .env("FORGE_NO_DOWNLOAD", "1")
        .run();

    let texts: Vec<_> = run.notes().iter().map(|n| n["text"].to_string()).collect();
    assert!(texts.iter().any(|t| t.contains("this run downloads nothing")), "{run:?}");
}
