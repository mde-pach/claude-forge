//! 04.1–04.20: the rule file, scope, `when`, severity, hint and review.

use forge_tests::{Pack, Project, json};

use super::{applied, drop_field, notes_text, rule_with, without_python};
use crate::s02_packs::support::*;

// ----- the rule file -----

#[test]
fn s04_1_rule_id_is_pack_and_stem_and_id_fields_are_refused() {
    let p = Project::new();
    p.pack(&marked("acme"));
    p.file("a.txt", "MARK\n");
    check(&p).has_finding_at("acme/marker", "a.txt");

    for field in ["id", "name", "pack"] {
        let p = Project::new();
        let mut rule = marker_rule();
        rule[field] = json!("acme/other");
        p.pack(&Pack::new("acme").rule("marker", rule));
        assert_rejected(
            &p,
            ".forge/packs/acme/rules/marker.yaml",
            &format!("/{field}"),
        );
    }
}

#[test]
fn s04_2_description_is_one_line_and_the_finding_text() {
    let p = Project::new();
    p.pack(&marked("acme"));
    p.file("a.txt", "MARK\n");
    let run = check(&p);
    let finding = &run.findings_of("acme/marker")[0];
    assert_eq!(finding["message"], "No MARK left in text files.");
    assert_eq!(finding["agent_text"], "a.txt:1 No MARK left in text files.");

    for bad in ["Two\nlines.", "A\ttab."] {
        let p = Project::new();
        let mut rule = marker_rule();
        rule["description"] = json!(bad);
        p.pack(&Pack::new("acme").rule("marker", rule));
        assert_rejected(&p, "acme/rules/marker.yaml", "/description");
    }
}

#[test]
fn s04_3_a_rule_without_enforcement_is_refused() {
    for enforce in [Some(json!([])), None] {
        let p = Project::new();
        let mut rule = marker_rule();
        match enforce {
            Some(empty) => rule["enforce"] = empty,
            None => {
                drop_field(&mut rule, "enforce");
            }
        }
        p.pack(&Pack::new("acme").rule("marker", rule));
        assert_rejected(&p, "acme/rules/marker.yaml", "");
    }
}

#[test]
fn s04_4_an_entry_has_exactly_one_kind_and_no_unknown_field() {
    let p = Project::new();
    let mut rule = marker_rule();
    rule["enforce"] = json!([{"grep": {"pattern": "MARK"}, "files": {"says": "x", "forbidden": {"files": ["*.log"]}}}]);
    p.pack(&Pack::new("acme").rule("marker", rule));
    assert_rejected(&p, "acme/rules/marker.yaml", "/enforce/0");

    let p = Project::new();
    let mut rule = marker_rule();
    rule["enforce"] = json!([{}]);
    p.pack(&Pack::new("acme").rule("marker", rule));
    assert_rejected(&p, "acme/rules/marker.yaml", "/enforce/0");

    let p = Project::new();
    let mut rule = marker_rule();
    rule["enforce"][0]["grep"]["colour"] = json!("red");
    p.pack(&Pack::new("acme").rule("marker", rule));
    assert_rejected(&p, "acme/rules/marker.yaml", "/enforce/0/grep/colour");
}

// ----- scope -----

#[test]
fn s04_5_without_scope_every_file_of_the_unit_is_judged() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "marker",
        rule_with(
            "No MARK anywhere.",
            json!({"grep": {"pattern": "MARK"}}),
            "MARK\n",
        ),
    ));
    // outside `docs/` and Markdown: grep never reads files of a role marked `prose` (04.32)
    p.file("a.txt", "MARK\n")
        .file("src/b.cfg", "MARK\n")
        .file("c.cfg", "MARK\n");

    let run = check(&p);
    assert_eq!(
        finding_paths(&run, "acme/marker"),
        ["a.txt", "c.cfg", "src/b.cfg"]
    );
}

