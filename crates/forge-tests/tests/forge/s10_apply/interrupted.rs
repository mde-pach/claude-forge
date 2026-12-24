//! 10 "A command that is stopped" (10.89–10.91) and "A record in conflict, or gone" (10.92–10.93).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::Duration;

use forge_tests::process::poll;
use forge_tests::{Key, Project, Running, Signal, json};

use super::files::PRE_COMMIT;
use super::*;

/// `served()` whose `.mcp.json` is a pipe: Forge waits on it for the test, so it stops where the test wants.
fn piped() -> Project {
    let p = served();
    p.file(".claude/settings.json", SETTINGS).commit("settings");
    pipe_at(&p, ".mcp.json");
    p
}

/// Puts a pipe at `rel`, in place of the file there.
fn pipe_at(p: &Project, rel: &str) {
    if p.exists(rel) {
        p.remove(rel);
    }
    p.program("/usr/bin/mkfifo").args([p.path(rel).display().to_string()]).run().success();
}

const SETTINGS: &str = "{\"model\": \"sonnet\"}";

/// Answers the reads of the pipe at `path` with `text`, until `written` holds: that read is left waiting, its answer in
/// the test's hand.
fn hold(running: &mut Running, path: &Path, text: &str, written: impl Fn() -> bool) -> fs::File {
    let nonblock = i32::try_from(rustix::fs::OFlags::NONBLOCK.bits()).expect("flags");
    let mut held = None;
    running.wait_for("the changes being half written", 60, || {
        // no reader yet: an error
        let Ok(mut pipe) = OpenOptions::new().write(true).custom_flags(nonblock).open(path) else { return false };
        if written() {
            held = Some(pipe);
            return true;
        }
        // a text longer than the pipe holds waits for its reader, who may stop before its end
        rustix::fs::fcntl_setfl(&pipe, rustix::fs::OFlags::empty()).expect("the pipe");
        let _ = pipe.write_all(text.as_bytes());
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
    let pipe = hold(&mut running, &p.path(".mcp.json"), "{}\n", written);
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
    // what a write stopped before its rename leaves
    p.file(".forge-tmp-Abc123", "[acme");
    // the command outlives a kill: it ends here
    p.file(&p.sandbox().join("stop").display().to_string(), "");
    // what the person did since is not lost
    p.file("lock.bin", "theirs");
    let run = p.forge(["remove", "--yes"]);
    run.success().stderr_has("Acme").stderr_has("conf.toml").stderr_has("lock.bin");
    assert_put_back(&p);
    assert_clean(&p);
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
    let run = p.forge(["apply", "--yes"]);
    run.success().stderr_has("permissions").stderr_has("leaves them");
    let theirs = run.stderr.lines().find_map(|l| l.split_once("who wrote ")).expect("what was there").1;
    let mut keys: Vec<&str> = theirs.split(", there already").next().into_iter().flat_map(|k| k.split(", ")).collect();
    let all = keys.len();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), all, "a key is named twice: {theirs}");
    p.forge(["remove", "--yes"]).success();

    p.assert_file_eq("ruff.toml", "line-length = 100\n").assert_file_eq(PRE_COMMIT, PRE_COMMIT_CONFIG);
    p.assert_absent(".mcp.json").assert_absent(".forge/tools").assert_absent(".serena/project.yml");
    let left = settings(&p);
    assert_eq!(left["model"], "sonnet");
    assert!(forge_entries(&left).is_empty(), "{left}");
    // a permission may be the person's: it stays, as apply said
    assert!(!strings_at(&left, "permissions.ask").is_empty(), "{left}");
}

/// Runs Forge until `written` holds as it reads `rel`, whose text is `text` until then, and kills it there.
fn killed(p: &Project, args: &[&str], (rel, text): (&str, &str), written: impl Fn() -> bool) {
    pipe_at(p, rel);
    let mut running = p.forge_cmd().args(args.iter().copied()).spawn();
    let pipe = hold(&mut running, &p.path(rel), text, written);
    running.signal(Signal::Kill);
    drop(pipe);
    running.finish();
    p.remove(rel);
    p.file(rel, text);
}

