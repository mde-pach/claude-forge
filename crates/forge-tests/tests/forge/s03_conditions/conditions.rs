//! 03.1–03.13: conditions, their truth, sites and reasons.

use forge_tests::{Pack, Project, json};

use super::fixtures::*;
use forge_tests::fixtures::*;
use forge_tests::report::entry;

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
    let active = |p: &Project| !p.check().findings_of("acme/marker").is_empty();

    assert!(!active(&p), "one.flag alone: the `any` fails");
    p.file("three.flag", "");
    assert!(!active(&p), "three.flag without four.flag: the inner `all` fails");
    p.file("four.flag", "");
    assert!(active(&p), "one.flag, and the inner `all`");
    p.file("off.flag", "");
    assert!(!active(&p), "the `not` fails");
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
fn s03_4_truth_combines_as_kleene_logic() {
    let p = Project::new();
    let env = json!({"env": {"var": "ACME_X"}});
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
    p.pack(&Pack::new("acme").rule("marker", marker_when(json!({"env": {"var": "ACME_X"}}))));

    let without = p.forge(["status", "--json"]);
    let with = p.forge_cmd().args(["status", "--json"]).env("ACME_X", "1").run();

    without.success();
    with.success();
    assert_eq!(entry(&without.json()["rules"], "acme/marker"), entry(&with.json()["rules"], "acme/marker"));
}

#[test]
fn s03_6_a_plan_time_site_refuses_run_atoms_and_machine_facts() {
    let p = Project::new();
    p.pack(&marked_when("acme", json!({"env": {"var": "ACME_X"}})));
    let issue = p.assert_refused_at(".forge/packs/acme/pack.yaml", "/when");
    assert!(issue["message"].as_str().unwrap_or_default().contains("env"), "{issue:#}");

    let q = Project::new();
    q.pack(&facts_pack());
    q.pack(&marked_when("acme", json!({"facts": {"acme.mode": "on"}})));
    let issue = q.assert_refused_at(".forge/packs/acme/pack.yaml", "/when");
    assert!(issue["message"].as_str().unwrap_or_default().contains("acme.mode"), "{issue:#}");
}

#[test]
fn s03_7_an_atom_a_site_does_not_allow_is_refused() {
    // `rules` is allowed only in a setup's and a setup action's `when`
    let p = Project::new();
    p.pack(&marked_when("acme", json!({"rules": ["acme/marker"]})));
    p.assert_refused_at(".forge/packs/acme/pack.yaml", "/when");

    // a signal's `when` takes no `packs` atom
    let q = Project::new();
    q.pack(&Pack::new("acme").ecosystem(json!({
        "facts": {"acme.kind": {"description": "A kind.", "otherwise": "none"}},
        "signals": {"acme.kind": [{"rank": 10, "value": "a", "when": {"packs": ["code"]}}]},
    })));
    q.assert_refused_at(".forge/packs/acme/ecosystem.yaml", "/signals");
}

#[test]
fn s03_8_a_fact_atom_names_a_value_the_fact_can_take() {
    let p = Project::new();
    p.pack(&facts_pack());
    p.pack(&marked_when("acme", json!({"facts": {"acme.kind": "purple"}})));
    p.assert_refused_at(".forge/packs/acme/pack.yaml", "/when");

    let q = Project::new();
    q.pack(&facts_pack());
    q.pack(&marked_when("acme", json!({"facts": {"acme.kind": ["a", "none"]}})));
    q.assert_loads();
}

#[test]
fn s03_9_a_plan_time_false_deactivates_and_unknown_keeps() {
    let p = Project::new();
    p.pack(&units_pack());
    p.pack(&Pack::new("acme").rule("marker", marker_when(json!({"files": ["on.flag"], "env": {"var": "ACME_X"}}))));
    unit(&p, "api");
    unit(&p, "web");
    p.file("api/on.flag", "").file("api/a.txt", "MARK\n").file("web/a.txt", "MARK\n");

    // api: unknown at plan time, so active, and its run atom holds at run time; web: false at plan time
    let run = checked_with(&p, "ACME_X", "1");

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
        skipped.notes().iter().any(|n| n["rule"] == "acme/marker"
            && n["text"].as_str().is_some_and(|t| t.contains("skipped: set ACME_MODE to check text files"))),
        "{skipped:?}"
    );
    assert!(!forge_tests::run::array_at(&skipped.json(), "ran").iter().any(|r| r == "acme/marker"));

    checked_with(&p, "ACME_MODE", "1").has_finding_at("acme/marker", "a.txt");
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
    p.pack(&Pack::new("acme").rule("marker", marker_when(json!({"env": {"var": "ACME_X"}}))));

    let text = p.status_text();

    let line = text.lines().find(|l| l.contains("judged when it runs: ")).unwrap_or_else(|| panic!("{text}"));
    assert!(line.contains("ACME_X"), "{line}");
}

/// `forge check --json` with one more variable, which must run.
#[track_caller]
fn checked_with(p: &Project, key: &str, value: &str) -> forge_tests::Run {
    let run = p.forge_cmd().args(["check", "--json"]).env(key, value).run();
    assert!(matches!(run.code, 0 | 1), "the check did not run\n{run:?}");
    run
}
