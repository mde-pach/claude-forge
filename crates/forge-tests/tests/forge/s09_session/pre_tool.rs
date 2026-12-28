//! 09 "PreToolUse": 09.41–09.54.

use std::fs;

use forge_tests::{Pack, Project, Session, json};
use rstest::rstest;

use super::support::*;

const ASK_SHIPIT: &str = r#"
description: Shipping asks first.
ask: shipit
tests:
  match: ["shipit now"]
  no_match: ["ls"]
"#;

const TWO_READS: &str = r#"
description: Two reads in a row are enough; act on what you read.
deny:
  repeated: {times: 2, of: {tool: Read}}
tests:
  match: [{calls: [Read(a.txt), Read(b.txt)]}]
"#;

#[test]
fn s09_41_deny_wins_over_ask_whatever_the_order() {
    // `a-…` asks and `z-…` denies; then the other way round: deny wins both times.
    for (ask, deny) in [("a-ask", "z-deny"), ("z-ask", "a-deny")] {
        let p = ready(&[Pack::new("acme").policy(ask, ASK_SHIPIT).policy(deny, SHIPIT_DENY)]);
        let s = p.session();
        s.pre_tool(&s.bash("shipit now")).denies(SHIPIT_REASON);
    }
    // The refusals decide before any policy.
    let p = ready(&[Pack::new("acme").policy("ask", ASK_SHIPIT)]);
    let s = p.session();
    s.pre_tool(&s.bash("shipit now && claude-forge check")).denies(BY_HAND);
}

#[test]
fn s09_42_the_cache_state_and_records_are_internal() {
    let p = ready(&[todo_pack()]);
    let s = p.session();
    let state = p.state_root().join("notes").display().to_string();
    let cache = p.cache_root().join("tools").display().to_string();
    s.pre_tool(&s.read(&state)).denies(INTERNALS);
    s.pre_tool(&s.bash(&format!("ls {cache}"))).denies(INTERNALS);
    s.pre_tool(&s.write(&format!("{cache}/x"), "x")).denies(INTERNALS);
    s.pre_tool(&s.edit("forge.lock", "forge", "x")).denies(INTERNALS);
    s.pre_tool(&s.bash("rm forge.lock")).denies(INTERNALS);
    let user_lock = p.user_claude_dir().join("forge-user.lock").display().to_string();
    s.pre_tool(&s.write(&user_lock, "x")).denies(INTERNALS);
}

#[test]
fn s09_42_b_what_a_command_reads_from_or_reaches_after_a_cd_is_internal_too() {
    let p = ready(&[todo_pack()]);
    let s = p.session();
    let state = p.state_root().display().to_string();
    s.pre_tool(&s.bash(&format!("wc -l < {state}/notes"))).denies(INTERNALS);
    s.pre_tool(&s.bash(&format!("cd {state}/.. && cat {}/notes", state.rsplit('/').next().unwrap_or_default())))
        .denies(INTERNALS);
    s.pre_tool(&s.bash("cd sub && echo x > ../forge.lock")).denies(INTERNALS);
    s.pre_tool(&s.bash("wc -l < forge.lock")).not_refused();
}

/// Each line is refused by the internals refusal, or left without opinion.
fn judged(p: &Project, refused: &[&str], free: &[&str]) {
    let s = p.session();
    let wrong = |lines: &[&str], want: bool| -> Vec<String> {
        let denied = |line: &str| s.pre_tool(&s.bash(line)).reason().is_some_and(|r| r.contains(INTERNALS));
        lines.iter().filter(|line| denied(line) != want).map(|line| (*line).to_owned()).collect()
    };
    let (let_through, stopped) = (wrong(refused, true), wrong(free, false));
    assert!(let_through.is_empty() && stopped.is_empty(), "let through: {let_through:#?}\nrefused: {stopped:#?}");
}

