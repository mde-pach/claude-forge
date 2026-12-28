//! 04.56–04.77, 04.129–04.131: the `files` and `run` enforcements.

use forge_tests::{LoadIssues, Pack, Project, Value, json, merge};

use super::shell_run;
use forge_tests::fixtures::*;

/// A rule running `script` (phase lint) as its whole action.
fn shell_lint(script: &str) -> Value {
    rule_with("Runs a shell command.", shell_run(script), "x\n")
}

// ----- files -----

/// Files of `frozen/` stay as the base had them.
fn frozen() -> Value {
    json!({"files": "frozen/*", "change": ["modified", "deleted"], "forbidden": true, "says": "{file} was {what}"})
}

#[test]
fn s04_57_ignore_says_what_is_no_change() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "frozen",
        files_rule(
            "The lock list stays as it is.",
            json!({"files": "locked.txt", "change": ["modified", "deleted"], "ignore": ["re:^version:.*"], "forbidden": true, "says": "{file} was {what}"}),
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
fn s04_58_a_change_needs_a_changed_file_in_each_set() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "migrations",
        files_rule(
            "Models change with a migration.",
            json!({
                "files": "**/models.txt",
                "needs": [{"files": "**/migrations/*.txt", "change": "created"}],
                "says": "{file} changed without its migration",
            }),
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
    let bump = json!({
        "files": "**/*.txt",
        "nearest": {"files": "unit.toml"},
        "needs": [{"files": "{dir}/VERSION"}],
        "says": "{dir}: bump the version",
    });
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
    let bump = json!({
        "files": "**/*.txt",
        "nearest": {"files": "package.json", "not": {"key": "private", "equals": true}},
        "needs": [{"files": "{dir}/VERSION"}],
        "says": "{dir}: bump the version",
    });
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
    let noted = json!({
        "files": "*.txt",
        "content": "^api",
        "needs": [{"files": "NOTES"}],
        "says": "{file} changed without a note",
    });
    p.pack(&Pack::new("acme").rule("noted", files_rule("A change of the API is noted.", noted)));
    p.file("bytes.txt", "api 1\n").file("gone.txt", "api 1\n").file("other.txt", "api 1\n").commit("base");
    std::fs::write(p.path("bytes.txt"), b"api \xff\x00\n").expect("written");
    p.file("other.txt", "none\n").remove("gone.txt").stage_all();

    assert_eq!(p.check_changed().finding_messages("acme/noted"), ["bytes.txt changed without a note"]);
}

#[test]
fn s04_59_the_file_beside_is_the_first_that_is_there_and_holds_the_line() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "tested",
        files_rule(
            "Each module has its test.",
            json!({
                "files": "src/*.txt",
                "beside": {"first": ["{file}.test", "{dir}/shared.test"], "content": "^test "},
                "says": "{file} has no test in {beside}",
            }),
        ),
    ));
    p.file("src/a.txt", "a\n").file("src/b.txt", "b\n").file("src/c.txt", "c\n");
    // the first one that is there counts
    p.file("src/b.txt.test", "notes only\n").file("src/c.txt.test", "test c\n");
    p.commit("base");
    p.file("src/a.txt", "a2\n").file("src/b.txt", "b2\n").file("src/c.txt", "c2\n").stage_all();

    assert_eq!(
        p.check_changed().sorted_messages("acme/tested"),
        ["src/a.txt has no test in src/a.txt.test", "src/b.txt has no test in src/b.txt.test"]
    );
}

#[test]
fn s04_60_a_message_of_all_files_is_said_once() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "migrations",
        files_rule(
            "Models change with a migration.",
            json!({
                "files": "**/models.txt",
                "needs": [{"files": "**/migrations/*.txt", "change": "created"}],
                "says": "{files} changed without a migration",
            }),
        ),
    ));
    p.file("a/models.txt", "1\n").file("b/models.txt", "1\n");
    p.commit("base");
    p.file("a/models.txt", "2\n").file("b/models.txt", "2\n").stage_all();

    assert_eq!(p.check_changed().findings_of("acme/migrations").len(), 1);
}

