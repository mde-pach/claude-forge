//! 03.1–03.13: conditions, their truth, sites and reasons.

use forge_tests::{Pack, Project, json};

use super::fixtures::*;
use forge_tests::fixtures::*;
use forge_tests::report::{entry, finding_tuples};

#[test]
fn s03_1_a_condition_is_atoms_all_any_not() {
    let p = Project::new();
    p.pack(&marked_when(
        "acme",
        json!({
            "files": ["one.flag"],
            "any": [{"files": ["two.flag"]}, {"all": [{"files": ["three.flag"]}, {"files": ["four.flag"]}]}],
            "not": {"files": ["off.flag"]},
        }),
    ));
    p.file("a.txt", "MARK\n").file("one.flag", "");

    assert!(!active_at_root(&p, "acme"), "one.flag alone: the `any` fails");
    p.file("three.flag", "");
    assert!(!active_at_root(&p, "acme"), "three.flag without four.flag: the inner `all` fails");
    p.file("four.flag", "");
    assert!(active_at_root(&p, "acme"), "one.flag, and the inner `all`");
    p.file("off.flag", "");
    assert!(!active_at_root(&p, "acme"), "the `not` fails");
}

#[test]
fn s03_1_b_a_number_equals_itself_in_every_format() {
    let p = Project::new();
    let places = ["a.toml", "a.json", "a.jsonc", "a.yaml"].into_iter().flat_map(|f| [(f, "whole"), (f, "float")]);
    let equals = |to: &str| {
        let atoms: Vec<String> =
            places.clone().map(|(f, at)| format!("      - {{key: {at}, files: {f}, equals: {to}}}\n")).collect();
        format!(
            "description: No MARK left.\nwhen:\n  all:\n{}enforce:\n  - grep: {{pattern: MARK}}\ntests:\n  match: [{{files: {{a.txt: MARK}}}}]\n",
            atoms.concat().replace("      -", "    -")
        )
    };
    p.pack(&Pack::new("acme").rule("one", equals("1").as_str()).rule("one-dot-zero", equals("1.0").as_str()));
    let json = "{\"whole\": 1, \"float\": 1.0}\n";
    p.file("a.toml", "whole = 1\nfloat = 1.0\n").file("a.json", json).file("a.jsonc", json);
    p.file("a.yaml", "whole: 1\nfloat: 1.0\n").file("a.txt", "MARK\n");

    let run = p.check();

    run.has_finding_at("acme/one", "a.txt").has_finding_at("acme/one-dot-zero", "a.txt");
}

#[test]
fn s03_2_an_absent_condition_holds() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("marker", marker_rule()));
    p.file("a.txt", "MARK\n");

    p.check().has_finding_at("acme/marker", "a.txt");
}

#[test]
fn s03_3_a_condition_is_judged_per_unit() {
    let p = Project::new();
    p.pack(&units_pack());
    p.pack(&Pack::new("acme").rule("marker", marker_when(json!({"files": ["on.flag"]}))));
    unit(&p, "api");
    unit(&p, "web");
    p.file("api/on.flag", "").file("api/a.txt", "MARK\n").file("web/a.txt", "MARK\n").file("a.txt", "MARK\n");
    assert_eq!(p.check().finding_paths("acme/marker"), ["api/a.txt"]);

    p.file("on.flag", "");
    assert_eq!(p.check().finding_paths("acme/marker"), ["a.txt", "api/a.txt", "web/a.txt"]);
}

