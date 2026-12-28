//! 04.78–04.86: fixes, rule tests, and what is in effect here.

use forge_tests::{Pack, Project, Value, json};

use super::grep_files_shell;
use forge_tests::fixtures::*;
use forge_tests::gg::{gg_out, out_findings};

/// A rule whose lint files action reports `MARK` in `.txt` files, with this `fix`.
fn fixable(fix: Value) -> Value {
    json!({
        "description": "No MARK in text files.",
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"shell": "true", "phase": "lint", "on_files": {"shell": grep_files_shell("MARK")}}],
        "fix": fix,
        "tests": {"match": [{"files": {"a.txt": "MARK\n"}}]},
    })
}

#[test]
fn s04_78_a_fix_without_check_applies_before_the_rules_run() {
    let p = ready(&[Pack::new("acme").rule("marks", fixable(json!({"shell": SED_FIX})))]);

    let cycle = p.session().write_through("a.txt", "MARK\n");
    p.assert_file_eq("a.txt", "done\n");
    cycle.batch.context_lacks("MARK found");
}

#[test]
fn s04_80_applied_advice() {
    let p = ready(&[Pack::new("acme").rule("marks", fixable(json!({"shell": SED_FIX})))]);
    let cycle = p.session().write_through("a.txt", "MARK\n");
    cycle.batch.has_context("Advice: Forge applied safe fixes to a.txt.");
}

/// A pack whose rule `marks` lints `.txt` files with an operation that notes its files in `runs` and finds `BAD`, and
/// fixes them with one that writes `done` for `MARK`; `findings`: that one says the `BAD` it leaves.
fn fixer(runs: &std::path::Path, findings: bool) -> Pack {
    let bad = "grep -Hn BAD \"$@\"; true";
    let mut tool = gg_out(&format!("sh -c 'echo \"$@\" >> {}; {bad}' sh", runs.display()), Some(out_findings()));
    let sed = "for f; do sed s/MARK/done/ \"$f\" > \"$f.tmp\"; mv \"$f.tmp\" \"$f\"; done";
    let fix = format!("alias.fix=!sh -c '{sed}; {bad}' sh");
    tool["operations"]["fix"] = json!({"args": ["-c", fix, "fix", "{files}"]});
    if findings {
        tool["operations"]["fix"]["findings"] = out_findings();
    }
    tool["operations"]["out"]["args"].as_array_mut().expect("the words of out").push(json!("{files}"));
    let mut marks = fixable(json!({"run": "gg/fix"}));
    marks["enforce"][0]["on_files"] = json!({"run": "gg/out"});
    marks["scope"]["files"] = json!(["**/*.txt", "lint.cfg"]);
    marks["tests"]["match"] = json!([{"files": {"a.txt": "BAD\n"}}]);
    Pack::new("acme").tool("gg", tool).rule("marks", marks)
}

#[test]
fn s04_81_what_a_fix_finds_is_the_lint_of_an_edit() {
    let p = Project::new();
    let runs = p.sandbox().join("lint.log");
    p.pack(&fixer(&runs, true));
    p.file("README.md", "x\n").commit("init");
    p.apply();

    let cycle = p.session().write_through("a.txt", "MARK\nBAD\n");

    p.assert_file_eq("a.txt", "done\nBAD\n");
    cycle.batch.has_context("a.txt:2");
    assert!(!runs.exists(), "the files action ran after its fix had said what it finds");

    // of an operation without `findings`, what the fix prints says nothing: the lint does
    p.pack(&fixer(&runs, false));
    p.session().write_through("a.txt", "MARK\nBAD\nmore\n").batch.has_context("a.txt:2");
    assert!(runs.exists(), "the files action did not run");
}

#[test]
fn s04_81_b_the_lint_runs_where_the_fix_did_not_have_the_last_word() {
    let p = Project::new();
    let runs = p.sandbox().join("lint.log");
    // a second rule's fix gives each file a title, once
    let mut title = fixable(
        json!({"shell": "for f in {files}; do grep -q '^#' \"$f\" || { { echo '# title'; cat \"$f\"; } > \"$f.tmp\"; mv \"$f.tmp\" \"$f\"; }; done"}),
    );
    title["scope"]["files"] = json!(["titled/*.txt"]);
    title["tests"]["match"] = json!([{"files": {"titled/a.txt": "MARK\n"}}]);
    p.pack(&fixer(&runs, true).rule("title", title));
    p.file("README.md", "x\n").commit("init");
    p.apply();
    let ran = || std::fs::read_to_string(&runs).unwrap_or_default();

    // the file was rewritten after the fix read it: its lines moved
    p.session().write_through("titled/a.txt", "MARK\nBAD\n").batch.has_context("a.txt:3").context_lacks("a.txt:2");
    assert_eq!(ran(), "titled/a.txt\n");

    // the configuration a tool lints itself is a file of its rule: read after an edit as the others are
    p.session().write_through("lint.cfg", "BAD\n").batch.has_context("lint.cfg:1");
}