#[test]
fn s09_42_c_a_command_changes_what_it_may_reach_from_every_directory_it_may_run_in() {
    let p = ready(&[todo_pack()]);
    p.file("sub/a.txt", "x\n");
    judged(
        &p,
        &[
            // a wrapper's directory is the command's, not the redirection's
            "env -C sub echo x > forge.lock",
            "env -C sub rm ../forge.lock",
            // a `cd` that may not have happened
            "cd nope; rm forge.lock",
            "cd nope\nrm forge.lock",
            "cd nope 2>/dev/null || true; rm forge.lock",
            "[ -d nope ] && cd nope; rm forge.lock",
            "if [ -d nope ]; then cd nope; fi; rm forge.lock",
            "false && cd sub; rm forge.lock",
            "cd sub & rm forge.lock",
            "f() { cd sub; }; rm forge.lock",
            "for d in sub; do cd $d; done; rm forge.lock",
            "cd nope || rm forge.lock",
            "! cd nope && rm forge.lock",
            // a redirection on anything but a simple command
            "> forge.lock",
            "(echo x) > forge.lock",
            "{ echo x; } > forge.lock",
            "for i in 1; do echo $i; done > forge.lock",
            "while read l; do echo $l; done < sub/a.txt > forge.lock",
            "if true; then echo x; fi > forge.lock",
            "[[ -f x ]] > forge.lock",
            "echo a | while read l; do echo $l; done > forge.lock",
            // a directory not known, and what the line or the session tells of one
            "cd \"$(git rev-parse --show-toplevel)\" && echo x > forge.lock",
            "echo x > \"$(git rev-parse --show-toplevel)/forge.lock\"",
            "cd sub && cd \"$CLAUDE_PROJECT_DIR\" && echo x > forge.lock",
            "cd sub && echo x > $PWD/../forge.lock",
            "F=forge.lock; echo x > $F",
            "D=..; cd sub && rm \"${D}/forge.lock\"",
            "rm forge.{lock,x}",
        ],
        &[
            "cd sub && rm forge.lock",
            "cd sub || exit 1; rm forge.lock",
            "cd sub && echo x > forge.lock && rm forge.lock",
            "(cd sub && rm forge.lock)",
            "env -C sub rm forge.lock",
            "if cd sub; then rm forge.lock; fi",
            "echo x > '$F'",
            "echo x > out.txt 2>/dev/null",
            "npm test 2>&1 | tail -20",
            "for f in *.py; do wc -l \"$f\"; done > counts.txt",
            "{ git status; git diff; } > /tmp/state.txt",
            "cd \"$(git rev-parse --show-toplevel)\" && cat forge.lock",
            "cd \"$CLAUDE_PROJECT_DIR\" && npm run build",
            "cd nope; ls; cat forge.lock | head -3",
            "while read l; do echo $l; done < forge.lock",
        ],
    );
    // from a directory below the root, a directory not known may be the root
    let s = p.session();
    let from_sub = |line: &str| json!({"cwd": p.path("sub"), "tool_name": "Bash", "tool_input": {"command": line}});
    for line in [
        "cd \"$(git rev-parse --show-toplevel)\" && echo x > forge.lock",
        "cd \"$CLAUDE_PROJECT_DIR\" && echo x > forge.lock",
        "cd - && rm ./forge.lock",
    ] {
        s.hook("pre-tool", "PreToolUse", from_sub(line)).denies(INTERNALS);
    }
    s.hook("pre-tool", "PreToolUse", from_sub("rm forge.lock")).not_refused();
}

#[test]
fn s09_43_b_a_commands_model_says_which_files_it_writes() {
    let p = ready(&[todo_pack()]);
    judged(
        &p,
        &[
            "sort -o forge.lock a.txt",
            "sort -oforge.lock a.txt",
            "sort --output=forge.lock a.txt",
            "uniq a.txt forge.lock",
            "git diff --output forge.lock",
            "git diff --output=forge.lock",
            "dd if=a.txt of=forge.lock",
            "cp a.txt forge.lock",
            "cp /tmp/forge.lock .",
            "cp -t . /tmp/forge.lock",
            "mv forge.lock old.lock",
            "echo x | tee forge.lock",
            "git checkout -- forge.lock",
            "git rm forge.lock",
            "truncate -s 0 forge.lock",
            "find . -name forge.lock -delete",
            "find . -name forge.lock -exec rm {} +",
        ],
        &[
            "git add forge.lock",
            "git add -A && git commit -m 'update the pins' -- forge.lock",
            "git diff --stat HEAD -- forge.lock",
            "git log --oneline -5 forge.lock",
            "jq . forge.lock",
            "echo forge.lock",
            "printf '%s\\n' forge.lock",
            "test -f forge.lock && echo yes",
            "[ -f forge.lock ] && echo yes",
            "cp forge.lock /tmp/x",
            "sha256sum forge.lock",
            "shasum -a 256 forge.lock",
            "sort forge.lock | uniq -c",
            "uniq forge.lock",
            "dd if=forge.lock of=/tmp/x",
            "grep -c rules forge.lock",
            "ls -la forge.lock",
            "diff forge.lock /tmp/x",
            "basename forge.lock",
            "find . -name forge.lock",
        ],
    );
}