#[test]
fn s03_3_b_a_condition_naming_the_unit_kind_applies_only_in_the_units_it_holds_in() {
    let rules = || {
        Pack::new("acme")
            .rule("member", marker_when(json!({"unit": "member"})))
            .rule("not-member", marker_when(json!({"not": {"unit": "member"}})))
            .rule("root", marker_when(json!({"unit": ["root"]})))
            .rule("project", marker_when(json!({"unit": "project"})))
    };
    // a root whose declaration names libs/one: the root, and a member
    let ws = Project::new();
    ws.pack(&Pack::new("ws").ecosystem(json!({"workspaces": {
        "units": ["unit.toml"],
        "members": [{"files": "ws.json", "key": "members"}],
    }})));
    ws.pack(&rules());
    ws.file("ws.json", r#"{"members": ["libs/*"]}"#).file("libs/one/unit.toml", "");
    ws.file("a.txt", "MARK\n").file("libs/one/a.txt", "MARK\n");
    let run = ws.check();
    assert_eq!(run.finding_paths("acme/member"), ["libs/one/a.txt"]);
    // holding at the root does not mean every unit here (03.3)
    assert_eq!(run.finding_paths("acme/not-member"), ["a.txt"]);
    assert_eq!(run.finding_paths("acme/root"), ["a.txt"]);
    run.no_finding("acme/project");

    // no declaration: each package is its own project root
    let projects = Project::new();
    projects.pack(&units_pack()).pack(&rules());
    unit(&projects, "api");
    projects.file("a.txt", "MARK\n").file("api/a.txt", "MARK\n");
    let run = projects.check();
    assert_eq!(run.finding_paths("acme/project"), ["api/a.txt"]);
    assert_eq!(run.finding_paths("acme/not-member"), ["a.txt", "api/a.txt"]);
    run.no_finding("acme/member");
}

#[test]
fn s03_4_truth_combines_as_kleene_logic() {
    let p = Project::new();
    let env = json!({"env": {"ACME_X": "."}});
    p.pack(
        &Pack::new("acme")
            // any(unknown, true) is true; all(unknown, false) is false; not(unknown) is unknown
            .rule("any-true", marker_when(json!({"any": [env, {"files": ["here.flag"]}]})))
            .rule("all-false", marker_when(json!({"all": [env, {"files": ["absent.flag"]}]})))
            .rule("not-unknown", marker_when(json!({"not": env}))),
    );
    p.file("here.flag", "");

    let report = p.status_json();

    assert!(entry(&report["rules"], "acme/any-true").is_some(), "{report:#}");
    assert!(entry(&report["rules"], "acme/not-unknown").is_some(), "{report:#}");
    assert!(entry(&report["rules"], "acme/all-false").is_none(), "{report:#}");
}

#[test]
fn s03_5_a_run_atom_at_plan_time_reads_nothing() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("marker", marker_when(json!({"env": {"ACME_X": "."}}))));

    let without = p.forge(["status", "--json"]);
    let with = p.forge_cmd().args(["status", "--json"]).env("ACME_X", "1").run();

    without.success();
    with.success();
    let (without, with) = (without.json(), with.json());
    let marker = entry(&without["rules"], "acme/marker");
    assert!(marker.is_some(), "the rule is not in effect while its atom waits for the run: {without:#}");
    assert_eq!(marker, entry(&with["rules"], "acme/marker"));
}

#[test]
fn s03_9_a_plan_time_false_deactivates_and_unknown_keeps() {
    let p = Project::new();
    p.pack(&units_pack());
    p.pack(&Pack::new("acme").rule("marker", marker_when(json!({"files": ["on.flag"], "env": {"ACME_X": "."}}))));
    unit(&p, "api");
    unit(&p, "web");
    p.file("api/on.flag", "").file("api/a.txt", "MARK\n").file("web/a.txt", "MARK\n");

    // api: unknown at plan time, so active, and its run atom holds at run time; web: false at plan time
    let run = p.check_with("ACME_X", "1");

    assert_eq!(run.finding_paths("acme/marker"), ["api/a.txt"]);
}

#[test]
fn s03_10_a_run_judges_the_remaining_run_atoms() {
    let p = Project::new();
    p.pack(&facts_pack());
    let mut rule = marker_when(json!({"facts": {"acme.mode": "on"}}));
    rule["unmet"] = json!("set ACME_MODE to check text files");
    p.pack(&Pack::new("acme").rule("marker", rule));
    p.file("a.txt", "MARK\n");

    let skipped = p.check();
    skipped.no_finding("acme/marker");
    assert!(
        skipped.notes().iter().any(|n| n["about"] == "acme/marker"
            && n["text"].as_str().is_some_and(|t| t.contains("skipped: set ACME_MODE to check text files"))),
        "{skipped:?}"
    );
    skipped.not_ran("acme/marker");

    p.check_with("ACME_MODE", "1").has_finding_at("acme/marker", "a.txt");
}