#[test]
fn s04_83_a_fixture_case_commits_head_then_writes_the_change() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "few",
        json!({
            "description": "No more MARK.",
            "scope": {"files": ["**/*.txt"]},
            "enforce": [{"grep": "MARK", "mode": "no-increase"}],
            "tests": {
                "match": [{"head": {"a.txt": "MARK\n"}, "files": {"a.txt": "MARK\nMARK\n"}}],
                "no_match": [{"head": {"a.txt": "MARK\nMARK\n"}, "files": {"a.txt": "MARK\n"}}],
            },
        }),
    ));

    let run = p.pack_test(&["acme/few"]);
    run.success();
    let cases = run.json_lines();
    assert_eq!(cases.len(), 2, "{run:?}");
    assert!(cases.iter().all(|c| c["outcome"] == "pass"), "{run:?}");
}

#[test]
fn s04_83_c_a_case_says_which_files_are_executable() {
    let p = Project::new();
    let script = json!({"text": "#!/bin/sh\n", "executable": true});
    p.pack(&Pack::new("acme").rule(
        "scripts",
        json!({
            "description": "A script is executable.",
            "enforce": [{"files": "bin/*", "executable": true, "forbidden": true}],
            "tests": {
                "match": [{"files": {"bin/run": script}}, {"head": {"a.txt": "x\n"}, "files": {"bin/run": script}}],
                // the case before wrote it executable
                "no_match": [{"files": {"bin/run": "#!/bin/sh\n"}}, {"head": {"bin/run": script}, "files": {"bin/run": "#!/bin/sh\n"}}],
            },
        }),
    ));

    let run = p.pack_test(&["acme/scripts"]);

    let cases = run.success().json_lines();
    assert!(cases.len() == 4 && cases.iter().all(|c| c["outcome"] == "pass"), "{run:?}");
}

#[test]
fn s04_83_b_a_fails_case_passes_when_the_failure_says_what_it_expects() {
    // the tool fails when the change holds `broken.txt`, saying why on stderr
    let script = "if [ -f broken.txt ]; then printf 'reading\\nbroken.txt: no closing quote\\n' >&2; exit 4; fi";
    let p = Project::new();
    let mut rule = forge_tests::gg::run_rule("gg", "out");
    rule["tests"]["fails"] = json!([
        {"files": {"broken.txt": "x\n"}, "says": "reading | broken.txt: no closing quote"},
        {"files": {"broken.txt": "x\n"}, "says": "something else"},
    ]);
    p.pack(
        &Pack::new("acme")
            .tool("gg", forge_tests::gg::gg_out(script, Some(forge_tests::gg::out_findings())))
            .rule("todo", rule),
    );

    let run = p.pack_test(&["acme/todo"]);

    run.exit(1);
    let fails: Vec<Value> =
        run.json_lines().into_iter().filter(|c| c["expect"] == "fails").map(|c| c["outcome"].clone()).collect();
    assert_eq!(fails, [json!("pass"), json!("fail")], "{run:?}");
}

/// The packages of `tests.deps` are declared in the case's project: in the manifest the ecosystem starts, or in the
/// case's own, where one it declares already keeps its version.
#[rstest::rstest]
#[case::keys("acme.json", r#"{"private": true}"#, json!({"deps": {"{name}": "{version}"}}), json!({"key": "deps.*", "fields": {"name": "{key}", "version": "."}}), r#"{"deps": {"left": "1.0.0"}}"#)]
#[case::items("acme.toml", "[acme]\n", json!({"acme": {"deps": ["{name}={version}"]}}), json!({"key": "acme.deps.*", "lines": "^(?P<name>[^=]+)=(?P<version>.+)$"}), "[acme]\ndeps = [\"left=1.0.0\"]\n")]
#[case::line("acme.mod", "acme 1", json!("need {name} {version}"), json!({"lines": "^need (?P<name>\\S+) (?P<version>\\S+)$"}), "acme 1\nneed left 1.0.0\n")]
fn s04_83_c_a_test_s_packages_are_declared_as_the_ecosystem_says(
    #[case] file: &str,
    #[case] start: &str,
    #[case] add: Value,
    #[case] read: Value,
    #[case] own: &str,
) {
    let p = Project::new();
    p.pack(&Pack::new("acme-packages").when(json!({"files": ["never.flag"]})).ecosystem(json!({
        "ecosystems": {"acme": {"test_manifest": {"file": file, "start": start, "add": add}}},
        "dependencies": [{"rank": 1, "ecosystem": "acme", "files": file, "read": read}],
    })));
    let changed = |head: Value| json!({"head": head, "files": {"a.txt": "MARK\n"}});
    // the packages are at 2.0.0, but where the case declares one itself
    let rule = |when: &str, cases: Value| json!({"when": {"dep": when}, "tests": {"deps": ["acme:left 2.0.0", "acme:right 2.0.0"], "match": cases}});
    p.pack(&marked_with("started", rule("acme:left 2.0.0", json!([changed(json!({}))]))));
    p.pack(&marked_with("kept", rule("acme:left 1.0.0", json!([changed(json!({file: own}))]))));
    p.pack(&marked_with(
        "added",
        rule("acme:right 2.0.0", json!([changed(json!({file: own})), {"files": {"a.txt": "MARK\n", file: own}}])),
    ));

    p.pack_test(&["started/marker", "kept/marker", "added/marker"]).success();
}

