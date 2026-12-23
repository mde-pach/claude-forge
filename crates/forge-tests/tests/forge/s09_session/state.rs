//! 09 "PermissionRequest, Notification, SessionEnd", "Session state" and "Failure": 09.100–09.111 (09.107 is with
//! the post-tool tests; 09.106 and 09.109: see the chapter's module).

use std::fs;
use std::os::unix::fs::PermissionsExt;

use forge_tests::{Project, json};

use super::support::*;

#[test]
fn s09_100_a_permission_request_is_answered_only_when_routed_to_the_reviewer() {
    let p = ready(&[acme()]);
    let call_of = |s: &forge_tests::Session| s.bash("rm -rf build");
    let attended = p.session();
    attended.prompt("clean");
    attended.permission(&call_of(&attended)).no_opinion();
    let unattended = p.session().unattended();
    unattended.prompt("clean");
    let r = unattended.permission(&call_of(&unattended));
    assert!(r.verdict().is_some(), "{r:?}");
}

#[test]
fn s09_101_a_notification_answers_a_terminal_sequence() {
    let p = Project::without_git();
    p.apply_user();
    let s = p.session().user_level();
    let seq = |s: &forge_tests::Session, msg: &str| {
        s.notification(msg, "permission_prompt").terminal_sequence().unwrap_or_default()
    };

    let iterm = s.clone().env("TERM_PROGRAM", "iTerm.app");
    assert!(seq(&iterm, "Claude needs you").starts_with("\u{1b}]9;"), "{:?}", seq(&iterm, "x"));
    let wezterm = s.clone().env("TERM_PROGRAM", "WezTerm");
    assert!(seq(&wezterm, "Claude needs you").starts_with("\u{1b}]9;"));
    let other = s.clone().env("TERM_PROGRAM", "Apple_Terminal");
    let plain = seq(&other, "Claude needs you");
    assert!(plain.starts_with("\u{1b}]777;") && plain.contains("Claude needs you"), "{plain:?}");

    let stripped = seq(&other, "hi\u{7}\u{1b}there");
    assert!(stripped.contains("hithere"), "control characters kept: {stripped:?}");
    let long = seq(&other, &"a".repeat(300));
    assert!(long.contains(&"a".repeat(200)) && !long.contains(&"a".repeat(201)), "{long:?}");
    assert!(seq(&other, "").contains("Claude Code needs your attention"));
}

#[test]
fn s09_102_session_end_says_nothing() {
    let p = ready(&[acme()]);
    let s = p.session();
    s.session_start("startup");
    s.prompt("go");
    s.pre_tool(&s.bash("printf 'x\\n' > a.txt"));
    s.session_end("prompt_input_exit").no_opinion();
}

#[test]
fn s09_103_the_store_lives_under_the_state_root() {
    let p = ready(&[acme()]);
    let s = p.session().unattended();
    s.prompt("deploy");
    s.pre_tool(&s.bash("deploy prod"));
    assert!(p.session_store(s.id()).is_dir(), "no store under the state root");
    assert_eq!(git_status(&p), "", "the session wrote into the repository");

    let outside = Project::without_git();
    outside.apply_user();
    let u = outside.session().unattended().user_level();
    // a permission request the user level reviews: the review is kept in its store
    assert!(u.permission(&u.bash("rm -rf build")).verdict().is_some(), "the user level gave no verdict");
    assert!(outside.user_session_store(u.id()).is_dir(), "no user-level store");
}

#[test]
fn s09_104_the_store_is_readable_by_the_user_only() {
    let p = ready(&[acme()]);
    let s = p.session().unattended();
    s.prompt("deploy");
    s.pre_tool(&s.bash("deploy prod"));
    let store = p.session_store(s.id());
    let mut dirs = vec![store.clone()];
    dirs.extend(tree(&store, &[]).keys().filter_map(|rel| store.join(rel).parent().map(|d| d.to_path_buf())));
    for dir in dirs {
        let mode = fs::metadata(&dir).expect("dir").permissions().mode() & 0o777;
        assert_eq!(mode, 0o700, "{} has mode {mode:o}", dir.display());
    }
}

