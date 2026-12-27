//! Spec chapter 05, setups (05.66–05.93).
//!
//! The reason typed at a terminal when a proposal is declined (05.77) is `s10_apply::tour`'s (10.83); here, a decision
//! that stands.

use std::path::PathBuf;

use forge_tests::{Key, Pack, Project, Value, json};

use forge_tests::fixtures::*;
use forge_tests::pinned::pinned;

/// The pack `acme` with the setup `ignore-build` (title `Acme`) ignoring `build/`.
fn ignore_pack() -> Pack {
    Pack::new("acme").role(ANY_FILE, any_file_role()).setup("ignore-build", ignore_setup("Acme", "build/"))
}

/// A project holding [`ignore_pack`], its files committed.
fn ignore_project() -> Project {
    let p = Project::new();
    p.pack(&ignore_pack());
    p.file("app.txt", "x\n").commit("init");
    p
}

/// The `setups` section of `forge status --json`, as text.
fn setups_json(p: &Project) -> String {
    p.status_json()["setups"].to_string()
}

/// A uv-managed Python project (`[tool.uv]` in pyproject.toml, chapter 03's `python.pm` fact), committed.
fn uv_project(extra_pyproject: &str) -> Project {
    let p = Project::new();
    p.file(
        "pyproject.toml",
        &format!(
            "[project]\nname = \"shop\"\nversion = \"0.1.0\"\nrequires-python = \">=3.9\"\n\n[tool.uv]\nexclude-newer = \"7 days\"\nrequired-version = \">=0.9.17\"\n{extra_pyproject}"
        ),
    );
    p.file("app.py", "x = 1\n").commit("init");
    // The person of a uv project has uv: Forge's own uv pin, linked onto the project's PATH (05.86 runs uv's `lock`).
    on_path(&p, "uv-bin", "uv", &pinned("uv"));
    p
}

/// A Python project declaring ruff and configuring it in `ruff.toml` (its text given), so only ruff's include setup is open for ruff.
fn ruff_project(ruff_toml: &str) -> Project {
    let p = Project::new();
    p.file(
        "pyproject.toml",
        "[project]\nname = \"shop\"\nversion = \"0.1.0\"\n\n[dependency-groups]\ndev = [\"ruff>=0.6\"]\n",
    )
    .file("ruff.toml", ruff_toml)
    .file("app.py", "x = 1\n")
    .commit("init");
    p
}

const RUFF_INCLUDE: &str = "python/tools/ruff";

#[test]
fn s05_66_setups_are_proposed_only_by_apply() {
    let p = ignore_project();

    p.forge(["check", "--json"]);
    p.forge(["status"]).success();
    p.forge(["diff"]);
    p.assert_absent(".gitignore");

    p.apply();

    p.assert_file_has(".gitignore", "build/");
}

#[test]
fn s05_67_a_setup_is_open_where_it_holds_and_shows_only_actions_with_something_to_do() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .role(ANY_FILE, any_file_role())
            .setup(
                "partial",
                json!({"title": "Partial", "actions": [
                    gitignore("done/"),
                    gitignore("todo/"),
                ]}),
            )
            .setup(
                "gated",
                json!({"title": "Gated", "when": {"files": ["want.txt"]},
                       "actions": [gitignore("gated/")]}),
            ),
    );
    p.file(".gitignore", "done/\n").file("app.txt", "x\n");

    let before = setups_json(&p);
    p.file("want.txt", "x\n");
    let after = setups_json(&p);

    assert!(before.contains("acme/partial") && before.contains("ignore todo/"), "{before}");
    assert!(!before.contains("ignore done/"), "an action with nothing to do is shown: {before}");
    assert!(!before.contains("acme/gated"), "{before}");
    assert!(after.contains("acme/gated"), "{after}");
}

#[test]
fn s05_67_c_a_setup_holding_at_the_root_writes_only_in_the_units_where_it_holds() {
    let p = Project::new();
    p.pack(&units_pack());
    p.pack(&Pack::new("acme").setup(
        "conf",
        json!({"title": "Conf", "when": {"files": ["conf.toml"]},
               "actions": [{"set": {"conf.toml": {"acme.extra": "on"}}, "what": "add acme.extra"}]}),
    ));
    unit(&p, "web");
    p.file("conf.toml", "[acme]\n").commit("init");

    p.apply();

    // the root's conf.toml opened it at the root, not in web/, which has none to edit
    p.assert_file_has("conf.toml", "extra = \"on\"");
    p.assert_absent("web/conf.toml");
}

/// A project with the unit `web`, and the pack `acme` proposing a `gg.toml` where the tool gg is not configured.
fn gg_units() -> Project {
    let p = Project::new();
    p.pack(&units_pack());
    let mut gg = forge_tests::gg::gg();
    gg["config"] = json!({"files": ["gg.toml"]});
    p.pack(
        &Pack::new("acme")
            .tool("gg", gg)
            .setup(
                "gg-config",
                json!({"title": "gg", "when": {"not": {"configured": ["gg"]}},
               "actions": [{"create": "gg.toml", "what": "create gg.toml"}]}),
            )
            .file("setups/gg-config/gg.toml", "forge = true\n"),
    );
    unit(&p, "web");
    p
}

#[test]
fn s05_67_d_a_setup_for_a_tool_the_project_configures_above_the_unit_is_not_open_there() {
    let p = gg_units();
    p.file("gg.toml", "root = true\n").commit("init");

    p.apply();

    // web/ reads the root's gg.toml from above: a file of its own would shadow it
    p.assert_absent("web/gg.toml");
    assert_eq!(p.read("gg.toml"), "root = true\n");
}

#[test]
fn s05_68_a_personal_rule_counts_as_not_active_in_a_setup_when() {
    let p = Project::new();
    p.file("app.txt", "x\n");
    p.pack(&marked("acme").role(ANY_FILE, any_file_role()).setup(
        "needs-rule",
        json!({"title": "Needs rule", "when": {"rules": ["acme/marker"]},
               "actions": [gitignore("out/")]}),
    ));

    let undecided = setups_json(&p);
    p.forge_yaml(json!({"decisions": {"acme/marker": "personal"}}));
    p.personal_yaml(json!({"decisions": {"acme/marker": "personal"}}));
    let personal = setups_json(&p);

    assert!(undecided.contains("acme/needs-rule"), "{undecided}");
    assert!(!personal.contains("acme/needs-rule"), "{personal}");
}

#[test]
fn s05_69_setups_run_in_order_each_on_what_earlier_ones_left() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .role(ANY_FILE, any_file_role())
            .setup(
                "a-late",
                json!({"title": "Late", "order": 20, "when": {"files": ["conf.txt"]},
                       "actions": [gitignore("conf.txt")]}),
            )
            .setup(
                "z-early",
                json!({"title": "Early", "order": 10,
                       "actions": [{"create": "conf.txt", "what": "create conf.txt"}]}),
            )
            // without an order, 100: after both
            .setup(
                "b-last",
                json!({"title": "Last", "when": {"files": [".gitignore"]}, "actions": [gitignore("last.txt")]}),
            )
            .file("setups/z-early/conf.txt", "conf\n"),
    );
    p.commit("init");

    p.apply();

    p.assert_file_eq("conf.txt", "conf\n").assert_file_has(".gitignore", "conf.txt");
    p.assert_file_has(".gitignore", "last.txt");
}

