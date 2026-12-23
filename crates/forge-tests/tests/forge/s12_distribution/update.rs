//! 12 "Updating": 12.36–12.40.

use std::fs;
use std::path::{Path, PathBuf};

use forge_tests::Project;

use super::*;

/// The binary under test copied to `<sandbox>/<path>/claude-forge`: its directory.
fn copied(p: &Project, path: &str) -> PathBuf {
    let dir = p.sandbox().join(path);
    fs::create_dir_all(&dir).expect("inst");
    fs::copy(require_forge_bin(), dir.join("claude-forge")).expect("copy");
    dir
}

/// An install as `install.sh` leaves it in a directory the person chose: `claude-forge` and the `forge` link.
fn installed(p: &Project) -> PathBuf {
    let dir = copied(p, "inst");
    std::os::unix::fs::symlink("claude-forge", dir.join("forge")).expect("link");
    dir
}

/// Runs `self update <args>` with the install in `dir`, releases coming from `url`.
fn update(p: &Project, dir: &Path, args: &[&str], url: &str) -> Run {
    let args: Vec<&str> = ["self", "update"].iter().chain(args).copied().collect();
    run_program(p, &dir.join("claude-forge"), &args, &[("FORGE_DOWNLOAD_URL", url)], p.root())
}

/// A release 9.9.9 whose `claude-forge` is a small script (so a replaced install is told apart).
fn release_999(p: &Project) -> (HttpServer, Vec<u8>) {
    let payload = p.sandbox().join("payload");
    let bytes = b"#!/bin/sh\necho 9.9.9\n".to_vec();
    fs::write(&payload, &bytes).expect("payload");
    (HttpServer::files(release_dir(p, &[("9.9.9", &payload)], true)), bytes)
}

#[test]
fn s12_36_self_update_replaces_the_installed_binary() {
    let p = Project::without_git();
    let dir = installed(&p);
    let (server, bytes) = release_999(&p);
    update(&p, &dir, &["--version", "9.9.9"], &server.url).success();
    assert_eq!(fs::read(dir.join("claude-forge")).expect("installed"), bytes);
    assert_eq!(fs::read_link(dir.join("forge")).expect("link"), PathBuf::from("claude-forge"));
}

#[test]
fn s12_37_an_install_at_that_version_is_up_to_date() {
    let p = Project::without_git();
    let dir = installed(&p);
    let v = running_version(&p);
    let (server, _) = release_999(&p);
    let run = update(&p, &dir, &["--version", &v], &server.url);
    run.success().stderr_has(&format!("forge: claude-forge {v} is up to date"));
}

#[test]
fn s12_36_b_the_latest_release_is_the_one_its_sums_name() {
    let p = Project::without_git();
    let dir = installed(&p);
    let payload = p.sandbox().join("payload");
    fs::write(&payload, "#!/bin/sh\necho 9.9.9\n").expect("payload");
    // The releases as GitHub serves what release.yml publishes: `download/<tag>/` and `latest/download/`.
    let releases = p.sandbox().join("host/releases");
    fs::create_dir_all(releases.join("latest/download")).expect("releases");
    fs::rename(release_dir(&p, &[("9.9.9", &payload)], true), releases.join("download")).expect("releases");
    fs::copy(releases.join("download/v9.9.9/SHA256SUMS"), releases.join("latest/download/SHA256SUMS")).expect("latest");
    let server = HttpServer::files(p.sandbox().join("host"));

    let run = update(&p, &dir, &[], &format!("{}/releases/download", server.url));

    run.success().stderr_has("to 9.9.9");
    assert_eq!(fs::read(dir.join("claude-forge")).expect("installed"), fs::read(&payload).expect("payload"));
}

/// Where each installer puts the executable, with what it leaves beside it; a leftover `install.toml` says nothing.
#[rstest::rstest]
#[case::npm(
    "lib/node_modules/@maximedepachtere/claude-forge-linux-x64/bin",
    None,
    "npm install -g @maximedepachtere/claude-forge@latest"
)]
#[case::pypi(
    "uv/tools/claude-forge/bin",
    Some(("pyvenv.cfg", "home = /usr/bin\n")),
    "uv tool upgrade claude-forge (or pipx upgrade claude-forge)"
)]
#[case::cargo(
    ".cargo/bin",
    Some((".crates.toml", "[v1]\n\"forge-cli 0.1.0 (git+https://github.com/mde-pach/claude-forge#0)\" = [\"claude-forge\"]\n")),
    "cargo install --git https://github.com/mde-pach/claude-forge forge-cli"
)]
#[case::unknown("opt", None, "install.sh | FORGE_INSTALL_DIR=")]
fn s12_38_self_update_leaves_other_installs_to_their_installer(
    #[case] path: &str,
    #[case] beside: Option<(&str, &str)>,
    #[case] want: &str,
) {
    let p = Project::without_git();
    let dir = copied(&p, path);
    if let Some((name, text)) = beside {
        fs::write(dir.parent().expect("a root").join(name), text).expect("beside");
    }
    fs::create_dir_all(p.state_root()).expect("state");
    fs::write(p.state_root().join("install.toml"), "method = \"script\"\n").expect("leftover");
    // As a package manager puts it on the PATH: a link to the executable.
    let bin = p.sandbox().join("on-path");
    fs::create_dir_all(&bin).expect("bin");
    std::os::unix::fs::symlink(dir.join("claude-forge"), bin.join("claude-forge")).expect("link");
    let before = fs::read(dir.join("claude-forge")).expect("installed");
    let (server, _) = release_999(&p);

    let run = update(&p, &bin, &["--version", "9.9.9"], &server.url);

    run.exit(1).stderr_has(want);
    assert_eq!(fs::read(dir.join("claude-forge")).expect("installed"), before, "the install was replaced");
}

#[test]
fn s12_38_b_an_install_in_the_default_directory_is_install_shs() {
    let p = Project::without_git();
    // no `forge` link: another program had the name (12.12)
    let dir = p.home().join(".local/bin");
    fs::create_dir_all(&dir).expect("dir");
    fs::copy(require_forge_bin(), dir.join("claude-forge")).expect("copy");
    let (server, bytes) = release_999(&p);
    update(&p, &dir, &["--version", "9.9.9"], &server.url).success();
    assert_eq!(fs::read(dir.join("claude-forge")).expect("installed"), bytes);
}

#[test]
fn s12_39_self_update_never_changes_the_pin() {
    let p = ready(&[todo_pack()]);
    let lock = p.read("forge.lock");
    let dir = installed(&p);
    let (server, _) = release_999(&p);
    update(&p, &dir, &["--version", "9.9.9"], &server.url).success();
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
            "forge: this project pins Forge 999.0.0, newer than the installed {v}; update Forge first (claude-forge self update)"
        )
    );
}
