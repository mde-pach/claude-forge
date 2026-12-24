//! 10 "A command that is stopped" (10.89–10.91) and "A record in conflict, or gone" (10.92–10.93).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::Duration;

use forge_tests::process::poll;
use forge_tests::{Project, Running, Signal, json};

use super::files::PRE_COMMIT;
use super::*;

/// `served()` whose `.mcp.json` is a pipe: Forge waits on it for the test, so it stops where the test wants.
fn piped() -> Project {
    let p = served();
    p.file(".claude/settings.json", SETTINGS).commit("settings");
    p.program("/usr/bin/mkfifo").args([p.path(".mcp.json").display().to_string()]).run().success();
    p
}

const SETTINGS: &str = "{\"model\": \"sonnet\"}";

/// Answers the reads of the pipe at `path` with an empty object, until `written` holds: that read is left waiting, its
/// answer in the test's hand.
fn hold(running: &mut Running, path: &Path, written: impl Fn() -> bool) -> fs::File {
    let nonblock = i32::try_from(rustix::fs::OFlags::NONBLOCK.bits()).expect("flags");
    let mut held = None;
    running.wait_for("the changes being half written", 60, || {
        // no reader yet: an error
        let Ok(mut pipe) = OpenOptions::new().write(true).custom_flags(nonblock).open(path) else { return false };
        if written() {
            held = Some(pipe);
            return true;
        }
        pipe.write_all(b"{}\n").expect("the pipe");
        drop(pipe);
        std::thread::sleep(Duration::from_millis(50));
        false
    });
    held.expect("a pipe")
}

/// An apply stopped with its settings entries written and its `.mcp.json` not.
fn half_applied(p: &Project) -> (Running, fs::File) {
    let mut running = p.forge_cmd().args(["apply", "--yes"]).spawn();
    let settings = p.path(".claude/settings.json");
    let written = || fs::read_to_string(&settings).is_ok_and(|t| t.contains("claude-forge"));
    let pipe = hold(&mut running, &p.path(".mcp.json"), written);
    (running, pipe)
}

/// No temporary file of Forge's is left beside the person's files.
#[track_caller]
fn assert_clean(p: &Project) {
    let left: Vec<String> =
        tree(p.root(), &[".git"]).into_keys().filter(|f| f.contains("tmp") || f.contains("journal")).collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn s10_89_a_signal_waits_for_the_record() {
    let p = piped();
    let (mut running, mut pipe) = half_applied(&p);
    running.signal(Signal::Int);
    assert!(!running.exited_within(Duration::from_millis(500)), "ended with its changes half written");
    pipe.write_all(b"{}\n").expect("the pipe");
    drop(pipe);
    running.finish().exit(130);

    assert!(recorded_files(&p.path("forge.lock")).contains(&NORMS.to_owned()));
    p.forge(["remove", "--yes"]).success();
    p.assert_file_eq(".claude/settings.json", SETTINGS).assert_absent("forge.lock").assert_absent(NORMS);
    assert_clean(&p);
}

#[test]
fn s10_90_the_command_after_a_kill_records_what_was_written() {
    let p = piped();
    let (mut running, pipe) = half_applied(&p);
    running.signal(Signal::Kill);
    drop(pipe);
    running.finish();
    p.assert_absent("forge.lock");
    p.remove(".mcp.json");
    // what a write stopped before its rename leaves
    p.file(".claude/.forge-tmp-Abc123", "{");

    // a preview writes nothing
    p.forge(["apply", "--dry-run"]).success().stderr_has("stopped before it was done");
    p.assert_absent("forge.lock");
    p.forge(["remove", "--yes"]).success().stderr_has("stopped before it was done");

    p.assert_file_eq(".claude/settings.json", SETTINGS).assert_absent("forge.lock").assert_absent(NORMS);
    assert_clean(&p);
}

/// A project whose setup edits `conf.toml`, then runs a command that changes `lock.bin` and waits for the test.
fn slow_setup() -> Project {
    let p = Project::new();
    let at = p.sandbox().display().to_string();
    let script = format!("printf half > lock.bin; touch {at}/started; until test -e {at}/stop; do sleep 0.1; done");
    let mut tool = forge_tests::gg::gg_out(&script, None);
    tool["operations"]["fail"] = tool["operations"]["out"].take();
    tool["operations"].as_object_mut().expect("operations").remove("out");
    let ops = &mut tool["versions"]["ranges"][0]["ops"];
    ops["fail"] = ops["out"].take();
    ops.as_object_mut().expect("ops").remove("out");
    let locks = json!({"locks": [{"rank": 90, "ecosystem": "npm", "manager": "npm", "lock": "lock.bin", "manifest": "package.json", "reader": "npm-lock"}]});
    p.pack(&Pack::new("acme").tool("gg", tool).ecosystem(locks).setup(
        "slow",
        json!({"title": "Acme", "actions": [
            {"toml": {"file": "conf.toml", "table": "acme", "keys": {"level": "high"}}, "what": "add acme.level"},
            {"operation": {"tool": "gg", "op": "fail"}, "what": "run gg"},
        ]}),
    ));
    p.file("conf.toml", CONF);
    fs::write(p.path("lock.bin"), LOCK).expect("test setup");
    p.commit("init");
    p
}

const CONF: &str = "# ours\n[acme]\nname = \"a\"\n";
/// No text: put back as it was too.
const LOCK: &[u8] = b"\xff\x00lock";

/// Starts an apply and waits for its setup's command.
fn in_setup(p: &Project) -> Running {
    let mut running = p.forge_cmd().args(["apply", "--yes"]).spawn();
    running.wait_for_file(&p.sandbox().join("started"), 60);
    p.assert_file_has("conf.toml", "level = \"high\"");
    running
}

#[track_caller]
fn assert_put_back(p: &Project) {
    p.assert_file_eq("conf.toml", CONF);
    assert_eq!(fs::read(p.path("lock.bin")).expect("lock.bin"), LOCK);
}

#[test]
fn s10_91_a_setup_that_is_stopped_is_put_back() {
    let p = slow_setup();
    let mut running = in_setup(&p);
    running.signal(Signal::Term);
    running.finish().exit(143);
    assert_put_back(&p);

    let p = slow_setup();
    let mut running = in_setup(&p);
    running.signal(Signal::Kill);
    running.finish();
    // the command outlives a kill: it ends here
    p.file(&p.sandbox().join("stop").display().to_string(), "");
    // what the person did since is not lost
    p.file("lock.bin", "theirs");
    let run = p.forge(["remove", "--yes"]);
    run.success().stderr_has("Acme").stderr_has("conf.toml").stderr_has("lock.bin");
    assert_put_back(&p);
    let kept = run
        .stderr
        .split_whitespace()
        .map(|w| w.trim_matches([',', ';', ')', '(']))
        .find(|w| w.ends_with("lock.bin") && w.starts_with('/'));
    assert_eq!(fs::read(kept.unwrap_or_else(|| panic!("{run:?}"))).expect("the kept file"), b"theirs");
    assert!(poll(Duration::from_secs(5), || forge_tests::files::files_below(&p.state_root())
        .iter()
        .all(|f| !f.ends_with("journal.json"))));
}

/// Commits `theirs` on a branch and `ours` on the first one, then merges: forge.lock is left in conflict.
fn conflicted(p: &Project, ours: impl Fn(&Project), theirs: impl Fn(&Project)) {
    let main = p.git(["branch", "--show-current"]).trim().to_owned();
    p.git(["checkout", "-q", "-b", "theirs"]);
    theirs(p);
    p.apply().commit("theirs");
    p.git(["checkout", "-q", &main]);
    ours(p);
    p.apply().commit("ours");
    let merge = p.program(forge_tests::gg::git_exe()).args(["merge", "-q", "theirs"]).run();
    assert_ne!(merge.code, 0, "no conflict");
    p.assert_file_has("forge.lock", "<<<<<<<");
}

/// Two branches each added a pack with a norm: its norms file and its place in the record.
fn two_packs() -> Project {
    let p = fresh();
    p.file(".claude/settings.json", SETTINGS).commit("settings");
    p.apply().commit("applied");
    let pack = |id: &'static str| {
        move |p: &Project| {
            p.pack(&Pack::new(id).norm(&format!("One more, for {id}.")).rule("no-todo", TODO_RULE));
        }
    };
    conflicted(&p, pack("bravo"), pack("charlie"));
    p
}