#[test]
fn s03_11_status_shows_the_failing_branch_in_one_line() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .child(marked_when("sub", json!({"all": [{"files": ["present.flag"]}, {"files": ["never.flag"]}]})))
            .rule("other", marker_when(json!({"files": ["absent.flag"]}))),
    );
    p.file("present.flag", "");

    let text = p.status_text();

    let pack =
        text.lines().find(|l| l.contains("acme/sub") && l.contains("not active")).unwrap_or_else(|| panic!("{text}"));
    assert!(pack.contains("never.flag") && !pack.contains("present.flag"), "{pack}");
    let rule = text.lines().find(|l| l.contains("acme/other")).unwrap_or_else(|| panic!("{text}"));
    assert!(rule.contains("absent.flag"), "{rule}");
}

#[test]
fn s03_12_explain_prints_the_whole_reason_tree() {
    let p = Project::new();
    p.pack(&marked_when("acme", json!({"all": [{"files": ["present.flag"]}, {"files": ["never.flag"]}]})));
    p.file("present.flag", "");

    let run = p.forge(["explain", "acme"]);

    run.success().stdout_has("present.flag").stdout_has("never.flag");
}

#[test]
fn s03_13_a_deferred_condition_is_shown_as_judged_when_it_runs() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("marker", marker_when(json!({"env": {"ACME_X": "."}}))));

    let text = p.status_text();

    let line = text.lines().find(|l| l.contains("judged when it runs: ")).unwrap_or_else(|| panic!("{text}"));
    assert!(line.contains("ACME_X"), "{line}");
}

#[test]
fn s03_10_b_a_file_git_ignores_is_read_when_the_rule_runs() {
    let p = Project::new();
    let when = json!({"files": [".env.local", ".env"], "on_disk": true, "content": "^MODE=on"});
    p.pack(&Pack::new("acme").rule("marker", marker_when(when)));
    p.file(".gitignore", ".env\n").file("a.txt", "MARK\n").file(".env", "MODE=off\n");

    assert!(entry(&p.status_json()["rules"], "acme/marker").is_some());
    p.check().no_finding("acme/marker");

    p.file(".env", "MODE=on\n");
    p.check().has_finding_at("acme/marker", "a.txt");
}

