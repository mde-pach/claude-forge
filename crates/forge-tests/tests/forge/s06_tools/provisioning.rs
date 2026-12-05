//! 06.84–06.103: provisioning, the network policy and exposure.

use std::fs;
use std::os::unix::fs::PermissionsExt;

use forge_tests::{Pack, Project, json};

use super::support::*;

/// The pin's directory in this project's cache root.
fn pin_dir(p: &Project, tool: &str, version: &str) -> std::path::PathBuf {
    p.cache_root().join("tools").join(tool).join(version)
}

/// Proxies that refuse every connection: downloads fail as a network failure.
fn dead_proxy(cmd: forge_tests::Forge<'_>) -> forge_tests::Forge<'_> {
    let dead = "http://127.0.0.1:9";
    cmd.env("HTTPS_PROXY", dead)
        .env("https_proxy", dead)
        .env("ALL_PROXY", dead)
        .env("all_proxy", dead)
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
}

/// A Python project whose pack `t` type-checks with ty (an operation call: ty is exposed and installed).
fn ty_project() -> Project {
    let p = Project::new();
    p.pack(&Pack::new("t").rule(
        "types",
        json!({
            "description": "The code type-checks.",
            "scope": {"files": ["**/*.py"]},
            "enforce": [{"run": {"phase": "typecheck", "whole": {"tool": "ty", "op": "typecheck"}}}],
            "tests": {
                "match": [file_case("app.py", "x: int = \"a\"\n")],
                "no_match": [file_case("app.py", "x: int = 1\n")]
            }
        }),
    ));
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0\"\n",
    );
    p.file("app.py", "x: int = 1\n");
    p
}

