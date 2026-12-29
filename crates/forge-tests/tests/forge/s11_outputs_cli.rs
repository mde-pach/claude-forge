//! Spec chapter 11: outputs, reports and the command line (spec/11-*.md).
//!
//! One test per behaviour, named `s11_<M>_<slug>` after behaviour 11.M.

// Not observable: none. 11.46 (commands are told as `claude-forge`) is held by the texts the tests of each chapter
// compare. 11.11 asks the harness's loopback capability selector (`forge_tests::Selector`).

use std::process::{Command, Stdio};

use forge_tests::{Pack, Project, Run, Value, json};

use forge_tests::files::tree;
use forge_tests::fixtures::*;
use forge_tests::record::pin_version;
use forge_tests::selector::{BREAD_TEXT, bread, bread_selector};

const SKIP_RULE: &str = r#"
description: Checks what only runs on release machines.
enforce:
  - shell: "echo 'not here'; exit 77"
    phase: lint
tests:
  match: [{files: {a.txt: "x\n"}}]
"#;

const NO_ORIG: &str = r#"
description: No .orig files are kept.
enforce:
  - files: "**/*.orig"
    forbidden: true
tests:
  match:
    - {files: {a.orig: "x\n"}}
"#;

const BROKEN_BUILD: &str = r#"
description: The build passes.
enforce:
  - shell: "if [ -f broken ]; then echo 'the build is broken'; exit 1; fi"
    phase: lint
tests:
  match:
    - {files: {broken: "x\n"}}
"#;

const OFF_HERE: &str = r#"
description: Only where a release file exists.
when: {files: [release.cfg]}
enforce:
  - shell: "exit 0"
    phase: lint
tests:
  match: [{files: {a.txt: "x\n"}}]
"#;

fn pack() -> Pack {
    Pack::new("acme")
        .rule("no-todo", TODO_RULE)
        .rule("notes", NOTE_RULE)
        .rule("skip", SKIP_RULE)
        .policy("shipit", SHIPIT_DENY)
}

fn finding_texts(run: &forge_tests::Run) -> Vec<String> {
    run.findings().iter().map(|f| f["agent_text"].as_str().unwrap_or_default().to_string()).collect()
}

#[test]
fn s11_1_the_agent_reads_location_then_message() {
    let p = ready(&[Pack::new("acme")
        .rule("no-todo", TODO_RULE)
        .rule("no-orig", NO_ORIG)
        .rule("build", BROKEN_BUILD)
        .rule("hacks", NO_MORE_HACKS)]);
    p.file("a.txt", "x\nTODO\n").file("b.orig", "x\n").file("broken", "x\n");
    let texts = finding_texts(&p.forge(["check", "--all", "--json"]));
    for want in [
        format!("a.txt:2 {TODO_MSG}"),
        "b.orig No .orig files are kept.".to_string(),
        "the build is broken".to_string(),
    ] {
        assert!(texts.contains(&want), "no agent text {want:?} in {texts:#?}");
    }

    let p = ready(&[Pack::new("acme").rule("hacks", NO_MORE_HACKS)]);
    p.file("h1.txt", "HACK\n").file("h2.txt", "HACK\n").commit("hacks");
    p.file("h1.txt", "HACK\nHACK\n").file("h2.txt", "HACK\nHACK\n").stage_all();
    let texts = finding_texts(&p.forge(["check", "--changed", "--json"]));
    assert!(
        texts.iter().any(|t| t.starts_with("h1.txt") && t.contains("(2 -> 4)") && t.contains(" (also h2.txt")),
        "{texts:#?}"
    );
}

#[test]
fn s11_2_the_agent_reads_advice_with_its_word() {
    let p = ready(&[pack()]);
    p.file("a.txt", "NOTE\n");
    let texts = finding_texts(&p.forge(["check", "--all", "--json"]));
    assert!(texts.contains(&format!("a.txt:1 Advice: {NOTE_MSG}")), "{texts:#?}");
}

#[test]
fn s11_3_agent_text_holds_no_rule_id_and_no_internals() {
    let p = ready(&[pack()]);
    p.file("a.txt", "TODO NOTE\n");
    let texts = finding_texts(&p.forge(["check", "--all", "--json"]));
    assert_eq!(texts.len(), 2, "{texts:#?}");
    for text in texts {
        let lower = text.to_lowercase();
        for bad in ["acme/", "forge", ".forge"] {
            assert!(!lower.contains(bad), "{text}");
        }
    }
    let s = p.session().prompted("write");
    let c = s.write_through("b.txt", "TODO\n");
    let context = c.batch.context().unwrap_or_default();
    assert!(context.contains(TODO_MSG), "{context}");
    assert!(!context.contains("acme/") && !context.to_lowercase().contains("forge"), "{context}");
}

#[test]
fn s11_4_findings_reach_the_agent_through_hooks_and_reasons_are_policies() {
    let p = ready(&[pack()]);
    let s = p.session().prompted("write");
    s.write_through("a.txt", "TODO\n").batch.has_context(&format!("a.txt:1 {TODO_MSG}"));
    let deny = s.pre_tool(&s.bash("shipit now"));
    assert_eq!(deny.reason().unwrap_or_default(), SHIPIT_REASON);
    p.file("b.txt", "TODO\n");
    s.stop().blocks(&format!("b.txt:1 {TODO_MSG}"));
    s.stop_again().context_lacks("skipped");
}

