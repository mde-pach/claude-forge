//! 12 "Releases and platforms" (12.5–12.7) and "`install.sh`" (12.8–12.14).

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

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

struct Release {
    server: HttpServer,
    dir: PathBuf,
}

fn release(p: &Project, good: bool) -> Release {
    let root = release_dir(p, &[(VERSION, &require_forge_bin())], good);
    Release { server: HttpServer::files(root), dir: p.sandbox().join("installed") }
}

impl Release {
    /// Runs an install script with `sh`, HOME and the state root of the sandbox: it installs this release in `dir`,
    /// with the variables `more`.
    fn install(&self, p: &Project, script: &Path, more: &[(&str, &str)]) -> Run {
        let (path, dir) = (forge_tests::paths::base_path(), self.dir.display().to_string());
        let own = [("PATH", path.as_str()), ("FORGE_DOWNLOAD_URL", &self.server.url), ("FORGE_INSTALL_DIR", &dir)];
        run_program(p, Path::new("/bin/sh"), &[&script.display().to_string()], &[&own, more].concat(), p.sandbox())
    }
}

#[test]
fn s12_5_hooks_and_the_commit_check_run_claude_forge() {
    let p = ready(&[todo_pack()]);
    let entries = forge_entries(&json_at(&p, ".claude/settings.json"));
    assert!(!entries.is_empty(), "no hook entry");
    for e in entries {
        assert!(e.command.contains("exec claude-forge hook "), "{e:?}");
    }
    p.assert_file_has(".git/hooks/pre-commit", "exec claude-forge check --changed");
}

#[test]
fn s12_6_apply_refuses_an_old_or_missing_claude_code() {
    let p = Project::new();
    p.pack(&todo_pack()).commit("init");
    let claude = p.sandbox_bin().join("claude");
    let refused = |run: forge_tests::Run, start: &str| {
        run.exit(2);
        let line = run.stderr.trim_end();
        assert!(line.starts_with(start) && line.contains("; forge needs claude >= "), "{run:?}");
        p.assert_absent("forge.lock");
    };

    write_exe(&claude, "#!/bin/sh\necho '1.0.0 (Claude Code)'\n");
    refused(p.forge(["apply", "--yes"]), "forge: Claude Code 1.0.0 is too old");

    // a `claude` the shell would not run is none
    fs::set_permissions(&claude, fs::Permissions::from_mode(0o644)).expect("chmod");
    refused(p.forge(["apply", "--yes"]), "forge: Claude Code not found");

    fs::remove_file(&claude).expect("claude");
    refused(p.forge(["apply", "--yes"]), "forge: Claude Code not found");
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
    r.install(&p, &filled(&p), &[]).success();
    assert!(r.dir.join("claude-forge").is_file());

    let p = Project::without_git();
    let r = release(&p, true);
    r.install(&p, &script(), &[("FORGE_VERSION", VERSION)]).success();
    assert!(r.dir.join("claude-forge").is_file());

    let p = Project::without_git();
    let r = release(&p, true);
    r.install(&p, &script(), &[("FORGE_VERSION", "1.0;rm")]).exit(1);
    assert!(!r.dir.join("claude-forge").exists());
    let no_version = r.install(&p, &script(), &[]);
    no_version.exit(1).stderr_has("FORGE_VERSION");
}

#[rstest::rstest]
#[case::system("FreeBSD", "x86_64")]
#[case::processor("Linux", "riscv64")]
fn s12_9_an_unknown_platform_is_refused_with_the_cargo_line(#[case] system: &str, #[case] processor: &str) {
    let p = Project::without_git();
    let r = release(&p, true);
    let fake = p.sandbox().join("fake-uname");
    let uname = format!("#!/bin/sh\ncase $1 in -s) echo {system};; *) echo {processor};; esac\n");
    write_exe(&fake.join("uname"), &uname);
    let path = format!("{}:{}", fake.display(), forge_tests::paths::base_path());
    let run = r.install(&p, &filled(&p), &[("PATH", &path)]);
    run.exit(1).stderr_has("cargo install --git https://github.com/mde-pach/claude-forge forge-cli");
    assert!(!r.dir.join("claude-forge").exists());
}

