//! 04.56–04.77, 04.129–04.131: the `files` and `run` enforcements.

use forge_tests::{LoadIssues, Pack, Project, Value, json};

use super::shell_run;
use forge_tests::fixtures::*;

/// A rule running `script` (phase lint) as its whole action.
fn shell_lint(script: &str) -> Value {
    rule_with("Runs a shell command.", shell_run(script), "x\n")
}

// ----- files -----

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
    p.commit("base");

    p.file("locked.txt", "version: 2\nentry\n").stage_all();
    p.check_changed().no_finding("acme/frozen");

    p.file("locked.txt", "version: 2\nanother entry\n").stage_all();
    p.check_changed().has_finding_at("acme/frozen", "locked.txt");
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
    p.file("app/models.txt", "one\n").file("app/migrations/0001.txt", "init\n");
    p.commit("base");

    p.file("app/models.txt", "two\n").stage_all();
    let run = p.check_changed();
    assert_eq!(run.finding_messages("acme/migrations"), ["app/models.txt changed without its migration"]);

    p.file("app/migrations/0002.txt", "two\n").stage_all();
    p.check_changed().no_finding("acme/migrations");
}

#[test]
fn s04_60_each_unit_has_its_finding_about_no_file() {
    let p = Project::new();
    p.pack(&units_pack());
    let mut said = shell_lint("echo no licence; exit 1");
    said["when"] = json!({"files": ["unit.toml"]});
    let bump = json!({"says": "{dir}: bump the version", "pair": {
        "group": {"nearest": "unit.toml"},
        "changed": {"files": ["**/*.txt"]},
        "needs": [{"files": ["{dir}/VERSION"]}],
    }});
    p.pack(&Pack::new("acme").rule("said", said).rule("bump", files_rule("A change bumps its unit.", bump)));
    unit(&p, "a");
    unit(&p, "b");
    p.file("a/x.txt", "1\n").file("b/x.txt", "1\n");
    p.commit("base");
    p.file("a/x.txt", "2\n").file("b/x.txt", "2\n").stage_all();

    assert_eq!(p.check().sorted_messages("acme/said"), ["a: no licence", "b: no licence"]);
    assert_eq!(p.check_changed().sorted_messages("acme/bump"), ["a: bump the version", "b: bump the version"]);
}