#[test]
fn s09_105_the_session_directory_name_is_sanitised() {
    let p = ready(&[acme()]);
    let s = p.session().unattended().with_id("a/b c.d");
    s.prompt("deploy");
    s.pre_tool(&s.bash("deploy prod"));
    assert!(p.session_store("a_b_c_d").is_dir(), "no store a_b_c_d");
    p.session().unattended().with_id("_abc").prompt("deploy");
    assert!(p.session_store("_abc").is_dir(), "no store _abc");

    let input =
        json!({"cwd": p.root().display().to_string(), "hook_event_name": "UserPromptSubmit", "prompt": "deploy"});
    let anon = p.session().unattended();
    anon.hook_raw("prompt", input.to_string().into_bytes());
    let pre = json!({
        "cwd": p.root().display().to_string(), "hook_event_name": "PreToolUse",
        "tool_name": "Bash", "tool_input": {"command": "deploy prod"}, "tool_use_id": "toolu_x",
    });
    anon.hook_raw("pre-tool", pre.to_string().into_bytes());
    assert!(p.session_store("default").is_dir(), "no store named default");
}

#[test]
fn s09_108_a_failure_inside_forge_never_refuses() {
    let p = ready(&[acme()]);
    let s = p.session();
    s.prompt("write");
    p.file("a.txt", "TODO\n");
    let (c, stop) = p.with_broken_index(|| (s.write_through("a.txt", "TODO\n"), s.stop()));
    c.post.no_opinion();
    c.batch.no_opinion();
    stop.no_opinion();
    p.assert_note("forge-failure");
}

#[test]
fn s09_110_hooks_record_notes_once_and_never_print_them() {
    let p = ready(&[acme()]);
    let outputs: Vec<String> =
        p.with_broken_index(|| (0..3).map(|_| p.session().prompt("do it").run.output()).collect());
    assert!(outputs.iter().all(|o| !o.contains("note")), "a hook printed a note: {outputs:?}");
    let notes = p.take_notes();
    let failures: Vec<&str> =
        notes.iter().filter(|n| n["kind"] == "forge-failure").filter_map(|n| n["text"].as_str()).collect();
    assert!(!failures.is_empty(), "no forge-failure note recorded");
    let mut unique = failures.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), failures.len(), "the same note was kept more than once: {failures:#?}");
}

#[test]
fn s09_110_b_hooks_recording_notes_at_once_keep_every_note() {
    let p = ready(&[acme()]);
    let s = p.session();
    s.prompt("write");
    let hooks = [
        ("stop", "Stop", json!({"stop_hook_active": false})),
        ("session-start", "SessionStart", json!({"source": "startup"})),
    ];
    // Each round records one forge-failure note per hook, every hook at the same moment: none is lost.
    for round in 0..4 {
        p.with_broken_index(|| s.hooks_at_once(&hooks));
        let texts: Vec<String> = p.take_notes().iter().filter_map(|n| n["text"].as_str().map(str::to_owned)).collect();
        for start in ["The Stop check could not read the working tree", "SessionStart could not read the repository"] {
            assert!(texts.iter().any(|t| t.starts_with(start)), "round {round}: no note {start:?} in {texts:#?}");
        }
    }
}

#[test]
fn s09_111_only_the_bash_pre_tool_entry_fails_closed() {
    let p = ready(&[acme()]);
    for e in forge_entries(&json_at(&p, ".claude/settings.json")) {
        let bash_pre = e.event == "PreToolUse" && e.matcher.as_deref() == Some("Bash");
        assert_eq!(e.on_failure.as_deref() == Some("block"), bash_pre, "{e:?}");
    }
}