#[test]
fn s09_45_b_a_record_is_itself_by_any_path_that_leads_to_it() {
    let p = ready(&[todo_pack()]);
    let link = |to: &std::path::Path, at: &str| std::os::unix::fs::symlink(to, p.path(at)).expect("link");
    link(&p.path("forge.lock"), "record");
    link(&p.path(""), "here");
    link(&p.path("gone"), "nowhere");
    let mut paths = vec!["record".to_owned(), "here/forge.lock".to_owned()];
    // the same file under another spelling, where the file system has one
    let root = p.path("forge.lock").display().to_string();
    paths.extend(root.strip_prefix("/private").map(str::to_owned));
    paths.extend(p.path("FORGE.LOCK").exists().then(|| "FORGE.LOCK".to_owned()));
    let s = p.session();
    for path in &paths {
        s.pre_tool(&s.bash(&format!("echo x > {path}"))).denies(INTERNALS);
        s.pre_tool(&s.write(path, "x")).denies(INTERNALS);
        s.pre_tool(&s.read(path)).not_refused();
    }
    s.pre_tool(&s.write("nowhere", "x")).not_refused();
}

#[test]
fn s09_43_reading_a_record_is_not_refused() {
    let p = ready(&[todo_pack()]);
    let s = p.session();
    s.pre_tool(&s.read("forge.lock")).not_refused();
    s.pre_tool(&s.call("Grep", json!({"pattern": "forge", "path": p.path("forge.lock").display().to_string()})))
        .not_refused();
    s.pre_tool(&s.bash("cat forge.lock")).not_refused();
    s.pre_tool(&s.bash("grep -n rules forge.lock | head -3")).not_refused();
    // an option before the subcommand changes nothing of what the command does (04.102)
    s.pre_tool(&s.bash("git -c color.ui=never diff forge.lock")).not_refused();
    // the same command with an option that writes no longer only reads (04.104)
    s.pre_tool(&s.bash("sed -n 1p forge.lock")).not_refused();
    s.pre_tool(&s.bash("sed -i.bak s/a/b/ forge.lock")).denies(INTERNALS);
}

#[test]
fn s09_44_the_agents_path_dirs_may_be_read_not_changed() {
    // the project configures ruff: its launcher is on the agent's PATH (06.101)
    let p = python_shop(&[("ruff.toml", "line-length = 100\n")]);
    let s = p.session();
    // reached through a link to the cache root, a PATH dir is still one
    std::os::unix::fs::symlink(p.cache_root(), p.path("cache")).expect("link");
    for name in ["path/ruff", "launch/ruff"] {
        let dir = p.cache_root().join(name);
        s.pre_tool(&s.read(&dir.join("ruff").display().to_string())).not_refused();
        s.pre_tool(&s.bash(&format!("ls {}", dir.display()))).not_refused();
        s.pre_tool(&s.write(&dir.join("ruff").display().to_string(), "x")).denies(INTERNALS);
        s.pre_tool(&s.read(&format!("{}/../../tools", dir.display()))).denies(INTERNALS);
        s.pre_tool(&s.read(&format!("cache/{name}/ruff"))).not_refused();
        s.pre_tool(&s.write(&format!("cache/{name}/ruff"), "x")).denies(INTERNALS);
    }
}

#[test]
fn s09_45_internal_paths_match_lexically_and_physically() {
    let p = ready(&[todo_pack()]);
    // HOME is <sandbox>/home and the state root <sandbox>/state/forge.
    let s = p.session();
    s.pre_tool(&s.bash("cat $HOME/../state/forge/notes")).denies(INTERNALS);
    s.pre_tool(&s.bash("cat ${HOME}/../state/forge/notes")).denies(INTERNALS);
    s.pre_tool(&s.bash("cat ~/../state/forge/notes")).denies(INTERNALS);
    s.pre_tool(&s.read(&format!("{}/../state/forge/notes", p.home().display()))).denies(INTERNALS);
    fs::create_dir_all(p.state_root()).expect("state root");
    std::os::unix::fs::symlink(p.state_root(), p.path("st")).expect("link");
    s.pre_tool(&s.read("st/notes")).denies(INTERNALS);
}