#[test]
fn s04_58_a_group_its_file_leaves_out_needs_nothing() {
    let p = Project::new();
    let bump = json!({"says": "{dir}: bump the version", "pair": {
        "group": {"nearest": "package.json", "unless": {"key": "private", "equals": true}},
        "changed": {"files": ["**/*.txt"]},
        "needs": [{"files": ["{dir}/VERSION"]}],
    }});
    p.pack(&Pack::new("acme").rule("bump", files_rule("A change bumps its package.", bump)));
    // a nested key and a text are not the key's `true`
    p.file("a/package.json", r#"{"private": true}"#).file("a/x.txt", "1\n");
    p.file("b/package.json", r#"{"private": false, "config": {"private": true}}"#).file("b/x.txt", "1\n");
    p.file("c/package.json", r#"{"private": "true"}"#).file("c/x.txt", "1\n");
    p.commit("base");
    p.file("a/x.txt", "2\n").file("b/x.txt", "2\n").file("c/x.txt", "2\n").stage_all();

    assert_eq!(p.check_changed().sorted_messages("acme/bump"), ["b: bump the version", "c: bump the version"]);
}

/// 04.57: `content` reads a changed file as it is now, whatever its bytes, and not as it was.
#[test]
fn s04_57_b_the_content_of_a_changed_file_is_the_one_it_has_now() {
    let p = Project::new();
    let noted = json!({"says": "{file} changed without a note", "pair": {
        "changed": {"files": ["*.txt"], "content": {"pattern": "^api"}},
        "needs": [{"files": ["NOTES"]}],
    }});
    p.pack(&Pack::new("acme").rule("noted", files_rule("A change of the API is noted.", noted)));
    p.file("bytes.txt", "api 1\n").file("gone.txt", "api 1\n").file("other.txt", "api 1\n").commit("base");
    std::fs::write(p.path("bytes.txt"), b"api \xff\x00\n").expect("written");
    p.file("other.txt", "none\n").remove("gone.txt").stage_all();

    assert_eq!(p.check_changed().finding_messages("acme/noted"), ["bytes.txt changed without a note"]);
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
    p.file("src/a.txt", "a\n").file("src/b.txt", "b\n").file("src/c.txt", "c\n");
    // `first` templates take `{file}` (the repository path) and `{dir}`; the first existing companion counts
    p.file("src/b.txt.test", "notes only\n").file("src/c.txt.test", "test c\n");
    p.commit("base");
    p.file("src/a.txt", "a2\n").file("src/b.txt", "b2\n").file("src/c.txt", "c2\n").stage_all();

    assert_eq!(
        p.check_changed().sorted_messages("acme/tested"),
        ["src/a.txt has no test file", "src/b.txt's test file tests nothing"]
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
    p.commit("base");
    p.file("a/models.txt", "2\n").file("b/models.txt", "2\n").stage_all();

    assert_eq!(p.check_changed().findings_of("acme/migrations").len(), 1);
}

#[test]
fn s04_61_immutable_reports_modified_and_deleted_base_files() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "frozen",
        files_rule("Frozen files stay.", json!({"says": "{file} was {what}", "immutable": {"files": ["frozen/*"]}})),
    ));
    p.file("frozen/a.txt", "a\n").file("frozen/b.txt", "b\n");
    p.commit("base");
    p.file("frozen/a.txt", "a2\n").remove("frozen/b.txt").file("frozen/new.txt", "n\n").stage_all();

    assert_eq!(
        p.check_changed().sorted_messages("acme/frozen"),
        ["frozen/a.txt was modified", "frozen/b.txt was deleted"]
    );
}

#[test]
fn s04_61_b_a_message_names_the_file_by_its_repository_path() {
    let p = Project::new();
    p.pack(&units_pack());
    let mut rule =
        files_rule("Frozen files stay.", json!({"says": "{file} was {what}", "immutable": {"files": ["frozen/*"]}}));
    rule["when"] = json!({"files": ["unit.toml"]});
    p.pack(&Pack::new("acme").rule("frozen", rule));
    unit(&p, "svc");
    p.file("svc/frozen/a.txt", "a\n");
    p.commit("base");
    p.file("svc/frozen/a.txt", "a2\n").stage_all();

    assert_eq!(p.check_changed().finding_messages("acme/frozen"), ["svc/frozen/a.txt was modified"]);
}

#[test]
fn s04_62_forbidden_reports_each_changed_file_of_the_set() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule(
                "no-logs",
                files_rule("No logs.", json!({"says": "{file} is a log", "forbidden": {"files": ["**/*.log"]}})),
            )
            .rule(
                "no-new-dumps",
                files_rule(
                    "No new dumps.",
                    json!({"says": "{file} is a new dump", "forbidden": {"files": ["**/*.dump"], "added": true}}),
                ),
            ),
    );
    p.file("old.dump", "1\n");
    p.commit("base");
    p.file("run.log", "x\n").file("old.dump", "2\n").file("new.dump", "1\n").stage_all();

    let run = p.check_changed();
    assert_eq!(run.finding_paths("acme/no-logs"), ["run.log"]);
    assert_eq!(run.finding_paths("acme/no-new-dumps"), ["new.dump"]);

    // In the full report, each project file of the set.
    p.commit("all");
    assert_eq!(p.check().finding_paths("acme/no-logs"), ["run.log"]);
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
                "names": {"first": [{"pattern": "^command (\\w+)"}]},
                "related": {"templates": ["docs/{stem}.md"]},
            }}),
        ),
    ));
    p.file("src/cli.txt", "command start\n").file("docs/cli.md", "start: starts it\n");
    p.commit("base");

    p.file("src/cli.txt", "command start\ncommand stop\n").stage_all();
    // without `mention`, a related file lacking names is one finding with no location (04.63)
    assert_eq!(
        p.check_changed().finding_messages("acme/documented"),
        ["src/cli.txt declares a command its docs do not name"]
    );

    // `$` is a sign before a name (shell, PHP), not a part of it
    p.file("docs/cli.md", "start: starts it\n$stop: stops it\n").stage_all();
    p.check_changed().no_finding("acme/documented");
}

/// 04.63: a match its pattern's group takes no part in names nothing.
#[test]
fn s04_63_c_a_match_without_a_name_is_no_name() {
    let p = Project::new();
    let documented = json!({"says": "{related} lacks {missing}", "related": {
        "files": ["src/*.txt"],
        "names": {"first": [{"pattern": "^command(?: (\\w+))?"}]},
        "related": {"templates": ["docs/{stem}.md"]},
    }});
    p.pack(&Pack::new("acme").rule("documented", files_rule("Each new command is documented.", documented)));
    p.file("docs/cli.md", "used\n").commit("base");
    p.file("src/cli.txt", "command\ncommand stop\n").stage_all();

    assert_eq!(p.check_changed().finding_messages("acme/documented"), ["docs/cli.md lacks stop"]);
}

