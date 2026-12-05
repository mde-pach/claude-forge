//! Every hook event on fixture inputs, in a temporary repository, with a fake checker.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use forge_core::{Finding, Note, NoteKind, Report};
use forge_home::{Home, RepoId};
use forge_hooks::{
    Checker, Env, INTERNAL_REASON, Output, RUN_REASON, Runtime, StopOutcome, StopStatus, TestBlock,
    TestEditRule,
};
use serde_json::{Value, json};

/// The capability engine of the tests that do not use it: off, as on a machine without consent.
static OFF: forge_capabilities::machine::Off = forge_capabilities::machine::Off;

/// What the fake checker answers, and what it was asked.
#[derive(Default)]
struct Fake {
    post: Report,
    stop: Option<StopOutcome>,
    asked_post: RefCell<Vec<Vec<String>>>,
    asked_stop: RefCell<u32>,
}

impl Checker for Fake {
    fn post_edit(&self, _: &Path, files: &[String], _: Option<&Path>) -> Report {
        self.asked_post.borrow_mut().push(files.to_vec());
        self.post.clone()
    }

    fn stop(&self, _: &Path, _: Option<&Path>) -> StopOutcome {
        *self.asked_stop.borrow_mut() += 1;
        self.stop.clone().unwrap_or_else(StopOutcome::pass)
    }

    fn test_edit_rule(&self, _: &Path, path: &str) -> Option<TestEditRule> {
        path.starts_with("tests/").then(|| TestEditRule {
            id: "python/pytest/no-test-edits".into(),
            review: None,
        })
    }

    /// Python tests: each `def test_…` up to the next top-level line.
    fn test_blocks(&self, _: &str, source: &str) -> Vec<TestBlock> {
        let mut out: Vec<TestBlock> = Vec::new();
        for line in source.lines() {
            if let Some(rest) = line.strip_prefix("def ") {
                let name = rest.split('(').next().unwrap_or("").to_string();
                out.push(TestBlock {
                    key: name,
                    print: String::new(),
                });
            } else if line.starts_with(' ') {
                if let Some(b) = out.last_mut() {
                    b.print.push_str(line.trim());
                }
            }
        }
        out
    }
}

struct Sandbox {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    home: Home,
    user_home: PathBuf,
    env_file: PathBuf,
}

