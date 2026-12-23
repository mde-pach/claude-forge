//! 06.104–06.113: the tool-config audit, with the real pinned ruff.

use forge_tests::{Pack, Project, Value, json};

use super::support::*;

/// The rule `t/eval`: ruff's S307 on, with `tests`.
fn eval_rule(tests: Value) -> Value {
    forge_tests::merge(ruff_rule(&["S307"], json!({})), json!({"tests": tests}))
}

/// A Python project with `t/eval` and these tests, its ruff config `ruff_toml` (none when empty).
fn audited(tests: Value, ruff_toml: &str) -> Project {
    let p = Project::new();
    p.pack(&Pack::new("t").rule("eval", eval_rule(tests)));
    p.file("app.py", "x = 1\n");
    if !ruff_toml.is_empty() {
        p.file("ruff.toml", ruff_toml);
    }
    p
}

/// The `audits` section of `forge status --json`, as text, after `forge apply --yes`.
fn audits_after_apply(p: &Project) -> Value {
    p.apply();
    p.status_json()
}

/// Asserts `t/eval`'s audit has `status` and a `why` starting with `why` (11 Formats: `status` and `why` apart).
#[track_caller]
fn eval_audit_is(status: &Value, want: &str, why: &str) {
    let entry = status["audits"]
        .as_array()
        .and_then(|a| a.iter().find(|e| e["rule"] == "t/eval"))
        .unwrap_or_else(|| panic!("no audit of t/eval: {}", status["audits"]));
    assert_eq!(entry["status"], want, "{entry}");
    assert!(entry["why"].as_str().is_some_and(|w| w.starts_with(why)), "{entry}");
}

fn matching() -> Value {
    json!({"match": [file_case("app.py", "eval('1')\n")], "no_match": [file_case("app.py", "x = 1\n")]})
}

#[test]
fn s06_104_an_audit_is_reported_by_status_for_each_tool_enforcement() {
    let p = audited(matching(), "line-length = 100\n");

    let status = audits_after_apply(&p);

    section_has(&status, "audits", "t/eval");
    section_has(&status, "audits", "satisfied");
}

#[test]
fn s06_105_a_unit_where_the_tool_does_not_apply_is_not_audited() {
    let p = Project::new();
    p.pack(&Pack::new("t").rule("eval", eval_rule(matching())));
    p.file("README.md", "# no Python here\n");

    let status = audits_after_apply(&p);

    section_lacks(&status, "audits", "t/eval");
}

#[test]
fn s06_106_an_audit_of_an_unavailable_tool_is_skipped_with_its_reason() {
    let p = audited(matching(), "line-length = 100\n");
    let pin = bundled_pin(RUFF);

    let status = p.cold(["status", "--json"]).env("FORGE_NO_DOWNLOAD", "1").run();

    status.success();
    section_has(&status.json(), "audits", "skipped");
    section_has(&status.json(), "audits", &format!("skipped: Forge's ruff {pin} is not installed"));
}

#[test]
fn s06_107_an_audit_refused_as_code_too_new_is_unavailable() {
    let p = audited(matching(), "line-length = 100\n");
    p.pack(&Pack::new("u").tool("ruff", ruff_s307_too_new()));

    let status = audits_after_apply(&p);

    section_has(&status, "audits", "unavailable");
}

#[test]
fn s06_108_a_code_the_config_switches_off_is_unsatisfied() {
    let p = audited(matching(), "extend = \".forge/tools/ruff.toml\"\n\n[lint]\nignore = [\"S307\"]\n");

    let status = audits_after_apply(&p);

    eval_audit_is(
        &status,
        "unsatisfied",
        "S307 not on at a level that blocks in the config ruff runs with here: the project's config switches it off, or does not include Forge's settings (claude-forge apply says what to change)",
    );
}

#[test]
fn s06_109_audit_examples_are_removed_afterwards() {
    let p = audited(matching(), "line-length = 100\n");
    p.apply();
    p.commit("applied");
    let before = p.git(["status", "--porcelain", "--ignored"]);

    p.forge(["status"]).success();

    assert_eq!(p.git(["status", "--porcelain", "--ignored"]), before);
}

#[test]
fn s06_111_a_every_match_reported_and_no_no_match_is_satisfied() {
    let p = audited(matching(), "line-length = 100\n");

    let status = audits_after_apply(&p);

    section_has(&status, "audits", "satisfied");
    section_lacks(&status, "audits", "unsatisfied");
}

#[test]
fn s06_111_b_a_match_test_without_the_code_is_unsatisfied() {
    let p = audited(json!({"match": [file_case("app.py", "x = 1\n")]}), "line-length = 100\n");

    let status = audits_after_apply(&p);

    eval_audit_is(&status, "unsatisfied", "S307 not reported for: x = 1");
}

#[test]
fn s06_111_c_a_no_match_test_with_the_code_is_unsatisfied_and_long_texts_are_cut() {
    let long = format!("eval('{}')\n", "a".repeat(80));
    let p = audited(
        json!({"match": [file_case("app.py", "eval('1')\n")], "no_match": [file_case("app.py", &long)]}),
        "line-length = 100\n",
    );

    let status = audits_after_apply(&p);

    let cut: String = long.chars().take(57).collect();
    eval_audit_is(&status, "unsatisfied", &format!("S307 reported for a no_match test: {cut}..."));
}

#[test]
fn s06_112_a_rule_without_match_tests_or_effective_is_skipped() {
    let p = audited(json!({"no_match": [file_case("app.py", "x = 1\n")]}), "line-length = 100\n");
    let mut ruff = bundled_without_provision(RUFF);
    // Without its reading (`effective.op`); `effective.at` stays: rules switch ruff's codes on (06.145).
    let effective = ruff["audit"]["effective"].as_object_mut().expect("ruff's audit reads the effective config");
    effective.remove("op");
    effective.remove("text");
    p.pack(&Pack::new("u").tool("ruff", ruff));

    let status = audits_after_apply(&p);

    section_has(&status, "audits", "skipped");
}

#[test]
fn s06_113_an_unsatisfied_audit_leaves_the_rule_not_enforced_by_the_tool_and_says_why() {
    let p = audited(matching(), "extend = \".forge/tools/ruff.toml\"\n\n[lint]\nignore = [\"S307\"]\n");
    p.apply();

    let run = p.forge(["status"]);

    run.success()
        .stdout_has("tool ruff: not enforced (S307 not on at a level that blocks in the config ruff runs with");
}

#[test]
fn s06_110_b_an_audit_asks_the_running_server_its_cases() {
    // a session keeps ruff's server running, prepared by a check; the audit's cases are asked of it, no
    // `ruff check` reads them on stdin
    let p = audited(matching(), "line-length = 100\n");
    p.apply();
    p.session().session_start("startup");
    p.check_all();
    let log = p.tmp().join("forge-debug.log");
    p.env("FORGE_DEBUG", &log.display().to_string());

    let status = p.status_json();

    section_has(&status, "audits", "satisfied");
    let text = std::fs::read_to_string(&log).unwrap_or_default();
    let cases: Vec<&str> = text.lines().filter(|l| l.contains("\"ran\"") && l.contains("--stdin-filename")).collect();
    assert!(cases.is_empty(), "ruff check read a case beside its server: {cases:?}");
}