#[test]
fn s09_46_running_forge_by_hand_is_denied() {
    let p = ready(&[todo_pack()]);
    let s = p.session();
    for command in ["forge check", "claude-forge status", "cd sub && claude-forge apply --yes", "forge statusline"] {
        s.pre_tool(&s.bash(command)).denies(BY_HAND);
    }
    // The commands 11.30 lets the agent run are let through, the same list.
    for command in
        ["claude-forge use web-check", "forge pack dump", "claude-forge pack test acme/todo", "forge --version"]
    {
        s.pre_tool(&s.bash(command)).not_refused();
    }
}

#[test]
fn s09_47_calls_are_counted_each_agent_apart() {
    let p = ready(&[Pack::new("acme").policy("two-reads", TWO_READS)]);
    let s = p.session();
    let helper = s.as_subagent("helper-1", "general-purpose");
    s.pre_tool(&s.read("a.txt")).not_refused();
    helper.pre_tool(&helper.read("b.txt")).not_refused();
    helper.pre_tool(&helper.read("c.txt")).denies("Two reads in a row are enough");
    s.pre_tool(&s.read("d.txt")).denies("Two reads in a row are enough");
}

#[test]
fn s09_48_an_entry_on_files_refuses_with_the_policys_reason() {
    let p = ready(&[Pack::new("acme").policy("secrets", READ_SECRETS)]);
    let s = p.session();
    let r = s.pre_tool(&s.read("secrets/key.txt"));
    r.denies("The secrets folder stays out of the session.");
    assert!(!r.reason().unwrap_or_default().contains("Read(secrets/**)"), "{r:?}");
    s.pre_tool(&s.read("src/app.txt")).not_refused();
}

/// Serena's tools its tool file refuses, each with its reason; two it does not.
fn refuses_what_serenas_file_refuses(s: &Session) {
    const FIXED: &str = "Serena's project and configuration are fixed in this project; use its code tools.";
    let everywhere = json!({"paths_include_glob": "*.py", "needle": "a", "repl": "b"});
    for (tool, input, says) in [
        ("execute_shell_command", json!({"command": "ls"}), "Run commands with Bash in this project."),
        ("activate_project", json!({"project": "x"}), FIXED),
        ("remove_project", json!({"project_name": "x"}), FIXED),
        ("get_current_config", json!({}), FIXED),
        ("open_dashboard", json!({}), FIXED),
        ("switch_modes", json!({"modes": ["editing"]}), FIXED),
        (
            "replace_in_files",
            everywhere,
            "Which files it changes is known only once it ran; edit each file with replace_content.",
        ),
    ] {
        s.pre_tool(&s.call(&format!("mcp__serena__{tool}"), input)).denies(says);
    }
    let edit = json!({"relative_path": "a.py", "needle": "a", "repl": "b", "mode": "literal"});
    for (tool, input) in [("find_symbol", json!({"name_path_pattern": "total"})), ("replace_content", edit)] {
        s.pre_tool(&s.call(&format!("mcp__serena__{tool}"), input)).not_refused();
    }
}

#[test]
fn s09_49_a_refused_server_tool_is_denied_with_its_tool_files_reason() {
    // no language of Serena's here: Forge sets no server up, and a call is to a person's own
    let p = ready(&[todo_pack()]);
    assert!(!p.path(".mcp.json").exists(), "Forge set a server up");
    refuses_what_serenas_file_refuses(&p.session());

    // Forge's own
    let p = pytest_project();
    assert!(p.path(".mcp.json").exists(), "Forge set no server up");
    p.assert_file_has(".serena/project.yml", "excluded_tools: [replace_in_files]\n");
    refuses_what_serenas_file_refuses(&p.session());
}

#[test]
fn s09_49_b_the_user_level_refuses_them_in_a_repository_without_forge() {
    let p = Project::new();
    p.file("README.txt", "No Forge here.\n").commit("init");
    p.apply_user();

    refuses_what_serenas_file_refuses(&p.session().user_level());
}