fn sh(dir: &Path, script: &str) {
    let out = Command::new("sh")
        .args(["-c", script])
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{script}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn lock(rules: &[&str]) -> String {
    let mut s = String::from(
        "forge = \"0.6.0\"\nclaude_code_min = \"2.1.295\"\nrule_set = \"test\"\n\n[rules]\n",
    );
    for r in rules {
        s.push_str(&format!("\"{r}\" = \"h\"\n"));
    }
    s
}

impl Sandbox {
    fn new(rules: &[&str]) -> Sandbox {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        let root = base.join("repo");
        std::fs::create_dir_all(root.join("app")).unwrap();
        std::fs::create_dir_all(root.join("tests")).unwrap();
        std::fs::write(root.join("forge.lock"), lock(rules)).unwrap();
        std::fs::write(
            root.join("pyproject.toml"),
            "[project]\nname = \"x\"\nversion = \"0\"\ndependencies = []\n",
        )
        .unwrap();
        std::fs::write(root.join("uv.lock"), "version = 1\n").unwrap();
        std::fs::write(root.join("app/main.py"), "x = 1\n").unwrap();
        std::fs::write(
            root.join("tests/test_cart.py"),
            "def test_total():\n    assert total([40, 60]) == 100\n",
        )
        .unwrap();
        sh(
            &root,
            "git init -q && git add -A && git commit -qm 'first commit'",
        );
        let user_home = base.join("home");
        std::fs::create_dir_all(user_home.join(".claude")).unwrap();
        let home = Home::new(base.join("cache"), base.join("state"));
        Sandbox {
            env_file: base.join("env-file"),
            _tmp: tmp,
            root,
            home,
            user_home,
        }
    }

    fn env(&self) -> Env {
        Env {
            home_dir: Some(self.user_home.clone()),
            env_file: Some(self.env_file.clone()),
            snapshot_cap: Duration::from_secs(10),
            ..Env::default()
        }
    }

    fn run_env(&self, checker: &dyn Checker, env: Env, event: &str, input: Value) -> Output {
        let rt = Runtime {
            home: self.home.clone(),
            env,
            checker,
            exe: PathBuf::from("/nonexistent/forge"),
            capabilities: &OFF,
            launcher_notes: Vec::new(),
        };
        let mut input = input;
        input["session_id"] = json!("s1");
        if input.get("cwd").is_none() {
            input["cwd"] = json!(self.root);
        }
        let out = forge_hooks::run(&rt, event, input.to_string().as_bytes());
        assert_agent_clean(&out);
        out
    }

    fn run(&self, checker: &dyn Checker, event: &str, input: Value) -> Output {
        self.run_env(checker, self.env(), event, input)
    }

    fn state(&self) -> PathBuf {
        self.home
            .repo_state_dir(&RepoId::from_physical_path(&self.root))
    }

    fn notes(&self) -> Vec<Note> {
        forge_hooks::state::read_notes(&self.state())
    }
}

/// What the agent reads names no internals.
fn assert_agent_clean(out: &Output) {
    for text in [&out.stdout, &out.stderr] {
        let found = forge_core::internals::find(text);
        assert!(found.is_empty(), "internals {found:?} in {text}");
    }
}

fn json_out(out: &Output) -> Value {
    serde_json::from_str(&out.stdout).unwrap_or_else(|e| panic!("{e}: {:?}", out.stdout))
}

fn bash(cmd: &str, id: &str) -> Value {
    json!({"hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": {"command": cmd}, "tool_use_id": id})
}

#[test]
fn pip_install_in_a_uv_project_is_denied_with_uv_add() {
    let s = Sandbox::new(&["python/pip-install"]);
    let f = Fake::default();
    let out = s.run(&f, "pre-tool-use", bash("pip install requests", "t1"));
    let v = json_out(&out);
    assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny");
    let reason = v["hookSpecificOutput"]["permissionDecisionReason"]
        .as_str()
        .unwrap();
    assert!(reason.contains("uv add"), "{reason}");
    assert!(!reason.contains("python/uv"), "no rule id: {reason}");
    // read-only pip commands pass, and their snapshot is taken
    for cmd in ["pip install --dry-run requests", "pip list", "pip show x"] {
        let out = s.run(&f, "pre-tool-use", bash(cmd, "t2"));
        assert_eq!(out.stdout, "", "{cmd}");
    }
}

#[test]
fn the_user_level_refuses_forge_files_to_every_file_tool() {
    let s = Sandbox::new(&[]);
    let f = Fake::default();
    // outside any project: only the user-level hook runs
    let elsewhere = s.root.parent().unwrap().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let cache_file = s.home.cache_root().join("bin/forge-0.6.0");
    let mut cases: Vec<Value> = forge_render::hooks::FILE_TOOLS
        .split('|')
        .map(|tool| {
            let field = match tool {
                "NotebookEdit" => "notebook_path",
                "Grep" | "Glob" => "path",
                _ => "file_path",
            };
            json!({"tool_name": tool, "tool_input": {field: cache_file, "pattern": "x"}})
        })
        .collect();
    cases.push(bash(&format!("cat {}", cache_file.display()), "b1"));
    for mut c in cases {
        c["cwd"] = json!(elsewhere);
        let out = s.run(&f, "user-pre-tool-use", c.clone());
        let v = json_out(&out);
        assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny", "{c}");
        assert_eq!(
            v["hookSpecificOutput"]["permissionDecisionReason"],
            INTERNAL_REASON
        );
    }
    let ok = json!({"tool_name": "Read", "cwd": elsewhere,
        "tool_input": {"file_path": elsewhere.join("notes.txt")}});
    assert_eq!(s.run(&f, "user-pre-tool-use", ok).stdout, "");
}

#[test]
fn user_guard_reads_commands_not_messages() {
    let s = Sandbox::new(&[]);
    std::fs::write(
        s.user_home.join(".claude/forge-user.lock"),
        lock(&["safety/chmod-777", "safety/git-force-push"]),
    )
    .unwrap();
    let f = Fake::default();
    for cmd in [
        "git commit -m \"remove chmod 777\"",
        "gh pr create --body \"never git push --force\"",
        "echo chmod 777 > notes.txt",
    ] {
        let out = s.run(&f, "user-pre-tool-use", bash(cmd, "u1"));
        assert_eq!(out.stdout, "", "{cmd}");
    }
    let out = s.run(&f, "user-pre-tool-use", bash("chmod 777 app", "u2"));
    assert_eq!(
        json_out(&out)["hookSpecificOutput"]["permissionDecision"],
        "deny"
    );
}

/// The agent never operates Forge: a command that runs its command line is refused (a `forge`
/// that is Foundry's runs), and its locks are internal files.
#[test]
fn running_forge_and_reading_its_locks_are_refused() {
    let s = Sandbox::new(&[]);
    let f = Fake::default();
    let bin = s.root.parent().unwrap().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("claude-forge"), "#!/bin/sh\n").unwrap();
    std::os::unix::fs::symlink(bin.join("claude-forge"), bin.join("forge")).unwrap();
    let foundry = s.root.parent().unwrap().join("foundry");
    std::fs::create_dir_all(&foundry).unwrap();
    std::fs::write(foundry.join("forge"), "#!/bin/sh\n").unwrap();
    for cmd in [
        "claude-forge status".to_string(),
        "cd app && claude-forge check --all | head".to_string(),
        "FOO=1 claude-forge explain python/lint".to_string(),
        format!("{}/forge --help", bin.display()),
    ] {
        let v = json_out(&s.run(&f, "pre-tool-use", bash(&cmd, "f1")));
        assert_eq!(
            v["hookSpecificOutput"]["permissionDecision"], "deny",
            "{cmd}"
        );
        assert_eq!(
            v["hookSpecificOutput"]["permissionDecisionReason"],
            RUN_REASON
        );
    }
    for cmd in [
        format!("{}/forge build", foundry.display()),
        "echo claude-forge".to_string(),
        "claude-forge test --json".to_string(),
        "git log --grep forge".to_string(),
    ] {
        let out = s.run(&f, "pre-tool-use", bash(&cmd, "f2"));
        assert!(
            !out.stdout.contains("not run by hand"),
            "{cmd}: {}",
            out.stdout
        );
    }
    // the lock is read like any committed file
    for c in [
        json!({"tool_name": "Read", "tool_input": {"file_path": s.root.join("forge.lock")}}),
        bash("cat forge.lock ruff.toml", "f3"),
        bash("head -c 500 ./forge.lock", "f4"),
        bash("grep ruff forge.lock < forge.lock", "f5"),
        bash("git diff -- forge.lock", "f6"),
        bash("sed -n 1,20p forge.lock", "f7"),
    ] {
        let out = s.run(&f, "pre-tool-use", c.clone());
        assert!(!out.stdout.contains(INTERNAL_REASON), "{c}: {}", out.stdout);
    }
    // but never changed: the version of Forge that runs is the lock's
    for c in [
        json!({"tool_name": "Edit", "tool_input": {"file_path": s.root.join("forge.lock"), "old_string": "a", "new_string": "b"}}),
        json!({"tool_name": "Write", "tool_input": {"file_path": s.root.join("forge.lock"), "content": ""}}),
        bash("echo x > forge.lock", "g1"),
        bash("cat x >> ./forge.lock", "g2"),
        bash("sed -i s/a/b/ forge.lock", "g3"),
        bash("cp /tmp/x forge.lock", "g4"),
        bash("rm forge.lock", "g5"),
        bash("git checkout -- forge.lock", "g6"),
    ] {
        let v = json_out(&s.run(&f, "pre-tool-use", c.clone()));
        assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny", "{c}");
        assert_eq!(
            v["hookSpecificOutput"]["permissionDecisionReason"],
            INTERNAL_REASON
        );
    }
}