#[test]
fn s04_61_files_the_base_had_stay_as_they_were() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("frozen", files_rule("Frozen files stay.", frozen())));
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
    let mut rule = files_rule("Frozen files stay.", frozen());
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
                files_rule("No logs.", json!({"files": "**/*.log", "forbidden": true, "says": "{file} is a log"})),
            )
            .rule(
                "no-new-dumps",
                files_rule(
                    "No new dumps.",
                    json!({"files": "**/*.dump", "change": "created", "forbidden": true, "says": "{file} is a new dump"}),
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
fn s04_63_the_file_beside_has_the_names_a_file_declares() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "documented",
        files_rule(
            "Each new command is documented.",
            json!({
                "files": "src/*.txt",
                "beside": {"first": ["docs/{stem}.md"], "names": [{"capture": "^command (\\w+)"}]},
                "says": "{file} declares a command its docs do not name",
            }),
        ),
    ));
    p.file("src/cli.txt", "command start\n").file("docs/cli.md", "start: starts it\n");
    p.commit("base");

    p.file("src/cli.txt", "command start\ncommand stop\n").stage_all();
    // a file that lacks names is one finding with no location (04.63)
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
    let documented = json!({
        "files": "src/*.txt",
        "beside": {"first": ["docs/{stem}.md"], "names": [{"capture": "^command(?: (\\w+))?"}]},
        "says": "{beside} lacks {missing}",
    });
    p.pack(&Pack::new("acme").rule("documented", files_rule("Each new command is documented.", documented)));
    p.file("docs/cli.md", "start\n").commit("base");
    p.file("src/cli.txt", "command\ncommand start\ncommand stop\n").stage_all();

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
            json!({
                "files": ["parts/*.py", "!**/index.py"],
                "beside": {
                    "first": ["{dir}/index.py"],
                    "names": [{"capture": "^part (\\w+)"}],
                    "mention": "{stem}",
                },
                "says": "{missing} is not in {beside}",
            }),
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
            json!({"files": "build/**", "forbidden": true, "says": "{file} is build output"}),
        ),
    ));
    p.file("README.md", "x\n");
    p.commit("base");
    p.file("build/a.txt", "a\n").file("build/b.txt", "b\n").stage_all();

    let run = p.check_changed();
    assert_eq!(run.finding_paths("acme/no-build"), ["build/"]);
    assert_eq!(run.finding_messages("acme/no-build"), ["build/ is build output"]);

    // an accepted file is not of what the directory says
    let accept = |file: &str| json!({"rule": "acme/no-build", "files": file, "reason": "kept on purpose"});
    p.forge_yaml(json!({"accept": [accept("build/a.txt")]})).stage_all();
    assert_eq!(p.check_changed().finding_paths("acme/no-build"), ["build/"]);
    p.forge_yaml(json!({"accept": [accept("build/a.txt"), accept("build/b.txt")]})).stage_all();
    p.check_changed().no_finding("acme/no-build");
}

/// 04.62: a directory is named where the rule's scope holds it whole, by its own globs too; else each file is.
#[rstest::rstest]
#[case::the_scope_takes_it_whole(json!(["build/**"]), "build/")]
#[case::the_scope_takes_some(json!(["**/a.txt"]), "build/a.txt")]
fn s04_62_d_a_directory_stands_for_the_files_of_the_scope(#[case] scope: Value, #[case] at: &str) {
    let p = Project::new();
    let mut rule = files_rule("No build output.", json!({"files": "build/**", "forbidden": true}));
    rule["scope"] = json!({"files": scope});
    p.pack(&Pack::new("acme").rule("no-build", rule));
    p.file("build/a.txt", "a\n").file("build/b.md", "b\n");

    assert_eq!(p.check().finding_paths("acme/no-build"), [at]);
}