#[test]
fn s04_6_scope_language_judges_only_that_language_and_an_unknown_one_is_refused() {
    let p = Project::new();
    without_python(&p);
    let mut rule = marker_rule();
    rule["scope"] = json!({"language": "python"});
    p.pack(&Pack::new("acme").rule("marker", rule));
    p.file("a.py", "# MARK\n").file("a.txt", "MARK\n");
    assert_eq!(finding_paths(&check(&p), "acme/marker"), ["a.py"]);

    let p = Project::new();
    let mut rule = marker_rule();
    rule["scope"] = json!({"language": "klingon"});
    p.pack(&Pack::new("acme").rule("marker", rule));
    assert_rejected(&p, "acme/rules/marker.yaml", "/scope/language");
}

#[test]
fn s04_7_scope_globs_are_per_unit_with_exclusions_and_roles() {
    let p = Project::new();
    p.pack(&units_pack());
    let mut rule = marker_rule();
    rule["scope"] = json!({"files": ["src/*.txt", "!src/skip.txt"]});
    p.pack(&Pack::new("acme").rule("marker", rule));
    unit(&p, "svc");
    p.file("src/a.txt", "MARK\n")
        .file("src/skip.txt", "MARK\n")
        .file("svc/src/b.txt", "MARK\n")
        .file("svc/other.txt", "MARK\n");
    assert_eq!(
        finding_paths(&check(&p), "acme/marker"),
        ["src/a.txt", "svc/src/b.txt"]
    );

    let p = Project::new();
    p.role(
        "notes",
        json!({"description": "Notes.", "files": ["notes/*.txt"]}),
    );
    p.role(
        "nothing",
        json!({"description": "No file.", "files": ["none/*.txt"]}),
    );
    let mut by_role = marker_rule();
    by_role["scope"] = json!({"files": ["@notes"]});
    let mut empty_role = marker_rule();
    empty_role["scope"] = json!({"files": ["@nothing"]});
    p.pack(
        &Pack::new("acme")
            .rule("notes", by_role)
            .rule("nothing", empty_role),
    );
    p.file("notes/a.txt", "MARK\n").file("b.txt", "MARK\n");
    let run = check(&p);
    assert_eq!(finding_paths(&run, "acme/notes"), ["notes/a.txt"]);
    run.no_finding("acme/nothing");
}

#[test]
fn s04_8_an_anchored_glob_matches_from_the_root_and_never_outside() {
    let p = Project::new();
    p.pack(&units_pack());
    let mut rule = marker_rule();
    rule["scope"] = json!({"files": ["/top/*.txt"]});
    p.pack(&Pack::new("acme").rule("marker", rule));
    unit(&p, "svc");
    p.file("top/a.txt", "MARK\n")
        .file("svc/top/b.txt", "MARK\n");
    assert_eq!(finding_paths(&check(&p), "acme/marker"), ["top/a.txt"]);

    // A file written outside the repository is matched by its absolute path by a glob that is not anchored only.
    let p = Project::new();
    let loose = grep_rule("Loose MARK found.", "MARK", &["**/*.txt"], "MARK\n");
    let anchored = grep_rule("Anchored MARK found.", "MARK", &["/**/*.txt"], "MARK\n");
    p.pack(
        &Pack::new("acme")
            .rule("loose", loose)
            .rule("anchored", anchored),
    );
    p.file("README.md", "x\n").commit("init");
    applied(&p);
    let outside = p.home().join("notes/out.txt").display().to_string();
    let cycle = p.session().write_through(&outside, "MARK\n");
    cycle.batch.has_context("Loose MARK found.");
    cycle.batch.context_lacks("Anchored MARK found.");
}

#[test]
fn s04_9_scratch_files_are_judged_only_with_scope_scratch() {
    let p = Project::new();
    let mut scratch = grep_rule("Scratch MARK found.", "MARK", &["**/*.txt"], "MARK\n");
    scratch["scope"]["scratch"] = json!(true);
    let plain = grep_rule("Plain MARK found.", "MARK", &["**/*.txt"], "MARK\n");
    p.pack(
        &Pack::new("acme")
            .rule("scratch", scratch)
            .rule("plain", plain),
    );
    p.file("README.md", "x\n").commit("init");
    applied(&p);

    let file = p.tmp().join("try.txt").display().to_string();
    let cycle = p.session().write_through(&file, "MARK\n");
    cycle.batch.has_context("Scratch MARK found.");
    cycle.batch.context_lacks("Plain MARK found.");
}