/// The bundled ecosystems declare a test's packages, none installed where no tool reads them.
#[rstest::rstest]
#[case::go("go:example.com/left")]
#[case::cargo("cargo:left")]
#[case::ruby("rubygems:left")]
#[case::php("composer:acme/left")]
fn s04_83_d_a_bundled_ecosystem_declares_a_test_s_packages(#[case] package: &str) {
    let p = Project::new();
    p.pack(&marked_with(
        "acme",
        json!({
            "when": {"dep": format!("{package} 1.2.3")},
            "tests": {"deps": [format!("{package} 1.2.3")], "match": [{"files": {"a.txt": "MARK\n"}}]},
        }),
    ));

    p.pack_test(&["acme/marker"]).success();
}

/// 02.64 is one finding case of `pack test`; here, all four of an expectation and an outcome.
#[test]
fn s04_84_a_case_passes_by_its_expectation() {
    let p = Project::new();
    let case = |text: &str| json!({"files": {"a.txt": text}});
    let tests = json!({"match": [case("MARK\n"), case("fine\n")], "no_match": [case("fine\n"), case("MARK\n")]});
    p.pack(&marked_with("acme", json!({"tests": tests})));

    let run = p.pack_test(&["acme/marker"]);
    run.exit(1);
    let outcomes: Vec<(Value, Value)> =
        run.json_lines().iter().map(|c| (c["expect"].clone(), c["outcome"].clone())).collect();
    assert_eq!(outcomes.len(), 4, "{run:?}");
    assert_eq!(outcomes.iter().filter(|(_, o)| o == "pass").count(), 2, "{outcomes:?}");
    assert!(
        outcomes.contains(&(json!("match"), json!("pass"))) && outcomes.contains(&(json!("no_match"), json!("pass"))),
        "{outcomes:?}"
    );
}

#[test]
fn s04_84_c_a_tool_s_failure_is_no_finding_and_an_advice_rule_s_advice_is_one() {
    let p = Project::new();
    // a tool that reports a line, or fails with an output naming no file
    let script = "if [ -f broken.txt ]; then echo 'it broke'; exit 4; fi; echo 'a.txt:1: MARK'; exit 1";
    let case = |path: &str, text: &str| json!({"files": {path: text}});
    let mut tool = forge_tests::gg::run_rule("gg", "out");
    tool["tests"] = json!({"match": [case("a.txt", "MARK\n"), case("broken.txt", "x\n")]});
    let mut advice = marker_rule();
    advice["severity"] = json!("advice");
    advice["tests"] = json!({"match": [case("a.txt", "MARK\n")], "no_match": [case("a.txt", "MARK\n")]});
    p.pack(
        &Pack::new("acme")
            .tool("gg", forge_tests::gg::gg_out(script, Some(json!({"gnu": true}))))
            .rule("tool", tool)
            .rule("advice", advice),
    );

    let run = p.pack_test(&["acme/tool", "acme/advice"]);

    run.exit(1);
    let outcomes = |rule: &str| -> Vec<Value> {
        run.json_lines().into_iter().filter(|c| c["item"] == rule).map(|c| c["outcome"].clone()).collect()
    };
    assert_eq!(outcomes("acme/tool"), [json!("pass"), json!("fail")], "{run:?}");
    assert_eq!(outcomes("acme/advice"), [json!("pass"), json!("fail")], "{run:?}");
}

#[test]
fn s04_84_b_a_case_project_adds_only_the_packs_its_rule_needs() {
    // a rule that steps aside where another pack is active: its case project does not turn that pack on
    let p = Project::new();
    p.pack(&marked_with(
        "acme",
        json!({"when": {"not": {"packs": ["rival"]}}, "tests": {"match": [{"files": {"a.txt": "MARK\n"}}]}}),
    ));
    p.pack(&Pack::new("rival").when(json!({"files": ["rival.txt"]})));

    let run = p.pack_test(&["acme/marker"]);
    run.success();
    assert_eq!(run.json_lines()[0]["outcome"], json!("pass"), "{run:?}");
}

#[test]
fn s04_86_status_says_why_an_enforcement_is_not_in_effect() {
    let p = Project::new();
    p.role("acme-empty", json!({"description": "Nothing here.", "files": ["nowhere/*.txt"]}));
    p.pack(&marked_with("acme", json!({"scope": {"files": ["@acme-empty"]}})));
    p.file("a.txt", "MARK\n");
    p.commit("base");

    let entry = status_entry(&p, "rules", "acme/marker");
    // Report JSON (11): each enforcement is `{kind, enforced, why?, audit?}`
    let enforcement = &entry["enforcements"][0];
    assert_eq!(enforcement["enforced"], json!(false), "{entry:#}");
    assert!(enforcement["why"].to_string().contains("acme-empty"), "{entry:#}");
}
