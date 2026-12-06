//! 03.53–03.61, 03.63: `ecosystem.yaml`, the engine data, regular expressions.

use forge_tests::{Pack, Project, json};

use super::fixtures::*;
use crate::s02_packs::support::*;

// ----- `ecosystem.yaml` -----

#[test]
fn s03_53_an_ecosystem_is_declared_once_and_referenced_declared() {
    let twice = Project::new();
    twice.pack(&Pack::new("one").ecosystem(json!({"ecosystems": {"acmeeco": {"description": "Test packages."}}})));
    twice.pack(&Pack::new("two").ecosystem(json!({"ecosystems": {"acmeeco": {"description": "Test packages."}}})));
    assert_rejected_saying(&twice, "acmeeco");

    let undeclared = Project::new();
    undeclared.pack(&marked_when("acme", json!({"dep": {"ecosystem": "nowhere", "name": "x"}})));
    assert_rejected(&undeclared, ".forge/packs/acme/pack.yaml", "/when");
}

#[test]
fn s03_54_an_ecosystems_code_names_resolve_to_known_code() {
    let p = Project::new();
    p.pack(&Pack::new("acme").ecosystem(json!({
        "ecosystems": {"acmeeco": {"description": "Test packages.", "names": "no-such-names"}},
    })));
    assert_rejected(&p, ".forge/packs/acme/ecosystem.yaml", "/ecosystems/acmeeco/names");

    // a child of the bundled python pack names python's code
    let q = Project::new();
    deps_ecosystem(&q, json!({}));
    q.assert_loads();
}

#[test]
fn s03_55_forms_and_readers_are_code_of_their_kind() {
    let p = Project::new();
    deps_ecosystem(
        &p,
        json!({"dependencies": [{"rank": 10, "ecosystem": "acmedeps", "files": "deps.toml", "format": "toml",
                                 "read": [{"key": "deps", "form": "toml-packages"}]}]}),
    );
    assert_rejected(&p, "acmedeps/ecosystem.yaml", "/dependencies/0");

    let q = Project::new();
    deps_ecosystem(
        &q,
        json!({"locks": [{"rank": 10, "ecosystem": "acmedeps", "lock": "deps.lock", "reader": "requirements"}]}),
    );
    assert_rejected(&q, "acmedeps/ecosystem.yaml", "/locks/0");
}

// ----- Data the engine reads -----

#[test]
fn s03_56_packs_give_engine_data_keys_and_the_project_overrides_them() {
    // engine data needs no consumer of its own (02.38); the project's key replaces the pack's
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .data("comments", json!({"acmecfg": {"files": ["*.acfg"], "prefixes": [";"]}}))
            .rule("frozen", frozen_rule()),
    );
    p.data("comments", json!({"acmecfg": {"files": ["*.acfg"], "prefixes": ["#"]}}));
    p.file("app.acfg", "# a comment\nvalue = 1\n").commit("init");
    p.file("app.acfg", "# another comment\nvalue = 1\n").stage(&["app.acfg"]);

    check_changed(&p).no_finding("acme/frozen");
}

/// A rule: `.acfg` files the base had stay as they were, comment lines aside (03.58's `comments` data).
fn frozen_rule() -> forge_tests::Value {
    json!({
        "description": ".acfg files are not changed.",
        "enforce": [{"files": {"says": "{file} is frozen", "immutable": {"files": ["*.acfg"], "compare": {"comments": true}}}}],
        "tests": {"match": [{"head": {"app.acfg": "value = 1\n"}, "files": {"app.acfg": "value = 2\n"}}]},
    })
}

#[test]
fn s03_57_lock_entries_are_named_by_the_managers_fact() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .ecosystem(json!({
                "ecosystems": {"acmeeco": {"description": "Test packages.", "manager": "acme.pm"}},
                "facts": {"acme.pm": {"description": "The package manager.", "otherwise": "none"}},
                "signals": {"acme.pm": [{"rank": 10, "value": "acmepm", "when": {"files": ["acme.lock"]}}]},
            }))
            .data("locks", json!({"acmepm": {
                "files": ["acme.lock"], "default": "acme.lock", "manifest": "acme.toml", "command": "acmepm lock",
            }}))
            .rule("no-stray", json!({
                "description": "No stray files.",
                "enforce": [{"files": {"says": "{file} is stray; run {locks[acme.pm].command}", "forbidden": {"files": ["**/*.stray"]}}}],
                "tests": {"match": [{"files": {"a.stray": "x\n"}}]},
            })),
    );
    p.file("acme.lock", "").file("a.stray", "x\n");

    let run = check(&p);

    assert_eq!(finding_messages(&run, "acme/no-stray"), ["a.stray is stray; run acmepm lock"]);
}

#[test]
fn s03_58_comments_data_says_which_lines_are_only_comments() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .data("comments", json!({"acmecfg": {"files": ["*.acfg"], "prefixes": ["#"]}}))
            .rule("frozen", frozen_rule()),
    );
    p.file("app.acfg", "# a comment\nvalue = 1\n").commit("init");

    // a changed comment line is no change
    p.file("app.acfg", "# another comment\nvalue = 1\n").stage(&["app.acfg"]);
    check_changed(&p).no_finding("acme/frozen");

    // a changed value is
    p.file("app.acfg", "# a comment\nvalue = 2\n").stage(&["app.acfg"]);
    check_changed(&p).has_finding_at("acme/frozen", "app.acfg");
}

#[test]
fn s03_59_config_formats_give_a_keys_place_its_format() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .data("config-formats", json!({"settings.acme": "toml"}))
            .rule("named", json!({
                "description": "settings.acme names the project.",
                "enforce": [{"keys": {"files": [{"file": "settings.acme"}], "assert": [{"key": "name", "present": "required", "says": "{key} is missing"}]}}],
                "tests": {"match": [{"files": {"settings.acme": "other = 1\n"}}]},
            })),
    );
    p.file("settings.acme", "other = 1\n").commit("init");
    p.file("settings.acme", "other = 2\n").stage(&["settings.acme"]);
    check_changed(&p).no_finding("acme/named");

    let q = Project::new();
    q.pack(&Pack::new("acme").rule("named", json!({
        "description": "settings.zzz names the project.",
        "enforce": [{"keys": {"files": [{"file": "settings.zzz"}], "assert": [{"key": "name", "present": "required", "says": "{key} is missing"}]}}],
        "tests": {"match": [{"files": {"settings.zzz": "other = 1\n"}}]},
    })));
    assert_rejected(&q, ".forge/packs/acme/rules/named.yaml", "/enforce/0");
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
                "installed": {"hooks_path": [".acme"]},
                "install": "acmehooks install",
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
    p.forge(["apply", "--yes"]).success();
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
            .rule("lookbehind", grep_rule("No bar after foo.", "(?<=foo)bar", &["**/*.txt"], "foobar\n"))
            .rule("doubled", grep_rule("No doubled word.", "\\b(\\w+) \\1\\b", &["**/*.txt"], "the the\n")),
    );
    p.file("a.txt", "foobar\n").file("b.txt", "bazbar\n").file("c.txt", "say the the word\n");

    let run = check(&p);

    assert_eq!(finding_paths(&run, "acme/lookbehind"), ["a.txt"]);
    assert_eq!(finding_paths(&run, "acme/doubled"), ["c.txt"]);
}