#[test]
fn s05_70_a_proposal_at_a_terminal_shows_its_edits_and_asks_one_question() {
    let mut setup = ignore_setup("Acme", "build/");
    setup["why"] = json!("a build is never committed");
    let p = Project::new();
    p.pack(&Pack::new("acme").role(ANY_FILE, any_file_role()).setup("ignore-build", setup));
    p.file("app.txt", "x\n");
    p.forge_yaml(format!("{}decisions:\n  acme: project\n", bundled_off())).commit("init");

    let mut t = p.forge_cmd().arg("apply").terminal();
    t.expect_screen("Write them").press(&[Key::Enter]);
    t.expect_screen(" Commit check ").press(&[Key::Right, Key::Enter]);
    t.expect_screen("ignore build/ (a build is never committed)?")
        .expect_screen("+++ b/.gitignore")
        .expect_screen("+build/");
    p.assert_absent(".gitignore");
    // the plan it opens asks nothing again (05.80, 10.83): the commit check stays skipped
    t.press(&[Key::Enter]);
    t.finish().success();
    p.assert_file_has(".gitignore", "build/").assert_absent(".git/hooks/pre-commit");
}

#[test]
fn s05_71_yes_accepts_every_open_setup_without_asking() {
    let p = Project::new();
    p.pack(&ignore_pack().setup("ignore-dist", ignore_setup("Dist", "dist/")));
    p.file("app.txt", "x\n").commit("init");

    let run = p.forge(["apply", "--yes"]);

    run.success().stdout_lacks("[y/N]").stderr_lacks("[y/N]");
    p.assert_file_has(".gitignore", "build/").assert_file_has(".gitignore", "dist/");
}

#[test]
fn s05_72_without_a_terminal_or_yes_an_open_setup_writes_nothing() {
    // Forge's own files are applied first (with the setup decided off), so the setup is the only open change:
    // a write of Forge's own files without a terminal would stop at its own confirmation first (10's).
    let p = ignore_project();
    p.forge_yaml(json!({"decisions": {"acme/ignore-build": {"off": "later"}}}));
    p.apply();
    p.forge_yaml(json!({}));
    p.stage_all().commit_staged("applied");

    let run = p.forge(["apply"]);

    run.stderr_has("forge: the project's Acme setup is incomplete; re-run with --yes to ignore build/");
    // nothing else is left: said once, with the state of the rest
    assert_eq!(run.output().matches("setup is incomplete").count(), 1, "{run:?}");
    run.stderr_has("forge: up to date");
    p.assert_absent(".gitignore");
}

#[test]
fn s05_72_b_a_setup_whose_action_is_always_skipped_is_said_once() {
    let p = Project::new();
    // the operation always fails: the setup stays open after each round
    let tool = forge_tests::gg::gg_op("nothing", "false", None);
    p.pack(&Pack::new("acme").tool("gg", tool).setup(
        "never",
        json!({"title": "Acme", "actions": [{"run": "gg/nothing", "what": "make made.txt", "failed": "make it by hand"}]}),
    ));
    p.commit("init");
    p.forge(["apply", "--yes"]).exit(1).stderr_has("forge: applied ");
    let run = p.forge(["apply", "--yes"]);
    run.exit(1).stderr_lacks("up to date");
    assert_eq!(run.output().matches("make it by hand").count(), 1, "{run:?}");
}

#[test]
fn s05_73_status_lists_open_setups_or_says_complete() {
    let p = ignore_project();

    let open = p.status_text();
    p.apply();
    let done = p.status_text();

    assert!(open.contains("acme/ignore-build: ignore build/"), "{open}");
    assert!(done.contains("Setups: complete"), "{done}");
}

#[test]
fn s05_74_actions_run_in_order_each_on_the_file_as_it_is() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .setup(
                "conf",
                json!({"title": "Conf", "actions": [
                    {"create": "conf.toml", "what": "create conf.toml"},
                    {"set": {"conf.toml": {"acme.extra": "added"}}, "what": "add acme.extra"},
                ]}),
            )
            .file("setups/conf/conf.toml", "[acme]\nlevel = \"high\"\n"),
    );
    p.commit("init");

    p.apply();

    p.assert_file_has("conf.toml", "level = \"high\"").assert_file_has("conf.toml", "extra = \"added\"");
}

#[test]
fn s05_74_b_setups_that_edit_one_file_each_edit_it_as_the_one_before_left_it() {
    let p = Project::new();
    let mut pack = Pack::new("acme");
    // four setups, more than the rounds of one apply (05.80): each is proposed on the file as the one before left it
    for key in ["one", "two", "three", "four"] {
        pack = pack.setup(
            key,
            json!({"title": key, "actions": [{"set": {"conf.toml": {format!("acme.{key}"): "on"}}, "what": format!("add acme.{key}")}]}),
        );
    }
    p.pack(&pack);
    p.file("conf.toml", "[acme]\nlevel = \"high\"\n").commit("init");

    let run = p.forge(["apply", "--yes"]);

    run.success();
    assert!(!run.output().contains("changed while forge was writing"), "{run:?}");
    for key in ["level = \"high\"", "one = \"on\"", "two = \"on\"", "three = \"on\"", "four = \"on\""] {
        p.assert_file_has("conf.toml", key);
    }
}

/// A setup that runs `gg`'s `script`, then deletes `old.bin`, then does `more`; and `old.bin`, which is no text.
fn deletes_after(script: &str, more: &[Value]) -> Project {
    let mut actions = vec![
        json!({"run": "gg/out", "what": "make new.bin from old.bin"}),
        json!({"delete": "old.bin", "what": "delete old.bin"}),
    ];
    actions.extend_from_slice(more);
    let setup =
        json!({"title": "Acme", "when": {"files": ["old.bin"], "not": {"files": ["new.bin"]}}, "actions": actions});
    let p = Project::new();
    p.pack(&Pack::new("acme").tool("gg", forge_tests::gg::gg_out(script, None)).setup("move", setup));
    std::fs::write(p.path("old.bin"), OLD).expect("test setup");
    p.commit("init");
    p
}

/// Bytes that are no text.
const OLD: &[u8] = b"\xff\x00old";

#[test]
fn s05_74_c_a_file_is_deleted_after_the_command_before_it_read_it_and_need_not_be_text() {
    let p = deletes_after("cp old.bin new.bin", &[]);

    let run = p.forge(["apply", "--yes"]);

    run.success();
    assert_eq!(std::fs::read(p.path("new.bin")).expect("new.bin"), OLD);
    p.assert_absent("old.bin");
    let out = run.output();
    let line = out.lines().find(|l| l.contains("to commit")).unwrap_or_else(|| panic!("no `to commit` line\n{out}"));
    assert!(line.contains("old.bin"), "{line}");
}

#[test]
fn s05_74_d_a_file_the_command_before_it_deleted_already_is_deleted() {
    let p = deletes_after("mv old.bin new.bin", &[]);

    p.forge(["apply", "--yes"]).success();

    p.assert_absent("old.bin").assert_exists("new.bin");
}

#[test]
fn s05_74_e_a_file_an_action_deletes_is_not_written_by_one_after_it() {
    let named = json!({"lines": {"file": "old.bin", "add": "line"}, "what": "write old.bin"});
    let p = deletes_after("cp old.bin new.bin", &[named]);

    let run = p.forge(["apply", "--yes"]);

    run.stderr_has("old.bin is deleted by an action before");
    p.assert_exists("old.bin").assert_absent("new.bin");
}

#[test]
fn s05_75_c_a_deleted_file_is_put_back_when_an_action_after_it_fails() {
    let p = deletes_after("test -e old.bin && cp old.bin new.bin", &[json!({"run": "gg/out", "what": "run gg again"})]);

    let run = p.forge(["apply", "--yes"]);

    run.exit(1).stderr_has("forge: Acme: run gg again (");
    assert_eq!(std::fs::read(p.path("old.bin")).expect("old.bin"), OLD);
}

