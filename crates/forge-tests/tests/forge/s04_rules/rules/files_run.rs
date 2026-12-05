//! 04.56–04.77, 04.129–04.131: the `files` and `run` enforcements.

use forge_tests::{Pack, Project, Value, json};

use super::{base, push_enforce, rule_with, shell_run};
use crate::s02_packs::support::*;

/// A rule with one `files` enforcement and a `match` fixture case.
fn files_rule(description: &str, files: Value) -> Value {
    json!({
        "description": description,
        "enforce": [{"files": files}],
        "tests": {"match": [{"head": {"a.txt": "one\n"}, "files": {"a.txt": "two\n"}}]},
    })
}

/// A rule running `shell` (phase lint) as its `whole` action.
fn shell_rule(shell: &str) -> Value {
    rule_with("Runs a shell command.", shell_run(shell), "x\n")
}

// ----- files -----

#[test]
fn s04_56_a_files_enforcement_holds_exactly_one_form() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "two-forms",
        files_rule(
            "Two forms.",
            json!({"says": "{file}", "immutable": {"files": ["a.txt"]}, "forbidden": {"files": ["*.log"]}}),
        ),
    ));
    assert_rejected(&p, "acme/rules/two-forms.yaml", "/enforce/0/files");
}

#[test]
fn s04_57_compare_says_what_counts_as_a_change() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "frozen",
        files_rule(
            "The lock list stays as it is.",
            json!({"says": "{file} was {what}", "immutable": {"files": ["locked.txt"], "compare": {"skip": ["^version:"]}}}),
        ),
    ));
    p.file("locked.txt", "version: 1\nentry\n");
    base(&p);

    p.file("locked.txt", "version: 2\nentry\n").stage_all();
    check_changed(&p).no_finding("acme/frozen");

    p.file("locked.txt", "version: 2\nanother entry\n")
        .stage_all();
    check_changed(&p).has_finding_at("acme/frozen", "locked.txt");
}

#[test]
fn s04_58_a_pair_needs_a_changed_file_in_each_set() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "migrations",
        files_rule(
            "Models change with a migration.",
            json!({"says": "{file} changed without its migration", "pair": {
                "changed": {"files": ["**/models.txt"]},
                "needs": [{"files": ["**/migrations/*.txt"], "added": true}],
            }}),
        ),
    ));
    p.file("app/models.txt", "one\n")
        .file("app/migrations/0001.txt", "init\n");
    base(&p);

    p.file("app/models.txt", "two\n").stage_all();
    let run = check_changed(&p);
    assert_eq!(
        finding_messages(&run, "acme/migrations"),
        ["app/models.txt changed without its migration"]
    );

    p.file("app/migrations/0002.txt", "two\n").stage_all();
    check_changed(&p).no_finding("acme/migrations");
}

#[test]
fn s04_59_a_companion_is_the_first_existing_one_holding_the_line() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "tested",
        files_rule(
            "Each module has its test.",
            json!({"says": "{file} has no test file", "pair": {
                "changed": {"files": ["src/*.txt"]},
                "companion": {"first": ["{file}.test", "{dir}/shared.test"], "line": "^test ", "unmatched": "{file}'s test file tests nothing"},
            }}),
        ),
    ));
    p.file("src/a.txt", "a\n")
        .file("src/b.txt", "b\n")
        .file("src/c.txt", "c\n");
    // `first` templates take `{file}` (the repository path) and `{dir}`; the first existing companion counts
    p.file("src/b.txt.test", "notes only\n")
        .file("src/c.txt.test", "test c\n");
    base(&p);
    p.file("src/a.txt", "a2\n")
        .file("src/b.txt", "b2\n")
        .file("src/c.txt", "c2\n")
        .stage_all();

    let mut messages = finding_messages(&check_changed(&p), "acme/tested");
    messages.sort();
    assert_eq!(
        messages,
        [
            "src/a.txt has no test file",
            "src/b.txt's test file tests nothing"
        ]
    );
}

#[test]
fn s04_60_report_once_gives_one_finding_for_all() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "migrations",
        files_rule(
            "Models change with a migration.",
            json!({"says": "{files} changed without a migration", "pair": {
                "changed": {"files": ["**/models.txt"]},
                "needs": [{"files": ["**/migrations/*.txt"], "added": true}],
                "report": "once",
            }}),
        ),
    ));
    p.file("a/models.txt", "1\n").file("b/models.txt", "1\n");
    base(&p);
    p.file("a/models.txt", "2\n")
        .file("b/models.txt", "2\n")
        .stage_all();

    assert_eq!(check_changed(&p).findings_of("acme/migrations").len(), 1);
}