const BRAVO: &str = ".claude/rules/forge-bravo.md";

/// `served()` applied, then with one more pack: its norms file is written before `.mcp.json` is read again.
fn one_more_pack() -> Project {
    let p = served();
    p.forge_yaml("decisions:\n  acme: project\n").commit("decide");
    p.apply().commit("applied");
    p.pack(&Pack::new("bravo").norm("One more.").rule("no-todo", TODO_RULE));
    p.forge_yaml("decisions:\n  acme: project\n  bravo: project\n").commit("bravo");
    // a change of `.mcp.json` comes after it
    p.file(".mcp.json", "{}\n");
    p
}

#[test]
fn s10_90_b_the_apply_after_a_killed_one_tells_what_both_wrote() {
    let p = one_more_pack();
    killed(&p, &["apply", "--yes"], (".mcp.json", "{}\n"), || p.exists(BRAVO));

    let run = p.forge(["apply", "--yes"]);
    run.success().stderr_lacks("up to date").stderr_has("rules new since the last apply").stderr_has("bravo/no-todo");
    let line = run.stderr.lines().find(|l| l.contains("to commit")).unwrap_or_else(|| panic!("{run:?}"));
    for file in [BRAVO, ".mcp.json", "forge.lock"] {
        assert!(line.contains(file), "{line}");
    }
    assert!(recorded_files(&p.path("forge.lock")).contains(&BRAVO.to_owned()));
    p.forge(["apply", "--yes"]).success().stderr_has("up to date");
    assert_clean(&p);

    // killed with every change made and the record not written: what it wrote is told all the same
    let p = one_more_pack();
    p.remove(".mcp.json");
    let lock = p.read("forge.lock");
    let servers = || p.exists(BRAVO) && p.exists(".mcp.json");
    killed(&p, &["apply", "--yes"], ("forge.lock", &lock), servers);
    let run = p.forge(["apply", "--yes"]);
    run.success().stderr_lacks("up to date").stderr_has(BRAVO).stderr_has("forge.lock");
    assert!(!run.stderr.contains("applied 0"), "{run:?}");
    p.forge(["apply", "--yes"]).success().stderr_has("up to date");
}

#[test]
fn s10_90_c_the_remove_after_a_killed_one_finishes_it() {
    let applied = || {
        let p = served();
        p.file(".claude/settings.json", SETTINGS).commit("settings");
        p.apply();
        p
    };
    let gone = |p: &Project| {
        p.assert_file_eq(".claude/settings.json", SETTINGS).assert_absent("forge.lock").assert_absent(NORMS);
        p.assert_absent(".mcp.json").assert_absent(".serena/project.yml").assert_absent(".git/hooks/pre-commit");
        assert!(!p.machine_record().exists());
        assert_clean(p);
    };
    let removed = |run: &forge_tests::Run| {
        let line = run.stderr.lines().find(|l| l.contains("removed ")).unwrap_or_else(|| panic!("{run:?}")).to_owned();
        line.split(' ').nth(2).and_then(|n| n.parse::<usize>().ok()).unwrap_or_else(|| panic!("{line}"))
    };
    let p = applied();
    let whole = p.forge(["remove", "--yes"]);
    whole.success();

    // half way, then with every change made and the record still there
    for rel in [".mcp.json", "forge.lock"] {
        let p = applied();
        let text = p.read(rel);
        let done = |p: &Project| !p.exists(if rel == "forge.lock" { ".git/hooks/pre-commit" } else { NORMS });
        let reviewer = p.user_claude_dir().join("agents/quality-reviewer.md");
        killed(&p, &["remove", "--yes"], (rel, &text), || done(&p) && (rel != "forge.lock" || !reviewer.exists()));
        let run = p.forge(["remove", "--yes"]);
        run.success().stderr_lacks("nothing to remove");
        assert_eq!(removed(&run), removed(&whole), "{rel}: {run:?}");
        gone(&p);
    }

    // an apply settles it too, and Forge is there again
    let p = applied();
    let text = p.read(".mcp.json");
    killed(&p, &["remove", "--yes"], (".mcp.json", &text), || !p.exists(NORMS));
    p.forge(["apply", "--yes"]).success().stderr_lacks("up to date");
    p.forge(["apply", "--yes"]).success().stderr_has("up to date");
    p.forge(["remove", "--yes"]).success();
    gone(&p);
}