#[test]
fn s05_74_f_buns_binary_lock_becomes_the_text_one_with_the_same_versions() {
    let p = Project::new();
    p.file(".gitignore", "node_modules\n").file("tsconfig.json", "{}\n").file("src/a.ts", "export const a = 1;\n");
    p.file("bunfig.toml", "[install]\nsaveTextLockfile = false\n");
    p.file("package.json", "{\"name\": \"web\", \"devDependencies\": {\"typescript\": \"5.9.2\"}}\n");
    p.install_npm_tools();
    p.assert_exists("bun.lockb").assert_absent("bun.lock");
    p.prepend_path(pinned("bun").parent().expect("a directory")).commit("init");

    let run = p.forge(["apply", "--yes"]);

    assert!(!run.output().contains("cannot read"), "{run:?}");
    p.assert_file_has("bun.lock", "typescript@5.9.2").assert_absent("bun.lockb");
}

#[test]
fn s05_75_a_failing_action_puts_back_every_file_of_its_setup() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .role(ANY_FILE, any_file_role())
            .setup(
                "broken",
                json!({"title": "Acme", "actions": [
                    gitignore("out/"),
                    {"create": "blocker/conf.txt", "from": "conf.txt", "what": "create blocker/conf.txt",
                     "failed": "remove the file blocker"},
                ]}),
            )
            .file("setups/broken/conf.txt", "conf\n"),
    );
    p.file("blocker", "a file where a directory is needed\n").commit("init");

    let run = p.forge(["apply", "--yes"]);

    run.exit(1).stderr_has("forge: Acme: remove the file blocker (").stderr_lacks("up to date");
    p.assert_absent(".gitignore");
    // with nothing else to write, it is all there is to say
    p.forge(["apply", "--yes"]).exit(1).stderr_has("remove the file blocker (").stderr_lacks("up to date");
}

#[test]
fn s05_75_b_the_failure_says_what_the_action_that_failed_says() {
    let p = Project::new();
    let failing = json!({"title": "Acme", "actions": [
        {"create": "conf.txt", "what": "create conf.txt", "failed": "free conf.txt"},
        {"run": "gg/fail", "what": "run gg", "failed": "run gg by hand"},
    ]});
    let tool = forge_tests::gg::gg_op("fail", "printf 'half' > lock.bin; exit 3", None);
    let locks = json!({"managers": {"npm": {"ecosystem": "npm", "says": "Use npm.", "manifest": "package.json", "locks": [{"file": "lock.bin", "read": {"lines": "^(?P<name>[^ ]+) (?P<version>[^ ]+)$"}}]}}});
    p.pack(
        &Pack::new("acme")
            .tool("gg", tool)
            .ecosystem(locks)
            .setup("broken", failing)
            .file("setups/broken/conf.txt", "conf\n"),
    );
    // a lock that is no text is put back as it was too
    let lock: &[u8] = b"\xff\x00lock";
    std::fs::write(p.path("lock.bin"), lock).expect("test setup");
    p.commit("init");

    let run = p.forge(["apply", "--yes"]);

    run.stderr_has("forge: Acme: run gg by hand (");
    p.assert_absent("conf.txt");
    assert_eq!(std::fs::read(p.path("lock.bin")).expect("lock.bin"), lock);
}

#[test]
fn s05_76_files_an_accepted_setup_changed_are_to_commit_and_never_recorded() {
    let p = ignore_project();

    let run = p.forge(["apply", "--yes"]);

    run.success();
    let out = run.output();
    let line = out.lines().find(|l| l.contains("to commit")).unwrap_or_else(|| panic!("no `to commit` line\n{out}"));
    assert!(line.contains(".gitignore"), "{line}");
    p.assert_file_lacks("forge.lock", ".gitignore");
}

#[test]
fn s05_77_a_declined_setup_is_not_proposed_while_the_decision_stands() {
    let p = ignore_project();
    p.forge_yaml(json!({"decisions": {"acme/ignore-build": {"off": "declined at forge apply"}}}));

    let open = setups_json(&p);
    p.apply();

    assert!(!open.contains("acme/ignore-build"), "{open}");
    p.assert_absent(".gitignore");
}

#[test]
fn s05_78_what_an_accepted_setup_changed_is_the_projects() {
    let p = ignore_project();
    p.apply();
    p.file(".gitignore", &format!("{}mine/\n", p.read(".gitignore")));

    let diff = p.forge(["diff"]);
    diff.success().stdout_lacks(".gitignore");
    p.forge(["remove", "--yes"]).success();

    p.assert_file_has(".gitignore", "build/").assert_file_has(".gitignore", "mine/");
}

#[test]
fn s05_79_an_accepted_setup_is_proposed_again_only_when_it_has_something_to_do() {
    let p = ignore_project();
    p.apply();
    let done = setups_json(&p);

    p.file(".gitignore", "");
    let again = setups_json(&p);

    assert!(!done.contains("acme/ignore-build"), "{done}");
    assert!(again.contains("acme/ignore-build"), "{again}");
}

#[test]
fn s05_80_a_setup_that_changes_the_facts_makes_apply_plan_again() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .setup("flag", json!({"title": "Flag", "actions": [{"create": "flag.toml", "what": "create flag.toml"}]}))
            .file("setups/flag/flag.toml", "on = true\n"),
    )
    .pack(
        &Pack::new("flagged")
            .when(json!({"files": ["flag.toml"]}))
            .norm("Flagged is here.")
            .role(ANY_FILE, any_file_role())
            .setup("ignore", ignore_setup("Flagged", "flagged/")),
    );
    p.commit("init");

    p.apply();

    p.assert_exists("flag.toml");
    p.assert_file_has(".claude/rules/forge-flagged.md", "Flagged is here.");
    p.assert_file_has(".gitignore", "flagged/");
}

#[test]
fn s05_81_a_an_edit_adds_only_what_the_file_lacks_and_keeps_its_formatting() {
    let p = Project::new();
    p.pack(&Pack::new("acme").setup(
        "conf",
        json!({"title": "Conf", "actions": [
            {"set": {"conf.toml": {"acme.level": "low", "acme.extra": "added"}}, "what": "set acme"},
        ]}),
    ));
    p.file("conf.toml", "# the project's own\n[acme]\nlevel   =   \"high\"   # mine\n").commit("init");

    p.apply();

    p.assert_file_has("conf.toml", "# the project's own\n[acme]\nlevel   =   \"high\"   # mine\n")
        .assert_file_has("conf.toml", "extra = \"added\"")
        .assert_file_lacks("conf.toml", "\"low\"");
}

#[test]
fn s05_110_a_the_tables_on_the_way_are_made_and_an_inline_table_is_a_table() {
    let p = Project::new();
    p.pack(&Pack::new("acme").setup(
        "conf",
        json!({"title": "Conf", "actions": [
            {"set": {"conf.toml": {"tool.\"acme.lint\".extra": "added"}}, "what": "set lint"},
            {"set": {"conf.toml": {"inline.extra": "added"}}, "what": "set inline"},
        ]}),
    ));
    p.file("conf.toml", "inline = { level = \"high\" }\n").commit("init");

    p.apply();

    p.assert_file_has("conf.toml", "[tool.\"acme.lint\"]\nextra = \"added\"")
        .assert_file_has("conf.toml", "extra = \"added\" }")
        .assert_file_lacks("conf.toml", "[tool.acme.lint]")
        .assert_file_lacks("conf.toml", "[inline]");
}