#[test]
fn s10_92_a_record_in_conflict_is_made_again_from_both_sides() {
    let p = two_packs();
    p.forge(["status"]).success();
    p.forge(["apply", "--yes"]).success().stderr_has("forge.lock was in conflict");
    let recorded = recorded_files(&p.path("forge.lock"));
    for pack in ["acme", "bravo", "charlie"] {
        assert!(recorded.contains(&format!(".claude/rules/forge-{pack}.md")), "{recorded:?}");
    }
    p.forge(["apply", "--yes"]).success().stderr_has("up to date");

    // and remove takes out what either side wrote
    let p = two_packs();
    p.forge(["remove", "--yes"]).success();
    p.assert_file_eq(".claude/settings.json", SETTINGS).assert_absent("forge.lock");
    assert!(!tree(p.root(), &[".git"]).keys().any(|f| f.starts_with(".claude/rules/")));
}

#[test]
fn s10_93_without_a_record_apply_takes_as_its_own_only_what_can_only_be_forges() {
    let p = served();
    p.file(".claude/settings.json", SETTINGS).file("ruff.toml", "line-length = 100\n");
    p.file(PRE_COMMIT, PRE_COMMIT_CONFIG).commit("files");
    p.forge(["apply", "--yes", "--pre-commit"]).success();
    p.file("forge.lock", "forge = 12\n");
    for args in [&["status"][..], &["apply", "--yes"]] {
        p.forge(args.iter().copied()).exit(2).stderr_has("delete it").stderr_has("run `claude-forge apply`");
    }

    p.remove("forge.lock");
    p.forge(["apply", "--yes"]).success().stderr_has("permissions").stderr_has("leaves them");
    p.forge(["remove", "--yes"]).success();

    p.assert_file_eq("ruff.toml", "line-length = 100\n").assert_file_eq(PRE_COMMIT, PRE_COMMIT_CONFIG);
    p.assert_absent(".mcp.json").assert_absent(".forge/tools").assert_absent(".serena/project.yml");
    let left = settings(&p);
    assert_eq!(left["model"], "sonnet");
    assert!(forge_entries(&left).is_empty(), "{left}");
    // a permission may be the person's: it stays, as apply said
    assert!(!strings_at(&left, "permissions.ask").is_empty(), "{left}");
}