#[test]
fn s11_5_a_person_reads_the_rule_id_first() {
    let p = ready(&[pack()]);
    p.file("a.txt", "TODO\n").stage_all();
    p.forge(["check", "--changed"]).exit(1).stdout_has(&format!("acme/no-todo a.txt:1 {TODO_MSG}"));
}

#[test]
fn s11_6_a_note_has_one_of_the_kinds() {
    let p = ready(&[pack()]);
    let check = p.forge(["check", "--all", "--json", "--rules", "acme/skip"]);
    p.forge_yaml("decisions:\n  acme/no-such-rule: project\n");
    let status = p.forge(["status", "--json"]);
    let notes = status.notes();
    assert!(notes.iter().any(|n| n["kind"] == "config"), "{notes:#?}");
    let kinds =
        ["missing-tool", "not-enforced", "not-applicable", "findings-left", "machine", "config", "forge-failure"];
    for n in notes.iter().chain(check.notes().iter()) {
        assert!(kinds.contains(&n["kind"].as_str().unwrap_or_default()), "{n}");
    }
}

#[test]
fn s11_7_a_note_never_fails_a_run_or_denies() {
    let p = ready(&[Pack::new("acme").rule("skip", SKIP_RULE)]);
    let run = p.forge(["check", "--all", "--json"]);
    run.success().has_note_with("not-enforced", "skipped: not here");
    let s = p.session();
    s.pre_tool(&s.bash("ls")).no_opinion();
}

#[test]
fn s11_8_a_command_prints_its_notes_on_stderr() {
    let p = ready(&[Pack::new("acme").rule("skip", SKIP_RULE)]);
    let check = p.forge(["check", "--all"]);
    check.success().stdout_has("skipped: not here");
    assert!(!check.stderr.contains("forge: note: "), "{check:?}");
    pin_version(&p, "0.0.1");
    p.forge_cmd()
        .args(["diff"])
        .env("FORGE_NO_DOWNLOAD", "1")
        .run()
        .stderr_has("forge: note: This project pins Forge 0.0.1");
    // The version launcher's note goes in the report of every report command, explain's included.
    for args in [&["status"][..], &["check", "--all"], &["explain", "acme/skip"]] {
        let run = p.forge_cmd().args(args.iter().copied()).env("FORGE_NO_DOWNLOAD", "1").run();
        assert!(run.stdout.contains("  This project pins Forge 0.0.1"), "{args:?}: {run:?}");
        assert!(!run.stderr.contains("This project pins Forge"), "{args:?}: {run:?}");
    }
}

#[test]
fn s11_9_hook_notes_are_printed_by_status_then_cleared() {
    let p = ready(&[pack()]);
    p.with_broken_index(|| p.session().prompt("go"));
    // A JSON report reads them and keeps them.
    for _ in 0..2 {
        let json = p.forge(["status", "--json"]);
        assert!(json.notes().iter().any(|n| n["kind"] == "forge-failure"), "{json:?}");
    }
    let first = p.forge(["status"]);
    first.success();
    assert!(first.stdout.contains("Notes:") && !first.stdout.contains("Notes: none"), "{first:?}");
    let second = p.forge(["status", "--json"]);
    assert!(second.notes().iter().all(|n| n["kind"] != "forge-failure"), "the notes were not cleared");
}

#[test]
fn s11_9_b_a_recorded_note_keeps_what_it_is_about() {
    let p = ready(&[unchecked(1)]);
    p.session().write_through("app.txt", "TODO\n");
    // Read back from the notes file, the note is the one the hook recorded: its kind, subject, text and step.
    let json = p.forge(["status", "--json"]);
    let notes = json.notes();
    let note = notes.iter().find(|n| n["kind"] == "missing-tool").unwrap_or_else(|| panic!("{notes:#?}"));
    assert_eq!(note["about"], "t/r1", "{note}");
    assert_eq!(note["text"], "skipped: g1 is not installed (looked in repo)", "{note}");
    assert_eq!(note["next"]["by"], "claude", "{note}");
    // `forge apply` prints it on stderr, its step on the line under it, each line a person's line (11.8, 11.13).
    p.forge(["apply", "--yes"]).stderr_has(
        "forge: note: t/r1: skipped: g1 is not installed (looked in repo)\nforge:   next: tell Claude: \"install this project's development dependencies (g1 is missing here)\"\n",
    );
}

#[test]
fn s11_9_c_the_user_level_prints_and_clears_its_own_hooks_notes() {
    let p = Project::without_git();
    p.apply_user();
    let s = p.session().unattended().user_level();
    // the session's store cannot be made: the hook records the failure for the person
    let sessions = p.user_session_store(s.id()).parent().expect("the sessions directory").to_path_buf();
    std::fs::create_dir_all(sessions.parent().expect("the user state")).expect("test setup");
    std::fs::write(&sessions, "").expect("test setup");
    s.permission(&s.bash("rm -rf build"));
    let failures = |run: &Run| run.notes().iter().filter(|n| n["kind"] == "forge-failure").count();

    assert_eq!(failures(&p.forge(["status", "--user", "--json"])), 1);
    p.forge(["status", "--user"]).success().stdout_has("Notes:\n  The session store: cannot ");
    assert_eq!(failures(&p.forge(["status", "--user", "--json"])), 0, "the notes were not cleared");
}