#[test]
fn s05_110_b_an_ini_value_goes_into_its_section_and_a_key_value_line_before_the_first() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .setup(
                "conf",
                json!({"title": "Conf", "actions": [
                    {"set": {"conf.ini": {"acme.level": "low", "acme.extra": "added"}}, "what": "set acme"},
                    {"set": {"top.conf": {"age": 7, "kind": "new"}}, "what": "set the top"},
                ]}),
            )
            .data("config-formats", json!({"top.conf": "kv-lines"})),
    );
    p.file("conf.ini", "[acme]  # ours\r\nlevel = high\r\n\r\n[other]\r\na = 1\r\n");
    p.file("top.conf", "always-auth\nage=30\n\n[scope]\na = 1\n").commit("init");

    p.apply();

    p.assert_file_eq("conf.ini", "[acme]  # ours\r\nlevel = high\r\nextra = added\r\n\r\n[other]\r\na = 1\r\n");
    p.assert_file_eq("top.conf", "always-auth\nage=30\nkind = new\n\n[scope]\na = 1\n");
}

#[test]
fn s05_110_c_a_key_with_a_dot_in_it_is_quoted_in_a_path() {
    let p = Project::new();
    p.pack(&Pack::new("acme").setup(
        "conf",
        json!({"title": "Conf", "actions": [
            {"set": {"conf.json": {"paths.src/main": "x"}}, "what": "set path"},
            {"set": {"conf.json": {"dotted.\"a.b\"": "y"}}, "what": "set dotted"},
        ]}),
    ));
    p.file("conf.json", "{}\n").commit("init");

    p.apply();

    let conf: serde_json::Value = serde_json::from_str(&p.read("conf.json")).expect("JSON");
    assert_eq!(conf, json!({"paths": {"src/main": "x"}, "dotted": {"a.b": "y"}}), "{conf}");
}

#[test]
fn s05_81_b_a_path_that_holds_something_is_left_as_it_is_and_no_map_is_completed() {
    let p = Project::new();
    p.pack(&Pack::new("acme").setup(
        "conf",
        json!({"title": "Conf", "actions": [
            {"set": {"conf.json": {"engines": {"manager": {"name": "npm"}}}}, "what": "set the JSON engines"},
            {"set": {"conf.toml": {"engines": {"manager": "npm"}}}, "what": "set the TOML engines"},
        ]}),
    ));
    let (json, toml) = ("{\"engines\": {\"runtime\": \"node\"}}\n", "[engines]\nruntime = \"node\"\n");
    p.file("conf.json", json).file("conf.toml", toml).commit("init");

    let open = setups_json(&p);
    p.apply();

    assert!(!open.contains("acme/conf"), "{open}");
    p.assert_file_eq("conf.json", json).assert_file_eq("conf.toml", toml);
}

/// A Python project of pack `acme`, whose setup `add-ruff` needs ruff as a development dependency and, after it,
/// sets `ok` in `conf.toml`; `pyproject` is the project's own.
fn add_ruff_project(pyproject: &str) -> Project {
    let p = Project::new();
    let setup = json!({
        "title": "ruff",
        "adds_to": {"pypi": "dev"},
        "actions": [
            {"add": "ruff", "what": "add ruff"},
            {"set": {"conf.toml": {"acme.ok": true}}, "what": "set ok"}
        ]
    });
    p.pack(&Pack::new("acme").setup("add-ruff", setup));
    p.file("pyproject.toml", pyproject).commit("init");
    p
}

#[test]
fn s05_82_a_setup_waits_for_the_packages_the_project_does_not_declare_and_forge_installs_none() {
    let p = add_ruff_project(PYPROJECT);

    p.forge(["apply", "--yes"])
        .success()
        .stderr_has("acme/add-ruff: waiting for development dependencies: ruff>=")
        .stderr_has(
            "add them where this project keeps its development dependencies, install them, then run claude-forge apply",
        );

    p.assert_file_eq("pyproject.toml", PYPROJECT).assert_absent("conf.toml");
    let status = p.status_text();
    assert!(status.contains("acme/add-ruff: waiting for development dependencies"), "{status}");

    // a ruff Forge covers: below its span the setup, which adds ruff, is set aside (06.158)
    p.file("pyproject.toml", &format!("{PYPROJECT}\n[dependency-groups]\ndev = [\"ruff>=0.6\"]\n"));
    p.apply();

    p.assert_file_has("conf.toml", "ok = true");
}

#[test]
fn s05_83_a_add_a_tool_needs_its_package_at_the_oldest_driven_release() {
    let p = add_ruff_project(PYPROJECT);
    let tool = bundled_tool("ruff");
    let oldest = tool["releases"]["covers"].as_str().unwrap_or("?");

    let status = p.status_text();
    assert!(status.contains(&format!("waiting for development dependencies: ruff>={oldest}")), "{status}");
}

#[test]
fn s05_84_a_setup_that_adds_a_package_says_to_which_dependencies() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .setup("add-ruff", json!({"title": "ruff", "actions": [{"add": "ruff", "what": "add ruff"}]})),
    );

    p.forge(["status"])
        .exit(2)
        .stderr_has("a setup that adds a package says to which dependencies, `adds_to: {<ecosystem>: dev}`");
}

#[test]
fn s05_85_a_created_file_never_overwrites_one() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .setup("conf", json!({"title": "Conf", "actions": [{"create": "conf.txt", "what": "create conf.txt"}]}))
            .file("setups/conf/conf.txt", "from the setup\n"),
    );
    p.file("conf.txt", "the project's own\n").commit("init");

    let open = setups_json(&p);
    p.apply();

    assert!(!open.contains("acme/conf"), "{open}");
    p.assert_file_eq("conf.txt", "the project's own\n");
}

#[test]
fn s05_86_a_run_has_nothing_to_do_where_its_condition_finds_the_file() {
    let p = uv_project("");
    p.pack(&Pack::new("acme").setup(
        "lock",
        json!({"title": "Lock", "actions": [{
            "when": {"not": {"files": ["uv.lock"], "on_disk": true}},
            "run": "uv/lock",
            "what": "create uv.lock",
        }]}),
    ));

    let without = setups_json(&p);
    p.file("uv.lock", "version = 1\n");
    let with = setups_json(&p);

    assert!(without.contains("acme/lock"), "{without}");
    assert!(!with.contains("acme/lock"), "{with}");
}

#[test]
fn s05_85_b_the_text_a_setup_writes_may_have_another_name_than_its_file() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .setup(
                "attributes",
                json!({"title": "Attributes", "actions": [
                    {"create": ".acmeattributes", "from": "attributes.txt", "what": "create .acmeattributes"},
                ]}),
            )
            .file("setups/attributes/attributes.txt", "* text\n"),
    );
    p.commit("init");

    p.apply();

    p.assert_file_eq(".acmeattributes", "* text\n").assert_absent("attributes.txt");
}

#[test]
fn s05_87_an_include_setup_adds_the_include_to_the_tools_config() {
    let p = ruff_project("line-length = 100\n");

    let open = setups_json(&p);
    p.apply();

    assert!(open.contains(RUFF_INCLUDE), "{open}");
    p.assert_file_has("ruff.toml", ".forge/tools/").assert_file_has("ruff.toml", "line-length = 100");
}

#[test]
fn s05_87_b_an_include_forge_cannot_write_is_said_once_however_many_rounds_apply_takes() {
    // ruff.toml does not parse: the include is the person's to add; the setups apply accepts plan again (05.80)
    let p = ruff_project("line-length = \n");

    let run = p.forge(["apply", "--yes"]);

    let said = run.output().matches("add ruff's include by hand").count();
    assert_eq!(said, 1, "{run:?}");
}

