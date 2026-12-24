//! 12 "The version launcher" (12.20–12.30, 12.50–12.52) and "Downloading Forge releases" (12.31–12.35, 12.54).

use std::fs;
use std::os::unix::fs::PermissionsExt;

use forge_tests::Project;
use forge_tests::release::launched;

use super::*;

#[test]
fn s12_20_the_launcher_finds_the_repository_from_the_project_dir_or_cwd() {
    let p = pinned("0.0.1");
    p.file("sub/x.txt", "x\n");
    assert!(launched(&p.forge_cmd().args(["status"]).cwd("sub").run()));
    let run = p
        .forge_cmd()
        .args(["status"])
        .in_dir(p.sandbox())
        .env("CLAUDE_PROJECT_DIR", p.root().display().to_string())
        .run();
    assert!(launched(&run), "{run:?}");

    let q = Project::new();
    q.private_cache();
    q.forge_yaml("decisions: {}\n").commit("init");
    write_launcher_stub(&cached_release(&q, "0.0.1"));
    assert!(!launched(&q.forge(["status"])), "a repository without a lock pins nothing");
}

#[rstest::rstest]
#[case::quoted_key("\"forge\" = \"0.0.1\"\n")]
#[case::not_the_first_key("claude_code_min = \"2.1.0\"\nforge = \"0.0.1\"\n")]
#[case::no_spaces("forge=\"0.0.1\"\n")]
fn s12_21_the_launcher_reads_the_forge_key_as_toml(#[case] lock: &str) {
    let p = pinned("0.0.1");
    p.file("forge.lock", lock);
    let run = p.forge(["status"]);
    assert!(launched(&run), "{run:?}");
}

#[test]
fn s12_21_b_a_lock_that_is_not_toml_pins_nothing() {
    let p = pinned("0.0.1");
    p.file("forge.lock", "forge = \"0.0.1\"\n[[[ this is not toml\n");
    let run = p.forge(["status"]);
    assert!(run.output().contains("The installed Forge version ran instead"), "{run:?}");
    assert!(!launched(&run));
}

#[test]
fn s12_22_a_lock_pinning_the_running_version_runs_here() {
    let p = pinned("0.0.1");
    // Asked outside the project: inside it, `--version` itself is launched to the 0.0.1 stub.
    let v = running_version(&Project::without_git());
    pin_version(&p, &v);
    write_launcher_stub(&cached_release(&p, &v));
    assert!(!launched(&p.forge(["status"])));
}

#[test]
fn s12_23_another_pin_runs_the_cached_release() {
    let p = pinned("0.0.1");
    let run = p.forge(["status", "--json"]);
    run.success();
    assert_eq!(run.stdout, "launched 0.0.1 status --json\n");
}

#[test]
fn s12_24_a_launched_binary_never_launches_again() {
    let p = pinned("0.0.1");
    let run = p.forge_cmd().args(["status"]).env("FORGE_LAUNCHED_VERSION", "0.0.1").run();
    assert!(!launched(&run), "{run:?}");
    assert!(run.output().contains("0.0.1"), "no note about the version: {run:?}");

    let other = Project::new();
    other.private_cache();
    other.pack(&todo_pack()).commit("init");
    other.apply();
    pin_version(&other, "0.0.2");
    write_launcher_stub(&cached_release(&other, "0.0.2"));
    let run = other.forge_cmd().args(["status"]).env("FORGE_LAUNCHED_VERSION", "0.0.1").run();
    assert!(launched(&run), "a nested run in another repository did not launch: {run:?}");
}

fn release_server(p: &Project, version: &str, good: bool) -> HttpServer {
    HttpServer::files(release_dir(p, &[(version, &require_forge_bin())], good))
}