/// A project whose pack `t` lints Dockerfiles with hadolint (a PyPI package Forge installs with uv).
fn hadolint_project() -> Project {
    let p = Project::new();
    p.pack(&Pack::new("t").rule(
        "dockerfile",
        json!({
            "description": "Dockerfiles follow hadolint.",
            "scope": {"files": ["**/Dockerfile"]},
            "enforce": [{"run": {"phase": "lint", "whole": {"tool": "hadolint", "op": "lint"}}}],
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
    tool["provision"] = json!({
        "version": "1.0.0",
        "release": {"url": "https://example.invalid/", "assets": {}}
    });
    p.pack(
        &Pack::new("t")
            .tool("gg", tool)
            .rule("no-todo", run_rule("gg", "lint")),
    );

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
    let cache = tempfile::Builder::new()
        .prefix("ftc.")
        .tempdir_in(forge_tests::paths::temp_base())
        .expect("test setup");
    let cache_dir = cache.path().to_path_buf();
    let pin = bundled_pin(ACTIONLINT);

    let runs: Vec<forge_tests::Run> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..2)
            .map(|_| {
                let cache_dir = cache_dir.clone();
                scope.spawn(move || {
                    let p = actionlint_project();
                    p.env("XDG_CACHE_HOME", &cache_dir.display().to_string());
                    p.forge_cmd()
                        .args(["check", "--all", "--json"])
                        .env_remove("FORGE_TOOL_CACHE")
                        .run()
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("test setup"))
            .collect()
    });

    for run in &runs {
        run.exit(1)
            .has_finding_at("t/workflows", ".github/workflows/ci.yml");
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
fn s06_89_a_package_pin_is_installed_by_its_installer_ignoring_the_projects_config() {
    let p = hadolint_project();
    p.file(
        "uv.toml",
        "index-url = \"https://forge-test.invalid/simple\"\n",
    );
    let pin = bundled_pin("docker/tools/hadolint.yaml");
    let uv = bundled_pin("python/uv/tools/uv.yaml");

    p.cold(["apply", "--yes"]).run().success();

    assert!(
        pin_dir(&p, "uv", &uv).is_dir(),
        "the installer is provisioned first"
    );
    assert!(
        find_named(&pin_dir(&p, "hadolint", &pin), "hadolint").is_some(),
        "hadolint is installed despite the project's uv.toml"
    );
}

#[test]
fn s06_91_an_incomplete_package_install_is_installed_again() {
    let p = hadolint_project();
    let pin = bundled_pin("docker/tools/hadolint.yaml");
    p.private_cache();
    fs::create_dir_all(pin_dir(&p, "hadolint", &pin)).expect("test setup");

    p.cold(["apply", "--yes"]).run().success();

    assert!(
        find_named(&pin_dir(&p, "hadolint", &pin), "hadolint").is_some(),
        "the directory without its marker was replaced by a complete install"
    );
}

#[test]
fn s06_93_a_a_network_failure_is_a_machine_note_and_never_fails_the_check() {
    let p = actionlint_project();

    let run = dead_proxy(p.cold(["check", "--all", "--json"])).run();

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

    dead_proxy(p.cold(["check", "--all", "--json"]))
        .run()
        .success();

    let memory = p.repo_state().join("tools/failures.json");
    let text = fs::read_to_string(&memory).unwrap_or_default();
    assert!(
        text.contains("actionlint") && text.contains(&pin),
        "{}: {text}",
        memory.display()
    );
}

#[test]
fn s06_94_b_without_downloads_the_remembered_error_is_reported() {
    let p = actionlint_project();
    dead_proxy(p.cold(["check", "--all", "--json"]))
        .run()
        .success();

    let run = p.cold(["check", "--all", "--json"])
        .env("FORGE_NO_DOWNLOAD", "1")
        .run();

    run.success();
    assert!(
        !note_texts(&run, "machine").is_empty(),
        "the remembered network error\n{run:?}"
    );
}

#[test]
fn s06_94_c_a_later_success_forgets_the_failure() {
    let p = actionlint_project();
    dead_proxy(p.cold(["check", "--all", "--json"]))
        .run()
        .success();

    let run = p.cold(["check", "--all", "--json"]).run();

    run.exit(1);
    let text = fs::read_to_string(p.repo_state().join("tools/failures.json")).unwrap_or_default();
    assert!(!text.contains("actionlint"), "{text}");
}

#[test]
fn s06_96_a_forge_no_download_makes_every_command_cache_only() {
    let p = actionlint_project();

    let run = p.cold(["check", "--all", "--json"])
        .env("FORGE_NO_DOWNLOAD", "1")
        .run();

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
    p.private_cache();
    let s = p.session().env_remove("FORGE_TOOL_CACHE");

    s.session_start("startup");

    assert!(!p.cache_root().join("tools/actionlint").exists());
}

#[test]
fn s06_96_d_the_stop_hook_may_download() {
    let p = actionlint_project();
    // applied without downloading, so the Stop hook is the first to install the pin
    p.cold(["apply", "--yes"])
        .env("FORGE_NO_DOWNLOAD", "1")
        .run()
        .success();
    assert!(!p.cache_root().join("tools/actionlint").exists());
    p.commit("init");
    p.private_cache();
    let s = p.session().env_remove("FORGE_TOOL_CACHE");
    s.session_start("startup");
    s.prompt("fix the workflow");
    s.write_through(
        ".github/workflows/ci.yml",
        BAD_WORKFLOW.replace("events", "eventz").as_str(),
    );

    s.stop();

    assert!(pin_dir(&p, "actionlint", &bundled_pin(ACTIONLINT)).is_dir());
}

#[test]
fn s06_97_an_after_edit_hook_never_downloads() {
    let p = actionlint_project();
    p.commit("init");
    p.private_cache();
    let s = p.session().env_remove("FORGE_TOOL_CACHE");
    s.prompt("fix the workflow");

    s.write_through(
        ".github/workflows/ci.yml",
        BAD_WORKFLOW.replace("events", "eventz").as_str(),
    );

    assert!(!p.cache_root().join("tools/actionlint").exists());
}

#[test]
fn s06_98_apply_without_downloads_says_so() {
    let p = actionlint_project();

    let run = p.cold(["apply", "--yes"])
        .env("FORGE_NO_DOWNLOAD", "1")
        .run();

    run.success();
    assert!(
        out(&run).contains(
            "Forge's tools were not installed: downloads are turned off (FORGE_NO_DOWNLOAD)"
        ),
        "{run:?}"
    );
}

#[test]
fn s06_99_apply_installs_the_pins_active_rules_call() {
    let p = actionlint_project();
    let pin = bundled_pin(ACTIONLINT);

    let run = p.cold(["apply", "--yes"]).run();

    run.success();
    assert!(
        run.stderr
            .lines()
            .any(|l| l.starts_with("forge: installed ") && l.contains(&format!("actionlint {pin}"))),
        "{run:?}"
    );
}

#[test]
fn s06_100_the_path_directory_holds_only_the_pins_path_executables() {
    let p = ty_project();
    p.private_cache();
    fs::create_dir_all(p.cache_root().join("path/junk")).expect("test setup");

    p.cold(["apply", "--yes"]).run().success();

    let path = p.cache_root().join("path");
    assert!(
        path.join("ty/ty").exists(),
        "ty is linked into its PATH directory"
    );
    assert!(!path.join("junk").exists(), "any other entry is removed");
}

#[test]
fn s06_101_a_tool_an_active_rule_calls_is_on_the_sessions_path() {
    let p = ty_project();
    p.forge(["apply", "--yes"]).success();

    p.session().session_start("startup");

    // Other exposed tools (ty's installer uv, by its `expose.when`) may share the line: ty's directory is on it.
    let env = fs::read_to_string(p.env_file()).unwrap_or_default();
    let ty_dir = p.cache_root().join("path/ty").display().to_string();
    assert!(
        env.lines().any(|l| l.starts_with("export PATH=")
            && l.ends_with(":$PATH")
            && l.split([':', '=']).any(|d| d == ty_dir)),
        "{env}"
    );
}

#[test]
fn s06_102_a_project_tool_is_never_exposed() {
    let p = gg_project();
    p.forge(["apply", "--yes"]).success();

    p.session().session_start("startup");

    let env = fs::read_to_string(p.env_file()).unwrap_or_default();
    assert!(!env.contains("path/gg"), "{env}");
}

#[test]
fn s06_103_a_apply_writes_the_pins_into_the_lock() {
    let p = actionlint_project();

    p.forge(["apply", "--yes"]).success();

    p.assert_file_has("forge.lock", "actionlint")
        .assert_file_has("forge.lock", &bundled_pin(ACTIONLINT));
}

#[test]
fn s06_103_b_status_says_the_pins_match() {
    let p = actionlint_project();
    p.forge(["apply", "--yes"]).success();

    let run = p.forge(["status"]);

    run.success()
        .stdout_has("Tool pins: as this Forge pins them");
}

#[test]
fn s06_103_c_status_names_a_pin_that_differs() {
    let p = actionlint_project();
    p.forge(["apply", "--yes"]).success();
    let pin = bundled_pin(ACTIONLINT);
    let lock = p.read("forge.lock").replace(&pin, "0.0.1");
    p.file("forge.lock", &lock);

    let run = p.forge(["status"]);

    run.success()
        .stdout_lacks("Tool pins: as this Forge pins them")
        .stdout_has("0.0.1");
}