#[test]
fn s04_61_immutable_reports_modified_and_deleted_base_files() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule(
                "frozen",
                files_rule("Frozen files stay.", json!({"says": "{file} was {what}", "immutable": {"files": ["frozen/*"]}})),
            )
            .rule(
                "kept",
                files_rule(
                    "Frozen files are kept.",
                    json!({"says": "{file} was {what}", "immutable": {"files": ["frozen/*"], "changes": ["deleted"]}}),
                ),
            ),
    );
    p.file("frozen/a.txt", "a\n").file("frozen/b.txt", "b\n");
    base(&p);
    p.file("frozen/a.txt", "a2\n")
        .remove("frozen/b.txt")
        .file("frozen/new.txt", "n\n")
        .stage_all();

    let run = check_changed(&p);
    let mut messages = finding_messages(&run, "acme/frozen");
    messages.sort();
    assert_eq!(
        messages,
        ["frozen/a.txt was modified", "frozen/b.txt was deleted"]
    );
    assert_eq!(
        finding_messages(&run, "acme/kept"),
        ["frozen/b.txt was deleted"]
    );
}

#[test]
fn s04_62_forbidden_reports_each_changed_file_of_the_set() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule("no-logs", files_rule("No logs.", json!({"says": "{file} is a log", "forbidden": {"files": ["**/*.log"]}})))
            .rule(
                "no-new-dumps",
                files_rule(
                    "No new dumps.",
                    json!({"says": "{file} is a new dump", "forbidden": {"files": ["**/*.dump"], "added_only": true}}),
                ),
            ),
    );
    p.file("old.dump", "1\n");
    base(&p);
    p.file("run.log", "x\n")
        .file("old.dump", "2\n")
        .file("new.dump", "1\n")
        .stage_all();

    let run = check_changed(&p);
    assert_eq!(finding_paths(&run, "acme/no-logs"), ["run.log"]);
    assert_eq!(finding_paths(&run, "acme/no-new-dumps"), ["new.dump"]);

    // In the full report, each project file of the set.
    p.commit("all");
    assert_eq!(finding_paths(&check(&p), "acme/no-logs"), ["run.log"]);
}

#[test]
fn s04_63_related_files_name_what_a_file_declares() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "documented",
        files_rule(
            "Each new command is documented.",
            json!({"says": "{file} declares a command its docs do not name", "related": {
                "files": ["src/*.txt"],
                "names": {"first": [{"pattern": "^command (\\w+)"}], "new": true},
                "related": {"templates": ["docs/{stem}.md"]},
            }}),
        ),
    ));
    p.file("src/cli.txt", "command start\n")
        .file("docs/cli.md", "start: starts it\n");
    base(&p);

    p.file("src/cli.txt", "command start\ncommand stop\n")
        .stage_all();
    // without `mention`, a related file lacking names is one finding with no location (04.63)
    assert_eq!(
        finding_messages(&check_changed(&p), "acme/documented"),
        ["src/cli.txt declares a command its docs do not name"]
    );

    p.file("docs/cli.md", "start: starts it\nstop: stops it\n")
        .stage_all();
    check_changed(&p).no_finding("acme/documented");
}

#[test]
fn s04_64_data_placeholders_read_the_entry_the_fact_names() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .ecosystem(json!({
                "facts": {"acme.pm": {"description": "The acme package manager.", "otherwise": "none"}},
                "signals": {"acme.pm": [{"rank": 10, "value": "acme-tool", "when": {"files": ["acme.lock"]}}]},
            }))
            .data(
                "locks",
                json!({"acme-tool": {"files": ["acme.lock"], "default": "acme.lock", "manifest": "acme.toml", "command": "acme lock"}}),
            )
            .rule(
                "no-hand-lock",
                files_rule(
                    "The lock is written by its tool.",
                    json!({"says": "{file}: run {locks[acme.pm].command}", "forbidden": {"files": ["*.lock"]}}),
                ),
            ),
    );
    p.file("acme.lock", "1\n");
    base(&p);
    p.file("acme.lock", "2\n").stage_all();

    assert_eq!(
        finding_messages(&check_changed(&p), "acme/no-hand-lock"),
        ["acme.lock: run acme lock"]
    );
}