#[test]
fn s12_25_only_apply_and_the_session_start_download_a_pin() {
    let p = pinned("0.0.1");
    fs::remove_file(cached_release(&p, "0.0.1")).expect("unstub");
    let server = release_server(&p, "0.0.1", true);

    let run = p.forge_cmd().args(["status"]).env("FORGE_DOWNLOAD_URL", server.url.clone()).run();
    assert!(run.output().contains("This project pins Forge 0.0.1"), "{run:?}");
    assert!(server.paths().is_empty(), "status downloaded: {:?}", server.paths());

    let s = p.session().env("FORGE_DOWNLOAD_URL", &server.url);
    s.session_start("startup").has_message("is downloading in the background.");
    assert!(wait_until(60, || cached_release(&p, "0.0.1").is_file()), "the background download did not happen");

    let q = pinned("0.0.1");
    fs::remove_file(cached_release(&q, "0.0.1")).expect("unstub");
    let server = release_server(&q, "0.0.1", true);
    q.forge_cmd().args(["apply", "--yes"]).env("FORGE_DOWNLOAD_URL", server.url.clone()).run();
    assert!(cached_release(&q, "0.0.1").is_file(), "apply did not download the pin");
}

#[test]
fn s12_26_the_note_when_the_installed_version_runs_instead() {
    let p = pinned("0.0.1");
    fs::remove_file(cached_release(&p, "0.0.1")).expect("unstub");
    let v = running_version(&p);
    let run = p.forge_cmd().args(["status"]).env("FORGE_NO_DOWNLOAD", "1").run();
    let want = format!(
        "This project pins Forge 0.0.1, which is not downloaded yet, so Forge {v} ran instead. The download did not happen: downloads are turned off. Run `claude-forge apply` to get it now."
    );
    assert!(run.output().contains(&want), "{run:?}");
}

#[test]
fn s12_27_a_cached_binary_of_another_version() {
    let p = pinned("0.0.1");
    fs::copy(require_forge_bin(), cached_release(&p, "0.0.1")).expect("copy");
    let v = running_version(&p);
    let run = p.forge(["status"]);
    let want = format!(
        "The cached Forge 0.0.1 binary reports version {v}, so it ran as {v}. Delete it and run `claude-forge apply` to download it again."
    );
    assert!(run.output().contains(&want), "{run:?}");
}

#[test]
fn s12_28_a_cached_binary_that_cannot_start() {
    let p = pinned("0.0.1");
    let path = cached_release(&p, "0.0.1");
    fs::write(&path, b"\x00\x01not a program").expect("garbage");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).expect("chmod");
    let run = p.forge(["status"]);
    assert!(run.output().contains(&format!("Could not start the cached Forge binary {}", path.display())), "{run:?}");
    assert!(run.output().contains("so the installed version ran instead."));
}

#[test]
fn s12_28_b_a_cached_file_that_is_no_program_is_never_run() {
    let p = pinned("0.0.1");
    let path = cached_release(&p, "0.0.1");
    // executable, and not a program: a shell would read it
    fs::write(&path, b"\x00\x01not a program\n").expect("garbage");
    let run = p.forge(["status"]);
    run.success();
    assert!(run.output().contains(&format!("Could not start the cached Forge binary {}", path.display())), "{run:?}");
    assert!(!run.stderr.contains("not found"), "a shell ran it: {run:?}");

    // apply gets it again
    let server = release_server(&p, "0.0.1", true);
    p.forge_cmd().args(["apply", "--yes"]).env("FORGE_DOWNLOAD_URL", server.url.clone()).run();
    assert_eq!(fs::read(&path).expect("cached release"), fs::read(require_forge_bin()).expect("binary"));
}

#[test]
fn s12_40_b_apply_without_the_pinned_release_writes_nothing() {
    let refused = |p: &Project, envs: &[(&str, &str)]| {
        let before = tree(p.root(), &[".git"]);
        let cmd = envs.iter().fold(p.forge_cmd().args(["apply", "--yes"]), |c, (k, v)| c.env(k, *v));
        let run = cmd.run();
        run.exit(1).stderr_has("this project pins Forge 0.0.1").stderr_has("nothing was applied");
        assert!(run.stderr.contains("claude-forge apply --upgrade"), "{run:?}");
        assert_eq!(tree(p.root(), &[".git"]), before);
    };
    let p = pinned("0.0.1");
    let cached = cached_release(&p, "0.0.1");
    // it cannot start, and cannot be downloaded again
    fs::set_permissions(&cached, fs::Permissions::from_mode(0o644)).expect("chmod");
    refused(&p, &[("FORGE_NO_DOWNLOAD", "1")]);
    fs::remove_file(&cached).expect("unstub");
    let bad = release_server(&p, "0.0.1", false);
    refused(&p, &[("FORGE_DOWNLOAD_URL", &bad.url)]);
    // it is another version
    fs::copy(require_forge_bin(), &cached).expect("copy");
    refused(&p, &[]);
    // what writes nothing goes on
    fs::remove_file(&cached).expect("uncached");
    p.forge_cmd().args(["apply", "--dry-run"]).env("FORGE_NO_DOWNLOAD", "1").run().success();
}