#[test]
fn s11_10_the_same_note_again_replaces_the_earlier() {
    let p = ready(&[pack()]);
    p.with_broken_index(|| {
        for _ in 0..5 {
            p.session().prompt("go");
        }
    });
    let failures: Vec<Value> = p.take_notes_of("forge-failure");
    assert!(!failures.is_empty());
    let mut subjects: Vec<String> =
        failures.iter().map(|n| format!("{}|{}|{}", n["kind"], n["about"], n["text"])).collect();
    subjects.sort();
    subjects.dedup();
    assert_eq!(subjects.len(), failures.len(), "a repeated note was not replaced: {failures:#?}");
}

#[test]
fn s11_11_a_capability_reaches_the_agent_only_as_added_context_at_a_trigger() {
    let selector = bread_selector();
    selector.answers("browser", "The task needs a page checked in a real browser.", 0.95);
    let p = selector.project(&[Pack::new("acme").capability("web-check", WEB_CHECK).capability("bread", bread())]);
    let s = p.session();
    let start = s.session_start("startup");

    let r = s.prompt(
        "Bake a loaf of sourdough bread, then open http://localhost:3000 in a real browser and check the page shows it.",
    );

    start.context_lacks(BREAD_TEXT).context_lacks("web-check");
    r.has_context(BREAD_TEXT)
        .has_context("- web-check: Checks a web page in a browser. To use it, run: claude-forge use web-check");
    let message = r.system_message().unwrap_or_default();
    assert!(!message.contains(BREAD_TEXT) && !message.contains("web-check"), "{r:?}");
    assert!(!r.run.stderr.contains(BREAD_TEXT), "{r:?}");
    let status = p.forge(["status"]);
    assert!(!status.stdout.contains(BREAD_TEXT), "{status:?}");
}

#[test]
fn s11_12_a_capabilitys_text_is_its_files_own() {
    let p = ready(&[Pack::new("acme").capability("web-check", WEB_CHECK)]);
    let run = p.forge_cmd().args(["use", "web-check"]).from_agent().run();
    run.success();
    assert_eq!(run.stdout, "Open the page in the browser and check what it shows.\nThen close it.\n");
}

#[test]
fn s11_13_stderr_lines_start_with_forge() {
    let p = ready(&[Pack::new("acme").rule("skip", SKIP_RULE)]);
    p.forge(["check", "--all"]).stderr_lines_prefixed();
    p.forge(["explain", "acme/nope"]).stderr_lines_prefixed();
    Project::without_git().forge(["status"]).stderr_lines_prefixed();
}

#[test]
fn s11_14_an_error_is_one_line_and_exit_2() {
    let p = ready(&[pack()]);
    let run = p.forge(["explain", "acme/nope"]);
    run.exit(2);
    assert_eq!(run.stderr, "forge: unknown id acme/nope\n");
    for args in [&["check", "--no-such-flag"][..], &[], &["pack"], &["self"]] {
        let usage = p.forge(args.iter().copied());
        usage.exit(2).stdout_empty();
        assert_eq!(usage.stderr.lines().count(), 1, "{args:?}: {usage:?}");
        assert!(usage.stderr.starts_with("forge: "), "{args:?}: {usage:?}");
    }
}

#[test]
fn s11_15_help_and_version_name_the_program_as_invoked() {
    let p = Project::without_git();
    assert!(p.forge_cmd().arg("--version").as_forge().run().stdout.starts_with("forge "));
    assert!(p.forge(["--version"]).stdout.starts_with("claude-forge "));
    p.forge_cmd().arg("--help").as_forge().run().success().stdout_has("forge").stdout_lacks("claude-forge");
    p.forge(["--help"]).success().stdout_has("claude-forge");
}