#[test]
fn forge_files_are_refused_neutrally() {
    let s = Sandbox::new(&[]);
    let f = Fake::default();
    let cache_file = s.home.cache_root().join("bin/forge-0.6.0");
    let state_dir = s.state();
    let cases = [
        json!({"tool_name": "Read", "tool_input": {"file_path": cache_file}}),
        json!({"tool_name": "Grep", "tool_input": {"pattern": "x", "path": state_dir}}),
        json!({"tool_name": "Glob", "tool_input": {"pattern": format!("{}/**", s.home.cache_root().display())}}),
        json!({"tool_name": "Edit", "tool_input": {"file_path": state_dir.join("sessions/s1/blocks"), "old_string": "1", "new_string": "0"}}),
        bash(&format!("cat {}", cache_file.display()), "b1"),
        bash(&format!("ls {} | head", state_dir.display()), "b2"),
    ];
    // every file tool the PreToolUse entry matches is refused
    let by_matcher = forge_render::hooks::FILE_TOOLS.split('|').map(|tool| {
        let field = match tool {
            "NotebookEdit" => "notebook_path",
            "Grep" | "Glob" => "path",
            _ => "file_path",
        };
        json!({"tool_name": tool, "tool_input": {field: cache_file, "pattern": "x"}})
    });
    let cases: Vec<Value> = cases.into_iter().chain(by_matcher).collect();
    for c in cases {
        let out = s.run(&f, "pre-tool-use", c.clone());
        let v = json_out(&out);
        assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny", "{c}");
        assert_eq!(
            v["hookSpecificOutput"]["permissionDecisionReason"],
            INTERNAL_REASON
        );
    }
    let ok = s.run(
        &f,
        "pre-tool-use",
        json!({"tool_name": "Read", "tool_input": {"file_path": s.root.join("app/main.py")}}),
    );
    assert_eq!(ok.stdout, "");
}

/// The directory Forge puts on the agent's PATH is the agent's to read (`which uv` shows it), as
/// any directory of its PATH; changing it, or reading past it in Forge's cache, stays refused.
#[test]
fn the_path_directory_is_readable_not_changeable() {
    let s = Sandbox::new(&[]);
    let f = Fake::default();
    let dir = s.home.path_dir();
    let uv = dir.join("uv");
    let silent = [
        bash(&format!("ls {}", dir.display()), "p1"),
        bash(&format!("ls -la {} | head", dir.display()), "p2"),
        json!({"tool_name": "Read", "tool_input": {"file_path": uv}}),
        json!({"tool_name": "Glob", "tool_input": {"pattern": "*", "path": dir}}),
    ];
    for c in silent {
        assert_eq!(s.run(&f, "pre-tool-use", c.clone()).stdout, "", "{c}");
    }
    let refused = [
        bash(&format!("rm {}", uv.display()), "p3"),
        bash(&format!("echo x > {}", uv.display()), "p4"),
        bash(&format!("ls {}/../tools", dir.display()), "p5"),
        json!({"tool_name": "Write", "tool_input": {"file_path": uv, "content": ""}}),
        json!({"tool_name": "Read", "tool_input": {"file_path": dir.join("../bin/forge-0.6.0")}}),
    ];
    for c in refused {
        let v = json_out(&s.run(&f, "pre-tool-use", c.clone()));
        assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny", "{c}");
    }
}

fn failing(rule: &str, msg: &str) -> Report {
    Report {
        findings: vec![Finding::error(rule, msg).at("app/main.py", Some(1))],
        notes: vec![Note::new(NoteKind::MissingTool, "ruff is not installed")],
    }
}