#[test]
fn s12_29_an_unreadable_lock() {
    let p = pinned("0.0.1");
    p.file("forge.lock", "forge = 12\n");
    let run = p.forge(["status"]);
    assert!(run.output().contains("; restore it from git, or delete it and run `claude-forge apply`"), "{run:?}");
    assert!(!launched(&run));

    // a merge conflict is no damage: the newest pin of its sides runs
    let p = pinned("0.0.2");
    let lock = p.read("forge.lock");
    let ours = lock.replace("0.0.2", "0.0.1");
    p.file("forge.lock", &format!("<<<<<<< HEAD\n{ours}=======\n{lock}>>>>>>> theirs\n"));
    let run = p.forge(["status"]);
    assert!(run.stdout.starts_with("launched 0.0.2 status"), "{run:?}");
}

#[test]
fn s12_30_the_user_lock_pins_nothing() {
    let p = Project::new();
    p.private_cache();
    p.forge_yaml("decisions: {}\n").commit("init");
    p.apply_user();
    forge_tests::record::pin_version_at(&p.user_claude_dir().join("forge-user.lock"), "0.0.1");
    write_launcher_stub(&cached_release(&p, "0.0.1"));
    assert!(!launched(&p.forge(["status"])));
    assert!(!launched(&p.forge(["status", "--user"])));
}

#[test]
fn s12_31_a_download_that_does_not_match_installs_nothing() {
    let p = pinned("0.0.1");
    fs::remove_file(cached_release(&p, "0.0.1")).expect("unstub");
    let server = release_server(&p, "0.0.1", false);
    p.forge_cmd().args(["apply", "--yes"]).env("FORGE_DOWNLOAD_URL", server.url.clone()).run();
    let paths = server.paths();
    let sums = paths.iter().position(|x| x.ends_with("/SHA256SUMS"));
    let archive = paths.iter().position(|x| x.ends_with(".tar.gz"));
    assert!(sums.is_some() && sums < archive, "SHA256SUMS is not fetched first: {paths:?}");
    assert!(!cached_release(&p, "0.0.1").exists(), "a mismatching archive was installed");
}

#[test]
fn s12_32_a_pin_is_unpacked_into_the_cache() {
    let p = pinned("0.0.1");
    fs::remove_file(cached_release(&p, "0.0.1")).expect("unstub");
    let server = release_server(&p, "0.0.1", true);
    p.forge_cmd().args(["apply", "--yes"]).env("FORGE_DOWNLOAD_URL", server.url.clone()).run();
    let bin = cached_release(&p, "0.0.1");
    assert_eq!(fs::read(&bin).expect("cached release"), fs::read(require_forge_bin()).expect("binary"));
    assert!(fs::metadata(&bin).expect("meta").permissions().mode() & 0o111 != 0);
}

#[test]
fn s12_34_no_download_turns_downloads_off() {
    let p = pinned("0.0.1");
    fs::remove_file(cached_release(&p, "0.0.1")).expect("unstub");
    let server = release_server(&p, "0.0.1", true);
    let run = p
        .forge_cmd()
        .args(["apply", "--yes"])
        .env("FORGE_NO_DOWNLOAD", "1")
        .env("FORGE_DOWNLOAD_URL", server.url.clone())
        .run();
    run.exit(1).stderr_has("downloads are turned off");
    assert!(server.paths().is_empty());
    let update = p.forge_cmd().args(["self", "update"]).env("FORGE_NO_DOWNLOAD", "1").run();
    update.exit(1);
}

#[test]
fn s12_35_downloads_name_forge_as_their_user_agent() {
    let p = pinned("0.0.1");
    fs::remove_file(cached_release(&p, "0.0.1")).expect("unstub");
    let server = release_server(&p, "0.0.1", true);
    let v = running_version(&p);
    p.forge_cmd().args(["apply", "--yes"]).env("FORGE_DOWNLOAD_URL", server.url.clone()).run();
    let requests = server.requests();
    assert!(!requests.is_empty());
    for r in requests {
        assert_eq!(r.header("user-agent"), Some(format!("claude-forge/{v}").as_str()), "{}", r.path);
    }
}