/// Answers each read of the pipe at `path` with another object, until the command ends.
fn keep_changing(mut running: Running, path: &Path) -> forge_tests::Run {
    let nonblock = i32::try_from(rustix::fs::OFlags::NONBLOCK.bits()).expect("flags");
    let mut n = 0;
    while running.is_running() {
        if let Ok(mut pipe) = OpenOptions::new().write(true).custom_flags(nonblock).open(path) {
            n += 1;
            pipe.write_all(format!("{{\"n\": {n}}}\n").as_bytes()).expect("the pipe");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    running.finish()
}

#[test]
fn s10_95_a_file_that_keeps_changing_ends_apply_and_remove_which_say_so() {
    let p = piped();
    let before = [p.read(".claude/settings.json"), p.read("pyproject.toml")];
    let run = keep_changing(p.forge_cmd().args(["apply", "--yes"]).spawn(), &p.path(".mcp.json"));
    run.exit(1).stderr_has("forge: .mcp.json changed while forge was planning; run the command again");
    run.stderr_lacks("applied").stderr_lacks("up to date");
    p.assert_absent("forge.lock").assert_absent(NORMS);
    assert_eq!([p.read(".claude/settings.json"), p.read("pyproject.toml")], before);

    p.remove(".mcp.json");
    p.apply();
    pipe_at(&p, ".mcp.json");
    let run = keep_changing(p.forge_cmd().args(["remove", "--yes"]).spawn(), &p.path(".mcp.json"));
    run.exit(1).stderr_has("forge: .mcp.json changed while forge was planning; run the command again");
    p.assert_exists("forge.lock").assert_exists(NORMS);
}

#[test]
fn s10_95_b_a_command_that_waited_for_an_answer_plans_again_on_what_it_finds() {
    // another apply went through while the tour waited
    let p = super::apply::undecided();
    let mut t = p.forge_cmd().arg("apply").terminal();
    t.expect_screen("Who should these rules bind?").press(&[Key::Tab]);
    t.expect_screen(" Forge's files ");
    p.forge(["apply", "--yes"]).success();
    let lock = p.read("forge.lock");
    t.press(&[Key::Tab]);
    t.finish().success().stdout_lacks("cancelled").stdout_lacks("changed while");
    p.assert_file_eq("forge.lock", &lock).assert_exists(NORMS);
    p.forge(["apply", "--yes"]).success().stderr_has("up to date");

    // someone edited a file it asked about: the answer stands, and so does the edit
    let edited = |p: &Project| {
        let mut s = settings(p);
        s["model"] = "opus".into();
        p.file(".claude/settings.json", &s.to_string());
    };
    let mut t = p.forge_cmd().arg("remove").terminal();
    t.expect("[y/N]");
    edited(&p);
    t.send("y\n");
    let run = t.finish();
    run.success().stdout_has("forge: removed ");
    assert_eq!(run.stdout.matches("[y/N]").count(), 1, "{run:?}");
    assert_eq!(settings(&p), json!({"model": "opus"}));
    p.assert_absent("forge.lock").assert_absent(NORMS);

    // another remove went through while this one waited
    p.apply();
    let mut t = p.forge_cmd().arg("remove").terminal();
    t.expect("[y/N]");
    p.forge(["remove", "--yes"]).success();
    t.send("y\n");
    t.finish().success().stdout_lacks("nothing to remove");
    p.assert_absent("forge.lock").assert_absent(NORMS);
    assert_eq!(settings(&p), json!({"model": "opus"}));
}