#[test]
fn s05_88_an_include_the_config_leaves_no_place_for_is_reported_with_the_change_to_make() {
    // ruff reads one `extend`, and the project's is taken
    let own = "extend = \"base.toml\"\n";
    let p = ruff_project(own);
    p.file("base.toml", "line-length = 100\n").commit("base");

    let open = setups_json(&p);
    let run = p.forge(["apply", "--yes"]);

    assert!(!open.contains(RUFF_INCLUDE), "{open}");
    run.stderr_has("forge: ruff.toml: add ruff's include by hand: extend = \"base.toml\" (Forge's settings need extend = \"./.forge/tools/ruff.settings.toml\"");
    p.assert_file_eq("ruff.toml", own);
}

#[test]
fn s05_89_remove_takes_out_the_include_line_and_nothing_else() {
    let p = ruff_project("line-length = 100\n");
    p.apply();
    p.assert_file_has("ruff.toml", ".forge/tools/");

    p.forge(["remove", "--yes"]).success();

    p.assert_file_lacks("ruff.toml", ".forge/tools/").assert_file_has("ruff.toml", "line-length = 100");
}

#[test]
fn s05_90_a_declined_include_setup_leaves_the_audit_unsatisfied_with_a_config_note() {
    let p = ruff_project("line-length = 100\n");
    p.forge_yaml(json!({"decisions": {RUFF_INCLUDE: {"off": "we keep our own ruff settings"}}}));
    p.apply();

    let report = p.status_json();

    assert!(report["audits"].to_string().contains("unsatisfied"), "{report:#}");
    let notes = report["notes"].as_array().cloned().unwrap_or_default();
    assert!(notes.iter().any(|n| n["kind"] == "config" && n.to_string().contains(RUFF_INCLUDE)), "{report:#}");
}

#[test]
fn s05_90_b_an_include_setup_its_pack_declines_is_never_proposed() {
    // 07.10: the include setup of `python`'s ruff is decided by `python`'s entry, though a Django rule needs it.
    let p = Project::new();
    p.file(
        "pyproject.toml",
        "[project]\nname = \"shop\"\nversion = \"0.1.0\"\ndependencies = [\"django>=4\"]\n\n[dependency-groups]\ndev = [\"ruff>=0.6\"]\n",
    )
    .file("ruff.toml", "line-length = 100\n")
    .file("app.py", "x = 1\n")
    .commit("init");
    p.forge_yaml(json!({"decisions": {"python": {"off": "legacy"}, "python/django": "project"}}));
    p.apply();

    assert_eq!(p.read("ruff.toml"), "line-length = 100\n", "the declined include was written");
    let report = p.status_json();
    let notes = report["notes"].as_array().cloned().unwrap_or_default();
    assert!(notes.iter().any(|n| n["kind"] == "config" && n.to_string().contains(RUFF_INCLUDE)), "{report:#}");
}

#[test]
fn s05_91_setups_never_run_in_hooks() {
    let p = Project::new();
    let mut setup = ignore_setup("Acme", "build/");
    setup["when"] = json!({"files": ["late.txt"]});
    p.pack(&Pack::new("acme").role(ANY_FILE, any_file_role()).setup("ignore-build", setup));
    p.file("app.txt", "x\n").commit("init");
    p.apply(); // nothing open yet: late.txt does not exist
    let s = p.session();

    s.session_start("startup");
    s.prompt("add late.txt");
    s.write_through("late.txt", "y\n");
    s.stop();

    p.assert_absent(".gitignore");
}

#[test]
fn s05_92_a_yaml_value_goes_in_each_item_of_a_list_or_at_its_path() {
    let p = Project::new();
    p.pack(&Pack::new("acme").setup(
        "yaml",
        json!({"title": "YAML", "actions": [
            {"set": {"jobs.yaml": {"jobs.*.timeout": 10}}, "what": "give each job a timeout"},
            {"set": {"new.yaml": {"version": 2}}, "what": "set new.yaml's version"},
            {"set": {"deep.yaml": {"a.b": 1, "a.c": 2}}, "what": "set deep.yaml"},
        ]}),
    ));
    p.file("jobs.yaml", "jobs:\n  - name: a\n  - name: b\n    timeout: 99\n");
    p.file("deep.yaml", "a:\n  c: 3\n").commit("init");

    p.apply();

    let jobs = p.read("jobs.yaml");
    assert!(jobs.contains("timeout: 10") && jobs.contains("timeout: 99"), "{jobs}");
    assert_eq!(jobs.matches("timeout").count(), 2, "{jobs}");
    p.assert_file_has("new.yaml", "version: 2");
    p.assert_file_eq("deep.yaml", "a:\n  c: 3\n  b: 1\n");
}

#[test]
fn s05_92_b_a_yaml_list_item_with_nested_lists_and_block_text_gets_the_key_once_in_the_item() {
    let p = Project::new();
    p.pack(&Pack::new("acme").setup(
        "yaml",
        json!({"title": "YAML", "actions": [
            {"set": {"deps.yaml": {"updates.*.cooldown": 7}}, "what": "give each update a cooldown"},
        ]}),
    ));
    // the shape of a dependabot file: items holding lists, a block scalar, comments, an indentless list
    let text = "version: 2\nupdates:\n- package-ecosystem: pip\n  ignore:\n    - dependency-name: a\n    - dependency-name: b\n  note: |\n    two\n    lines\n\n  # trailing comment\n- package-ecosystem: npm\n  labels: [x, y]\nafter: 1\n";
    p.file("deps.yaml", text).commit("init");

    p.apply();

    let out = p.read("deps.yaml");
    // once in each item, after the item's last line, at its keys' column; the nested list and text untouched
    assert_eq!(out.matches("cooldown: 7").count(), 2, "{out}");
    assert!(
        out.contains("    - dependency-name: a\n    - dependency-name: b\n  note: |\n    two\n    lines\n"),
        "{out}"
    );
    let pip = &out[..out.find("- package-ecosystem: npm").expect("npm item")];
    assert!(pip.rfind("\n  cooldown: 7\n") > pip.find("    lines\n"), "{out}");
    assert!(out.ends_with("- package-ecosystem: npm\n  labels: [x, y]\n  cooldown: 7\nafter: 1\n"), "{out}");
}

#[test]
fn s05_93_lines_for_each_file_of_a_role_go_in_one_file_each() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .role("acme-mains", json!({"description": "The main files.", "files": ["**/main.txt"]}))
            .setup(
                "per-dir",
                json!({"title": "Per dir", "actions": [{"lines": {
                    "each": "@acme-mains", "file": ["{dir}.acmeignore", "{dir}.lastignore"],
                    "header": "# test", "add": "cache/"}, "what": "ignore cache/ beside each main"}]}),
            ),
    );
    p.file("a/main.txt", "x\n").file("a/.acmeignore", "old/\n").file("b/main.txt", "x\n").commit("init");

    p.apply();

    p.assert_file_has("a/.acmeignore", "old/").assert_file_has("a/.acmeignore", "cache/");
    p.assert_absent("a/.lastignore");
    p.assert_file_has("b/.lastignore", "cache/");
    p.assert_absent("b/.acmeignore");
}

#[test]
fn s05_93_c_lines_for_a_role_whose_files_are_in_a_member_go_in_the_roots_file() {
    let p = Project::new();
    p.pack(&units_pack());
    p.pack(
        &Pack::new("acme")
            .role("acme-made", json!({"description": "The generated files.", "files": ["**/*.made"]}))
            .setup(
                "marks",
                json!({"title": "Marks", "actions": [{"lines": {
                    "each": "@acme-made", "file": ".acmemarks", "add": ["*.made generated", "*.gen generated"],
                    "unless": "never"}, "what": "mark the generated files in {files}"}]}),
            ),
    );
    unit(&p, "web");
    p.file("web/one.made", "1\n").file("web/two.made", "2\n").commit("init");

    p.apply();

    // once, though the role has two files, and without a header, which the setup has none of
    p.assert_file_eq(".acmemarks", "*.made generated\n*.gen generated\n").assert_absent("web/.acmemarks");
}