/// 04.63: a comment names nothing, and a name the base had is not asked again.
#[test]
fn s04_63_b_a_mention_is_asked_of_new_names_where_the_convention_is_in_use() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "registered",
        files_rule(
            "Each part is registered.",
            json!({"says": "{name} is not in {related}", "related": {
                "files": ["parts/*.py", "!**/index.py"],
                "names": {"first": [{"pattern": "^part (\\w+)"}]},
                "mention": "{stem}",
                "related": {"templates": ["{dir}/index.py"]},
            }}),
        ),
    ));
    let found = || p.check_changed().finding_messages("acme/registered");
    p.file("parts/index.py", "# one two\n").file("parts/one.py", "part a\n").commit("base");
    // only a comment names the parts here: they are registered some other way
    p.file("parts/two.py", "part b\n").stage_all();
    assert!(found().is_empty(), "{:?}", found());

    p.file("parts/index.py", "use one\n# two three\n").file("parts/three.py", "part c\n").stage_all();
    assert_eq!(found(), ["c is not in parts/index.py", "b is not in parts/index.py"]);
    p.commit("three");
    p.file("parts/three.py", "part c\n\n").stage_all();
    assert!(found().is_empty(), "{:?}", found());
}

#[test]
fn s04_66_a_forbidden_path_is_placed_once_under_its_directory() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "no-build",
        files_rule(
            "No build output.",
            json!({"says": "{file} is build output", "forbidden": {"files": ["build/**"], "at": "directory"}}),
        ),
    ));
    p.file("README.md", "x\n");
    p.commit("base");
    p.file("build/a.txt", "a\n").file("build/b.txt", "b\n").stage_all();

    assert_eq!(p.check_changed().finding_paths("acme/no-build"), ["build/"]);
}

// ----- run -----

#[test]
fn s04_67_a_run_enforcement_has_a_phase_and_a_whole_action() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("lint", shell_lint("printf 'a.txt:1 bad line\\n'; exit 1")));
    p.file("a.txt", "x\n");
    let run = p.check();
    let finding = &run.findings_of("acme/lint")[0];
    assert_eq!((finding["path"].clone(), finding["line"].clone()), (json!("a.txt"), json!(1)));
    assert_eq!(finding["message"], "bad line");

    let p = Project::new();
    p.pack(
        &Pack::new("acme").rule(
            "lint",
            rule_with("No whole.", json!({"phase": "lint", "on_files": {"shell": "true {files}"}}), "x\n"),
        ),
    );
    p.assert_refused_at("acme/rules/lint.yaml", "/enforce/0");
}

#[test]
fn s04_70_a_tool_operation_is_read_by_the_tools_reader() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "ruff",
        json!({
            "description": "ruff passes.",
            "scope": {"files": ["**/*.py"]},
            "enforce": [{"run": "ruff/lint", "phase": "lint"}],
            "tests": {"match": [{"files": {"a.py": "import os\n"}}]},
        }),
    ));
    p.file("a.py", "import os\n");

    let run = p.check();
    let finding = run
        .findings_of("acme/ruff")
        .into_iter()
        .find(|f| f["code"] == "F401")
        .unwrap_or_else(|| panic!("no F401 of acme/ruff\n{run:?}"));
    assert_eq!((finding["path"].clone(), finding["line"].clone()), (json!("a.py"), json!(1)));
}