#[test]
fn s03_74_an_installed_package_is_what_the_units_environment_has_whatever_is_declared() {
    let p = Project::new();
    let when = |condition| Pack::new("acme").rule("marker", marker_when(condition));
    p.file(
        "package.json",
        r#"{"name": "app", "private": true, "workspaces": ["pkgs/*"], "dependencies": {"left": "^1.0.0"}}"#,
    );
    p.file("pkgs/a/package.json", r#"{"name": "a", "version": "0.0.0"}"#);
    p.file(".gitignore", "node_modules/\n").file("a.txt", "MARK\n").file("pkgs/a/a.txt", "MARK\n");
    let found = |condition| {
        p.pack(&when(condition));
        let run = p.check();
        let mut files: Vec<String> = finding_tuples(&run, "acme/marker").into_iter().map(|(file, _, _)| file).collect();
        files.sort();
        files
    };

    // declared, not installed
    let absent = found(json!({"installed": "npm:left"}));
    assert_eq!(absent, Vec::<String>::new());

    // installed at another version than the declared one; in one member, at a third
    p.file("node_modules/left/package.json", r#"{"name": "left", "version": "2.1.0"}"#);
    p.file("pkgs/a/node_modules/left/package.json", r#"{"name": "left", "version": "3.0.0"}"#);
    assert_eq!(found(json!({"installed": "npm:left ^2.0.0"})), ["a.txt"]);
    assert_eq!(found(json!({"installed": "npm:left ^3.0.0"})), ["pkgs/a/a.txt"]);
    assert_eq!(found(json!({"installed": "npm:left ^2.0.0", "in": "repository"})), ["a.txt", "pkgs/a/a.txt"]);
    assert_eq!(found(json!({"installed": ["npm:right", "npm:left >=2.0.0"]})), ["a.txt", "pkgs/a/a.txt"]);

    // a version that cannot be read
    p.file("node_modules/left/package.json", "{}");
    assert_eq!(found(json!({"installed": "npm:left"})), ["pkgs/a/a.txt"]);
}

/// 03.74: one file can say all that is installed (Composer's), and only it is read.
#[test]
fn s03_74_d_a_file_of_the_environment_lists_what_is_installed() {
    let p = Project::new();
    p.pack(&Pack::new("in").rule("marker", marker_when(json!({"installed": "composer:acme/left >=1.2.0 <1.3.0"}))));
    p.file("composer.json", r#"{"name": "acme/app", "require": {"acme/left": "^1.0"}}"#).file("a.txt", "MARK\n");
    let installed = |name: &str| {
        let listed = json!({"packages": [{"name": name, "version": "v1.2.3.4"}], "dev": true});
        p.file("vendor/autoload.php", "<?php\n").file("vendor/composer/installed.json", &listed.to_string());
        p.check().finding_paths("in/marker")
    };

    assert!(installed("acme/right").is_empty());
    assert_eq!(installed("acme/left"), ["a.txt"]);
}

#[test]
fn s03_74_c_an_installed_python_package_is_there_by_its_normal_name_at_its_own_version() {
    let p = Project::new();
    p.pack(&Pack::new("any").rule("marker", marker_when(json!({"installed": "pypi:Typing.Extensions"}))));
    p.pack(
        &Pack::new("in").rule("marker", marker_when(json!({"installed": "pypi:typing-extensions >=4.12.0 <4.13.0"}))),
    );
    p.pack(&Pack::new("out").rule("marker", marker_when(json!({"installed": "pypi:typing-extensions >=4.13.0"}))));
    p.pack(&Pack::new("six").rule("marker", marker_when(json!({"installed": "pypi:six"}))));
    p.pack(&Pack::new("egg").rule("marker", marker_when(json!({"installed": "pypi:acme-egg >=1.2.0 <1.3.0"}))));
    p.file(".gitignore", ".venv/\n").file("a.txt", "MARK\n");
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0\"\ndependencies = [\"typing-extensions\", \"six\"]\n",
    );
    p.venv(".venv").uv(["pip", "install", "--quiet", "--python", ".venv", "typing-extensions==4.12.2"]).run().success();
    // as setuptools installs without a wheel
    p.file(".venv/lib/python3.12/site-packages/acme_egg-1.2.0-py3.12.egg-info/PKG-INFO", "Name: acme-egg\n");

    let run = p.check_all();

    run.no_finding("out/marker").no_finding("six/marker");
    run.has_finding("any/marker").has_finding("in/marker").has_finding("egg/marker");
}

#[test]
fn s03_74_b_a_package_installed_under_an_alias_is_there_at_its_own_version() {
    let p = Project::new();
    p.pack(&Pack::new("six").rule("marker", marker_when(json!({"installed": "npm:left >=6.0.0 <7.0.0"}))));
    p.pack(&Pack::new("seven").rule("marker", marker_when(json!({"installed": "npm:left >=7.0.0"}))));
    p.file("package.json", r#"{"name": "app", "dependencies": {"left": "npm:@acme/left6@^6.0.2"}}"#);
    p.file(".gitignore", "node_modules/\n").file("a.txt", "MARK\n");
    p.file("node_modules/left/package.json", r#"{"name": "@acme/left6", "version": "6.0.2"}"#);

    let run = p.check();

    run.has_finding_at("six/marker", "a.txt");
    run.no_finding("seven/marker");
}