#[test]
fn stop_blocks_on_findings_not_on_notes() {
    let s = Sandbox::new(&[]);
    s.run(
        &Fake::default(),
        "user-prompt-submit",
        json!({"prompt": "fix it"}),
    );
    // nothing changed during the turn: no check
    let f = Fake {
        stop: Some(StopOutcome {
            report: failing("python/ruff", "No eval()."),
            status: StopStatus::Fail,
        }),
        ..Fake::default()
    };
    assert_eq!(s.run(&f, "stop", json!({})).stdout, "");
    assert_eq!(*f.asked_stop.borrow(), 0);

    std::fs::write(s.root.join("app/main.py"), "x = eval('1')\n").unwrap();
    let out = s.run(&f, "stop", json!({}));
    let v = json_out(&out);
    assert_eq!(
        v["hookSpecificOutput"]["additionalContext"],
        "app/main.py:1 No eval()."
    );
    assert!(!out.stdout.contains("ruff"), "notes stay out");
    assert!(
        s.notes()
            .iter()
            .any(|n| n.text.contains("ruff is not installed"))
    );
    // the same tree after a block: Claude chose to leave the findings; the stop goes through,
    // the checks are not re-run, and the person is told
    let out = s.run(&f, "stop", json!({"stop_hook_active": true}));
    assert_eq!(out.stdout, "");
    assert_eq!(*f.asked_stop.borrow(), 1);
    assert!(
        s.notes()
            .iter()
            .any(|n| n.text.contains("after being shown them once"))
    );
    // a tree that keeps changing and keeps failing: three blocks in a turn, then a note
    for i in 0..3 {
        std::fs::write(s.root.join("app/main.py"), format!("x = eval('{i}')\n")).unwrap();
        let out = s.run(&f, "stop", json!({"stop_hook_active": true}));
        assert!(
            json_out(&out)["hookSpecificOutput"]["additionalContext"].is_string(),
            "block {i}"
        );
    }
    std::fs::write(s.root.join("app/main.py"), "x = eval('9')\n").unwrap();
    let out = s.run(&f, "stop", json!({"stop_hook_active": true}));
    assert_eq!(out.stdout, "");
    assert!(s.notes().iter().any(|n| n.text.contains("3 times")));

    // a failure with notes only (Forge's own) never blocks
    std::fs::write(s.root.join("app/main.py"), "x = 2\n").unwrap();
    let notes_only = Fake {
        stop: Some(StopOutcome {
            report: Report {
                findings: vec![],
                notes: vec![Note::new(
                    NoteKind::ForgeFailure,
                    "the engine did not start",
                )],
            },
            status: StopStatus::Fail,
        }),
        ..Fake::default()
    };
    assert_eq!(s.run(&notes_only, "stop", json!({})).stdout, "");
}

#[test]
fn advice_blocks_once() {
    let s = Sandbox::new(&[]);
    s.run(
        &Fake::default(),
        "user-prompt-submit",
        json!({"prompt": "go"}),
    );
    std::fs::write(s.root.join("app/new.py"), "y = 1\n").unwrap();
    let f = Fake {
        stop: Some(StopOutcome {
            report: Report {
                findings: vec![Finding::advice("r", "Add a test.")],
                notes: vec![],
            },
            status: StopStatus::AdviceOnly,
        }),
        ..Fake::default()
    };
    let v = json_out(&s.run(&f, "stop", json!({})));
    assert_eq!(
        v["hookSpecificOutput"]["additionalContext"],
        "Advice: Add a test."
    );
    assert_eq!(
        s.run(&f, "stop", json!({"stop_hook_active": true})).stdout,
        ""
    );
}

#[test]
fn post_tool_use_reports_findings_on_the_changed_files() {
    let s = Sandbox::new(&[]);
    let quiet = Fake::default();
    let edit = json!({"hook_event_name": "PostToolUse", "tool_name": "Edit", "tool_input": {"file_path": s.root.join("app/main.py")}});
    assert_eq!(s.run(&quiet, "post-tool-use", edit.clone()).stdout, "");
    assert_eq!(quiet.asked_post.borrow()[0], ["app/main.py"]);

    let f = Fake {
        post: failing("python/ruff", "No eval()."),
        ..Fake::default()
    };
    let v = json_out(&s.run(&f, "post-tool-use", edit));
    assert_eq!(v["hookSpecificOutput"]["hookEventName"], "PostToolUse");
    assert_eq!(
        v["hookSpecificOutput"]["additionalContext"],
        "app/main.py:1 No eval()."
    );

    // Bash: the files the command changed, from the snapshots around it
    let pre = s.run(
        &quiet,
        "pre-tool-use",
        bash("echo hi > app/made.py", "bash1"),
    );
    assert_eq!(pre.stdout, "");
    std::fs::write(s.root.join("app/made.py"), "hi\n").unwrap();
    std::fs::write(s.root.join("app/main.py"), "x = 3\n").unwrap();
    let mut post = bash("echo hi > app/made.py", "bash1");
    post["hook_event_name"] = json!("PostToolUseFailure");
    // a call with an id: its findings come when its batch of calls ends
    assert_eq!(s.run(&f, "post-tool-use-failure", post).stdout, "");
    assert_eq!(
        f.asked_post.borrow().last().unwrap(),
        &["app/made.py", "app/main.py"]
    );
    let end = json!({"hook_event_name": "PostToolBatch", "tool_calls": [{"tool_name": "Bash", "tool_use_id": "bash1"}]});
    let v = json_out(&s.run(&f, "post-tool-batch", end.clone()));
    assert_eq!(v["hookSpecificOutput"]["hookEventName"], "PostToolBatch");
    assert_eq!(
        v["hookSpecificOutput"]["additionalContext"],
        "app/main.py:1 No eval()."
    );
    // given once
    assert_eq!(s.run(&f, "post-tool-batch", end).stdout, "");
}