#[test]
fn s12_10_install_sh_downloads_sums_and_archive_from_the_url() {
    let p = Project::without_git();
    let r = release(&p, true);
    r.install(&p, &filled(&p), &[]).success();
    let paths = r.server.paths();
    assert!(paths.contains(&format!("/v{VERSION}/SHA256SUMS")), "{paths:?}");
    assert!(paths.contains(&format!("/v{VERSION}/claude-forge-{VERSION}-{}.tar.gz", triple())), "{paths:?}");
}

#[test]
fn s12_10_b_install_sh_needs_curl() {
    let p = Project::without_git();
    let r = release(&p, true);
    // The system's programs without curl, beside a wget that would fetch: wget can follow a redirect to plain HTTP.
    let bin = p.sandbox().join("no-curl");
    fs::create_dir_all(&bin).expect("dir");
    for dir in ["/bin", "/usr/bin"] {
        for program in fs::read_dir(dir).expect("system programs").flatten() {
            let name = program.file_name();
            if name != "curl" && name != "wget" {
                let _ = std::os::unix::fs::symlink(program.path(), bin.join(name));
            }
        }
    }
    let wget = "#!/bin/sh\nfor a; do case $a in -O) o=1;; http*) url=$a;; *) [ -n \"$o\" ] && out=$a && o=;; esac; done\n\
                exec /usr/bin/curl -fs -o \"$out\" \"$url\"\n";
    write_exe(&bin.join("wget"), wget);
    let path = bin.display().to_string();
    let run = r.install(&p, &filled(&p), &[("PATH", &path)]);
    run.exit(1);
    assert_eq!(run.stderr, "claude-forge: curl is needed\n");
    assert!(!r.dir.join("claude-forge").exists());
}

#[test]
fn s12_11_an_archive_that_does_not_match_installs_nothing() {
    let p = Project::without_git();
    let r = release(&p, false);
    r.install(&p, &filled(&p), &[]).exit(1);
    assert!(!r.dir.join("claude-forge").exists());
}

#[test]
fn s12_12_install_sh_installs_both_names_and_nothing_else() {
    let p = Project::without_git();
    let r = release(&p, true);
    r.install(&p, &filled(&p), &[]).success();
    assert_eq!(fs::read_link(r.dir.join("forge")).expect("forge link"), PathBuf::from("claude-forge"));
    assert!(!p.state_root().join("install.toml").exists(), "install.sh wrote into the state root");

    let p = Project::without_git();
    let r = release(&p, true);
    fs::create_dir_all(&r.dir).expect("dir");
    fs::write(r.dir.join("forge"), "#!/bin/sh\necho foundry\n").expect("other forge");
    let run = r.install(&p, &filled(&p), &[]);
    run.success().stderr_has("warning");
    assert_eq!(fs::read_to_string(r.dir.join("forge")).expect("forge"), "#!/bin/sh\necho foundry\n");
}

#[test]
fn s12_13_install_sh_says_when_the_dir_is_not_on_the_path() {
    let p = Project::without_git();
    let r = release(&p, true);
    r.install(&p, &filled(&p), &[]).success().stderr_has("PATH");
    let p = Project::without_git();
    let r = release(&p, true);
    let path = format!("{}:{}", r.dir.display(), forge_tests::paths::base_path());
    r.install(&p, &filled(&p), &[("PATH", &path)]).success().stderr_lacks("PATH");
}

#[test]
fn s12_14_install_sh_prints_only_prefixed_lines_on_stderr() {
    let p = Project::without_git();
    let r = release(&p, true);
    let run = r.install(&p, &filled(&p), &[]);
    run.success().stdout_empty();
    assert!(!run.stderr.is_empty(), "install.sh said nothing");
    assert!(run.stderr.lines().all(|l| l.starts_with("claude-forge: ")), "{}", run.stderr);
}