#[test]
fn s04_10_a_finding_out_of_scope_is_dropped() {
    let p = Project::new();
    let mut rule = rule_with(
        "Reports two files.",
        super::shell_run("printf 'other/x.txt:1 out of scope\\nsrc/a.txt:1 in scope\\n'; exit 1"),
        "x\n",
    );
    rule["scope"] = json!({"files": ["src/**"]});
    p.pack(&Pack::new("acme").rule("two", rule));
    p.file("src/a.txt", "x\n").file("other/x.txt", "x\n");

    let run = check(&p);
    assert_eq!(finding_paths(&run, "acme/two"), ["src/a.txt"]);
}

// ----- when -----

#[test]
fn s04_11_a_rule_is_active_where_its_pack_is_and_its_when_holds() {
    let p = Project::new();
    let mut rule = marker_rule();
    rule["when"] = json!({"files": ["enable.flag"]});
    p.pack(&Pack::new("acme").rule("marker", rule));
    p.file("a.txt", "MARK\n");
    check(&p).no_finding("acme/marker");

    p.file("enable.flag", "");
    check(&p).has_finding_at("acme/marker", "a.txt");
}

/// A pack declaring the machine fact `acme.mode` (`on` where `ACME_MODE` is set) and a rule that needs it on.
fn machine_fact_pack(unmet: Option<&str>) -> Pack {
    let mut rule = json!({
        "description": "No MARK while the mode is on.",
        "scope": {"files": ["**/*.txt"]},
        "when": {"facts": {"acme.mode": "on"}},
        "enforce": [{"grep": {"pattern": "MARK"}}],
    });
    if let Some(unmet) = unmet {
        rule["unmet"] = json!(unmet);
    }
    Pack::new("acme")
        .ecosystem(json!({
            "facts": {"acme.mode": {"description": "Whether the acme mode is on here.", "otherwise": "off"}},
            "signals": {"acme.mode": [{"rank": 10, "value": "on", "when": {"env": {"var": "ACME_MODE"}}}]},
        }))
        .rule("moded", rule)
}

#[test]
fn s04_12_a_machine_fact_when_is_judged_when_the_rule_runs() {
    let p = Project::new();
    p.pack(&machine_fact_pack(Some("set ACME_MODE to check this")));
    p.file("a.txt", "MARK\n");

    let run = check(&p);
    run.no_finding("acme/moded");
    assert!(
        notes_text(&run).contains("skipped: set ACME_MODE to check this"),
        "{run:?}"
    );

    let run = p
        .forge_cmd()
        .args(["check", "--json"])
        .env("ACME_MODE", "1")
        .run();
    run.has_finding_at("acme/moded", "a.txt");

    // Without `unmet`, the skip is silent.
    let p = Project::new();
    p.pack(&machine_fact_pack(None));
    p.file("a.txt", "MARK\n");
    let run = check(&p);
    run.no_finding("acme/moded");
    assert!(!notes_text(&run).contains("skipped:"), "{run:?}");
}

#[test]
fn s04_13_unmet_without_a_machine_fact_when_is_refused() {
    let p = Project::new();
    let mut rule = marker_rule();
    rule["unmet"] = json!("never says anything");
    p.pack(&Pack::new("acme").rule("marker", rule));
    assert_rejected(&p, "acme/rules/marker.yaml", "/unmet");
}

// ----- severity, hint and review -----

#[test]
fn s04_14_the_default_severity_is_error() {
    let p = Project::new();
    p.pack(&marked("acme"));
    p.file("a.txt", "MARK\n");
    let run = check(&p);
    run.exit(1);
    assert_eq!(run.findings_of("acme/marker")[0]["severity"], "error");
}

#[test]
fn s04_15_an_advice_rule_gives_only_advice() {
    let p = Project::new();
    let mut rule = marker_rule();
    rule["severity"] = json!("advice");
    p.pack(&Pack::new("acme").rule("marker", rule));
    p.file("a.txt", "MARK\n").file("b.txt", "MARK MARK\n");

    let run = check(&p);
    run.exit(0);
    let findings = run.findings_of("acme/marker");
    assert_eq!(findings.len(), 2);
    assert!(
        findings.iter().all(|f| f["severity"] == "advice"),
        "{run:?}"
    );
}