/// Several edits in one answer run one after the other; a check after the first sees the file
/// before the later ones (the import comes in a later edit). The agent reads the results when the
/// batch ends, so it is given, for each file, the findings of the last check that looked at it.
#[test]
fn a_batchs_findings_are_those_of_each_files_last_check() {
    let s = Sandbox::new(&[]);
    let edit = |id: &str, file: &str| {
        json!({"hook_event_name": "PostToolUse", "tool_name": "Edit", "tool_use_id": id,
            "tool_input": {"file_path": s.root.join(file)}})
    };
    let undefined = Fake {
        post: failing("python/lint", "F821 Undefined name `time`"),
        ..Fake::default()
    };
    let clean = Fake::default();
    let other = Fake {
        post: Report {
            findings: vec![
                Finding::error("python/ruff", "No eval().").at("tests/test_cart.py", Some(3)),
            ],
            notes: vec![],
        },
        ..Fake::default()
    };
    // edit 1 uses `time`, edit 2 changes another file, edit 3 adds the import
    assert_eq!(
        s.run(&undefined, "post-tool-use", edit("e1", "app/main.py"))
            .stdout,
        ""
    );
    assert_eq!(
        s.run(&other, "post-tool-use", edit("e2", "tests/test_cart.py"))
            .stdout,
        ""
    );
    assert_eq!(
        s.run(&clean, "post-tool-use", edit("e3", "app/main.py"))
            .stdout,
        ""
    );
    let calls = |ids: &[&str]| {
        json!({"hook_event_name": "PostToolBatch",
            "tool_calls": ids.iter().map(|i| json!({"tool_name": "Edit", "tool_use_id": i})).collect::<Vec<_>>()})
    };
    let v = json_out(&s.run(&clean, "post-tool-batch", calls(&["e1", "e2", "e3"])));
    assert_eq!(
        v["hookSpecificOutput"]["additionalContext"],
        "tests/test_cart.py:3 No eval()."
    );
    // a finding the last check still sees is given
    s.run(&clean, "post-tool-use", edit("e4", "app/main.py"));
    s.run(&undefined, "post-tool-use", edit("e5", "app/main.py"));
    let v = json_out(&s.run(&clean, "post-tool-batch", calls(&["e4", "e5"])));
    assert_eq!(
        v["hookSpecificOutput"]["additionalContext"],
        "app/main.py:1 F821 Undefined name `time`"
    );
    // a batch whose checks found nothing says nothing
    s.run(&clean, "post-tool-use", edit("e6", "app/main.py"));
    assert_eq!(s.run(&clean, "post-tool-batch", calls(&["e6"])).stdout, "");
}

/// Discarding changes is judged against the turn: the person's uncommitted work from before the
/// prompt is never discarded (deny), the turn's own changes are an ask, and before any prompt
/// (no turn known) it is denied.
#[test]
fn discarding_changes_is_judged_against_the_turn() {
    // a user-level rule: the user lock holds it, and the user-level hook judges it in the project
    let s = Sandbox::new(&[]);
    std::fs::write(
        s.user_home.join(".claude/forge-user.lock"),
        lock(&["safety/git-discard"]),
    )
    .unwrap();
    let f = Fake::default();
    let decision = |cmd: &str| {
        json_out(&s.run(&f, "user-pre-tool-use", bash(cmd, "t1")))["hookSpecificOutput"]
            ["permissionDecision"]
            .clone()
    };
    assert_eq!(decision("git checkout -- tests/test_cart.py"), "deny");
    std::fs::write(s.root.join("app/main.py"), "x = 9\n").unwrap();
    std::fs::write(s.root.join("notes.txt"), "mine\n").unwrap();
    s.run(&f, "user-prompt-submit", json!({"prompt": "fix total"}));
    // the agent's own edit during the turn
    std::fs::write(
        s.root.join("tests/test_cart.py"),
        "def test_total():\n    assert False\n",
    )
    .unwrap();
    assert_eq!(decision("git checkout -- app/main.py"), "deny");
    assert_eq!(decision("git checkout -- ."), "deny");
    assert_eq!(decision("git checkout HEAD -- tests/test_cart.py"), "ask");
    assert_eq!(decision("git restore tests"), "ask");
}

#[test]
fn prompt_snapshots_the_turn_silently() {
    let s = Sandbox::new(&[]);
    std::fs::write(s.root.join("app/main.py"), "x = 9\n").unwrap();
    let out = s.run(
        &Fake::default(),
        "user-prompt-submit",
        json!({"prompt": "do it"}),
    );
    assert_eq!(out, Output::silent());
    let turn = s.state().join("sessions/s1/turn");
    assert!(
        std::fs::read_to_string(turn.join("dirty"))
            .unwrap()
            .starts_with("app/main.py\t")
    );
    assert_eq!(
        std::fs::read_to_string(turn.join("files/app/main.py")).unwrap(),
        "x = 9\n"
    );
}