/// 04.57: only a file is there; a link is the file it leads to, one to a directory or to nothing is none.
#[test]
fn s04_57_c_a_link_that_leads_to_no_file_is_no_file() {
    let p = Project::new();
    let entry = json!({"files": ["*.txt"], "change": ["created", "modified", "deleted"], "forbidden": true, "says": "{file} was {what}"});
    p.pack(&Pack::new("acme").rule("told", files_rule("Texts stay.", entry)));
    let link = |to: &str, at: &str| std::os::unix::fs::symlink(to, p.path(at)).expect("a link");
    p.file("dir/x", "x\n").file("dir2/x", "x\n").file("replaced.txt", "1\n").file("same.txt", "1\n");
    link("dir", "moved.txt");
    p.commit("base");
    p.remove("replaced.txt").remove("moved.txt");
    for (to, at) in [
        ("dir", "to-dir.txt"),
        ("nowhere", "broken.txt"),
        ("same.txt", "to-file.txt"),
        ("dir", "replaced.txt"),
        ("dir2", "moved.txt"),
    ] {
        link(to, at);
    }
    p.stage_all();

    assert_eq!(p.check_changed().sorted_messages("acme/told"), ["replaced.txt was deleted", "to-file.txt was created"]);
}

/// 04.57: a file whose mode alone changed is not modified, nor one whose blank lines did beside what is ignored.
#[test]
fn s04_57_d_a_new_mode_is_no_change() {
    use std::os::unix::fs::PermissionsExt as _;
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("frozen", files_rule("Frozen files stay.", frozen())));
    p.file("frozen/a.txt", "a\n").file("frozen/b.txt", "b\n").commit("base");
    std::fs::set_permissions(p.path("frozen/a.txt"), std::fs::Permissions::from_mode(0o755)).expect("set");
    p.file("frozen/b.txt", "b2\n").stage_all();

    assert_eq!(p.check_changed().finding_paths("acme/frozen"), ["frozen/b.txt"]);
}

/// 04.59: a file beside another is asked about from both ends, in a hidden directory too.
#[test]
fn s04_59_b_a_change_of_the_hidden_file_beside_asks_again() {
    let p = Project::new();
    let entry = json!({"files": "src/*.txt", "beside": {"first": [".github/{stem}.cfg"], "content": "^on"}, "says": "{beside}"});
    p.pack(&Pack::new("acme").rule("watched", files_rule("Each source is watched.", entry)));
    p.file("src/x.txt", "x\n").file("src/y.txt", "y\n");
    p.file(".github/x.cfg", "on\n").file(".github/y.cfg", "off\n").commit("base");
    p.file(".github/x.cfg", "off\n").stage_all();
    assert_eq!(p.check_changed().finding_paths("acme/watched"), ["src/x.txt"]);

    p.remove(".github/x.cfg").stage_all();
    assert_eq!(p.check_changed().finding_paths("acme/watched"), ["src/x.txt"]);
}

/// 04.59: a path of `beside` can lead to the file itself, which is there.
#[test]
fn s04_59_d_a_file_can_be_the_one_beside_itself() {
    let p = Project::new();
    let entry = json!({"files": "**/*.md", "beside": {"first": ["{dir}/README.md"]}, "says": "{file}"});
    p.pack(&Pack::new("acme").rule("read-first", files_rule("Each folder has its README.", entry)));
    p.file("a/README.md", "a\n").file("b/other.md", "b\n").stage_all();
    assert_eq!(p.check_changed().finding_paths("acme/read-first"), ["b/other.md"]);
}

/// 04.59: whether git ignores the file beside, there or not; a changed ignore file asks again.
#[test]
fn s04_59_c_git_ignores_the_file_beside() {
    let p = Project::new();
    let entry = |path: &str, ignored: bool| json!({"files": "*.tpl", "beside": {"first": [path], "git_ignored": ignored}, "says": "{beside} of {file}"});
    p.pack(
        &Pack::new("acme")
            .rule("kept-out", files_rule("The output is ignored.", entry("out/", true)))
            .rule("kept", files_rule("The lock is not ignored.", entry("{stem}.lock", false))),
    );
    p.file("a.tpl", "1\n").file(".gitignore", "out/\n").commit("base");
    p.file("a.tpl", "2\n").stage_all();
    p.check_changed().no_finding("acme/kept-out").no_finding("acme/kept");
    p.commit("two");

    p.file(".gitignore", "*.lock\n").stage_all();
    let run = p.check_changed();
    assert_eq!(run.finding_paths("acme/kept-out"), ["out/"]);
    assert_eq!(run.finding_paths("acme/kept"), ["a.lock"]);
    assert_eq!(run.finding_messages("acme/kept"), ["a.lock of a.tpl"]);
}

