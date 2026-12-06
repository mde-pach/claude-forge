//! 12 "Updating": 12.36–12.40.

use std::fs;
use std::path::PathBuf;

use forge_tests::Project;

use super::*;

/// An install of the binary under test in `<sandbox>/inst/` (`claude-forge` and the `forge` link), with the
/// install marker of `method` (none when None).
fn installed(p: &Project, method: Option<&str>) -> PathBuf {
    let dir = p.sandbox().join("inst");
    fs::create_dir_all(&dir).expect("inst");
    fs::copy(require_forge_bin(), dir.join("claude-forge")).expect("copy");
    std::os::unix::fs::symlink("claude-forge", dir.join("forge")).expect("link");
    if let Some(method) = method {
        fs::create_dir_all(p.state_root()).expect("state");
        fs::write(p.state_root().join("install.toml"), format!("method = \"{method}\"\n")).expect("marker");
    }
    dir
}

/// A release 9.9.9 whose `claude-forge` is a small script (so a replaced install is told apart).
fn release_999(p: &Project) -> (HttpServer, Vec<u8>) {
    let payload = p.sandbox().join("payload");
    let bytes = b"#!/bin/sh\necho 9.9.9\n".to_vec();
    fs::write(&payload, &bytes).expect("payload");
    (HttpServer::serve(release_dir(p, &[("9.9.9", &payload)], true)), bytes)
}

#[test]
fn s12_36_self_update_replaces_the_installed_binary() {
    let p = Project::without_git();
    let dir = installed(&p, Some("script"));
    let (server, bytes) = release_999(&p);
    run_program(
        &p,
        &dir.join("claude-forge"),
        &["self", "update", "--version", "9.9.9"],
        &[("FORGE_DOWNLOAD_URL", &server.url)],
        p.root(),
    )
    .success();
    assert_eq!(fs::read(dir.join("claude-forge")).expect("installed"), bytes);
    assert_eq!(fs::read_link(dir.join("forge")).expect("link"), PathBuf::from("claude-forge"));
}

#[test]
fn s12_37_an_install_at_that_version_is_up_to_date() {
    let p = Project::without_git();
    let dir = installed(&p, Some("script"));
    let v = running_version(&p);
    let (server, _) = release_999(&p);
    let run = run_program(
        &p,
        &dir.join("claude-forge"),
        &["self", "update", "--version", &v],
        &[("FORGE_DOWNLOAD_URL", &server.url)],
        p.root(),
    );
    run.success().stderr_has(&format!("forge: claude-forge {v} is up to date"));
}

#[test]
fn s12_38_self_update_leaves_package_manager_installs_to_them() {
    for (method, want) in [
        (Some("npm"), "npm install -g @maximedepachtere/claude-forge@latest"),
        (Some("pypi"), "claude-forge"),
        (Some("cargo"), "cargo install --git https://github.com/mde-pach/claude-forge forge-cli"),
        (None, "cargo install --git https://github.com/mde-pach/claude-forge forge-cli"),
    ] {
        let p = Project::without_git();
        let dir = installed(&p, method);
        let before = fs::read(dir.join("claude-forge")).expect("installed");
        let (server, _) = release_999(&p);
        let run = run_program(
            &p,
            &dir.join("claude-forge"),
            &["self", "update", "--version", "9.9.9"],
            &[("FORGE_DOWNLOAD_URL", &server.url)],
            p.root(),
        );
        run.exit(1);
        assert!(said(&run).contains(want), "{method:?}: {run:?}");
        if method == Some("pypi") {
            assert!(
                said(&run).contains("uv tool upgrade claude-forge") || said(&run).contains("pipx upgrade claude-forge"),
                "{run:?}"
            );
        }
        assert_eq!(fs::read(dir.join("claude-forge")).expect("installed"), before, "{method:?} install was replaced");
    }
}

#[test]
fn s12_39_self_update_never_changes_the_pin() {
    let p = ready(&[todo_pack()]);
    let lock = p.read("forge.lock");
    let dir = installed(&p, Some("script"));
    let (server, _) = release_999(&p);
    run_program(
        &p,
        &dir.join("claude-forge"),
        &["self", "update", "--version", "9.9.9"],
        &[("FORGE_DOWNLOAD_URL", &server.url)],
        p.root(),
    );
    p.assert_file_eq("forge.lock", &lock);
}

#[test]
fn s12_40_apply_upgrade_pins_the_installed_version() {
    let p = ready(&[todo_pack()]);
    p.private_cache();
    let v = running_version(&p);
    pin_version(&p, "0.0.1");
    p.forge_cmd().args(["apply", "--yes", "--upgrade"]).env("FORGE_NO_DOWNLOAD", "1").run().success();
    assert!(p.read("forge.lock").contains(&format!("forge = \"{v}\"")), "{}", p.read("forge.lock"));

    pin_version(&p, "999.0.0");
    let run = p.forge(["apply", "--yes", "--upgrade"]);
    run.exit(1);
    assert_eq!(
        run.stderr.lines().last().unwrap_or_default(),
        format!(
            "forge: this project pins Forge 999.0.0, newer than the installed {v}; update Forge first (forge self update)"
        )
    );
}
