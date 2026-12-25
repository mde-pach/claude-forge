//! 03.53–03.61, 03.63: `ecosystem.yaml`, the engine data, regular expressions.

use forge_tests::{LoadIssues, Pack, Project, json};

use forge_tests::fixtures::*;

// ----- Data the engine reads -----

#[test]
fn s03_56_packs_give_engine_data_keys_and_the_project_overrides_them() {
    // engine data needs no consumer of its own (02.38); the project's key replaces the pack's
    let p = Project::new();
    let on = json!({"key": "on", "file": "app.acfg", "is": "number"});
    p.pack(
        &Pack::new("acme")
            .data("config-formats", json!({"*.acfg": "kv-lines"}))
            .rule("no-stray", forge_tests::merge(no_stray("stray"), json!({"when": on}))),
    );
    p.file("app.acfg", "on = 1\n").file("a.stray", "x\n");
    p.check().no_finding("acme/no-stray");

    p.data("config-formats", json!({"*.acfg": "toml"}));
    p.check().has_finding_at("acme/no-stray", "a.stray");
}

/// The manager `acmepm`, used where `acme.lock` is, whose commands run by `exec`.
fn acme_pm(exec: &str) -> forge_tests::Value {
    json!({
        "ecosystems": {"acmeeco": {"manager": "acme.pm"}},
        "facts": {"acme.pm": "none"},
        "signals": {"acme.pm": [{"rank": 10, "value": "acmepm", "when": {"files": ["acme.lock"]}}]},
        "managers": {"acmepm": {"ecosystem": "acmeeco", "says": "Use acmepm.", "exec": exec}},
    })
}

/// A rule: no `.stray` file, whose message is `says`.
fn no_stray(says: &str) -> forge_tests::Value {
    json!({
        "description": "No stray files.",
        "enforce": [{"files": {"says": says, "forbidden": {"files": ["**/*.stray"]}}}],
        "tests": {"match": [{"files": {"a.stray": "x\n"}}]},
    })
}

/// A language whose comment lines start with `#`.
fn acme_language() -> forge_tests::Value {
    json!({"languages": {"acmecfg": {"files": ["*.acfg"], "comments": ["#"]}}})
}

/// A rule: `.acfg` files the base had stay as they were, comment lines aside (03.58).
fn frozen_rule() -> forge_tests::Value {
    json!({
        "description": ".acfg files are not changed.",
        "enforce": [{"files": {"says": "{file} is frozen", "immutable": {"files": ["*.acfg"], "compare": {"comments": true}}}}],
        "tests": {"match": [{"head": {"app.acfg": "value = 1\n"}, "files": {"app.acfg": "value = 2\n"}}]},
    })
}

#[test]
fn s03_57_a_message_says_how_the_units_manager_runs_a_command() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme").ecosystem(acme_pm("acmex")).rule("no-stray", no_stray("run {managers[acme.pm].exec} tidy")),
    );
    p.file("a.stray", "x\n");
    // no manager named none: the fact's value
    assert_eq!(p.check().finding_messages("acme/no-stray"), ["run none tidy"]);

    p.file("acme.lock", "");
    assert_eq!(p.check().finding_messages("acme/no-stray"), ["run acmex tidy"]);
}

#[test]
fn s03_58_a_language_says_which_lines_are_only_comments() {
    let p = Project::new();
    p.pack(&Pack::new("acme").ecosystem(acme_language()).rule("frozen", frozen_rule()));
    p.file("app.acfg", "# a comment\nvalue = 1\n").commit("init");

    // a changed comment line is no change
    p.file("app.acfg", "# another comment\nvalue = 1\n").stage(&["app.acfg"]);
    p.check_changed().no_finding("acme/frozen");

    // a changed value is
    p.file("app.acfg", "# a comment\nvalue = 2\n").stage(&["app.acfg"]);
    p.check_changed().has_finding_at("acme/frozen", "app.acfg");
}

