//! 04.78–04.86: fixes, rule tests, and what is in effect here.

use forge_tests::{Pack, Project, Value, json};

use super::{applied, base, drop_field, grep_files_shell, pack_test};
use crate::s02_packs::support::*;

/// A rule whose lint `files` action reports `MARK` in `.txt` files, with this `fix`.
fn fixable(fix: Value) -> Value {
    json!({
        "description": "No MARK in text files.",
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"run": {"phase": "lint", "whole": {"shell": "true"}, "files": {"shell": grep_files_shell("MARK")}}}],
        "fix": fix,
        "tests": {"match": [{"files": {"a.txt": "MARK\n"}}]},
    })
}

/// The shell command replacing `MARK` by `done` in `{files}`.
const SED_FIX: &str =
    "for f in {files}; do sed 's/MARK/done/' \"$f\" > \"$f.tmp\" && mv \"$f.tmp\" \"$f\"; done";

#[test]
fn s04_78_a_fix_without_check_applies_before_the_rules_run() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "marks",
        fixable(json!({"apply": {"shell": SED_FIX}, "applied": "replaced the marks in {files}"})),
    ));
    p.file("README.md", "x\n").commit("init");
    applied(&p);

    let cycle = p.session().write_through("a.txt", "MARK\n");
    p.assert_file_eq("a.txt", "done\n");
    cycle.batch.context_lacks("MARK found");
}

#[test]
fn s04_79_requires_limits_the_fix_to_units_where_its_paths_exist() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "marks",
        fixable(json!({"apply": {"shell": SED_FIX}, "requires": ["fix.enabled"]})),
    ));
    p.file("README.md", "x\n").commit("init");
    applied(&p);

    let cycle = p.session().write_through("a.txt", "MARK\n");
    p.assert_file_eq("a.txt", "MARK\n");
    cycle.batch.has_context("MARK found");
}

#[test]
fn s04_80_applied_advice_and_the_needed_finding() {
    let fix = json!({
        "check": {"shell": "! grep -q MARK {files}"},
        "apply": {"shell": SED_FIX},
        "applied": "replaced the marks in {files}",
        "needed": "the marks are not replaced",
    });
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("marks", fixable(fix)));
    p.file("README.md", "x\n").commit("init");
    applied(&p);
    let cycle = p.session().write_through("a.txt", "MARK\n");
    cycle
        .batch
        .has_context("Advice: replaced the marks in a.txt");

    // The commit check applies no fix: the check fails and the needed finding takes the rule's place.
    p.file("b.txt", "MARK\n").stage(&["b.txt"]);
    let run = check_changed(&p);
    let messages = finding_messages(&run, "acme/marks");
    assert_eq!(messages.len(), 1, "{run:?}");
    assert!(
        messages[0].starts_with("the marks are not replaced: run `")
            && messages[0].ends_with("`, then add it and commit again."),
        "{messages:?}"
    );
}

#[test]
fn s04_81_reports_needs_a_lint_files_action() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "marks",
        json!({
            "description": "No MARK.",
            "enforce": [{"run": {"phase": "test", "whole": {"shell": "true"}}}],
            "fix": {"apply": {"shell": SED_FIX}, "reports": true},
            "tests": {"match": [{"files": {"a.txt": "MARK\n"}}]},
        }),
    ));
    assert_rejected(&p, "acme/rules/marks.yaml", "/fix");
}

#[test]
fn s04_82_tests_are_required_but_for_tool_only_rules() {
    let p = Project::new();
    let mut rule = marker_rule();
    drop_field(&mut rule, "tests");
    p.pack(&Pack::new("acme").rule("marker", rule));
    assert_rejected(&p, "acme/rules/marker.yaml", "");

    let p = Project::new();
    let mut rule = marker_rule();
    rule["tests"] = json!({"no_match": [{"files": {"a.txt": "fine\n"}}]});
    p.pack(&Pack::new("acme").rule("marker", rule));
    assert_rejected(&p, "acme/rules/marker.yaml", "/tests");

    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "no-eval",
        json!({"description": "No eval.", "enforce": [{"tool": {"tool": "ruff", "codes": ["S307"]}}]}),
    ));
    p.assert_loads();
}

#[test]
fn s04_83_a_fixture_case_commits_head_then_writes_the_change() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "few",
        json!({
            "description": "No more MARK.",
            "scope": {"files": ["**/*.txt"]},
            "enforce": [{"grep": {"pattern": "MARK", "mode": "no-increase"}}],
            "tests": {
                "match": [{"head": {"a.txt": "MARK\n"}, "files": {"a.txt": "MARK\nMARK\n"}}],
                "no_match": [{"head": {"a.txt": "MARK\nMARK\n"}, "files": {"a.txt": "MARK\n"}}],
            },
        }),
    ));

    let run = pack_test(&p, "acme/few");
    run.success();
    let cases = run.json_lines();
    assert_eq!(cases.len(), 2, "{run:?}");
    assert!(cases.iter().all(|c| c["outcome"] == "pass"), "{run:?}");
}

#[test]
fn s04_84_a_case_passes_by_its_expectation() {
    let p = Project::new();
    let mut rule = marker_rule();
    let case = |text: &str| json!({"files": {"a.txt": text}});
    rule["tests"] = json!({"match": [case("MARK\n"), case("fine\n")], "no_match": [case("fine\n"), case("MARK\n")]});
    p.pack(&Pack::new("acme").rule("marker", rule));

    let run = pack_test(&p, "acme/marker");
    run.exit(1);
    let outcomes: Vec<(Value, Value)> = run
        .json_lines()
        .iter()
        .map(|c| (c["expect"].clone(), c["outcome"].clone()))
        .collect();
    assert_eq!(outcomes.len(), 4, "{run:?}");
    assert_eq!(
        outcomes.iter().filter(|(_, o)| o == "pass").count(),
        2,
        "{outcomes:?}"
    );
    assert!(
        outcomes.contains(&(json!("match"), json!("pass")))
            && outcomes.contains(&(json!("no_match"), json!("pass"))),
        "{outcomes:?}"
    );
}

#[test]
fn s04_85_a_case_naming_a_code_is_expected_by_the_audit() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "no-eval",
        json!({
            "description": "No eval.",
            "enforce": [{"tool": {"tool": "ruff", "codes": ["S307"]}}],
            "tests": {"match": [{"code": "S307", "files": {"app.py": "eval('1')\n"}}]},
        }),
    ));

    let run = pack_test(&p, "acme/no-eval");
    run.success();
    assert!(
        run.json_lines().iter().all(|c| c["outcome"] == "pass"),
        "{run:?}"
    );
}

#[test]
fn s04_86_status_says_why_an_enforcement_is_not_in_effect() {
    let p = Project::new();
    p.role(
        "acme-empty",
        json!({"description": "Nothing here.", "files": ["nowhere/*.txt"]}),
    );
    let mut rule = marker_rule();
    rule["scope"] = json!({"files": ["@acme-empty"]});
    p.pack(&Pack::new("acme").rule("marker", rule));
    p.file("a.txt", "MARK\n");
    base(&p);

    let entry = status_entry(&p, "rules", "acme/marker");
    // Report JSON (11): each enforcement is `{kind, enforced, why?, audit?}`
    let enforcement = &entry["enforcements"][0];
    assert_eq!(enforcement["enforced"], json!(false), "{entry:#}");
    assert!(
        text_of(&enforcement["why"]).contains("acme-empty"),
        "{entry:#}"
    );
}