#[test]
fn s04_16_advice_in_turn_is_advice_in_the_turn_and_an_error_elsewhere() {
    let p = Project::new();
    let mut rule = marker_rule();
    rule["severity"] = json!("advice-in-turn");
    p.pack(&Pack::new("acme").rule("marker", rule));
    p.file("README.md", "x\n").commit("init");
    applied(&p);

    let cycle = p.session().write_through("a.txt", "MARK\n");
    cycle
        .batch
        .has_context("a.txt:1 Advice: No MARK left in text files.");

    let run = check(&p);
    run.exit(1);
    assert_eq!(run.findings_of("acme/marker")[0]["severity"], "error");
}

#[test]
fn s04_17_advice_reads_with_the_advice_prefix_and_an_advice_description_is_linted() {
    let p = Project::new();
    let mut rule = marker_rule();
    rule["severity"] = json!("advice");
    p.pack(&Pack::new("acme").rule("marker", rule));
    p.file("a.txt", "MARK\n");
    let run = check(&p);
    assert_eq!(
        run.findings_of("acme/marker")[0]["agent_text"],
        "a.txt:1 Advice: No MARK left in text files."
    );

    let p = Project::new();
    let mut rule = marker_rule();
    rule["description"] = json!("Advice: no MARK left in text files.");
    p.pack(&Pack::new("acme").rule("marker", rule));
    let run = validate(&p);
    run.success();
    assert!(
        run.json_lines().iter().any(|i| i["severity"] == "warning"
            && i["file"]
                .as_str()
                .unwrap_or("")
                .contains("acme/rules/marker.yaml")),
        "{run:?}"
    );
}

#[test]
fn s04_18_the_hint_is_read_once_after_the_findings() {
    let p = Project::new();
    let mut rule = marker_rule();
    rule["hint"] = json!("Replace each MARK with the real text.");
    p.pack(&Pack::new("acme").rule("marker", rule));
    p.file("README.md", "x\n").commit("init");
    applied(&p);

    let cycle = p.session().write_through("a.txt", "MARK\nMARK\n");
    let context = cycle.batch.context().unwrap_or_default();
    assert_eq!(
        context
            .matches("Replace each MARK with the real text.")
            .count(),
        1,
        "{context}"
    );
    let hint_at = context.find("Replace each MARK").expect("the hint");
    assert!(
        context.rfind("a.txt:2").is_some_and(|at| at < hint_at),
        "{context}"
    );
}

#[test]
fn s04_19_accept_hint_gives_the_fixed_hint_and_excludes_hint() {
    let p = Project::new();
    let mut rule = marker_rule();
    rule["accept_hint"] = json!(true);
    p.pack(&Pack::new("acme").rule("marker", rule));
    p.file("README.md", "x\n").commit("init");
    applied(&p);
    let cycle = p.session().write_through("a.txt", "MARK\n");
    cycle
        .batch
        .has_context("Restore it, or ask the user to accept this change.");

    let p = Project::new();
    let mut rule = marker_rule();
    rule["accept_hint"] = json!(true);
    rule["hint"] = json!("Another hint.");
    p.pack(&Pack::new("acme").rule("marker", rule));
    assert_rejected(&p, "acme/rules/marker.yaml", "");
}

#[test]
fn s04_20_review_is_accepted_only_with_test_edits() {
    let p = Project::new();
    let mut rule = marker_rule();
    rule["review"] = json!("Is this change intended?");
    p.pack(&Pack::new("acme").rule("marker", rule));
    assert_rejected(&p, "acme/rules/marker.yaml", "/review");

    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "kept-tests",
        json!({
            "description": "Existing tests are kept.",
            "review": "Did the task ask to change these tests?",
            "enforce": [{"run": {"phase": "test", "whole": {"function": "test-edits"}}}],
            "tests": {"match": [{"head": {"tests/a.txt": "one\n"}, "files": {"tests/a.txt": "two\n"}}]},
        }),
    ));
    p.assert_loads();
}