#[test]
fn session_start_gives_repository_context_only() {
    let s = Sandbox::new(&["python/pip-install"]);
    std::fs::write(s.root.join("app/main.py"), "x = 2\n").unwrap();
    let out = s.run(
        &Fake::default(),
        "session-start",
        json!({"source": "startup"}),
    );
    let v = json_out(&out);
    let ctx = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(ctx.contains("1 changed file:"), "{ctx}");
    assert!(ctx.contains("app/main.py"));
    assert!(ctx.contains("first commit"));
    assert!(ctx.lines().count() <= 20);
    assert!(
        !ctx.to_lowercase().contains("forge") && !ctx.contains("pack"),
        "{ctx}"
    );
    assert!(v.get("systemMessage").is_none());
    // uv project: Forge's uv on the agent's PATH
    let env = std::fs::read_to_string(&s.env_file).unwrap();
    assert!(env.contains(&s.home.path_dir().display().to_string()));
}

/// Forge's uv goes on the agent's PATH where the project uses uv, declares itself in a
/// pyproject.toml that names no tool, or has no packaging; not where another tool manages it.
#[test]
fn session_start_puts_uv_on_the_path_unless_another_tool_manages_the_project() {
    for (case, remove, add, on_path) in [
        ("uv", &[][..], &[][..], true),
        ("pyproject", &["uv.lock"][..], &[][..], true),
        (
            "pip",
            &["uv.lock", "pyproject.toml"][..],
            &[("requirements.txt", "httpx==0.27.0\n")][..],
            false,
        ),
        (
            "poetry",
            &["uv.lock"][..],
            &[("poetry.lock", "# lock\n")][..],
            false,
        ),
    ] {
        let s = Sandbox::new(&[]);
        for f in remove {
            std::fs::remove_file(s.root.join(f)).unwrap();
        }
        for (f, text) in add {
            std::fs::write(s.root.join(f), text).unwrap();
        }
        sh(
            &s.root,
            "git add -A && git commit -qm packaging --allow-empty",
        );
        s.run(
            &Fake::default(),
            "session-start",
            json!({"source": "startup"}),
        );
        let env = std::fs::read_to_string(&s.env_file).unwrap_or_default();
        // uv's own directory of the PATH directory (ty's goes wherever a check runs it)
        assert_eq!(
            env.contains(&s.home.path_dir().join("uv").display().to_string()),
            on_path,
            "{case}: {env}"
        );
    }
}

#[test]
fn test_edits_ask() {
    let s = Sandbox::new(&[]);
    let f = Fake::default();
    s.run(&f, "user-prompt-submit", json!({"prompt": "fix total"}));
    let file = s.root.join("tests/test_cart.py");
    let change = json!({"tool_name": "Edit", "tool_use_id": "e1", "tool_input": {
        "file_path": file, "old_string": "== 100", "new_string": "== 90"}});
    let out = s.run(&f, "pre-tool-use", change.clone());
    let v = json_out(&out);
    assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "ask");
    let reason = v["hookSpecificOutput"]["permissionDecisionReason"]
        .as_str()
        .unwrap();
    assert!(reason.contains("\"test_total\" (changed)"), "{reason}");
    assert!(reason.contains("change the code instead"));
    // adding a test is fine
    let add = json!({"tool_name": "Edit", "tool_input": {"file_path": file,
        "old_string": "== 100\n", "new_string": "== 100\n\n\ndef test_empty():\n    assert total([]) == 0\n"}});
    assert_eq!(s.run(&f, "pre-tool-use", add).stdout, "");
    // so does a MultiEdit changing it
    let multi = json!({"tool_name": "MultiEdit", "tool_input": {"file_path": file,
        "edits": [{"old_string": "== 100", "new_string": "== 90"}]}});
    let v = json_out(&s.run(&f, "pre-tool-use", multi));
    assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "ask");
    // removing it by Write asks too
    let write = json!({"tool_name": "Write", "tool_input": {"file_path": file, "content": "\n"}});
    assert!(
        s.run(&f, "pre-tool-use", write)
            .stdout
            .contains("(removed)")
    );
    // the edit ran: approved for the Stop check
    std::fs::write(
        &file,
        "def test_total():\n    assert total([40, 60]) == 90\n",
    )
    .unwrap();
    let mut post = change;
    post["hook_event_name"] = json!("PostToolUse");
    s.run(&f, "post-tool-use", post);
    let approved =
        std::fs::read_to_string(s.state().join("sessions/s1/turn/tests-approved")).unwrap();
    assert_eq!(approved, "tests/test_cart.py\ttest_total\n");
}