#[test]
fn s05_93_d_a_file_an_unless_matches_is_left_alone() {
    let p = Project::new();
    p.pack(&Pack::new("acme").setup(
        "lines",
        json!({"title": "Lines", "actions": [
            {"lines": {"file": ["a.list", "b.list"], "add": "new", "unless": ["(?m)^all$", "(?m)^none$"]}, "what": "add new"},
        ]}),
    ));
    p.file("a.list", "all\n").commit("init");

    p.apply();

    p.assert_file_eq("a.list", "all\n").assert_absent("b.list");
}

#[test]
fn s05_93_b_generated_files_and_forges_own_are_marked_generated_by_the_first_apply() {
    // one apply marks the protobuf modules and Forge's own files linguist-generated; Forge's record is no project
    // file
    let p = Project::new();
    p.file("pyproject.toml", PYPROJECT);
    p.file("app/api_pb2.py", "# Generated by the protocol buffer compiler.  DO NOT EDIT!\n");
    p.file(".editorconfig", "root = true\n\n[*]\nmax_line_length = 20\n");
    p.file("README.md", "A line longer than twenty characters.\n");
    p.commit("init");

    p.apply();

    let attributes = p.read(".gitattributes");
    assert_eq!(attributes.lines().filter(|l| *l == "*_pb2.py linguist-generated").count(), 1, "{attributes}");
    for path in ["app/api_pb2.py", "forge.lock"] {
        let marked = p.git(["check-attr", "linguist-generated", "--", path]);
        assert!(!marked.contains("unspecified"), "{marked}");
    }
    p.apply();
    assert_eq!(p.read(".gitattributes"), attributes, "a second apply has nothing to add");

    // the project's line length judges its README, not Forge's record
    p.commit("forge");
    let judged = p.check_all().finding_paths("git/editorconfig");
    assert!(judged.contains(&"README.md".to_owned()) && !judged.iter().any(|f| f == "forge.lock"), "{judged:?}");
}

#[test]
fn s05_67_f_a_setup_open_in_a_unit_and_one_under_it_is_proposed_in_the_top_one_first() {
    // no gg.toml anywhere: the setup is open at the root and in web/; the root's is proposed, then web/ is judged
    // again from what it wrote and, reading the root's gg.toml from above, needs none of its own
    let p = gg_units();
    p.commit("init");

    p.apply();

    assert_eq!(p.read("gg.toml"), "forge = true\n");
    p.assert_absent("web/gg.toml");
}

#[test]
fn s05_67_e_a_setups_run_atoms_are_judged_on_this_machine() {
    // uv's environment setup holds where the lock has no environment here; the type check needs one (03)
    let p = Project::new();
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0\"\nrequires-python = \">=3.12\"\ndependencies = []\n\n[dependency-groups]\ndev = [\"ty\"]\n\n[tool.uv]\nexclude-newer = \"7 days\"\nrequired-version = \">=0.9.17\"\n",
    );
    p.file("example.py", "x: int = \"one\"\n");
    p.uv(["lock", "--quiet"]).run().success();
    p.commit("init");

    let before = p.status_json();
    let unchecked = p.check_all();
    p.apply();
    let after = p.status_json();
    let checked = p.check_all();

    assert!(before["setups"].to_string().contains("python/uv/environment"), "{:#}", before["setups"]);
    assert!(before["not_applicable"].to_string().contains("python/typecheck"), "{:#}", before["not_applicable"]);
    unchecked.no_finding("python/typecheck");
    assert!(p.root().join(".venv/pyvenv.cfg").exists(), "apply made the environment");
    assert!(!after["setups"].to_string().contains("python/uv/environment"), "{:#}", after["setups"]);
    checked.has_finding_at("python/typecheck", "example.py");
}

#[test]
fn s05_67_h_a_lock_git_ignores_is_not_created_again() {
    let p = Project::new();
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0\"\nrequires-python = \">=3.12\"\ndependencies = []\n\n[tool.uv]\nexclude-newer = \"7 days\"\nrequired-version = \">=0.9.17\"\n",
    );
    p.file(".gitignore", "uv.lock\n").commit("init");
    let creates = || p.status_json()["setups"].to_string().contains("create uv.lock");

    assert!(creates(), "there is no lock on this machine: {:#}", p.status_json()["setups"]);
    p.file("uv.lock", "version = 1\n");
    assert!(!creates(), "there is one, which git ignores");
}

#[test]
fn s05_67_i_buns_text_lock_is_made_only_where_there_is_none_even_ignored() {
    let p = Project::new();
    p.file("package.json", "{\"name\": \"web\"}\n").file("bun.lockb", "binary\n").file(".gitignore", "bun.lock\n");
    p.file("tsconfig.json", "{}\n").file("a.ts", "export const a = 1;\n").commit("init");
    let open = || setups_json(&p).contains("typescript/bun/text-lock");

    assert!(open(), "there is only the binary lock: {}", setups_json(&p));
    p.file("bun.lock", "{\"lockfileVersion\": 1, \"workspaces\": {}, \"packages\": {}}\n");
    assert!(!open(), "there is one, which git ignores: {}", setups_json(&p));
}

#[test]
fn s05_83_b_a_setup_recommends_a_type_checker_from_the_most_specific_pack_and_declaring_one_closes_them() {
    let p = Project::new();
    p.file("pyproject.toml", "[project]\nname = \"app\"\nversion = \"0\"\ndependencies = [\"django\"]\n");
    p.file("manage.py", "import django\n");
    p.commit("init");

    let none = p.status_json();
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0\"\ndependencies = [\"django\"]\n\n[dependency-groups]\ndev = [\"ty\"]\n",
    );
    let declared = p.status_json();

    let text = none.to_string();
    let (django, python) = (text.find("python/django/type-checker"), text.find("python/type-checker"));
    assert!(django.is_some() && python.is_some() && django < python, "both, Django's first: {:#}", none["setups"]);
    assert!(text.contains("django-stubs"), "{:#}", none["setups"]);
    assert!(!declared.to_string().contains("type-checker"), "{:#}", declared["setups"]);
}

#[test]
fn s05_67_b_a_setup_extension_reads_which_packs_are_active_together() {
    // the Compose stack runs PostgreSQL; the Python code talks to it (python/postgres active), the TypeScript code
    // does not: Testcontainers is offered to the Python tests alone (the docker/compose pack's setups)
    let p = Project::new();
    p.file("compose.yaml", "services:\n  db:\n    image: postgres:17\n");
    p.file(
        "pyproject.toml",
        "[project]\nname = \"shop\"\nversion = \"0.1.0\"\ndependencies = [\"psycopg2>=2.9\"]\n\n[dependency-groups]\ndev = [\"pytest>=8.3\"]\n",
    );
    p.file("tests/test_orders.py", "def test_count():\n    assert True\n");
    p.file(
        "package.json",
        "{\n  \"name\": \"web\",\n  \"devDependencies\": {\"typescript\": \"^5.9.2\", \"vitest\": \"^3.2.4\"}\n}\n",
    );
    p.file("src/sum.test.ts", "import { expect, it } from \"vitest\";\n\nit(\"adds\", () => expect(1 + 1).toBe(2));\n");
    p.commit("init");

    let status = p.status_text();

    assert!(
        status.contains("docker/compose/python-testcontainers: waiting for test dependencies: testcontainers"),
        "{status}"
    );
    assert!(!status.contains("docker/compose/typescript-testcontainers: "), "{status}");
}

