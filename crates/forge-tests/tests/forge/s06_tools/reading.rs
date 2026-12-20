//! 06.70–06.83: reading output.

use forge_tests::{Pack, Project, Value, json};

use super::support::*;

/// An `out` reader with these fields over [`out_reader`]'s.
fn reader(fields: Value) -> Value {
    forge_tests::merge(out_reader(), fields)
}

#[test]
fn s06_70_a_read_operation_gives_findings_not_raw_output() {
    let p = gg_project();
    p.apply();
    let s = p.session();

    let cycle = s.write_through("app.txt", "x\nTODO here\n");

    cycle.batch.has_context("app.txt:2 TODO here").context_lacks("app.txt:2:");
}

#[test]
fn s06_71_a_reader_whose_condition_fails_does_not_run() {
    let p = out_project("printf 'app.txt:1:found\\n'", Some(reader(json!({"when": {"files": ["never-here/**"]}}))));

    let run = p.check_all();

    run.success().no_finding(RULE);
}

#[test]
fn s06_72_a_shared_reader_runs_once_and_a_once_pattern_is_reported_once() {
    let p = Project::new();
    let tool = gg_out(
        "printf 'app.txt:1:shared\\n'",
        Some(json!({
            "files": "none",
            "shared": true,
            "lines": [{"pattern": "^(?P<path>[^:]+):(?P<line>[0-9]+):(?P<message>.*)$", "once": true}]
        })),
    );
    p.pack(&Pack::new("t").tool("gg", tool).rule("a", run_rule("gg", "out")).rule("b", run_rule("gg", "out")));
    p.file("app.txt", "x\n");

    let run = p.check_all();

    let all = run.findings();
    assert_eq!(all.len(), 1, "{run:?}");
    assert_eq!(all[0]["rule"], "t/a", "{run:?}");
}

#[test]
fn s06_73_a_a_status_outside_ok_and_found_is_the_fails_note() {
    let p = out_project("exit 3", Some(reader(json!({"fails": "gg could not check the files"}))));

    let run = p.check_all();

    run.success().no_finding(RULE);
    assert!(note_texts(&run, "forge-failure").iter().any(|t| t.contains("gg could not check the files")), "{run:?}");
}

#[test]
fn s06_73_b_fails_on_machine_makes_it_a_machine_note() {
    let p =
        out_project("exit 3", Some(reader(json!({"fails": "gg could not check the files", "fails_on": "machine"}))));

    let run = p.check_all();

    run.success().no_finding(RULE);
    assert!(note_texts(&run, "machine").iter().any(|t| t.contains("gg could not check the files")), "{run:?}");
}

#[test]
fn s06_73_c_a_found_status_with_nothing_read_could_not_run() {
    let p = out_project(
        "exit 5",
        Some(reader(json!({"exit": {"ok": [0], "found": [5]}, "fails": "gg could not check the files"}))),
    );

    let run = p.check_all();

    run.success().no_finding(RULE);
    assert!(note_texts(&run, "forge-failure").iter().any(|t| t.contains("gg could not check the files")), "{run:?}");
}

#[test]
fn s06_73_d_a_failure_says_what_its_error_output_says() {
    // condor's shape on element-web: an empty result on stdout, the reason on stderr
    let p =
        out_project("printf '[]\\n'; printf 'reading src\\nno such path: lib\\n' >&2; exit 4", Some(reader(json!({}))));

    let run = p.check_all();

    let notes = note_texts(&run, "forge-failure");
    assert!(notes.iter().any(|t| t.contains("reading src | no such path: lib")), "{run:?}");
    assert!(!notes.iter().any(|t| t.contains("([])")), "{run:?}");
}

#[test]
fn s06_73_e_a_tool_declares_the_lines_that_say_why_it_failed() {
    let mut tool = gg_out("printf 'step 1\\nfatal: bad config\\nstep 2\\n'; exit 4", Some(reader(json!({}))));
    tool["errors"] = json!({"stream": "stdout", "lines": "^fatal: "});
    let p = Project::new();
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "out")));
    p.file("app.txt", "a\n");

    let run = p.check_all();

    let notes = note_texts(&run, "forge-failure");
    assert!(notes.iter().any(|t| t.contains("(fatal: bad config)")), "{run:?}");
}

#[test]
fn s06_73_f_the_debug_log_holds_a_failure_s_whole_output() {
    let p = out_project("printf 'first\\n' >&2; printf 'second\\n' >&2; exit 4", Some(reader(json!({}))));
    let log = p.tmp().join("forge-debug.log");

    let run = p.forge_cmd().args(["check", "--all", "--json"]).env("FORGE_DEBUG", log.display().to_string()).run();

    run.success();
    let text = std::fs::read_to_string(&log).expect("the debug log");
    assert!(text.lines().any(|l| l.contains(r#""stderr":"first\nsecond\n""#)), "{text}");
}

#[test]
fn s06_73_g_a_tool_with_operations_must_say_how_its_failure_reads() {
    let mut tool = gg();
    tool.as_object_mut().expect("a tool").remove("errors");
    let p = Project::new();
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "lint")));

    let run = p.forge(["pack", "validate"]);

    run.exit(1);
    assert!(run.output().contains("declares `errors: {stream, lines?}`"), "{run:?}");
}