#[test]
fn s04_65_files_enforcements_share_phase_and_base_and_do_not_mix_forbidden() {
    let p = Project::new();
    let mut rule = files_rule(
        "Two phases.",
        json!({"says": "{file}", "immutable": {"files": ["a/*"]}}),
    );
    push_enforce(
        &mut rule,
        json!({"files": {"says": "{file}", "phase": "test", "immutable": {"files": ["b/*"]}}}),
    );
    p.pack(&Pack::new("acme").rule("mixed", rule));
    assert_rejected(&p, "acme/rules/mixed.yaml", "/enforce");

    let p = Project::new();
    let mut rule = files_rule(
        "Mixed forms.",
        json!({"says": "{file}", "immutable": {"files": ["a/*"]}}),
    );
    push_enforce(
        &mut rule,
        json!({"files": {"says": "{file}", "forbidden": {"files": ["*.log"]}}}),
    );
    p.pack(&Pack::new("acme").rule("mixed", rule));
    assert_rejected(&p, "acme/rules/mixed.yaml", "/enforce");
}

#[test]
fn s04_66_a_forbidden_path_is_placed_once_under_its_directory() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "no-build",
        files_rule(
            "No build output.",
            json!({"says": "{file} is build output", "forbidden": {"files": ["build/**"], "directories": true}}),
        ),
    ));
    p.file("README.md", "x\n");
    base(&p);
    p.file("build/a.txt", "a\n")
        .file("build/b.txt", "b\n")
        .stage_all();

    assert_eq!(
        finding_paths(&check_changed(&p), "acme/no-build"),
        ["build/"]
    );
}

// ----- run -----

#[test]
fn s04_67_a_run_enforcement_has_a_phase_and_a_whole_action() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("lint", shell_rule("printf 'a.txt:1 bad line\\n'; exit 1")));
    p.file("a.txt", "x\n");
    let run = check(&p);
    let finding = &run.findings_of("acme/lint")[0];
    assert_eq!(
        (finding["path"].clone(), finding["line"].clone()),
        (json!("a.txt"), json!(1))
    );
    assert_eq!(finding["message"], "bad line");

    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "lint",
        rule_with(
            "No whole.",
            json!({"run": {"phase": "lint", "files": {"shell": "true {files}"}}}),
            "x\n",
        ),
    ));
    assert_rejected(&p, "acme/rules/lint.yaml", "/enforce/0/run");
}

#[test]
fn s04_68_an_action_is_exactly_one_kind() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "lint",
        rule_with(
            "Two actions in one.",
            json!({"run": {"phase": "lint", "whole": {"shell": "true", "function": "lock-sync"}}}),
            "x\n",
        ),
    ));
    assert_rejected(&p, "acme/rules/lint.yaml", "/enforce/0/run/whole");
}

#[test]
fn s04_69_a_files_action_must_receive_files() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "lint",
        rule_with(
            "No files placeholder.",
            json!({"run": {"phase": "lint", "whole": {"shell": "true"}, "files": {"shell": "true"}}}),
            "x\n",
        ),
    ));
    assert_rejected(&p, "acme/rules/lint.yaml", "/enforce/0/run/files");
}

#[test]
fn s04_70_a_tool_operation_is_read_by_the_tools_reader() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "ruff",
        json!({
            "description": "ruff passes.",
            "scope": {"files": ["**/*.py"]},
            "enforce": [{"run": {"phase": "lint", "whole": {"tool": "ruff", "op": "lint"}}}],
            "tests": {"match": [{"files": {"a.py": "import os\n"}}]},
        }),
    ));
    p.file("a.py", "import os\n");

    let run = check(&p);
    let finding = run
        .findings_of("acme/ruff")
        .into_iter()
        .find(|f| f["code"] == "F401")
        .unwrap_or_else(|| panic!("no F401 of acme/ruff\n{run:?}"));
    assert_eq!(
        (finding["path"].clone(), finding["line"].clone()),
        (json!("a.py"), json!(1))
    );
}

#[test]
fn s04_71_an_extension_must_be_a_check_bound_in_a_composed_pack() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "ext",
        rule_with(
            "Unknown extension.",
            json!({"run": {"phase": "lint", "whole": {"extension": "no-such-check"}}}),
            "x\n",
        ),
    ));
    assert_rejected(&p, "acme/rules/ext.yaml", "/enforce/0/run/whole");
}

#[test]
fn s04_72_a_function_names_an_engine_function() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "fn",
        rule_with(
            "Unknown function.",
            json!({"run": {"phase": "lint", "whole": {"function": "make-coffee"}}}),
            "x\n",
        ),
    ));
    assert_rejected(&p, "acme/rules/fn.yaml", "/enforce/0/run/whole");
}