#[test]
fn s05_82_b_pytest_s_setup_waits_for_its_plugins_then_writes_their_settings() {
    let p = Project::new();
    let pyproject =
        "[project]\nname = \"shop\"\nversion = \"0.1.0\"\n\n[dependency-groups]\ntest = [\"pytest>=8.3\"]\n";
    p.file("pyproject.toml", pyproject);
    p.file("tests/test_orders.py", "def test_count():\n    assert True\n").commit("init");

    let status = p.status_text();
    assert!(
        status.contains(
            "python/pytest/setup: waiting for test dependencies: pytest-socket>=0.7, pytest-randomly>=3.15, pytest-timeout>=2.3"
        ),
        "{status}"
    );
    p.apply();
    p.assert_file_eq("pyproject.toml", pyproject);

    let declared = pyproject.replace(
        "\"pytest>=8.3\"",
        "\"pytest>=8.3\", \"pytest-socket>=0.7\", \"pytest-randomly>=3.15\", \"pytest-timeout>=2.3\"",
    );
    p.file("pyproject.toml", &declared);
    p.apply();

    p.assert_file_has("pyproject.toml", "--disable-socket").assert_file_has("pyproject.toml", "timeout = 120");
}

/// What `forge status` says of the open setup `id`: its question.
fn question(p: &Project, id: &str) -> String {
    let status = p.status_json();
    let open = status["setups"]["open"].as_array().into_iter().flatten().find(|s| s["id"] == id);
    open.and_then(|s| s["why"].as_str()).unwrap_or_else(|| panic!("{id} is not open: {status:#}")).to_owned()
}

#[test]
fn s05_70_d_a_setup_written_in_code_says_why_of_each_setting_it_adds() {
    let packages = "\"pytest>=8.3\", \"pytest-socket>=0.7\", \"pytest-randomly>=3.15\", \"pytest-timeout>=2.3\"";
    let pytest = |settings: &str| {
        let p = Project::new();
        p.file(
            "pyproject.toml",
            &format!("[project]\nname = \"shop\"\nversion = \"0.1.0\"\n\n[dependency-groups]\ntest = [{packages}]\n{settings}"),
        );
        p.file("tests/test_orders.py", "def test_count():\n    assert True\n").commit("init");
        question(&p, "python/pytest/setup")
    };
    let all = pytest("");
    assert!(
        all.ends_with(
            "(a test then fails when it reaches the network; hangs; uses an unknown marker or setting; is marked xfail and passes)"
        ),
        "{all}"
    );
    // a setting the project has is not one the setup adds
    let timed = pytest("\n[tool.pytest.ini_options]\ntimeout = 10\n");
    assert!(timed.contains("reaches the network") && !timed.contains("hangs"), "{timed}");

    let p = Project::new();
    p.file(
        "package.json",
        "{\"name\": \"web\", \"jest\": {}, \"devDependencies\": {\"typescript\": \"^5.9.2\", \"jest\": \"^29.7.0\", \"nock\": \"^14.0.0\"}}\n",
    );
    p.file("src/sum.test.ts", "it(\"adds\", () => expect(1 + 1).toBe(2));\n").commit("init");
    let both = question(&p, "typescript/test-runner");
    // with msw, whose own way it is to refuse the network, the tests are only put in a random order
    p.file("package.json", &p.read("package.json").replace("\"nock\"", "\"msw\"")).commit("msw");
    let shuffled = question(&p, "typescript/test-runner");
    assert!(shuffled.ends_with("(a test then fails when it depends on the order the tests run in)"), "{shuffled}");
    assert!(
        both.ends_with(
            "(a test then fails when it reaches a host other than this machine; depends on the order the tests run in)"
        ),
        "{both}"
    );
}

/// The lines of `text` that do not end as Windows writes them.
fn bare_lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').filter(|l| !l.ends_with("\r\n")).collect()
}

#[test]
fn s05_81_e_a_setup_written_in_code_keeps_a_toml_files_line_endings() {
    let p = Project::new();
    let packages = "\"pytest>=8.3\", \"pytest-socket>=0.7\", \"pytest-randomly>=3.15\", \"pytest-timeout>=2.3\"";
    let pyproject = format!(
        "[project]\r\nname = \"shop\"\r\nversion = \"0.1.0\"\r\n\r\n[dependency-groups]\r\ntest = [{packages}]\r\n"
    );
    p.file("pyproject.toml", &pyproject);
    p.file("tests/test_orders.py", "def test_count():\n    assert True\n").commit("init");
    p.apply();
    let text = p.assert_file_has("pyproject.toml", "timeout = 120").read("pyproject.toml");
    assert_eq!(bare_lines(&text), Vec::<&str>::new(), "{text}");

    let p = Project::new();
    p.file(
        "package.json",
        "{\"name\": \"web\", \"devDependencies\": {\"typescript\": \"^5.9.2\", \"nock\": \"^14.0.0\"}}\n",
    );
    p.file(
        "bun.lock",
        "{\n  \"lockfileVersion\": 1,\n  \"workspaces\": {\"\": {\"name\": \"web\"}},\n  \"packages\": {}\n}\n",
    );
    p.file("sum.test.ts", "import { expect, it } from \"bun:test\";\n\nit(\"adds\", () => expect(1 + 1).toBe(2));\n");
    p.file("bunfig.toml", "[test]\r\ncoverage = false\r\n").commit("init");
    p.apply();
    let text = p.assert_file_has("bunfig.toml", "randomize = true").read("bunfig.toml");
    assert_eq!(bare_lines(&text), Vec::<&str>::new(), "{text}");
}

#[test]
fn s05_67_g_a_setup_adds_to_the_jest_configuration_whatever_else_has_its_keys_name() {
    // package.json has the key `jest` twice: the script and the configuration
    let p = Project::new();
    p.file(
        "package.json",
        "{\n  \"name\": \"web\",\n  \"wireit\": {\"jest\": {\"command\": \"jest\"}},\n  \"jest\": {\"testEnvironment\": \"node\"},\n  \"devDependencies\": {\"typescript\": \"^5.9.2\", \"jest\": \"^29.7.0\", \"nock\": \"^14.0.0\"}\n}\n",
    );
    p.file("src/sum.test.ts", "it(\"adds\", () => expect(1 + 1).toBe(2));\n");
    // the setup file is there, so the configuration loads it
    p.file("test/no-network.cjs", "require(\"nock\").disableNetConnect();\n").commit("init");

    p.apply();

    let package: Value = serde_json::from_str(&p.read("package.json")).expect("package.json is JSON");
    assert_eq!(package["jest"]["randomize"], true, "{package:#}");
    assert_eq!(package["jest"]["setupFilesAfterEnv"][0], "<rootDir>/test/no-network.cjs", "{package:#}");
    assert_eq!(package["wireit"]["jest"], json!({"command": "jest"}), "{package:#}");
    p.assert_file_eq("test/no-network.cjs", "require(\"nock\").disableNetConnect();\n");
}