#[test]
fn s06_74_output_matching_skips_is_a_machine_note() {
    let p = out_project(
        "printf 'no network here\\n'; exit 2",
        Some(reader(json!({"skips": [{"pattern": "^no network", "says": "gg needs the network"}]}))),
    );

    let run = p.check_all();

    run.success().no_finding(RULE);
    assert!(note_texts(&run, "machine").iter().any(|t| t.contains("gg needs the network")), "{run:?}");
}

#[test]
fn s06_75_lines_are_matched_stdout_first_and_the_first_pattern_takes_a_line() {
    let p = out_project(
        "printf 'other.txt:2:to stderr\\n' >&2; printf 'app.txt:1:first\\n'",
        Some(json!({
            "files": "none",
            "lines": [
                {"pattern": "^(?P<path>app\\.txt):(?P<line>[0-9]+):(?P<message>.*)$"},
                {"pattern": "^(?P<path>[a-z.]+):(?P<line>[0-9]+):(?P<message>.*)$", "says": "other: {message}"}
            ]
        })),
    );

    let run = p.check_all();

    assert_eq!(
        finding_tuples(&run, RULE),
        vec![
            ("app.txt".to_string(), 1, "first".to_string()),
            ("other.txt".to_string(), 2, "other: to stderr".to_string()),
        ],
        "{run:?}"
    );
}

#[test]
fn s06_76_json_output_is_read_from_the_first_document_of_its_shape() {
    let p = out_project(
        r#"printf 'starting\n[\173"f":"app.txt","l":2,"m":"bad"\175,\173"f":"other.txt","m":"whole"\175]\n'"#,
        Some(json!({
            "files": "none",
            "format": "json",
            "json": {"items": "*", "fields": {"path": "f", "line": "l", "message": "m"}}
        })),
    );

    let run = p.check_all();

    assert_eq!(
        finding_tuples(&run, RULE),
        vec![("app.txt".to_string(), 2, "bad".to_string()), ("other.txt".to_string(), 0, "whole".to_string()),],
        "{run:?}"
    );
    let whole = &run.findings_of(RULE)[1];
    assert!(whole["line"].is_null(), "a JSON finding without a line has none: {whole}");
}

#[test]
fn s06_77_paths_are_made_relative_to_the_repository() {
    let p = out_project(r#"printf '%s/app.txt:1:absolute\n./other.txt:2:dotted\n' "$(pwd -P)""#, Some(out_reader()));

    let run = p.check_all();

    assert_eq!(
        finding_tuples(&run, RULE),
        vec![("app.txt".to_string(), 1, "absolute".to_string()), ("other.txt".to_string(), 2, "dotted".to_string()),],
        "{run:?}"
    );
}

#[test]
fn s06_77_b_paths_a_tool_prints_in_a_member_unit_are_made_relative_to_the_repository_once() {
    let p = Project::new();
    // run from the member's directory: a path relative to it, one with `./`, one absolute
    let script = r#"cd "./$GIT_PREFIX" && [ -f gg.toml ] && printf 'app.txt:1:relative\n./other.txt:2:dotted\n%s/third.txt:3:absolute\n' "$(pwd -P)""#;
    let mut tool = gg_out(script, Some(out_reader()));
    // its own config makes the member run on its own (08.67)
    tool["config"] = json!({"locations": [{"file": "gg.toml"}]});
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "out")));
    p.file("pyproject.toml", "[project]\nname = \"root\"\nversion = \"0\"\n");
    p.file("pkgs/b/pyproject.toml", "[project]\nname = \"b\"\nversion = \"0\"\n").file("pkgs/b/gg.toml", "\n");
    for f in ["app.txt", "other.txt", "third.txt"] {
        p.file(&format!("pkgs/b/{f}"), "a\nb\nc\n");
    }

    let run = p.check_all();

    let mut found = finding_tuples(&run, RULE);
    found.sort();
    let at = |path: &str, line, message: &str| (path.to_owned(), line, message.to_owned());
    assert_eq!(
        found,
        vec![
            at("pkgs/b/app.txt", 1, "relative"),
            at("pkgs/b/other.txt", 2, "dotted"),
            at("pkgs/b/third.txt", 3, "absolute")
        ],
        "{run:?}"
    );
}