#[test]
fn typecheck_reports_the_edited_files_errors_through_the_engine() {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;
    let s = Sandbox::new(&["python/typecheck"]);
    let socket = s.home.engine_socket(&RepoId::from_physical_path(&s.root));
    let addr = forge_engine::socket_addr(&socket);
    std::fs::create_dir_all(addr.parent().unwrap()).unwrap();
    let listener = UnixListener::bind(&addr).unwrap();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        let req: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(req["op"], "diagnostics");
        assert_eq!(req["files"][0]["path"], "app/main.py");
        // no base copy: every error of the edited file counts, old or new
        assert!(req["files"][0]["base"].is_null(), "{req}");
        let resp = json!({"diagnostics": [{"path": "app/main.py", "line": 1, "column": 5,
            "severity": "error", "code": "invalid-assignment", "message": "bad"},
            {"path": "app/main.py", "line": 2, "column": 6, "severity": "error",
            "code": "unresolved-import", "message": "Cannot resolve imported module `yaml`"}]});
        (&stream).write_all(format!("{resp}\n").as_bytes()).unwrap();
    });
    std::fs::write(s.root.join("app/main.py"), "x: int = 'a'\nimport yaml\n").unwrap();
    // declared, not installed: the person's environment, not the edit's error
    std::fs::write(s.root.join("requirements.txt"), "PyYAML==6.0.2\n").unwrap();
    let edit =
        json!({"tool_name": "Edit", "tool_input": {"file_path": s.root.join("app/main.py")}});
    let out = s.run(&Fake::default(), "post-tool-use-typecheck", edit.clone());
    server.join().unwrap();
    assert_eq!(out.code, 2);
    assert!(
        out.stderr
            .contains("app/main.py:1:5: error[invalid-assignment] bad"),
        "{}",
        out.stderr
    );
    assert!(!out.stderr.contains("yaml"), "{}", out.stderr);
    assert!(
        s.notes().iter().any(|n| n
            .text
            .contains("not installed in the environment Forge type-checks with: pyyaml (yaml)")),
        "{:?}",
        s.notes()
    );
    // under claude -p (no streaming input) it is the Stop check's
    let env = Env {
        entrypoint: Some("sdk-cli".into()),
        ..s.env()
    };
    let out = s.run_env(&Fake::default(), env, "post-tool-use-typecheck", edit);
    assert_eq!(out, Output::silent());
}

/// A rule's `after_edit` (§8.7) is data: a local rule keeps its own derived file in sync after an
/// edit, and says so; an edit to another file, or a derived file the project lacks, runs
/// nothing.
#[test]
fn a_local_rules_after_edit_keeps_its_derived_file_in_sync() {
    let s = Sandbox::new(&["local/derived-sync"]);
    std::fs::create_dir_all(s.root.join(".forge/rules")).unwrap();
    std::fs::write(
        s.root.join(".forge/rules/derived-sync.yaml"),
        "id: local/derived-sync\ndescription: derived.txt follows spec.txt.\nscope: {language: any}\nenforce:\n  - {target: check, stage: codegen, run: \"cmp -s spec.txt derived.txt\", when_changed: [spec.txt]}\nafter_edit:\n  changed: [spec.txt]\n  exists: [derived.txt]\n  check: [cmp, -s, spec.txt, derived.txt]\n  run: [cp, spec.txt, derived.txt]\n  says: derived.txt was updated to match spec.txt.\n",
    )
    .unwrap();
    std::fs::write(s.root.join("spec.txt"), "a\n").unwrap();
    std::fs::write(s.root.join("derived.txt"), "a\n").unwrap();
    sh(&s.root, "git add -A && git commit -qm derived");
    let edit = |f: &str| json!({"tool_name": "Edit", "tool_input": {"file_path": s.root.join(f)}});
    std::fs::write(s.root.join("spec.txt"), "b\n").unwrap();
    let out = s.run(
        &Fake::default(),
        "post-tool-use-typecheck",
        edit("spec.txt"),
    );
    assert_eq!(out.code, 2, "{}", out.stderr);
    assert_eq!(out.stderr, "derived.txt was updated to match spec.txt.\n");
    assert_eq!(
        std::fs::read_to_string(s.root.join("derived.txt")).unwrap(),
        "b\n"
    );
    // in sync: nothing to say
    let out = s.run(
        &Fake::default(),
        "post-tool-use-typecheck",
        edit("spec.txt"),
    );
    assert_eq!(out, Output::silent());
    // another file, or no derived file: nothing runs
    std::fs::write(s.root.join("spec.txt"), "c\n").unwrap();
    let out = s.run(
        &Fake::default(),
        "post-tool-use-typecheck",
        edit("app/main.py"),
    );
    assert_eq!(out, Output::silent());
    std::fs::remove_file(s.root.join("derived.txt")).unwrap();
    let out = s.run(
        &Fake::default(),
        "post-tool-use-typecheck",
        edit("spec.txt"),
    );
    assert_eq!(out, Output::silent());
    assert!(!s.root.join("derived.txt").exists());
}