#[test]
fn s04_73_a_shell_runs_from_the_unit_with_quoted_placeholders() {
    // From the unit's directory, its paths made repository-relative.
    let p = Project::new();
    p.pack(&units_pack());
    let mut rule = shell_rule("printf 'unit.toml:1 in %s\\n' \"$(basename \"$PWD\")\"; exit 1");
    rule["when"] = json!({"files": ["unit.toml"]});
    p.pack(&Pack::new("acme").rule("where", rule));
    unit(&p, "svc");
    let run = check(&p);
    assert_eq!(finding_messages(&run, "acme/where"), ["in svc"]);
    assert_eq!(finding_paths(&run, "acme/where"), ["svc/unit.toml"]);

    // `{files}` is shell-quoted; `{setting.<key>}` is the pack's setting.
    let p = Project::new();
    p.forge_yaml("settings:\n  acme:\n    greeting: hello\n");
    p.pack(
        &Pack::new("acme")
            .field("settings", json!({"properties": {"greeting": {"type": "string"}}}))
            .rule(
                "seen",
                json!({
                    "description": "Sees its files.",
                    "scope": {"files": ["**/*.txt"]},
                    "enforce": [{"run": {"phase": "lint", "whole": {"shell": "true"}, "files": {"shell":
                        "for f in {files}; do printf '%s:1 %s\\n' \"$f\" {setting.greeting}; done; exit 1"}}}],
                    "tests": {"match": [{"files": {"a.txt": "x\n"}}]},
                }),
            ),
    );
    p.file("README.md", "x\n");
    base(&p);
    p.file("a b.txt", "x\n").stage_all();
    let run = check_changed(&p);
    assert_eq!(finding_paths(&run, "acme/seen"), ["a b.txt"]);
    assert_eq!(finding_messages(&run, "acme/seen"), ["hello"]);
}

#[test]
fn s04_74_shell_output_is_read_as_located_lines() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "lint",
        shell_rule("printf 'a.txt:3:5 first\\n  more detail\\nb.txt:1 second\\n'; exit 1"),
    ));
    p.file("a.txt", "1\n2\n3\n").file("b.txt", "1\n");

    let run = check(&p);
    let findings = run.findings_of("acme/lint");
    assert_eq!(findings.len(), 2, "{run:?}");
    assert_eq!(findings[0]["path"], "a.txt");
    assert_eq!(findings[0]["line"], 3);
    assert_eq!(findings[0]["column"], 5);
    let message = findings[0]["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("first") && message.contains("more detail"),
        "{message}"
    );
    assert_eq!(findings[1]["path"], "b.txt");

    let p = Project::new();
    p.pack(&Pack::new("acme").rule("lint", shell_rule("echo all good")));
    p.file("a.txt", "x\n");
    let run = check(&p);
    run.no_finding("acme/lint").ran("acme/lint");
}

#[test]
fn s04_130_shell_exit_statuses() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule("plain", shell_rule("echo something went wrong; exit 1"))
            .rule("skips", shell_rule("echo; echo needs a database; exit 77"))
            .rule("breaks", shell_rule("exit 3")),
    );
    p.file("a.txt", "x\n");

    let run = check(&p);
    let plain = run.findings_of("acme/plain");
    assert_eq!(plain.len(), 1, "{run:?}");
    assert!(
        plain[0]["message"]
            .as_str()
            .unwrap_or("")
            .contains("something went wrong")
    );
    run.no_finding("acme/skips").no_finding("acme/breaks");
    let notes = run.notes();
    assert!(
        notes
            .iter()
            .any(|n| n["kind"] == "not-enforced" && n["text"] == "skipped: needs a database"),
        "{notes:#?}"
    );
    assert!(
        notes.iter().any(|n| n["kind"] == "forge-failure"
            && n["text"]
                .as_str()
                .unwrap_or("")
                .contains("acme/breaks: the shell command exited 3")),
        "{notes:#?}"
    );
}

#[test]
fn s04_75_a_shell_running_a_driven_tool_directly_is_refused() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("lint", shell_rule("ruff check .")));
    let issue = assert_rejected(&p, "acme/rules/lint.yaml", "/enforce/0");
    assert!(
        issue["message"]
            .as_str()
            .unwrap_or("")
            .contains("invalid rule: run ruff as an operation call ({tool: ruff, op: …})"),
        "{issue:#}"
    );

    let p = Project::new();
    p.pack(&Pack::new("acme").rule("lint", shell_rule("echo 'ruff check .'")));
    p.assert_loads();
}