#[test]
fn s06_77_c_a_path_is_one_repository_path_and_one_outside_stays_as_printed() {
    let p = out_project(r#"printf './docs/../other.txt:2:climbed\n/elsewhere/x.txt:1:outside\n'"#, Some(out_reader()));

    let run = p.check_all();

    let mut found = finding_tuples(&run, RULE);
    found.sort();
    assert_eq!(
        found,
        vec![
            ("/elsewhere/x.txt".to_string(), 1, "outside".to_string()),
            ("other.txt".to_string(), 2, "climbed".to_string())
        ],
        "{run:?}"
    );
}

/// gg with `out` running `script` and no reader, its diagnostics forms `diagnostics`, called by a lint rule.
fn unread_project(script: &str, diagnostics: Value) -> Project {
    let p = Project::new();
    let mut tool = gg_out(script, None);
    if !diagnostics.is_null() {
        tool["diagnostics"] = diagnostics;
    }
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "out")));
    p.file("app.txt", "a\nb\n");
    p
}

#[test]
fn s06_78_a_a_summary_line_is_never_a_finding() {
    let p = unread_project(
        "printf 'app.txt:2: bad\\nFound 1 error.\\n'; exit 1",
        json!({"summary": ["^Found [0-9]+ errors?\\.$"]}),
    );

    let run = p.check_all();

    run.exit(1);
    let messages = run.finding_messages(RULE);
    assert_eq!(messages.len(), 1, "{run:?}");
    assert!(!messages[0].contains("Found 1 error."), "{run:?}");
}

#[test]
fn s06_78_b_a_run_that_printed_only_summary_lines_keeps_them_as_one_finding() {
    let p = unread_project("printf 'Found 2 errors.\\n'; exit 1", json!({"summary": ["^Found [0-9]+ errors?\\.$"]}));

    let run = p.check_all();

    run.exit(1);
    let findings = run.findings_of(RULE);
    assert_eq!(findings.len(), 1, "{run:?}");
    assert!(findings[0]["message"].as_str().is_some_and(|m| m.contains("Found 2 errors.")), "{run:?}");
}

#[test]
fn s06_79_severity_maps_levels_to_error_advice_or_nothing() {
    let p =
        out_project("printf 'app.txt:1:warning:w\\napp.txt:2:error:e\\napp.txt:3:note:n\\n'", Some(severity_reader()));

    let run = p.check_all();

    // By line: the report's own order (errors before advice) is chapter 11's, not this behaviour's.
    let mut got: Vec<(u64, String)> = run
        .findings_of(RULE)
        .iter()
        .map(|f| (f["line"].as_u64().unwrap_or(0), f["severity"].as_str().unwrap_or_default().to_string()))
        .collect();
    got.sort();
    assert_eq!(got, vec![(1, "advice".to_string()), (2, "error".to_string())], "{run:?}");
}

#[test]
fn s06_80_an_unread_phase_output_takes_the_location_form() {
    let p = unread_project("printf 'app.txt:2:5: bad thing\\n'; exit 1", Value::Null);

    let run = p.check_all();

    run.exit(1);
    let f = &run.findings_of(RULE)[0];
    assert_eq!(f["path"], "app.txt", "{run:?}");
    assert_eq!(f["line"], 2, "{run:?}");
}

#[test]
fn s06_81_the_note_about_a_fixed_file_names_the_codes_fixed() {
    let p = Project::new();
    let mut tool =
        gg_out("printf 'fixed\\n' >> app.txt; printf 'Fixed 1 error:\\n- app.txt:\\n    1 x X100 (thing)\\n'", None);
    tool["diagnostics"] = json!({
        "fixes": {"start": "^Fixed (.* )?error", "file": "^- (?P<path>.*):$", "code": "^ .*?(?P<code>[A-Z]+[0-9]+) \\("}
    });
    p.pack(&Pack::new("t").tool("gg", tool).rule(
        "no-todo",
        json!({
            "description": "No TODO is left.",
            "scope": {"files": ["**/*.txt"]},
            "enforce": [{"grep": {"pattern": "TODO"}}],
            "fix": {"apply": {"tool": "gg", "op": "out"}},
            "tests": {"match": [file_case("a.txt", "TODO\n")], "no_match": [file_case("a.txt", "fine\n")]}
        }),
    ));
    p.apply();
    let s = p.session();
    s.prompt("tidy the notes");

    // The note the agent reads about the fixed file (04.80) names the codes the fix summary named.
    let edit = s.write_through("app.txt", "x\n");

    edit.batch.has_context("X100");
}

#[test]
fn s06_83_a_rerun_attribution_drops_what_the_base_also_had_by_key() {
    let p = Project::new();
    let mut tool = gg();
    tool["read"]["lint"]["attribute"] = json!({"rerun": true, "key": "{message}"});
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "lint")));
    p.file("app.txt", "TODO old\n").commit("init");
    p.file("app.txt", "new first line\nTODO old\nTODO new\n").stage(&["app.txt"]);

    let run = p.check_changed();

    assert_eq!(finding_tuples(&run, RULE), vec![("app.txt".to_string(), 3, "TODO new".to_string())], "{run:?}");
}