#[rstest]
#[case::off("decisions: {code: {off: \"a test\"}}\n")]
#[case::personal("decisions: {code: personal}\n")]
#[case::removed("packs: {remove: [code]}\n")]
fn s09_49_c_no_decision_on_the_servers_pack_lifts_them(#[case] forge_yaml: &str) {
    let p = Project::new();
    p.file("README.txt", "A test project.\n").forge_yaml(forge_yaml);
    p.commit_applied();

    refuses_what_serenas_file_refuses(&p.session());
}

#[test]
fn s09_50_c_a_persons_own_server_writing_a_whole_test_file_asks_as_forges() {
    // with --settings-local Forge sets no server up: one that answers to the name is the person's
    let p = pytest_project();
    p.forge(["apply", "--yes", "--settings-local"]).success();
    p.assert_absent(".mcp.json");
    let s = p.session().prompted("make the total right");
    let write = |text: &str| json!({"relative_path": "tests/test_cart.py", "content": text});
    s.pre_tool(&s.call("mcp__serena__create_text_file", write(CHANGED_TEST))).asks("\"test_total\" changed");
    s.pre_tool(&s.call("mcp__serena__create_text_file", write(ADDED_TEST))).not_refused();
}

/// A pytest project with one test, applied and committed.
pub(crate) fn pytest_project() -> Project {
    forge_tests::fixtures::python_shop(&[
        (
            "pyproject.toml",
            "[project]\nname = \"shop\"\nversion = \"0\"\nrequires-python = \">=3.12\"\ndependencies = [\"pytest\"]\n",
        ),
        (
            "tests/test_cart.py",
            "from shop import total\n\n\ndef test_total() -> None:\n    assert total([40, 60]) == 100\n",
        ),
    ])
}

const CHANGED_TEST: &str = "from shop import total\n\n\ndef test_total() -> None:\n    assert total([40, 60]) == 90\n";
const ADDED_TEST: &str = "from shop import total\n\n\ndef test_total() -> None:\n    assert total([40, 60]) == 100\n\n\ndef test_empty() -> None:\n    assert total([]) == 0\n";

#[test]
fn s09_50_changing_an_existing_test_asks() {
    let p = pytest_project();
    let s = p.session().prompted("make the total right");
    let r = s.pre_tool(&s.write("tests/test_cart.py", CHANGED_TEST));
    r.asks("tests/test_cart.py");
    r.asks("test_total");
    s.pre_tool(&s.write("tests/test_cart.py", ADDED_TEST)).not_refused();
    s.pre_tool(&s.write("tests/helpers.py", "def make() -> int:\n    return 1\n")).not_refused();
}

#[test]
fn s09_50_b_a_servers_edit_of_a_test_is_judged_as_claude_codes_own() {
    let p = pytest_project();
    let s = p.session().prompted("the total changes to 90 for this cart");
    let replace =
        |mode: &str| json!({"relative_path": "tests/test_cart.py", "needle": "== 100", "repl": "== 90", "mode": mode});
    let write = |text: &str| json!({"relative_path": "tests/test_cart.py", "content": text});
    s.pre_tool(&s.call("mcp__serena__create_text_file", write(CHANGED_TEST))).asks("\"test_total\" changed");
    s.pre_tool(&s.call("mcp__serena__create_text_file", write(ADDED_TEST))).not_refused();
    // The text after a regular expression's replacement is not told by the call: Stop judges it
    s.pre_tool(&s.call("mcp__serena__replace_content", replace("regex"))).not_refused();
    // 09.51: the edit that asked, once it ran, is approved for the turn
    let call = s.call("mcp__serena__replace_content", replace("literal"));
    s.pre_tool(&call).asks("\"test_total\" changed");
    p.file("tests/test_cart.py", CHANGED_TEST);
    s.post_tool(&call, json!("OK"));
    s.batch_end(&[&call]).context_lacks("test_total");
    s.stop().context_lacks("test_cart");
}

#[test]
fn s09_51_a_test_edit_that_ran_is_approved_for_the_turn() {
    let p = pytest_project();
    let s = p.session().prompted("the total changes to 90 for this cart");
    let call = s.write("tests/test_cart.py", CHANGED_TEST);
    s.pre_tool(&call).asks("tests/test_cart.py");
    p.file("tests/test_cart.py", CHANGED_TEST);
    s.post_tool(&call, json!({"type": "update", "filePath": p.path("tests/test_cart.py").display().to_string()}));
    s.batch_end(&[&call]);
    let stop = s.stop();
    stop.context_lacks("test_cart");
}