/// The setup of typescript's test runners in a project declaring `packages`, whose test file `test` asks another host:
/// it waits for nock to be declared, then writes `written`, which refuses the host when `runner` runs the test (its
/// executable, given the project, and its arguments); and the rules that keep it hold on what it wrote, and on its loss.
fn refuses_the_network(
    packages: Value,
    test: (&str, &str),
    (runner, args): (impl Fn(&Project) -> PathBuf, &[&str]),
    written: &str,
) {
    let manifest = |packages: &Value| json!({"name": "web", "type": "module", "devDependencies": packages}).to_string();
    let p = Project::new();
    p.file(".gitignore", "node_modules\n").file("tsconfig.json", "{}\n").file(test.0, test.1);
    p.file("package.json", &manifest(&packages));
    p.file(
        "bun.lock",
        "{\n  \"lockfileVersion\": 1,\n  \"workspaces\": {\"\": {\"name\": \"web\"}},\n  \"packages\": {}\n}\n",
    );
    p.commit("init");

    // nothing is written before the project declares what the file imports
    let run = p.forge(["apply", "--yes"]);
    run.exit(1).stderr_has("typescript/test-runner: waiting for test dependencies: nock^14");
    // the setup installing from the lock is refused: its program is not here yet
    run.stderr_has("bun is not installed");
    p.assert_absent(written);

    p.file("package.json", &manifest(&forge_tests::merge(packages, json!({"nock": "14.0.10"}))));
    p.install_npm_tools();
    p.commit("nock").apply();

    let run = p.program(runner(&p)).args(args).run();
    let said = format!("{}{}", run.stdout, run.stderr);
    assert!(said.contains("nock/lib/intercept"), "the test reached another host: {said}");

    let guards = "typescript/no-network-setup,typescript/no-network-opt-out,typescript/vitest/setup-ratchet,typescript/jest/setup-ratchet,typescript/bun/test-setup-ratchet";
    p.git(["add", "-A"]);
    p.forge(["check", "--changed", "--rules", guards]).success();
    p.commit("network");
    p.file(written, &p.read(written).replace("nock.disableNetConnect();\n", ""));
    p.git(["add", "-A"]);
    p.forge(["check", "--changed", "--rules", guards]).exit(1).stdout_has("typescript/no-network-setup");
}

/// The pack `acme`, whose setup `runner` edits `runner.json` by the version of typing-extensions installed: `load`
/// before 4.13, `shuffle` from it.
fn runner_pack() -> Pack {
    let package = |range: &str| format!("pypi:typing-extensions {range}");
    let action = json!({"run": "forge/test-runners", "what": "set {files}", "with": {
        "network": {"package": "pypi:typing-extensions", "why": "asks"},
        "shuffle_why": "order",
        "runners": [{
            "rule": "acme/none",
            "edit": {"setup": "load", "shuffle": "shuffle"},
            "configs": ["runner.json"],
            "otherwise": "runner.json",
            "setup": {"file": "load.py", "template": "load.py", "as": "load.py"},
            "since": {"setup": package(">=4.12.0 <4.13.0"), "shuffle": package(">=4.13.0")},
        }],
    }});
    Pack::new("acme")
        .setup("runner", json!({"title": "Runner", "order": 50, "actions": [action]}))
        .file("setups/runner/load.py", "x = 1\n")
}

/// A project of [`runner_pack`] declaring typing-extensions at `range`.
fn runner_project(pack: &Pack, range: &str) -> Project {
    let p = Project::new();
    p.pack(pack);
    p.file(".gitignore", ".venv/\n").file("runner.json", "{}\n").file(
        "pyproject.toml",
        &format!(
            "[project]\nname = \"app\"\nversion = \"0\"\nrequires-python = \">=3.12\"\ndependencies = [\"typing-extensions{range}\"]\n"
        ),
    );
    p
}

/// typing-extensions 4.12.2 installed in the project's `.venv`.
fn install_old(p: &Project) {
    p.venv(".venv").uv(["pip", "install", "--quiet", "--python", ".venv", "typing-extensions==4.12.2"]).run().success();
}

#[track_caller]
fn assert_runner(p: &Project, expected: Value) {
    let written: Value = serde_json::from_str(&p.read("runner.json")).expect("JSON");
    assert_eq!(written, expected);
}

#[test]
fn s05_67_j_a_setup_is_given_the_version_installed_whatever_the_ecosystem() {
    let p = runner_project(&runner_pack(), ">=4.13");
    install_old(&p);

    p.commit("init").apply();

    // 4.12.2 is installed; the declaration alone says 4.13
    assert_runner(&p, json!({"load": ["load.py"]}));
}

#[test]
fn s05_74_g_a_setup_after_one_that_installs_is_given_the_version_it_installed() {
    let sync = json!({"title": "Sync", "order": 1, "actions": [{"run": "uv/sync", "what": "install"}]});
    let p = runner_project(&runner_pack().setup("sync", sync), ">=4.12");
    install_old(&p);
    p.uv(["lock", "--quiet", "--upgrade"]).run().success();

    p.commit("init").apply();

    assert_runner(&p, json!({"shuffle": true}));
}

/// A test asking another host, its `it` a global.
const ASKS: &str = "it(\"asks\", async () => {\n  await fetch(\"http://forge-test.invalid/\");\n});\n";

/// The executable `name` of the packages a project installed.
fn installed(name: &'static str) -> impl Fn(&Project) -> PathBuf {
    move |p| p.path(&format!("node_modules/.bin/{name}"))
}

#[test]
fn s05_85_b_the_test_runners_setup_writes_the_file_that_refuses_the_network_and_vitest_loads_it() {
    let test = format!("import {{ it }} from \"vitest\";\n\n{ASKS}");
    let vitest = (installed("vitest"), &["run"][..]);
    refuses_the_network(json!({"vitest": "5.0.4"}), ("src/ask.test.ts", &test), vitest, "test/no-network.ts");
}

#[test]
fn s05_85_c_the_test_runners_setup_writes_the_file_that_refuses_the_network_and_jest_loads_it() {
    let jest = (installed("jest"), &["--testMatch", "**/*.test.cjs"][..]);
    refuses_the_network(json!({"jest": "30.0.0"}), ("src/ask.test.cjs", ASKS), jest, "test/no-network.cjs");
}

#[test]
fn s05_85_d_the_test_runners_setup_writes_the_file_that_refuses_the_network_and_bun_loads_it() {
    let test = format!("import {{ it }} from \"bun:test\";\n\n{ASKS}");
    let bun = (|_: &Project| pinned("bun"), &["test"][..]);
    refuses_the_network(json!({}), ("src/ask.test.ts", &test), bun, "test/no-network.ts");
}

#[test]
fn s05_108_a_setup_action_that_fails_leaves_its_setup_out_with_a_note_saying_why() {
    // the pack code of typescript's test-runner setup reads Jest's configuration, which is no text here
    let jest = |config: &[u8]| {
        let p = ignore_project();
        p.file(
            "package.json",
            "{\"name\": \"web\", \"devDependencies\": {\"typescript\": \"^5.9.2\", \"jest\": \"^29.7.0\", \"nock\": \"^14.0.10\"}}\n",
        );
        p.file("src/sum.test.ts", "it(\"adds\", () => expect(1 + 1).toBe(2));\n");
        std::fs::write(p.path("jest.config.js"), config).expect("test setup");
        p.commit("jest");
        p.status_json()
    };
    let setups = |status: &Value| status["setups"].to_string();
    let read = jest(b"module.exports = {\n  testEnvironment: \"node\",\n};\n");
    let unread = jest(b"module.exports = {\n  testEnvironment: \"\xff\",\n};\n");

    assert!(setups(&read).contains("typescript/test-runner"), "{read:#}");
    assert!(!setups(&unread).contains("typescript/test-runner"), "{unread:#}");
    let notes = unread["notes"].as_array().cloned().unwrap_or_default();
    let said = |n: &Value| n["kind"] == "config" && n["text"].as_str().is_some_and(|t| t.contains("jest.config.js"));
    assert_eq!(notes.iter().filter(|n| said(n)).count(), 1, "{unread:#}");
    assert!(setups(&unread).contains("acme/ignore-build"), "the other setups are proposed: {unread:#}");
}
