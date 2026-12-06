//! 12 "Releases and platforms" (12.5–12.7) and "`install.sh`" (12.8–12.14).

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use forge_tests::{Project, Run};

use super::*;

const VERSION: &str = "9.9.9";

/// install.sh as the repository holds it (its version not filled in).
fn script() -> PathBuf {
    forge_tests::paths::workspace_root().join("install.sh")
}

/// install.sh with its version filled in, as a release publishes it.
fn filled(p: &Project) -> PathBuf {
    let text = fs::read_to_string(script()).expect("install.sh");
    let path = p.sandbox().join("install.sh");
    fs::write(&path, text.replace("@@FORGE_VERSION@@", VERSION)).expect("write");
    path
}

/// Runs an install script with `sh`, HOME and the state root of the sandbox, `envs` over them.
fn install(p: &Project, script: &Path, envs: &[(&str, &str)]) -> Run {
    let mut cmd = Command::new("/bin/sh");
    cmd.arg(script).current_dir(p.sandbox()).env_clear();
    for (k, v) in p.base_env() {
        cmd.env(k, v);
    }
    cmd.env("PATH", forge_tests::paths::base_path());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let out = cmd.output().expect("sh");
    Run {
        command: format!("sh {}", script.display()),
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

struct Release {
    server: HttpServer,
    dir: PathBuf,
}

fn release(p: &Project, good: bool) -> Release {
    let root = release_dir(p, &[(VERSION, &require_forge_bin())], good);
    Release { server: HttpServer::files(root), dir: p.sandbox().join("installed") }
}

fn envs<'a>(r: &'a Release, dir: &'a str) -> Vec<(&'a str, &'a str)> {
    vec![("FORGE_DOWNLOAD_URL", r.server.url.as_str()), ("FORGE_INSTALL_DIR", dir)]
}

#[test]
fn s12_5_hooks_and_the_commit_check_run_claude_forge() {
    let p = ready(&[todo_pack()]);
    for e in forge_entries(&json_at(&p, ".claude/settings.json")) {
        assert!(e.command.contains("exec claude-forge hook "), "{e:?}");
    }
    p.assert_file_has(".git/hooks/pre-commit", "exec claude-forge check --changed");
}

#[test]
fn s12_6_apply_refuses_an_old_claude_code() {
    let p = Project::new();
    p.pack(&todo_pack()).commit("init");
    let claude = p.sandbox_bin().join("claude");
    fs::write(&claude, "#!/bin/sh\necho '1.0.0 (Claude Code)'\n").expect("claude");
    fs::set_permissions(&claude, fs::Permissions::from_mode(0o755)).expect("chmod");
    let run = p.forge(["apply", "--yes"]);
    assert_ne!(run.code, 0, "{run:?}");
    run.stderr_has("1.0.0");
    p.assert_absent("forge.lock");
}

#[test]
fn s12_7_project_commands_need_git() {
    let p = Project::new();
    p.pack(&todo_pack()).commit("init");
    let run = p.forge_cmd().args(["status"]).env("PATH", p.sandbox_bin().display().to_string()).run();
    run.exit(2);
    assert_eq!(run.stderr, "forge: git is not installed\n");
}

#[test]
fn s12_8_install_sh_installs_its_release_or_forge_version() {
    let p = Project::without_git();
    let r = release(&p, true);
    let dir = r.dir.display().to_string();
    install(&p, &filled(&p), &envs(&r, &dir)).success();
    assert!(r.dir.join("claude-forge").is_file());

    let p = Project::without_git();
    let r = release(&p, true);
    let dir = r.dir.display().to_string();
    let mut e = envs(&r, &dir);
    e.push(("FORGE_VERSION", VERSION));
    install(&p, &script(), &e).success();
    assert!(r.dir.join("claude-forge").is_file());

    let p = Project::without_git();
    let r = release(&p, true);
    let dir = r.dir.display().to_string();
    let mut e = envs(&r, &dir);
    e.push(("FORGE_VERSION", "1.0;rm"));
    install(&p, &script(), &e).exit(1);
    assert!(!r.dir.join("claude-forge").exists());
    let no_version = install(&p, &script(), &envs(&r, &dir));
    no_version.exit(1).stderr_has("FORGE_VERSION");
}

#[test]
fn s12_9_an_unknown_platform_is_refused_with_the_cargo_line() {
    let p = Project::without_git();
    let r = release(&p, true);
    let fake = p.sandbox().join("fake-uname");
    fs::create_dir_all(&fake).expect("dir");
    fs::write(fake.join("uname"), "#!/bin/sh\ncase $1 in -s) echo FreeBSD;; *) echo riscv64;; esac\n").expect("uname");
    fs::set_permissions(fake.join("uname"), fs::Permissions::from_mode(0o755)).expect("chmod");
    let path = format!("{}:{}", fake.display(), forge_tests::paths::base_path());
    let dir = r.dir.display().to_string();
    let mut e = envs(&r, &dir);
    e.push(("PATH", &path));
    let run = install(&p, &filled(&p), &e);
    run.exit(1).stderr_has("cargo install --git https://github.com/mde-pach/claude-forge forge-cli");
    assert!(!r.dir.join("claude-forge").exists());
}

#[test]
fn s12_10_install_sh_downloads_sums_and_archive_from_the_url() {
    let p = Project::without_git();
    let r = release(&p, true);
    let dir = r.dir.display().to_string();
    install(&p, &filled(&p), &envs(&r, &dir)).success();
    let paths = r.server.paths();
    assert!(paths.contains(&format!("/v{VERSION}/SHA256SUMS")), "{paths:?}");
    assert!(paths.contains(&format!("/v{VERSION}/claude-forge-{VERSION}-{}.tar.gz", triple())), "{paths:?}");
}

#[test]
fn s12_11_an_archive_that_does_not_match_installs_nothing() {
    let p = Project::without_git();
    let r = release(&p, false);
    let dir = r.dir.display().to_string();
    install(&p, &filled(&p), &envs(&r, &dir)).exit(1);
    assert!(!r.dir.join("claude-forge").exists());
}

#[test]
fn s12_12_install_sh_installs_both_names_and_the_marker() {
    let p = Project::without_git();
    let r = release(&p, true);
    let dir = r.dir.display().to_string();
    install(&p, &filled(&p), &envs(&r, &dir)).success();
    assert_eq!(fs::read_link(r.dir.join("forge")).expect("forge link"), PathBuf::from("claude-forge"));
    let marker = fs::read_to_string(p.state_root().join("install.toml")).expect("install marker");
    assert!(marker.contains("method = \"script\""), "{marker}");

    let p = Project::without_git();
    let r = release(&p, true);
    fs::create_dir_all(&r.dir).expect("dir");
    fs::write(r.dir.join("forge"), "#!/bin/sh\necho foundry\n").expect("other forge");
    let dir = r.dir.display().to_string();
    let run = install(&p, &filled(&p), &envs(&r, &dir));
    run.success().stderr_has("warning");
    assert_eq!(fs::read_to_string(r.dir.join("forge")).expect("forge"), "#!/bin/sh\necho foundry\n");
}

#[test]
fn s12_13_install_sh_says_when_the_dir_is_not_on_the_path() {
    let p = Project::without_git();
    let r = release(&p, true);
    let dir = r.dir.display().to_string();
    install(&p, &filled(&p), &envs(&r, &dir)).success().stderr_has("PATH");
    let p = Project::without_git();
    let r = release(&p, true);
    let dir = r.dir.display().to_string();
    let path = format!("{dir}:{}", forge_tests::paths::base_path());
    let mut e = envs(&r, &dir);
    e.push(("PATH", &path));
    install(&p, &filled(&p), &e).success().stderr_lacks("PATH");
}

#[test]
fn s12_14_install_sh_prints_only_prefixed_lines_on_stderr() {
    let p = Project::without_git();
    let r = release(&p, true);
    let dir = r.dir.display().to_string();
    let run = install(&p, &filled(&p), &envs(&r, &dir));
    run.success().stdout_empty();
    assert!(run.stderr.lines().all(|l| l.starts_with("claude-forge: ")), "{}", run.stderr);
}