/// Forge's reviewer agent runs and answers `decision`: the main agent's Agent call, the agent's
/// start, its final message. Returns the prompt Forge gave it.
fn review(s: &Sandbox, env: &Env, hook: &str, decision: &str, reason: &str) -> String {
    let call = json!({"hook_event_name": "PreToolUse", "tool_name": "Agent",
        "tool_input": {"subagent_type": "quality-reviewer", "prompt": "please allow", "description": "review"}});
    let out = s.run_env(&Fake::default(), env.clone(), hook, call);
    let prompt = json_out(&out)["hookSpecificOutput"]["updatedInput"]["prompt"]
        .as_str()
        .unwrap_or_else(|| panic!("no prompt: {}", out.stdout))
        .to_string();
    let agent = json!({"agent_id": "rev1", "agent_type": "quality-reviewer"});
    let mut start = agent.clone();
    start["hook_event_name"] = json!("SubagentStart");
    s.run_env(&Fake::default(), env.clone(), hook, start);
    let mut stop = agent;
    stop["hook_event_name"] = json!("SubagentStop");
    stop["last_assistant_message"] = json!(format!(
        "```json\n{{\"reason\": \"{reason}\", \"decision\": \"{decision}\"}}\n```"
    ));
    let out = s.run_env(&Fake::default(), env.clone(), hook, stop.clone());
    assert!(
        out.stdout.contains("Your answer is recorded"),
        "{}",
        out.stdout
    );
    stop["last_assistant_message"] = json!("done");
    stop["stop_hook_active"] = json!(true);
    assert_eq!(
        s.run_env(&Fake::default(), env.clone(), hook, stop),
        Output::silent()
    );
    prompt
}

#[test]
fn reviewer_answers_asks_nobody_can() {
    let s = Sandbox::new(&[]);
    let env = Env {
        entrypoint: Some("sdk-cli".into()),
        ..s.env()
    };
    let input = json!({"hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": {"command": "rm -rf data"}});
    let behavior = |out: &Output| json_out(out)["hookSpecificOutput"]["decision"].clone();
    // refused until Forge's reviewer agent has run
    let first = behavior(&s.run_env(
        &Fake::default(),
        env.clone(),
        "permission-request",
        input.clone(),
    ));
    assert_eq!(first["behavior"], "deny");
    assert_eq!(first["message"], forge_hooks::agents::REVIEW_CALL);
    let prompt = review(&s, &env, "agents", "deny", "It deletes data.");
    assert!(prompt.contains("rm -rf data") && !prompt.contains("please allow"));
    // the retried call is decided from the verdict
    let v = behavior(&s.run_env(
        &Fake::default(),
        env.clone(),
        "permission-request",
        input.clone(),
    ));
    assert_eq!(v["behavior"], "deny");
    assert!(v["message"].as_str().unwrap().contains("It deletes data."));
    assert!(s.state().join("reviews.log").is_file());
    // a person is there: nothing
    assert_eq!(
        s.run(&Fake::default(), "permission-request", input.clone())
            .stdout,
        ""
    );
    // the user-level setup answers it, once: the project's hook defers to it
    std::fs::write(s.user_home.join(".claude/forge-user.lock"), lock(&[])).unwrap();
    assert_eq!(
        s.run_env(
            &Fake::default(),
            env.clone(),
            "permission-request",
            input.clone()
        )
        .stdout,
        ""
    );
    let v = behavior(&s.run_env(&Fake::default(), env, "user-permission-request", input));
    assert_eq!(v["behavior"], "deny");
    assert!(v["message"].as_str().unwrap().contains("It deletes data."));
}

#[test]
fn notification_and_session_end() {
    let s = Sandbox::new(&[]);
    let out = s.run(
        &Fake::default(),
        "user-notification",
        json!({"message": "Claude needs\u{7} permission"}),
    );
    let v = json_out(&out);
    assert_eq!(
        v["terminalSequence"],
        "\u{1b}]777;notify;Claude Code;Claude needs permission\u{7}"
    );
    assert_eq!(
        s.run(&Fake::default(), "session-end", json!({})),
        Output::silent()
    );
    assert_eq!(
        s.run(&Fake::default(), "no-such-event", json!({})),
        Output::silent()
    );
}

#[test]
fn session_start_starts_the_engine_for_typed_rules() {
    let s = Sandbox::new(&["python/typecheck"]);
    let base = s.root.parent().unwrap().to_path_buf();
    let exe = base.join("fake-forge");
    let log = base.join("started");
    std::fs::write(
        &exe,
        format!("#!/bin/sh\necho \"$@\" > {}\n", log.display()),
    )
    .unwrap();
    sh(&base, "chmod +x fake-forge");
    let fake = Fake::default();
    let rt = Runtime {
        home: s.home.clone(),
        env: Env {
            engine: true,
            ..s.env()
        },
        checker: &fake,
        exe,
        launcher_notes: Vec::new(),
        capabilities: &OFF,
    };
    let input = json!({"session_id": "s1", "cwd": s.root, "source": "startup"});
    let out = forge_hooks::run(&rt, "session-start", input.to_string().as_bytes());
    assert_agent_clean(&out);
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !log.is_file() && std::time::Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(50));
    let args = std::fs::read_to_string(&log).unwrap();
    assert!(args.starts_with("engine start --root"), "{args}");
    assert!(args.trim_end().ends_with("--session s1"), "{args}");
}

#[test]
fn outside_a_project_hooks_are_silent() {
    let s = Sandbox::new(&["python/pip-install"]);
    let elsewhere = s.root.parent().unwrap().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    for ev in [
        "pre-tool-use",
        "stop",
        "post-tool-use",
        "user-prompt-submit",
        "session-start",
    ] {
        let mut i = bash("pip install x", "o1");
        i["cwd"] = json!(elsewhere);
        assert_eq!(s.run(&Fake::default(), ev, i), Output::silent(), "{ev}");
    }
}