/// 04.62: a finding stands at the first place that says it.
#[test]
fn s04_62_b_a_finding_stands_at_the_first_line_that_says_it() {
    let p = Project::new();
    let entry = |test: Value| merge(json!({"forbidden": true, "says": "{file}"}), test);
    p.pack(
        &Pack::new("acme")
            .rule("text", files_rule("No MARK.", entry(json!({"files": "*.txt", "content": "MARK"}))))
            .rule("value", files_rule("No b.", entry(json!({"files": "*.json", "key": "a.b"}))))
            .rule(
                "was",
                files_rule("MARK stays.", entry(json!({"files": "*.txt", "content": "MARK", "change": "modified"}))),
            ),
    );
    p.file("a.txt", "one\nMARK\n").commit("base");
    p.file("a.txt", "one\ntwo\nMARK\nMARK\n").file("a.json", "{\n  \"a\": {\n    \"b\": 1\n  }\n}\n").stage_all();

    let run = p.check_changed();
    let line = |rule: &str| run.findings_of(rule)[0]["line"].clone();
    assert_eq!((line("acme/text"), line("acme/value")), (json!(3), json!(3)));
    assert!(line("acme/was").is_null(), "the text of the base is not this one");
}

/// 04.62: a file is asked again when the change touched the file it was told by.
#[test]
fn s04_62_c_a_change_of_the_nearest_file_asks_again() {
    let p = Project::new();
    let entry = json!({
        "files": "**/*.lock",
        "nearest": {"files": "package.json", "key": "published", "equals": true},
        "forbidden": true,
        "says": "{file}",
    });
    p.pack(&Pack::new("acme").rule("no-lock", files_rule("A published package has no lock.", entry)));
    p.file("a/x.lock", "1\n").file("a/package.json", "{}").file("b/x.lock", "1\n").file("b/package.json", "{}");
    p.commit("base");
    p.file("a/package.json", r#"{"published": true}"#).stage_all();

    assert_eq!(p.check_changed().finding_paths("acme/no-lock"), ["a/x.lock"]);
}

/// 04.58: a needed value is one that passes the test; a unit none of whose files has it needs nothing.
#[test]
fn s04_58_b_a_need_of_a_value() {
    let p = Project::new();
    let entry = json!({
        "files": "**/*.txt",
        "nearest": {"files": "unit.json"},
        "needs": [{"files": "{dir}/unit.json", "key": "version"}],
        "says": "{dir} is still {value}",
    });
    p.pack(&Pack::new("acme").rule("bump", files_rule("A change bumps its unit.", entry)));
    for (dir, unit) in [("a", r#"{"version": "1.0.0"}"#), ("b", r#"{"version": "2.0.0"}"#), ("c", "{}")] {
        p.file(&format!("{dir}/unit.json"), unit).file(&format!("{dir}/x.txt"), "1\n");
    }
    p.commit("base");
    p.file("a/x.txt", "2\n").file("b/x.txt", "2\n").file("c/x.txt", "2\n");
    p.file("b/unit.json", r#"{"version": "2.0.1"}"#).stage_all();

    assert_eq!(p.check_changed().finding_messages("acme/bump"), ["a is still 1.0.0"]);
}

/// 04.58: beside `key`, a need asks all that its set says of the file whose value changed.
#[rstest::rstest]
#[case::nothing_more(json!({}), true)]
#[case::content(json!({"content": "\"kind\": \"app\""}), true)]
#[case::other_content(json!({"content": "NOPE"}), false)]
#[case::not(json!({"not": {"content": "app"}}), false)]
#[case::created(json!({"change": "created"}), false)]
#[case::modified(json!({"change": "modified"}), true)]
#[case::ignored(json!({"ignore": ["re:.*"]}), false)]
#[case::small(json!({"size_over": 1000}), false)]
#[case::attribute(json!({"attribute": "generated"}), false)]
#[case::nearest(json!({"nearest": {"files": "none.toml"}}), false)]
fn s04_58_c_a_need_of_a_value_asks_all_its_set_says(#[case] with: Value, #[case] met: bool) {
    let p = Project::new();
    let need = merge(json!({"files": "unit.json", "key": "version"}), with);
    let entry = json!({"files": "**/*.txt", "needs": [need], "says": "{file} asks for a version"});
    p.pack(&Pack::new("acme").rule("bump", files_rule("A change bumps its unit.", entry)));
    p.file("unit.json", r#"{"version": "1.0.0", "kind": "app"}"#).file("x.txt", "1\n").commit("base");
    p.file("x.txt", "2\n").file("unit.json", r#"{"version": "1.0.1", "kind": "app"}"#).stage_all();

    let found = p.check_changed().finding_messages("acme/bump");

    assert_eq!(found.is_empty(), met, "{found:?}");
}

/// 04.59: of `every` file beside one, each that lacks what it is to hold is a finding.
#[test]
fn s04_59_e_each_file_beside_one_is_said() {
    let p = Project::new();
    let entry =
        json!({"files": "a.txt", "beside": {"every": ["*.md"], "content": "MARK"}, "says": "{beside} lacks it"});
    p.pack(&Pack::new("acme").rule("mirrored", files_rule("Each mirror has the line.", entry)));
    p.file("one.md", "x\n").file("two.md", "x\n").file("three.md", "MARK\n").commit("base");
    p.file("a.txt", "x\n").stage_all();

    assert_eq!(p.check_changed().sorted_messages("acme/mirrored"), ["one.md lacks it", "two.md lacks it"]);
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

/// A rule with `enforce` alone over every file.
fn one_entry(enforce: Value) -> Value {
    rule_with("The notes are tidy.", enforce, "x\n")
}

#[test]
fn s04_67_a_run_is_about_the_files_of_its_entry() {
    let p = Project::new();
    let every = r#"for f in notes/a.md notes/b.txt; do echo "$f:1 found"; done; echo about nothing; exit 1"#;
    p.pack(&Pack::new("acme").rule("notes", one_entry(json!({"shell": every, "files": "**/*.md"}))));
    p.file("notes/a.md", "a\n").file("notes/b.txt", "b\n").commit("base");

    // what it finds in another file is no finding of it
    assert_eq!(p.check().finding_paths("acme/notes"), ["notes/a.md"]);

    // and a change to another file does not make it due
    p.file("notes/b.txt", "b2\n").stage_all();
    p.check_changed().not_ran("acme/notes");
    p.file("notes/a.md", "a2\n").stage_all();
    p.check_changed().ran("acme/notes");
}

#[test]
fn s04_7_b_a_scope_says_what_its_files_hold() {
    let p = Project::new();
    let ruled = |scope: Value| {
        let mut rule = one_entry(json!({"grep": "MARK"}));
        rule["scope"] = scope;
        rule
    };
    p.pack(
        &Pack::new("acme")
            .rule("content", ruled(json!({"files": ["**/*.txt"], "content": "^kind: note"})))
            .rule("key", ruled(json!({"files": ["**/*.json"], "key": "kind", "equals": "note"}))),
    );
    p.file("a.txt", "kind: note\nMARK\n").file("b.txt", "MARK\n");
    p.file("a.json", r#"{"kind": "note", "x": "MARK"}"#).file("b.json", r#"{"kind": "task", "x": "MARK"}"#);

    let run = p.check();

    assert_eq!(run.finding_paths("acme/content"), ["a.txt"], "{run:?}");
    assert_eq!(run.finding_paths("acme/key"), ["a.json"], "{run:?}");

    // a deleted file is asked of the text it had
    let mut kept = ruled(json!({"files": ["**/*.txt"], "content": "^kind: note"}));
    kept["enforce"] = json!([{"change": "deleted", "forbidden": true}]);
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("kept", kept));
    p.file("a.txt", "kind: note\n").file("b.txt", "MARK\n").commit("base");
    p.remove("a.txt").remove("b.txt").stage_all();
    assert_eq!(p.check_changed().finding_paths("acme/kept"), ["a.txt"]);

    let p = Project::new();
    p.pack(&Pack::new("acme").rule("key", ruled(json!({"files": ["**/*.none"], "key": "kind"}))));
    p.assert_refused_at("acme/rules/key.yaml", "/scope/files/0");
}

#[test]
fn s04_74_c_a_shell_command_says_how_its_findings_are_read() {
    let p = Project::new();
    let findings = json!({
        "json": "items.*",
        "fields": {"path": "file", "line": "at", "level": "level", "message": "text"},
        "levels": {"high": "blocks", "low": "advises"},
    });
    let printed = r#"{"items": [{"file": "a.txt", "at": 2, "level": "high", "text": "first"}, {"file": "a.txt", "at": 1, "level": "low"}]}"#;
    let entry = |then: &str| {
        one_entry(json!({"shell": format!("echo '{printed}'; {then}"), "findings": findings, "says": "tidy it"}))
    };
    p.pack(
        &Pack::new("acme")
            .rule("found", entry("exit 1"))
            .rule("breaks", entry("echo no licence >&2; exit 3"))
            .rule("skips", one_entry(json!({"shell": "echo no licence; exit 77", "findings": findings}))),
    );
    p.file("a.txt", "x\ny\n");

    let run = p.check();

    let found: Vec<_> = finding_rows(&run, "acme/found");
    assert_eq!(
        found,
        [(1, "advice".to_owned(), "tidy it".to_owned()), (2, "error".to_owned(), "first".to_owned())],
        "{run:?}"
    );
    run.no_finding("acme/breaks").has_note_with("forge-failure", "the shell command could not run");
    run.no_finding("acme/skips").has_note_with("not-enforced", "skipped: no licence");
}

/// 04.76: an entry of `when_changed` with `!` takes files out, as in every list of files.
#[test]
fn s04_76_e_when_changed_leaves_out_what_it_excludes() {
    let p = Project::new();
    let mut watched = shell_lint("echo due; exit 1");
    watched["scope"] = json!({"files": ["*.txt"]});
    watched["enforce"][0]["when_changed"] = json!(["*.lock", "!b.lock"]);
    p.pack(&Pack::new("acme").rule("lint", watched));
    p.file("a.txt", "x\n").file("a.lock", "1\n").file("b.lock", "1\n").commit("base");

    p.file("b.lock", "2\n").stage_all();
    p.check_changed().no_finding("acme/lint");
    p.file("a.lock", "2\n").stage_all();
    assert_eq!(p.check_changed().finding_messages("acme/lint").len(), 1);
}

/// 04.76: a rule of a workspace's root that watches its members' manifests speaks after an edit of one.
#[test]
fn s04_76_f_a_members_manifest_is_judged_after_its_edit() {
    let p = Project::new();
    let mut lock = shell_lint("grep -q new m/unit.toml && { echo 'the lock is stale'; exit 1; }; true");
    lock["when"] = json!({"not": {"unit": "member"}});
    lock["scope"] = json!({"files": ["unit.lock"]});
    lock["enforce"][0]["when_changed"] = json!(["**/unit.toml"]);
    p.pack(&Pack::new("acme").ecosystem(json!({"workspaces": {"units": ["unit.toml"]}})).rule("lock", lock));
    p.file("unit.toml", "a = 1\n").file("m/unit.toml", "a = 1\n").file("unit.lock", "1\n").commit("base");
    p.apply();

    let s = p.session().started().prompted("add a dependency");
    s.write_through("m/unit.toml", "new = 1\n").batch.has_context("the lock is stale");
}

/// 04.76: where a files action judges the edited file, what the rule watches has all of them read at the end of the turn.
#[test]
fn s04_76_g_a_configuration_edit_starts_no_whole_run_in_its_batch() {
    let p = Project::new();
    let mut lint = shell_lint("echo 'whole run'; exit 1");
    lint["scope"] = json!({"files": ["*.txt"]});
    lint["enforce"][0]["on_files"] = json!({"shell": "true {files}"});
    lint["enforce"][0]["when_changed"] = json!(["lint.cfg"]);
    p.pack(&Pack::new("acme").rule("lint", lint));
    p.file("a.txt", "x\n").file("lint.cfg", "1\n").commit("base");
    p.apply();

    let s = p.session().started().prompted("raise the level");
    s.write_through("lint.cfg", "2\n").batch.context_lacks("whole run");
    s.stop().blocks("whole run");
}

/// 04.63: names are asked of a file that holds one of them already, so of none that is not there.
#[test]
fn s04_63_d_a_file_that_is_not_there_lacks_no_name() {
    let p = Project::new();
    let beside = json!({"first": ["index.cfg"], "names": [{"capture": "^def ([a-z]+)"}]});
    let entry = json!({"files": "*.txt", "beside": beside, "says": "{beside} lacks {missing}"});
    p.pack(&Pack::new("acme").rule("listed", one_entry(entry)));
    p.file("notes.md", "x\n").commit("base");

    p.file("a.txt", "def one\n").stage_all();

    p.check_changed().no_finding("acme/listed");
}

/// 04.79: a formatter that checks nothing itself: a file is badly formatted when what the tool prints for it differs.
#[test]
fn s04_79_b_what_the_tool_prints_says_whether_a_file_is_formatted() {
    let run = |filter: &str| {
        let mut tool = forge_tests::gg::gg();
        let words = ["-c", &format!("alias.fmt=!{filter}; :"), "fmt", "{file}"];
        tool["operations"]["fmt"] = json!({"formats": "stdin", "args": words});
        let mut rule = rule_with("The texts are formatted.", json!({"format": "gg"}), "x \n");
        rule["scope"] = json!({"files": ["*.txt"]});
        let p = Project::new();
        p.pack(&Pack::new("acme").tool("gg", tool).rule("format", rule));
        p.file("good.txt", "x\n").file("bad.txt", "x  \n").file("bad.md", "x  \n");
        p.check()
    };

    let judged = run("sed 's/ *$//'");
    assert_eq!(judged.finding_paths("acme/format"), ["bad.txt"]);
    assert_eq!(judged.finding_messages("acme/format"), ["The texts are formatted."]);

    // one that fails says why, and judges no file; one that prints nothing leaves the file as it is (06.148)
    let failed = run("echo 'cannot parse' >&2; exit 3").finding_messages("acme/format");
    assert!(failed.len() == 1 && failed[0].contains("cannot parse"), "{failed:?}");
    run("true").no_finding("acme/format");
}

/// 04.130: exit 1 says that something is wrong, whether or not the output reads as findings.
#[rstest::rstest]
#[case::lines(json!({"lines": "^(?P<path>\\S+):(?P<line>[0-9]+) (?P<message>.*)$"}))]
#[case::a_document(json!({"json": "items.*", "fields": {"message": "text"}}))]
fn s04_130_b_an_unread_failure_is_its_output(#[case] findings: Value) {
    let p = Project::new();
    let entry = json!({"shell": "echo 'cannot start: broken' >&2; exit 1", "findings": findings});
    p.pack(&Pack::new("acme").rule("starts", one_entry(entry)));
    p.file("a.txt", "x\n");

    let messages = p.check().finding_messages("acme/starts");

    assert!(messages.len() == 1 && messages[0].contains("cannot start: broken"), "{messages:?}");
}

/// Each finding of `rule`: its line, its severity, its message; by line.
fn finding_rows(run: &forge_tests::Run, rule: &str) -> Vec<(u64, String, String)> {
    let text = |f: &Value, key: &str| f[key].as_str().unwrap_or_default().to_owned();
    let findings = run.findings_of(rule);
    let mut rows: Vec<_> = findings
        .iter()
        .map(|f| (f["line"].as_u64().unwrap_or_default(), text(f, "severity"), text(f, "message")))
        .collect();
    rows.sort();
    rows
}

#[test]
fn s04_75_a_shell_command_runs_in_each_file_directory_or_project() {
    let p = Project::new();
    let entry = |shell: &str, each: &str| {
        let mut rule = one_entry(json!({"shell": shell, "in_each": each}));
        rule["scope"] = json!({"files": ["**/*.txt"]});
        rule
    };
    let ls = "echo $(basename \"$PWD\"): {files}; exit 1";
    p.pack(
        &Pack::new("acme")
            .rule("file", entry("grep -q MARK {file} || exit 0; echo marked; exit 1", "file"))
            .rule("directory", entry(ls, "directory"))
            .rule("project", entry(ls, "module.cfg"))
            .rule("folder", entry(ls, "app/")),
    );
    p.file("a/module.cfg", "").file("a/one.txt", "MARK\n").file("a/sub/two.txt", "x\n");
    p.file("a/deep/module.cfg", "").file("a/deep/three.txt", "MARK\n").file("b/app/four.txt", "x\n");

    let run = p.check();

    // a finding that names no path is about the file of its run, or says the directory
    let at = |rule: &str| {
        let mut out = run.finding_messages(rule);
        out.sort();
        out
    };
    assert_eq!(run.finding_paths("acme/file"), ["a/deep/three.txt", "a/one.txt"], "{run:?}");
    assert_eq!(
        at("acme/directory"),
        ["a/deep: deep: three.txt", "a/sub: sub: two.txt", "a: a: one.txt", "b/app: app: four.txt"],
        "{run:?}"
    );
    // each project has the files no project below it holds; `app/` is a project by its folder
    assert_eq!(at("acme/project"), ["a: one.txt sub/two.txt", "deep: three.txt"], "{run:?}");
    assert_eq!(at("acme/folder"), ["b: app/four.txt"], "{run:?}");
}

/// A project whose `api` is a unit, with a rule running a tool configured by the key `tool.gg` of `shared.toml`.
fn configured_above() -> Project {
    // git runs an alias at the top of a repository, and where it was started in the copy of the base
    let raised = "cat shared.toml ../shared.toml 2>/dev/null | grep -q 'level = 2'";
    let script = format!("{raised} && printf 'api/a.txt:1:found\\n'; true");
    let mut tool = forge_tests::gg::gg_out(&script, Some(forge_tests::gg::out_findings()));
    tool["config"] = json!({"files": [{"files": "shared.toml", "key": "tool.gg"}]});
    let mut rule = forge_tests::gg::run_rule("gg", "out");
    rule["when"] = json!({"files": ["pyproject.toml"]});
    rule["enforce"][0]["when_changed"] = json!(["shared.toml"]);
    let p = Project::new();
    p.pack(&Pack::new("acme").tool("gg", tool).rule("read", rule));
    p.file("shared.toml", "[tool.gg]\nlevel = 1\n\n[tool.other]\nlevel = 1\n");
    p.file("api/pyproject.toml", &pyproject("api")).file("api/a.txt", "x\n").commit("base");
    p
}

#[test]
fn s04_76_c_the_configuration_a_tool_reads_is_watched_wherever_it_is() {
    let p = configured_above();

    // what changed is another tool's
    p.file("shared.toml", "[tool.gg]\nlevel = 1\n\n[tool.other]\nlevel = 2\n").stage_all();
    p.check_changed().not_ran("acme/read");

    p.file("shared.toml", "[tool.gg]\nlevel = 2\n\n[tool.other]\nlevel = 1\n").stage_all();
    p.check_changed().ran("acme/read");

    // not after an edit: the end of the turn says it
    let p = configured_above();
    p.apply();
    let s = p.session().started().prompted("raise the level");
    s.write_through("shared.toml", "[tool.gg]\nlevel = 2\n").batch.context_lacks("found");
    s.stop().blocks("found");
}

#[test]
fn s04_76_d_a_configuration_above_a_member_has_its_queries_read_again() {
    let p = Project::new();
    p.file(".sqlfluff", "[sqlfluff]\ndialect = postgres\n");
    p.file("api/pyproject.toml", "[project]\nname = \"api\"\nversion = \"0\"\ndependencies = [\"sqlfluff\"]\n");
    p.file("api/queries/orders.sql", "SELECT 1\n").commit("base");

    p.file(".sqlfluff", "[sqlfluff]\ndialect = sqlite\n").stage(&[".sqlfluff"]);

    // sqlfluff is not installed: a run that is due says so
    let run = p.check_changed();
    assert!(run.notes().iter().any(|n| n["about"] == "sql/sqlfluff"), "{run:?}");
}

#[test]
fn s04_77_base_branch_refuses_fixes() {
    let p = Project::new();
    let mut rule = files_rule("Branch check.", merge(frozen(), json!({"base": "branch"})));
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