/// 03.14, 04.72: no lock rule judges a lock git ignores, there or not: a note says so.
#[test]
fn s04_72_b_a_lock_git_ignores_is_not_judged() {
    let ignored = |run: &forge_tests::Run, rule: &str, lock: &str| {
        run.no_finding(rule);
        let notes = run.notes();
        let said = notes.iter().any(|n| n["about"] == rule && n.to_string().contains(&format!("git ignores {lock}")));
        assert!(said, "no note says {rule} does not judge {lock}: {run:?}");
    };
    let p = Project::new();
    p.pack(&deps_ecosystem(json!({})));
    p.pack(&Pack::new("t").rule(
        "locked",
        json!({
            "description": "A changed manifest comes with its lock.",
            "enforce": [{"run": "forge/lock-updated", "with": {"ecosystem": "acmedeps"}, "phase": "lint", "when_changed": ["deps.toml"]}],
            "tests": {"match": [{"head": {"deps.lock": ""}, "files": {"deps.toml": "deps = [\"left-pad\"]\n"}}]},
        }),
    ));
    p.file("deps.toml", "deps = []\n").file(".gitignore", "deps.lock\n").commit("init");
    p.file("deps.toml", "deps = [\"left-pad\"]\n").stage(&["deps.toml"]);
    ignored(&p.check_changed(), "t/locked", "deps.lock");
    p.file("deps.lock", "");
    ignored(&p.check_changed(), "t/locked", "deps.lock");
    // tracked in spite of the pattern: the project shares it
    p.git(["add", "-f", "deps.lock"]);
    p.check_changed().has_finding_at("t/locked", "deps.toml");

    let p = Project::new();
    let uv = "[project]\nname = \"a\"\nversion = \"0\"\nrequires-python = \">=3.12\"\ndependencies = []\n\n[tool.uv]\n";
    p.file("pyproject.toml", uv).file(".gitignore", "uv.lock\n").commit("init");
    let check = || p.cold(["check", "--all", "--json"]).env("FORGE_NO_DOWNLOAD", "1").run();
    ignored(&check(), "python/uv/lock-sync", "uv.lock");
    p.file("uv.lock", "version = 1\n");
    ignored(&check(), "python/uv/lock-sync", "uv.lock");
}

#[test]
fn s04_73_a_shell_runs_from_the_unit_with_quoted_placeholders() {
    // From the unit's directory, its paths made repository-relative.
    let p = Project::new();
    p.pack(&units_pack());
    let mut rule = shell_lint("printf 'unit.toml:1 in %s\\n' \"$(basename \"$PWD\")\"; exit 1");
    rule["when"] = json!({"files": ["unit.toml"]});
    p.pack(&Pack::new("acme").rule("where", rule));
    unit(&p, "svc");
    let run = p.check();
    assert_eq!(run.finding_messages("acme/where"), ["in svc"]);
    assert_eq!(run.finding_paths("acme/where"), ["svc/unit.toml"]);

    // `{files}` is shell-quoted; `{setting.<key>}` is the pack's setting.
    let p = Project::new();
    p.forge_yaml("settings:\n  acme:\n    greeting: hello\n");
    p.pack(&Pack::new("acme").field("settings", json!({"properties": {"greeting": {"type": "string"}}})).rule(
        "seen",
        json!({
            "description": "Sees its files.",
            "scope": {"files": ["**/*.txt"]},
            "enforce": [{"shell": "true", "phase": "lint", "on_files": {"shell": "for f in {files}; do printf '%s:1 %s\\n' \"$f\" {setting.greeting}; done; exit 1"}}],
            "tests": {"match": [{"files": {"a.txt": "x\n"}}]},
        }),
    ));
    p.file("README.md", "x\n");
    p.commit("base");
    p.file("a b.txt", "x\n").stage_all();
    let run = p.check_changed();
    assert_eq!(run.finding_paths("acme/seen"), ["a b.txt"]);
    assert_eq!(run.finding_messages("acme/seen"), ["hello"]);
}

#[test]
fn s04_73_a_base_copy_needs_a_change() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule("same", shell_lint("awk '{print}' {base}/a.txt | cmp -s - a.txt || { echo differs; exit 1; }")),
    );
    p.file("a.txt", "one\n");
    p.commit("base");

    let whole = p.check();
    whole.no_finding("acme/same").has_note_with("not-enforced", "this run has no change");

    p.file("a.txt", "two\n").stage_all();
    assert_eq!(p.check_changed().finding_messages("acme/same"), ["differs"]);
}

#[test]
fn s04_74_b_an_absolute_path_a_shell_command_prints_is_the_repositorys() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "lint",
        shell_lint("printf '%s/a.txt:3 a line\\n%s/b.txt: a file\\n' \"$(pwd -P)\" \"$(pwd -P)\"; exit 1"),
    ));
    p.file("api/pyproject.toml", &pyproject("api"));
    p.file("api/a.txt", "1\n2\n3\n").file("api/b.txt", "1\n");

    let run = p.check();

    // run in the root unit too, whose b.txt is no file
    assert_eq!(run.finding_paths("acme/lint"), ["a.txt", "api/a.txt", "api/b.txt"], "{run:?}");
}