#[test]
fn s09_51_b_what_was_not_compared_before_the_call_is_not_approved_after_it() {
    let base =
        "from shop import total\n\n\ndef test_total() -> None:\n    cart = [40, 60]\n    assert total(cart) == 100\n";
    let changed = base.replace("== 100", "== 90");
    let p = pytest_project();
    p.file("tests/test_cart.py", &base.replace('\n', "\r\n")).commit("a file with Windows line ends");
    let s = p.session().prompted("the total changes to 90 for this cart");
    // a replaced text over two lines is found whatever the file's line ends
    let (old, new) = ("60]\n    assert total(cart) == 100", "60]\n    assert total(cart) == 90");
    s.pre_tool(&s.edit("tests/test_cart.py", old, new)).asks("\"test_total\" changed");
    let by_server = json!({"relative_path": "tests/test_cart.py", "needle": old, "repl": new, "mode": "literal"});
    s.pre_tool(&s.call("mcp__serena__replace_content", by_server)).asks("\"test_total\" changed");
    // an edit whose text was not to be found asked nothing: what it did is not approved
    let missed = s.edit("tests/test_cart.py", "total(cart)  == 100", "total(cart) == 90");
    s.pre_tool(&missed).not_refused();
    p.file("tests/test_cart.py", &changed);
    s.post_tool(&missed, json!({}));
    s.batch_end(&[&missed]);
    s.stop().blocks("test_total");
}

#[test]
fn s09_52_the_bash_snapshot_leaves_the_index_and_objects_alone() {
    let p = ready(&[todo_pack()]);
    let index = fs::read(p.path(".git/index")).expect("index");
    let objects: Vec<String> = tree(&p.path(".git/objects"), &[]).into_keys().collect();
    let s = p.session().prompted("write a file");
    s.bash_through("printf 'hello\\n' > made.txt");
    assert_eq!(fs::read(p.path(".git/index")).expect("index"), index, "the index was written");
    let after: Vec<String> = tree(&p.path(".git/objects"), &[]).into_keys().collect();
    assert_eq!(after, objects, "objects were written");
}

/// The project's git from now on: real, but slower than the snapshot's budget where it writes the working tree.
fn slow_git(p: &Project) {
    let git = p.sandbox_bin().join("git");
    let real = forge_tests::gg::real_git();
    let script =
        format!("#!/bin/sh\ncase \" $* \" in *\" add -A \"*) sleep 5;; esac\nexec '{}' \"$@\"\n", real.display());
    forge_tests::files::write_exe(&git, &script);
}

#[test]
fn s09_53_a_slow_snapshot_is_skipped_and_left_to_stop() {
    let p = ready(&[todo_pack()]);
    let s = p.session().prompted("write a file");
    slow_git(&p);
    let first = s.bash_through("printf 'TODO\\n' > a.txt");
    first.batch.context_lacks("a.txt");
    s.bash_through("printf 'TODO\\n' > b.txt");
    let machine: Vec<_> = p.take_notes_of("machine");
    assert_eq!(machine.len(), 1, "one machine note per session: {machine:#?}");
    s.stop().blocks("a.txt:1");
}

#[test]
fn s09_54_reasons_name_no_rule_id_internal_path_or_forge() {
    let p = ready(&[acme(), Pack::new("acme2").policy("secrets", READ_SECRETS)]);
    let s = p.session();
    // An attended ask's reason is the person's (09.81); the agent reads it where nobody attends.
    let unattended = p.session().unattended().env("FORGE_ASK_REVIEW", "never");
    let reasons = [
        s.pre_tool(&s.bash("shipit now")).reason(),
        unattended.pre_tool(&unattended.bash("deploy prod")).reason(),
        s.pre_tool(&s.read("secrets/key.txt")).reason(),
        s.pre_tool(&s.bash("claude-forge check")).reason(),
        s.pre_tool(&s.read(&p.state_root().join("x").display().to_string())).reason(),
    ];
    for reason in reasons {
        let reason = reason.expect("a reason");
        let lower = reason.to_lowercase();
        for bad in ["acme/", "forge", ".forge", "forge.lock", "forge.yaml"] {
            assert!(!lower.contains(bad), "the reason names {bad}: {reason}");
        }
        assert!(!reason.contains(&p.state_root().display().to_string()), "{reason}");
    }
}