#[test]
fn s11_16_a_closed_stdout_ends_quietly_with_141() {
    let p = ready(&[pack()]);
    let mut cmd = Command::new(p.sandbox_bin().join("claude-forge"));
    cmd.args(["pack", "dump"]).current_dir(p.root()).env_clear();
    for (k, v) in p.base_env() {
        cmd.env(k, v);
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("spawn");
    drop(child.stdout.take());
    let out = child.wait_with_output().expect("wait");
    let code = out.status.code().unwrap_or_else(|| {
        use std::os::unix::process::ExitStatusExt;
        128 + out.status.signal().unwrap_or(0)
    });
    assert_eq!(code, 141);
    assert!(out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn s11_17_status_explain_and_diff_render_one_report() {
    let p = ready(&[pack()]);
    p.file(".claude/settings.json", "{}\n");
    let status = p.forge(["status", "--json"]).json();
    let diff = p.forge(["diff", "--json"]).json();
    assert_eq!(status["changes"], diff["changes"]);
    assert_eq!(status["drift"], diff["drift"]);
    let explain = p.forge(["explain", "acme/no-todo", "--json"]).json();
    let of = |v: &Value| v["rules"].as_array().into_iter().flatten().find(|r| r["id"] == "acme/no-todo").cloned();
    assert!(of(&status).is_some());
    assert_eq!(of(&explain), of(&status));
}

/// The section keys, in the order of the section table.
const SECTIONS: &[&str] = &[
    "forge",
    "counts",
    "progress",
    "packs",
    "rules",
    "undecided",
    "personal",
    "off",
    "accepted",
    "not_applicable",
    "capabilities",
    "moves",
    "setups",
    "roles",
    "audits",
    "tools",
    "servers",
    "commit_check",
    "ci",
    "changes",
    "drift",
    "notes",
];

#[test]
fn s11_18_each_section_is_text_and_json() {
    let p = ready(&[pack()]);
    let json = p.forge(["status", "--json"]).json();
    let text = p.forge(["status"]).stdout;
    let headings = [
        ("packs", "Packs:"),
        ("undecided", "Undecided:"),
        ("personal", "Personal:"),
        ("off", "Off:"),
        ("accepted", "Accepted:"),
        ("not_applicable", "Not applicable here:"),
        ("setups", "Setups"),
        ("roles", "Roles:"),
        ("audits", "Audits:"),
        ("commit_check", "Commit check:"),
        ("ci", "CI:"),
        ("drift", "Drift:"),
        ("notes", "Notes:"),
    ];
    for (key, heading) in headings {
        assert!(json.get(key).is_some(), "no {key} in the JSON");
        assert!(text.contains(heading), "no {heading} in the text:\n{text}");
    }
    assert!(
        text.contains("claude-forge check --since origin/main")
            && json["ci"].to_string().contains("claude-forge check --since origin/main")
    );
}

#[test]
fn s11_19_status_renders_every_section_in_order() {
    let p = ready(&[todo_pack()]);
    let json = p.forge(["status", "--json"]).json();
    let keys: Vec<&str> = json.as_object().expect("object").keys().map(String::as_str).collect();
    assert_eq!(keys, SECTIONS);
    let text = p.forge(["status"]).stdout;
    let order = [
        "Packs:",
        "Undecided:",
        "Personal:",
        "Off:",
        "Accepted:",
        "Not applicable here:",
        "Roles:",
        "Audits:",
        "Commit check:",
        "CI:",
        "Drift:",
        "Notes:",
    ];
    let at: Vec<usize> = order.iter().map(|h| text.find(h).unwrap_or_else(|| panic!("no {h}:\n{text}"))).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "out of order:\n{text}");
    assert!(text.lines().any(|l| l == "Drift: none"), "{text}");
}

#[test]
fn s11_20_status_exits_0_whenever_it_can_build_the_report() {
    let p = ready(&[pack()]);
    p.file(".claude/settings.json", "{}\n");
    p.file("a.txt", "TODO\n");
    p.forge(["status"]).success();
    Project::new().forge(["status"]).success();
}

#[test]
fn s11_21_explain_renders_one_item() {
    let p = ready(&[pack().capability("web-check", WEB_CHECK)]);
    let rule = p.forge(["explain", "acme/no-todo"]);
    rule.success().stdout_has(".forge/packs/acme/rules/no-todo.yaml");
    let pack = p.forge(["explain", "acme"]);
    pack.success().stdout_has("acme/no-todo").stdout_has("acme/shipit");
    let capability = p.forge(["explain", "acme/web-check"]);
    capability.success().stdout_has(".forge/packs/acme/capabilities/web-check.yaml").stdout_has("on-demand");
}

#[test]
fn s11_22_explain_of_an_unknown_id_and_outside_a_repository() {
    let p = ready(&[pack()]);
    p.forge(["explain", "acme/nope"]).exit(2).stderr_has("forge: unknown id acme/nope");
    let outside = Project::without_git();
    outside.forge(["explain", "python/ruff"]).success().stdout_has("ruff");
}

#[test]
fn s11_23_diff_renders_changes_as_unified_diffs_and_writes_nothing() {
    let p = Project::new();
    p.pack(&todo_pack()).commit("init");
    let before = tree(p.root(), &[".git"]);
    let run = p.forge(["diff"]);
    for want in ["--- ", "+++ ", "@@", ".claude/settings.json"] {
        assert!(run.stdout.contains(want), "no {want}:\n{}", run.stdout);
    }
    assert_eq!(tree(p.root(), &[".git"]), before);
}

#[test]
fn s11_24_diff_exits_1_on_a_change_or_drift() {
    let p = Project::new();
    p.pack(&todo_pack()).commit("init");
    p.forge(["diff"]).exit(1);
    p.apply();
    p.forge(["diff"]).success();
    p.file(".claude/settings.json", "{}\n");
    p.forge(["diff"]).exit(1);
}

#[test]
fn s11_25_check_prints_blocking_findings_advice_then_notes() {
    // The commit check runs no advice rule and stops after a failing step (08.6), so the findings and the notes are
    // asked of two changes.
    let p = ready(&[pack()]);
    p.file("b.txt", "TODO\n").stage_all();
    let out = p.forge(["check", "--changed"]).stdout;
    assert!(out.starts_with(&format!("acme/no-todo b.txt:1 {TODO_MSG}\n")), "{out}");
    let p = ready(&[pack()]);
    p.file("c.txt", "x\n").stage_all();
    let out = p.forge(["check", "--changed"]).stdout;
    let notes = out.split("Notes:\n").nth(1).unwrap_or_else(|| panic!("no Notes:\n{out}"));
    assert!(notes.lines().any(|l| l == "  acme/skip: skipped: not here"), "{out}");
}

#[test]
fn s11_26_check_json_is_one_object() {
    let p = ready(&[pack().rule("hacks", NO_MORE_HACKS)]);
    p.file("h1.txt", "HACK\n").file("h2.txt", "HACK\n").commit("hacks");
    // The ratchets step that fails ends a commit run (08.20), so the related locations come from a run of
    // their own.
    p.file("h1.txt", "HACK\nHACK\n").file("h2.txt", "HACK\nHACK\n").stage_all();
    let run = p.forge(["check", "--changed", "--json"]);
    let hacks = run.findings_of("acme/hacks");
    assert!(
        hacks.iter().any(|h| h["related"].as_array().is_some_and(|r| r.iter().any(|l| l["path"] == "h2.txt"))),
        "{hacks:#?}"
    );
    p.file("h1.txt", "HACK\n").file("h2.txt", "HACK\n").file("a.txt", "x\nTODO\n").stage_all();
    let run = p.forge(["check", "--changed", "--json"]);
    run.exit(1);
    let v = run.json();
    assert_eq!(v["status"], "fail");
    assert_eq!(v["exit"], 1);
    let todo = run.findings_of("acme/no-todo");
    assert_eq!(todo.len(), 1);
    let f = &todo[0];
    assert_eq!(f["severity"], "error");
    assert_eq!(f["path"], "a.txt");
    assert_eq!(f["line"], 2);
    assert_eq!(f["message"], TODO_MSG);
    assert_eq!(f["agent_text"], format!("a.txt:2 {TODO_MSG}"));
    // Each note is the one `<note>` form: kind, about, text (next only with a step).
    assert!(
        v["notes"].as_array().is_some_and(|n| {
            n.iter().all(|n| n.get("kind").is_some() && n.get("about").is_some() && n.get("text").is_some())
                && n.iter().all(|n| n.get("rule").is_none())
        }),
        "{v}"
    );
    assert!(v["ran"].as_array().is_some_and(|r| r.contains(&json!("acme/no-todo"))));
    assert!(v["timings_ms"].get("forge").is_some() && v["timings_ms"].get("tools").is_some(), "{v}");
}

#[test]
fn s11_27_a_rule_that_did_not_run_is_not_in_ran() {
    let p = ready(&[Pack::new("acme").rule("no-todo", TODO_RULE).rule("off-here", OFF_HERE)]);
    p.file("a.txt", "x\n");
    let run = p.forge(["check", "--all", "--json"]);
    run.ran("acme/no-todo");
    assert!(!run.json()["ran"].as_array().expect("ran").contains(&json!("acme/off-here")));
}

#[test]
fn s11_28_the_full_report() {
    let p = ready(&[pack()]);
    p.file("a.txt", "TODO\nx\nTODO\n").file("b.txt", "TODO\n").file("c.txt", "NOTE\n");
    let out = p.forge(["check", "--all"]).stdout;
    let lines: Vec<&str> = out.lines().collect();
    assert!(
        lines[0].starts_with("Full report: ")
            && lines[0].contains(" errors, ")
            && lines[0].contains(" advice, from ")
            && lines[0].ends_with(" files."),
        "{out}"
    );
    assert!(lines[1].starts_with("Ran: ") && lines[1].contains(" rules, ") && lines[1].contains(" passed: "), "{out}");
    let at = |s: &str| out.find(s).unwrap_or_else(|| panic!("no {s}:\n{out}"));
    assert!(at("Not covered (install what is missing, then run it again):") < at("By rule:"), "{out}");
    assert!(at("By rule:") < at("acme/no-todo (3)"), "{out}");
    assert_eq!(out.matches(TODO_MSG).count(), 1, "a shared message is not said once:\n{out}");
    for place in ["- a.txt:1", "- a.txt:3", "- b.txt:1"] {
        assert!(out.lines().any(|l| l.trim() == place), "no {place}:\n{out}");
    }
}

#[test]
fn s11_29_a_failed_commit_check_ends_with_accept_entries() {
    let p = ready(&[todo_pack()]);
    p.file("a.txt", "TODO\nfine\nTODO\n").stage_all();
    let out = p.forge(["check", "--changed"]).stdout;
    assert_eq!(out.matches("{rule: acme/no-todo, files: ").count(), 1, "two findings, one entry:\n{out}");
    let tail: Vec<&str> = out.lines().rev().take(3).collect();
    assert!(out.contains("\naccept:\n"), "{out}");
    assert!(tail.iter().any(|l| l.contains("{rule: acme/no-todo, files: \"a.txt\", reason: ")), "{out}");

    let p = ready(&[todo_pack()]);
    p.forge_yaml("accept:\n  - {rule: acme/no-todo, files: \"old.txt\", reason: legacy}\n").commit("accept");
    p.file("a.txt", "TODO\n").stage_all();
    let out = p.forge(["check", "--changed"]).stdout;
    assert!(!out.contains("accept:"), "{out}");
    assert!(
        out.lines().last().unwrap_or_default().contains("{rule: acme/no-todo, files: \"a.txt\", reason: "),
        "{out}"
    );
}

#[test]
fn s11_29_b_the_accept_entry_holds_the_finding_it_is_given_for() {
    let accept = |p: &Project| {
        let out = p.forge(["check", "--changed"]).exit(1).stdout.clone();
        let (_, entries) = out.split_once("\naccept:\n").unwrap_or_else(|| panic!("no accept entries:\n{out}"));
        p.forge_yaml(format!("accept:\n{entries}").as_str());
        entries.to_owned()
    };

    // a path with a glob's characters is that path, not a pattern
    let p = ready(&[todo_pack()]);
    p.file("app/[slug]/a.txt", "TODO\n").stage_all();
    let entry = accept(&p);
    p.forge(["check", "--changed"]).success();
    // …and no other
    p.file("app/s/a.txt", "TODO\n").stage_all();
    p.forge(["check", "--changed"]).exit(1);
    assert!(entry.contains("files: "), "{entry}");

    // a finding about several files is accepted by its text: one file's entry would not hold it
    let p = ready(&[Pack::new("acme").rule("hacks", NO_MORE_HACKS)]);
    p.file("h1.txt", "HACK\n").file("h2.txt", "HACK\n").commit("hacks");
    p.file("h1.txt", "HACK\nHACK\n").file("h2.txt", "HACK\nHACK\n").stage_all();
    accept(&p);
    p.forge(["check", "--changed"]).success();
}

#[test]
fn s11_30_commands_refuse_an_agent() {
    let p = ready(&[pack()]);
    for args in [
        &["status"][..],
        &["apply", "--yes"],
        &["check"],
        &["diff"],
        &["explain", "acme"],
        &["remove", "--yes"],
        &["self", "update"],
        &["check", "--help"],
    ] {
        let run = p.forge_cmd().args(args.iter().copied()).from_agent().run();
        run.exit(2);
        assert_eq!(run.stderr, format!("forge: {BY_HAND}\n"), "{args:?}");
        run.stdout_empty();
    }
    p.assert_exists("forge.lock");
    let ok = |args: &[&str]| p.forge_cmd().args(args.iter().copied()).from_agent().run();
    ok(&["--version"]).success();
    assert_ne!(ok(&["use", "nothing"]).stderr, format!("forge: {BY_HAND}\n"));
    assert_ne!(ok(&["pack", "validate"]).stderr, format!("forge: {BY_HAND}\n"));
    let dump = ok(&["pack", "dump"]);
    dump.success();
    assert!(dump.stdout.starts_with('{'), "pack dump prints the packs as JSON: {}", dump.stdout);
    let hook = p.forge_cmd().args(["hook", "stop"]).from_agent().stdin("{}").run();
    hook.success();
}

#[test]
fn s11_31_exit_codes() {
    let p = ready(&[todo_pack()]);
    p.forge(["check", "--all"]).exit(0);
    p.file("a.txt", "TODO\n");
    p.forge(["check", "--all"]).exit(1);
    p.forge(["explain", "acme/nope"]).exit(2);
    p.forge(["check", "--changed", "--all"]).exit(2);
    p.forge(["check", "--since", "no-such-ref"]).exit(2);
    Project::without_git().forge(["status"]).exit(2);
    p.file(".claude/settings.json", "{}\n");
    p.forge(["diff"]).exit(1);
}

#[test]
fn s11_32_no_command_exits_3_or_4() {
    let p = ready(&[todo_pack()]);
    p.file("a.txt", "TODO\n").file("forge.yaml", "decisions: [broken\n");
    for args in [
        &["status"][..],
        &["check"],
        &["check", "--changed"],
        &["diff"],
        &["apply", "--yes"],
        &["remove", "--yes"],
        &["explain", "x"],
        &["pack", "validate"],
        &["pack", "test", "acme"],
        &["use", "x"],
        &["self", "update"],
        &["no-such-command"],
    ] {
        let run = p.forge_cmd().args(args.iter().copied()).env("FORGE_NO_DOWNLOAD", "1").run();
        assert!(run.code != 3 && run.code != 4, "{run:?}");
    }
}

#[test]
fn s11_33_forge_hook_exits_0_for_every_event() {
    let p = ready(&[todo_pack()]);
    for event in [
        "session-start",
        "prompt",
        "pre-tool",
        "post-tool",
        "post-tool-types",
        "batch-end",
        "stop",
        "permission",
        "subagent-start",
        "subagent-stop",
        "trigger",
        "notification",
        "session-end",
    ] {
        let run = p.forge_cmd().args(["hook", event]).stdin("{}").run();
        assert_eq!(run.code, 0, "{event}: {run:?}");
    }
}

#[test]
fn s11_34_forge_and_claude_forge_are_one_program() {
    let p = Project::without_git();
    let a = p.forge(["--version"]).stdout;
    let b = p.forge_cmd().arg("--version").as_forge().run().stdout;
    assert_eq!(a.trim().trim_start_matches("claude-forge "), b.trim().trim_start_matches("forge "));
}

#[test]
fn s11_35_commands_run_the_version_launcher_first() {
    let p = ready(&[todo_pack()]);
    pin_version(&p, "0.0.1");
    let run = p.forge_cmd().args(["status"]).env("FORGE_NO_DOWNLOAD", "1").run();
    assert!(run.output().contains("This project pins Forge 0.0.1"), "{run:?}");
}

#[test]
fn s11_36_project_commands_need_a_git_repository() {
    let p = Project::without_git();
    for args in [&["status"][..], &["apply"], &["check"], &["diff"], &["remove"]] {
        let run = p.forge(args.iter().copied());
        run.exit(2);
        assert_eq!(run.stderr, "forge: not inside a git repository (use --user for the user-level setup)\n");
    }
}

#[test]
fn s11_47_a_command_acts_on_the_nearest_project() {
    let p = Project::new();
    p.pack(&pack()).file("sub/forge.yaml", "").file("sub/deep/a.txt", "x\n").file("other/a.txt", "x\n");
    p.env("CLAUDE_PROJECT_DIR", &p.root().display().to_string());

    // `sub` holds a forge.yaml: it is the project, whatever Claude Code's project directory is
    p.forge_cmd().args(["apply", "--yes"]).cwd("sub/deep").run().success();
    p.assert_exists("sub/forge.lock");
    p.forge_cmd().args(["explain", "acme/no-todo"]).cwd("sub").run().exit(2);

    // nothing nearer than the git root
    p.forge_cmd().args(["apply", "--yes"]).cwd("other").run().success();
    p.assert_exists("forge.lock").assert_absent("other/forge.lock");
    p.forge_cmd().args(["explain", "acme/no-todo"]).cwd("other").run().success();
}

#[test]
fn s11_37_user_and_settings_local_are_a_usage_error() {
    let p = ready(&[todo_pack()]);
    p.forge(["apply", "--user", "--settings-local"]).exit(2);
    p.forge(["status", "--user", "--settings-local"]).exit(2);
}

#[test]
fn s11_38_pack_dump_prints_the_loaded_packs_as_json() {
    let p = ready(&[pack()]);
    let run = p.forge(["pack", "dump"]);
    run.success();
    let v = run.json();
    assert!(v.is_object());
    let text = v.to_string();
    for want in ["acme", "no-todo", "No TODO left in code.", "python", "ruff"] {
        assert!(text.contains(want), "the dump lacks {want}");
    }
}

#[test]
fn s11_38_b_pack_dump_gives_a_move_the_capability_forge_made_of_it() {
    let dump = ready(&[pack()]).forge(["pack", "dump"]).success().json();
    let guide = &dump["packs"]["chrome-extension"]["capabilities"]["chrome-extension/migrate-mv2-to-mv3"];

    assert_eq!(guide["file"], "packs/chrome-extension/pack.yaml");
    assert_eq!(guide["value"]["deliver"], "on-demand");
    assert_eq!(guide["value"]["relevant"].as_array().map(Vec::len), Some(1));
    assert!(guide["value"]["text"].as_str().is_some_and(|t| t.contains("From the official documentation:")));
    assert!(guide["value"].get("migrations").is_none(), "{guide:#}");
}

#[test]
fn s11_48_a_value_a_variable_does_not_take_changes_nothing_and_is_noted() {
    let p = Project::new();
    p.pack(&pack()).commit("init");
    let sections = |p: &Project| {
        let status = p.status_json();
        (status["servers"].clone(), status["capabilities"].clone())
    };
    let without = sections(&p);
    let said = [
        "FORGE_SERVERS=\"no\" is not valid: expected off",
        "FORGE_CAPABILITIES=\"0\" is not valid: expected off",
        "FORGE_ASK_REVIEW=\"yes\" is not valid: expected always or never",
        "FORGE_EDIT_TYPECHECK=\"off\" is not valid: expected always or never",
    ];
    p.env("FORGE_SERVERS", "no").env("FORGE_CAPABILITIES", "0");
    p.env("FORGE_ASK_REVIEW", "yes").env("FORGE_EDIT_TYPECHECK", "off");

    let status = p.status_json();
    let apply = p.forge(["apply", "--yes"]);

    let notes = status["notes"].as_array().cloned().unwrap_or_default();
    for text in said {
        assert!(notes.iter().any(|n| n["kind"] == "config" && n["text"] == text), "{text}: {notes:#?}");
        apply.success().stderr_has(text);
    }
    assert_eq!(sections(&p), without);
}

#[test]
fn s11_39_forge_debug_logs_each_command_and_process() {
    let p = ready(&[todo_pack()]);
    let quiet = p.session().prompted("write");
    let plain = quiet.bash_through("printf 'TODO\\n' > a.txt");

    let log = p.debug_log();
    let s = p.session().prompted("write");
    let debugged = s.bash_through("printf 'TODO\\n' > b.txt");

    let lines = log.take();
    let hooks: Vec<&Value> = lines.iter().filter(|l| l["forge"][0] == "hook").collect();
    assert!(hooks.iter().any(|l| l["forge"][1] == "post-tool" && l["exit"] == 0 && l["ms"].is_u64()), "{lines:#?}");
    assert!(hooks.iter().all(|l| l["cpu_ms"].is_u64()), "{lines:#?}");
    assert!(
        lines.iter().any(|l| l["ran"].as_str().is_some_and(|r| r.ends_with("git")) && l["pid"].is_u64()),
        "{lines:#?}"
    );
    assert_eq!(plain.batch.context().is_some(), debugged.batch.context().is_some(), "the log changed what was said");
}

// ----- next steps, the session line, the status line, progress -----

#[test]
fn s11_40_a_missing_tool_note_carries_its_next_step() {
    let p = Project::new();
    p.pack(&unchecked(1));
    p.file("app.txt", "TODO\n");

    let text = p.forge(["check", "--all"]);
    // The report prints the step on the line under its note.
    text.success().stdout_has(
        "  t/r1: skipped: g1 is not installed (looked in repo)\n    next: tell Claude: \"install this project's development dependencies (g1 is missing here)\"",
    );

    let json = p.forge(["check", "--all", "--json"]);
    let notes = json.notes();
    assert_eq!(notes[0]["about"], "t/r1", "{notes:?}");
    assert_eq!(notes[0]["next"]["by"], "claude", "{notes:?}");
    assert!(notes[0]["next"]["say"].as_str().unwrap_or_default().contains("g1 is missing here"), "{notes:?}");
}

#[test]
fn s11_41_the_agent_never_gets_a_next_step() {
    let p = ready(&[unchecked(1)]);
    let s = p.session();
    let cycle = s.write_through("app.txt", "TODO\n");
    for r in [&cycle.pre, &cycle.post, &cycle.batch, &s.stop()] {
        let said = format!("{:?} {:?}", r.context(), r.block_reason());
        assert!(!said.contains("next:") && !said.contains("tell Claude"), "{said}");
    }
}

#[test]
fn s11_42_the_session_line_names_two_notes_then_how_many_more() {
    let p = ready(&[unchecked(3)]);
    p.session().write_through("app.txt", "TODO\n");

    let message = p.session().session_start("startup").system_message().unwrap_or_default();
    assert_eq!(message.matches(": skipped: g").count(), 2, "{message}");
    assert!(message.contains("Forge: and 1 more (claude-forge status)"), "{message}");
}

/// `forge statusline` with Claude Code's input for session `id` in the project.
fn statusline(p: &Project, id: &str) -> String {
    let input = json!({"session_id": id, "workspace": {"current_dir": p.root()}}).to_string();
    let run = p.forge_cmd().arg("statusline").stdin(input).run();
    run.success();
    run.stdout.trim_end().to_owned()
}

#[test]
fn s11_43_a_the_status_line_says_all_is_well() {
    let p = ready(&[pack()]);
    let s = p.session();
    s.session_start("startup");
    assert_eq!(statusline(&p, s.id()), "forge ●");

    // Outside a project Forge applied, nothing.
    let bare = Project::new();
    assert_eq!(statusline(&bare, "a-session"), "");
}

#[test]
fn s11_43_b_the_status_line_counts_what_is_not_checked() {
    let p = ready(&[unchecked(2)]);
    let s = p.session();
    s.write_through("app.txt", "TODO\n");
    assert_eq!(statusline(&p, s.id()), "forge ◐ 2 not checked here");
    // It clears nothing.
    assert_eq!(statusline(&p, s.id()), "forge ◐ 2 not checked here");
}

#[test]
fn s11_43_c_a_blocked_stop_comes_first() {
    let p = ready(&[pack()]);
    let s = p.session();
    s.write_through("app.txt", "TODO\n");
    s.stop().blocks("TODO");
    assert_eq!(statusline(&p, s.id()), "forge ✗ stop blocked");
}

#[test]
fn s11_43_d_findings_left_at_a_stop_are_not_counted_as_unchecked() {
    let p = ready(&[Pack::new("acme").rule("no-todo", TODO_RULE)]);
    let s = p.session().prompted("write");
    p.file("app.txt", "TODO\n");
    s.stop().blocks("TODO");
    // let through with the findings left (09.72), then a turn that ends clear
    s.stop_again().no_opinion();
    assert_eq!(statusline(&p, s.id()), "forge ✗ findings left (claude-forge check)");
    s.prompt("finish");
    p.file("app.txt", "done\n");
    s.stop().no_opinion();
    assert_eq!(statusline(&p, s.id()), "forge ●");
    p.assert_note("findings-left");
}

#[test]
fn s11_44_apply_never_writes_the_status_line_setting() {
    let p = ready(&[pack()]);
    for file in [".claude/settings.json", ".claude/settings.local.json"] {
        p.assert_exists(file).assert_file_lacks(file, "statusLine");
    }
}

#[test]
fn s11_45_progress_names_the_states_in_order() {
    let p = ready(&[pack()]);
    let status = p.status_json();
    let states: Vec<&str> = status["progress"]
        .as_array()
        .map(|a| a.iter().filter_map(|s| s["state"].as_str()).collect())
        .unwrap_or_default();
    assert_eq!(
        states,
        [
            "every rule decided",
            "every setup complete",
            "every audit satisfied",
            "every move taken or declined",
            "commit check on"
        ]
    );
    let decided = &status["progress"][0];
    assert_eq!(decided["holds"], false, "{decided}");
    assert!(decided["why"].as_str().unwrap_or_default().ends_with(" undecided"), "{decided}");

    let text = p.forge(["status"]);
    text.success().stdout_has("Recommended setup: ").stdout_has(" of 5 hold").stdout_has("  ○ every rule decided: ");
}