#[test]
fn s04_74_shell_output_is_read_as_located_lines() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule("lint", shell_lint("printf 'a.txt:3:5 first\\n  more detail\\nb.txt:1 second\\n'; exit 1")),
    );
    p.file("a.txt", "1\n2\n3\n").file("b.txt", "1\n");

    let run = p.check();
    let findings = run.findings_of("acme/lint");
    assert_eq!(findings.len(), 2, "{run:?}");
    assert_eq!(findings[0]["path"], "a.txt");
    assert_eq!(findings[0]["line"], 3);
    assert_eq!(findings[0]["column"], 5);
    let message = findings[0]["message"].as_str().unwrap_or_default();
    assert!(message.contains("first") && message.contains("more detail"), "{message}");
    assert_eq!(findings[1]["path"], "b.txt");

    let p = Project::new();
    p.pack(&Pack::new("acme").rule("lint", shell_lint("echo all good")));
    p.file("a.txt", "x\n");
    let run = p.check();
    run.no_finding("acme/lint").ran("acme/lint");
}

#[test]
fn s04_130_shell_exit_statuses() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule("plain", shell_lint("echo something went wrong; exit 1"))
            .rule("skips", shell_lint("echo; echo needs a database; exit 77"))
            .rule("breaks", shell_lint("exit 3")),
    );
    p.file("a.txt", "x\n");

    let run = p.check();
    let plain = run.findings_of("acme/plain");
    assert_eq!(plain.len(), 1, "{run:?}");
    assert!(plain[0]["message"].as_str().unwrap_or("").contains("something went wrong"));
    run.no_finding("acme/skips").no_finding("acme/breaks");
    let notes = run.notes();
    assert!(
        notes.iter().any(|n| n["kind"] == "not-enforced" && n["text"] == "skipped: needs a database"),
        "{notes:#?}"
    );
    assert!(
        notes.iter().any(|n| n["kind"] == "forge-failure"
            && n["about"] == "acme/breaks"
            && n["text"].as_str().unwrap_or("").starts_with("the shell command exited 3")),
        "{notes:#?}"
    );
}

#[test]
fn s04_76_when_changed_makes_a_run_due_and_timeout_is_bounded() {
    let p = Project::new();
    let mut rule = rule_with(
        "Runs when the trigger changes.",
        json!({"shell": "printf 'src/a.txt:1 due\\n'; exit 1", "phase": "lint", "when_changed": ["trigger.cfg"]}),
        "x\n",
    );
    rule["scope"] = json!({"files": ["src/**"]});
    p.pack(&Pack::new("acme").rule("due", rule));
    p.file("src/a.txt", "x\n").file("trigger.cfg", "1\n").file("other.txt", "1\n");
    p.commit("base");

    p.file("other.txt", "2\n").stage_all();
    p.check_changed().no_finding("acme/due");

    p.file("trigger.cfg", "2\n").stage_all();
    p.check_changed().ran("acme/due");

    for timeout in [json!("0s"), json!("601s"), json!("soon"), json!(120)] {
        let p = Project::new();
        p.pack(
            &Pack::new("acme")
                .rule("slow", rule_with("Slow.", json!({"shell": "true", "phase": "lint", "timeout": timeout}), "x\n")),
        );
        p.assert_refused_at("acme/rules/slow.yaml", "/enforce/0/timeout");
    }
}

#[test]
fn s04_77_base_branch_refuses_fixes() {
    let p = Project::new();
    let mut rule = files_rule(
        "Branch check.",
        json!({"says": "{file} was {what}", "base": "branch", "immutable": {"files": ["frozen/*"]}}),
    );
    rule["fix"] = json!({"shell": "true {files}"});
    p.pack(&Pack::new("acme").rule("branch", rule));
    p.assert_refused_at("acme/rules/branch.yaml", "/fix");
}