#[test]
fn s03_59_config_formats_give_a_settings_file_its_format() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .data("config-formats", json!({"settings.acme": "toml"}))
            .rule("named", json!({
                "description": "settings.acme names the project.",
                "enforce": [{"settings": ["settings.acme"], "check": [{"key": "name", "must": "be_set", "says": "{key} is missing"}]}],
                "tests": {"match": [{"files": {"settings.acme": "other = 1\n"}}]},
            })),
    );
    p.file("settings.acme", "other = 1\n").commit("init");
    p.file("settings.acme", "other = 2\n").stage(&["settings.acme"]);
    p.check_changed().no_finding("acme/named");

    // a condition's `key` reads the file in the same format
    let c = Project::new();
    c.pack(&Pack::new("acme").data("config-formats", json!({"settings.acme": "toml"})).rule(
        "strict",
        json!({
            "description": "A strict project keeps no a.txt.",
            "when": {"key": "strict", "file": "settings.acme"},
            "enforce": [{"files": {"says": "{file} is there", "forbidden": {"files": ["a.txt"]}}}],
            "tests": {"match": [{"files": {"settings.acme": "strict = true\n", "a.txt": "x\n"}}]},
        }),
    ));
    c.file("settings.acme", "strict = true\n").file("a.txt", "x\n");
    c.check().has_finding_at("acme/strict", "a.txt");

    let q = Project::new();
    q.pack(&Pack::new("acme").rule("named", json!({
        "description": "settings.zzz names the project.",
        "enforce": [{"settings": ["settings.zzz"], "check": [{"key": "name", "must": "be_set", "says": "{key} is missing"}]}],
        "tests": {"match": [{"files": {"settings.zzz": "other = 1\n"}}]},
    })));
    q.assert_refused_at(".forge/packs/acme/rules/named.yaml", "/enforce/0/settings/0");
}

#[test]
fn s03_60_apply_uses_the_first_hook_manager_found_by_rank() {
    let p = Project::new();
    p.pack(&Pack::new("acme").data(
        "hook-managers",
        json!({
            "acmehooks": {
                "rank": 1,
                "detect": [".acme-hooks"],
                "block": "shell",
            },
        }),
    ));
    p.file(".acme-hooks", "#!/bin/sh\n").commit("init");

    p.forge(["apply", "--yes", "--pre-commit"]).success();

    p.assert_file_has(".acme-hooks", "check --changed");
    p.assert_absent(".git/hooks/pre-commit");
}

#[test]
fn s03_63_test_blocks_find_a_test_files_tests() {
    let p = Project::new();
    // pytest as a dependency activates python/pytest, whose test blocks the rule `code/no-test-edits` reads
    p.file(
        "pyproject.toml",
        "[project]\nname = \"x\"\nversion = \"0\"\n\n[dependency-groups]\ndev = [\"pytest>=8\"]\n",
    );
    p.file(
        "tests/test_math.py",
        "def test_add():\n    assert 1 + 1 == 2\n\n\ndef test_sub():\n    assert 2 - 1 == 1\n",
    );
    p.commit("init");
    p.apply();
    let s = p.session();
    s.prompt("tidy the tests");

    // the python entry of `test-blocks` finds `test_add`: changing it asks, naming it
    let changed = s.pre_tool(&s.edit("tests/test_math.py", "assert 1 + 1 == 2", "assert True"));
    changed.asks("test_add");
    // a new test is not one that existed when the turn opened
    let added = s.pre_tool(&s.edit(
        "tests/test_math.py",
        "def test_sub():",
        "def test_mul():\n    assert 2 * 2 == 4\n\n\ndef test_sub():",
    ));
    added.not_refused();
}

// ----- Regular expressions -----

#[test]
fn s03_61_regexes_have_look_around_and_backreferences() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule("lookbehind", grep_rule_in("No bar after foo.", "(?<=foo)bar", &["**/*.txt"], "foobar\n"))
            .rule("doubled", grep_rule_in("No doubled word.", "\\b(\\w+) \\1\\b", &["**/*.txt"], "the the\n")),
    );
    p.file("a.txt", "foobar\n").file("b.txt", "bazbar\n").file("c.txt", "say the the word\n");

    let run = p.check();

    assert_eq!(run.finding_paths("acme/lookbehind"), ["a.txt"]);
    assert_eq!(run.finding_paths("acme/doubled"), ["c.txt"]);
}