#[test]
fn s12_23_b_an_mcp_server_runs_in_the_pinned_forge() {
    // what `.mcp.json` runs from the project (10.32, 11.35)
    let p = pinned("0.0.1");
    let run = p.forge(["serve", "mcp", "serena"]);
    run.success();
    assert_eq!(run.stdout, "launched 0.0.1 serve mcp serena\n");
}

#[test]
fn s12_25_b_a_server_of_a_pin_not_downloaded_runs_in_the_installed_forge() {
    let p = pinned("0.0.1");
    fs::remove_file(cached_release(&p, "0.0.1")).expect("unstub");
    let mut served = p.serve(["types"]);
    served.types_socket();
    let run = served.stop();
    run.stderr_has("This project pins Forge 0.0.1, which is not downloaded yet");
}

#[test]
fn s12_50_self_commands_are_never_launched() {
    let p = pinned("0.0.1");
    let run = p.forge_cmd().args(["self", "update"]).env("FORGE_NO_DOWNLOAD", "1").run();
    assert!(!launched(&run), "{run:?}");
    let help = p.forge(["self", "update", "--help"]);
    assert!(!launched(&help), "{help:?}");
}

#[test]
fn s12_51_user_commands_and_user_hooks_run_the_installed_forge() {
    let p = pinned("0.0.1");
    assert!(!launched(&p.forge(["status", "--user"])));
    let s = p.session().user_level();
    let r = s.pre_tool(&s.bash("ls"));
    assert!(!r.run.stdout.starts_with("launched"), "{r:?}");
}

#[test]
fn s12_52_outside_a_project_the_installed_forge_runs() {
    let p = Project::new();
    p.private_cache();
    p.file("x.txt", "x\n").commit("init");
    fs::write(p.sandbox().join("forge.lock"), "forge = \"0.0.1\"\n").expect("lock above");
    write_launcher_stub(&cached_release(&p, "0.0.1"));
    assert!(!launched(&p.forge(["status"])));
    let outside = Project::without_git();
    outside.private_cache();
    outside.file("forge.lock", "forge = \"0.0.1\"\n");
    write_launcher_stub(&cached_release(&outside, "0.0.1"));
    assert!(!launched(&outside.forge(["--version"])));
}

#[test]
fn s12_54_release_downloads_go_through_the_mirror() {
    let p = pinned("0.0.1");
    fs::remove_file(cached_release(&p, "0.0.1")).expect("unstub");
    // The mirror holds the default download base (the GitHub releases) under `<host>/<path>`.
    let root = p.sandbox().join("mirror");
    let base = root.join("github.com/mde-pach/claude-forge/releases");
    fs::create_dir_all(&base).expect("test setup");
    fs::rename(release_dir(&p, &[("0.0.1", &require_forge_bin())], true), base.join("download")).expect("test setup");
    let mirror = HttpServer::files(root);
    forge_tests::http::write_mirror_config(&p.config_root(), &mirror.url);

    p.forge_cmd().args(["apply", "--yes"]).run();

    assert!(cached_release(&p, "0.0.1").is_file(), "the pin was not downloaded through the mirror");
    let asset = format!("claude-forge-0.0.1-{}.tar.gz", triple());
    let want: Vec<String> = ["SHA256SUMS", asset.as_str()]
        .iter()
        .map(|f| format!("/github.com/mde-pach/claude-forge/releases/download/v0.0.1/{f}"))
        .collect();
    assert_eq!(mirror.paths(), want);
}

#[test]
fn s12_54_b_a_plain_http_mirror_on_another_host_is_refused() {
    let p = pinned("0.0.1");
    fs::remove_file(cached_release(&p, "0.0.1")).expect("unstub");
    forge_tests::http::write_mirror_config(&p.config_root(), "http://mirror.example");

    let run = p.forge(["apply", "--yes"]);

    let said = "the mirror http://mirror.example is refused: only https:// URLs are allowed";
    assert!(run.output().contains(said), "{run:?}");
    assert!(!cached_release(&p, "0.0.1").exists(), "a release was downloaded");
}