#[test]
fn s04_129_files_via_maps_files_through_related_data() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .data("acme-tests", json!({"related": [{"named": ["src/*.txt"], "related": ["tests/test_{stem}.txt", "tests/{stem}/*.txt"]}]}))
            .rule(
                "tests",
                json!({
                    "description": "Runs the related tests.",
                    "enforce": [{"shell": "true", "phase": "lint", "files_via": {"data": "acme-tests"}, "on_files": {"shell": "for f in {files}; do printf '%s:1 got\\n' \"$f\"; done; exit 1"}}],
                    "tests": {"match": [{"files": {"src/a.txt": "x\n"}}]},
                }),
            ),
    );
    p.file("src/a.txt", "a\n").file("tests/test_a.txt", "t\n").file("notes.txt", "n\n");
    p.commit("base");

    p.file("src/a.txt", "a2\n").stage_all();
    assert_eq!(p.check_changed().finding_paths("acme/tests"), ["tests/test_a.txt"]);

    // a pattern gives the files there are: not the one the change deleted
    p.file("tests/a/one.txt", "1\n").file("tests/a/two.txt", "2\n").commit("more");
    p.remove("tests/a/two.txt").file("src/a.txt", "a3\n").stage_all();
    assert_eq!(p.check_changed().finding_paths("acme/tests"), ["tests/a/one.txt", "tests/test_a.txt"]);

    // A file no rule names is dropped: the run gets no file and runs nothing.
    p.file("src/a.txt", "a2\n").file("tests/a/two.txt", "2\n").file("notes.txt", "n2\n").stage_all();
    p.check_changed().no_finding("acme/tests");

    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "tests",
        rule_with(
            "Unknown mapping.",
            json!({"shell": "true", "phase": "lint", "files_via": {"data": "acme-none"}, "on_files": {"shell": "true {files}"}}),
            "x\n",
        ),
    ));
    p.assert_refused_at("acme/rules/tests.yaml", "/enforce/0/files_via");
}

#[test]
fn s04_131_a_rule_keeps_its_own_state_directory() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "count",
        shell_lint("echo run >> {state_dir}/runs; printf 'a.txt:1 run %s\\n' \"$(wc -l < {state_dir}/runs | tr -d ' ')\"; exit 1"),
    ));
    p.file("a.txt", "x\n");

    assert_eq!(p.check().finding_messages("acme/count"), ["run 1"]);
    assert_eq!(p.check().finding_messages("acme/count"), ["run 2"]);

    let runs = p.rule_state("acme/count").join("runs");
    assert!(runs.is_file(), "no {}", runs.display());
    assert!(!p.git(["status", "--porcelain"]).contains("runs"));
}

#[test]
fn s04_76_b_astro_check_runs_where_the_project_has_what_it_needs() {
    // before Astro 3 the checker is in astro; from it, `@astrojs/check` and `typescript` are both needed, and without
    // one `astro check` checks nothing and exits 0
    let runs = |deps: Value| {
        let p = Project::new();
        p.file("package.json", &json!({"name": "site", "devDependencies": deps}).to_string());
        p.file("src/pages/index.astro", "<p>1</p>\n");
        // nothing is installed: a run that is due says the tool is not there
        p.check_all().notes().iter().any(|n| n["about"] == "typescript/astro/check")
    };

    assert!(!runs(json!({"astro": "5.13.0", "typescript": "5.9.2"})));
    assert!(!runs(json!({"astro": "5.13.0", "@astrojs/check": "0.9.4"})));
    assert!(runs(json!({"astro": "5.13.0", "@astrojs/check": "0.9.4", "typescript": "5.9.2"})));
    assert!(runs(json!({"astro": "2.10.0", "typescript": "5.9.2"})));
}

#[test]
fn s04_18_b_the_openapi_hints_hold_no_unfilled_placeholder() {
    let document = |paths: &str| format!("openapi: 3.1.0\ninfo: {{title: Shop, version: 1.0.0}}\npaths: {paths}\n");
    let client = |body: &str| format!("/** This file was auto-generated by openapi-typescript. */\n{body}\n");
    let p = Project::new();
    p.file(
        "package.json",
        "{\"name\": \"web\", \"scripts\": {\"gen:api\": \"openapi-typescript ./openapi.yaml -o ./schema.d.ts\"}, \
         \"devDependencies\": {\"openapi-typescript\": \"7.13.0\"}}\n",
    );
    p.file("tsconfig.json", "{}\n");
    p.file("openapi.yaml", &document("{}")).file("schema.d.ts", &client("export {};")).commit("init");
    p.apply();

    for (path, text, hint) in [
        ("openapi.yaml", document("{/a: {}}"), "Regenerate the client"),
        ("schema.d.ts", client("export type A = 1;"), "Change the OpenAPI document"),
    ] {
        let before = p.read(path);
        let s = p.session().prompted("edit");
        p.file(path, &text);

        let stop = s.stop();

        let context = stop.context().unwrap_or_default();
        assert!(context.contains(hint) && !context.contains("{if}"), "{stop:?}");
        p.file(path, &before);
    }
}