#[test]
fn s04_76_when_changed_makes_a_run_due_and_timeout_is_bounded() {
    let p = Project::new();
    let mut rule = rule_with(
        "Runs when the trigger changes.",
        json!({"run": {"phase": "lint", "whole": {"shell": "printf 'src/a.txt:1 due\\n'; exit 1"}, "when_changed": ["trigger.cfg"]}}),
        "x\n",
    );
    rule["scope"] = json!({"files": ["src/**"]});
    p.pack(&Pack::new("acme").rule("due", rule));
    p.file("src/a.txt", "x\n")
        .file("trigger.cfg", "1\n")
        .file("other.txt", "1\n");
    base(&p);

    p.file("other.txt", "2\n").stage_all();
    check_changed(&p).no_finding("acme/due");

    p.file("trigger.cfg", "2\n").stage_all();
    check_changed(&p).ran("acme/due");

    for timeout in [0, 601] {
        let p = Project::new();
        p.pack(&Pack::new("acme").rule(
            "slow",
            rule_with(
                "Slow.",
                json!({"run": {"phase": "lint", "whole": {"shell": "true"}, "timeout": timeout}}),
                "x\n",
            ),
        ));
        assert_rejected(&p, "acme/rules/slow.yaml", "/enforce/0/run/timeout");
    }
}

#[test]
fn s04_77_base_branch_refuses_fixes_and_format_stdin() {
    let p = Project::new();
    let mut rule = rule_with(
        "Branch check.",
        json!({"run": {"phase": "lint", "base": "branch", "whole": {"shell": "true"}}}),
        "x\n",
    );
    rule["fix"] = json!({"apply": {"shell": "true {files}"}});
    p.pack(&Pack::new("acme").rule("branch", rule));
    assert_rejected(&p, "acme/rules/branch.yaml", "");

    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "branch",
        rule_with(
            "Branch format.",
            json!({"run": {"phase": "format", "base": "branch", "whole": {"shell": "true"}, "format_stdin": {"shell": "cat {file}"}}}),
            "x\n",
        ),
    ));
    assert_rejected(&p, "acme/rules/branch.yaml", "/enforce/0/run");
}

#[test]
fn s04_129_files_via_maps_files_through_related_data() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .data("acme-tests", json!({"related": [{"named": ["src/*.txt"], "related": ["tests/test_{stem}.txt"]}]}))
            .rule(
                "tests",
                json!({
                    "description": "Runs the related tests.",
                    "enforce": [{"run": {"phase": "lint", "whole": {"shell": "true"}, "files_via": {"data": "acme-tests"},
                        "files": {"shell": "for f in {files}; do printf '%s:1 got\\n' \"$f\"; done; exit 1"}}}],
                    "tests": {"match": [{"files": {"src/a.txt": "x\n"}}]},
                }),
            ),
    );
    p.file("src/a.txt", "a\n")
        .file("tests/test_a.txt", "t\n")
        .file("notes.txt", "n\n");
    base(&p);

    p.file("src/a.txt", "a2\n").stage_all();
    assert_eq!(
        finding_paths(&check_changed(&p), "acme/tests"),
        ["tests/test_a.txt"]
    );

    // A file no rule names is dropped: the run gets no file and runs nothing.
    p.file("src/a.txt", "a\n")
        .file("notes.txt", "n2\n")
        .stage_all();
    check_changed(&p).no_finding("acme/tests");

    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "tests",
        rule_with(
            "Unknown mapping.",
            json!({"run": {"phase": "lint", "whole": {"shell": "true"}, "files_via": {"data": "acme-none"}, "files": {"shell": "true {files}"}}}),
            "x\n",
        ),
    ));
    assert_rejected(&p, "acme/rules/tests.yaml", "/enforce/0/run/files_via");
}

#[test]
fn s04_131_a_rule_keeps_its_own_state_directory() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "count",
        shell_rule("echo run >> {state_dir}/runs; printf 'a.txt:1 run %s\\n' \"$(wc -l < {state_dir}/runs | tr -d ' ')\"; exit 1"),
    ));
    p.file("a.txt", "x\n");

    assert_eq!(finding_messages(&check(&p), "acme/count"), ["run 1"]);
    assert_eq!(finding_messages(&check(&p), "acme/count"), ["run 2"]);

    let state = p.state_root();
    let found = std::fs::read_dir(&state)
        .into_iter()
        .flatten()
        .flatten()
        .any(|repo| repo.path().join("rules/acme/count/runs").is_file());
    assert!(found, "no rules/acme/count/runs under {}", state.display());
    assert!(!p.git(["status", "--porcelain"]).contains("runs"));
}
