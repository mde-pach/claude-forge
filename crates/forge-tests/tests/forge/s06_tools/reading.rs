//! 06.70–06.83: reading output.

use forge_tests::{Pack, Project, Value, json};

use super::support::*;

/// [`out_findings`] with these fields over its own.
fn findings(fields: Value) -> Value {
    forge_tests::merge(out_findings(), fields)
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
fn s06_71_a_an_operation_with_none_of_the_files_it_reads_does_not_run() {
    let mut tool = gg_out("printf 'app.txt:1:found\\n'", Some(out_findings()));
    tool["operations"]["out"]["reads"] = json!(["*.lock"]);
    tool["operations"]["out"]["in_each"] = json!("directory");
    let p = Project::new();
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "out")));
    p.file("app.txt", "x\n");

    let run = p.check_all();

    run.success().no_finding(RULE).not_ran(RULE);
}

#[test]
fn s06_175_a_a_copy_the_run_changed_is_a_finding() {
    let mut tool =
        gg_out("for f in $*; do printf 'done\\n' > \"$f\"; done; true", Some(json!({"says": "{path} is not done"})));
    tool["operations"]["out"]["args"].as_array_mut().expect("its words").push(json!("{files}"));
    tool["operations"]["out"]["copies"] = json!(true);
    let p = Project::new();
    p.pack(&Pack::new("acme").tool("gg", tool).rule("done", entry_rule("Done.", json!([{"run": "gg/out"}]))));
    p.file("a.txt", "to do\n").file("b.txt", "done\n");

    let run = p.check();
    assert_eq!(run.finding_messages("acme/done"), ["a.txt is not done"], "{run:?}");
    p.assert_file_eq("a.txt", "to do\n");
}

#[test]
fn s06_175_b_a_status_that_says_only_that_it_found_something_is_a_finding() {
    let found = json!({"says": "it is not done", "exits": {"ok": [0], "found": [3]}});
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .tool("gg", gg_out("exit 3", Some(found)))
            .rule("done", entry_rule("Done.", json!([{"run": "gg/out"}]))),
    );
    p.file("a.txt", "to do\n");

    let run = p.check();
    assert_eq!(run.finding_messages("acme/done"), ["it is not done"], "{run:?}");
}

#[test]
fn s06_71_b_an_operation_runs_once_in_each_directory_of_the_files_it_reads() {
    let mut tool = gg_out("printf '%s\\n' \"in ${GIT_PREFIX%/}\"", Some(message_findings()));
    tool["operations"]["out"]["in_each"] = json!("directory");
    let p = Project::new();
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "out")));
    p.file("a/one.txt", "x\n").file("a/two.txt", "x\n").file("b/three.txt", "x\n");

    let run = p.check_all();

    // each is about its directory, which it does not name itself
    let mut messages = run.finding_messages(RULE);
    messages.sort();
    assert_eq!(messages, ["a: in a", "b: in b"], "{run:?}");
}

#[test]
fn s06_72_rules_taking_their_codes_of_the_same_run_share_it() {
    // each run says how many there were
    let script = "printf x >> .git/runs; n=$(wc -c < .git/runs); printf 'app.txt:1:A1:%s\\napp.txt:2:B2:%s\\n' $n $n";
    let tool = gg_out(
        script,
        Some(json!({
            "lines": ["^(?P<path>[^:]+):(?P<line>[0-9]+):(?P<code>[A-Z0-9]+):\\s*(?P<message>.*)$"],
            "exits": {"ok": [0]}
        })),
    );
    let taking = |code: &str| {
        let mut rule = run_rule("gg", "out");
        rule["enforce"][0]["codes"] = json!([code]);
        rule
    };
    let p = Project::new();
    p.pack(&Pack::new("t").tool("gg", tool).rule("a", taking("A1")).rule("b", taking("B2")));
    p.file("app.txt", "x\ny\n").commit("init");

    let run = p.check_all();

    assert_eq!(finding_tuples(&run, "t/a"), vec![("app.txt".to_string(), 1, "1".to_string())], "{run:?}");
    assert_eq!(finding_tuples(&run, "t/b"), vec![("app.txt".to_string(), 2, "1".to_string())], "{run:?}");
}

/// `gg` whose `out` prints a finding of `A1`, `B2` and `C3`, each saying the words that it was given last, and is told codes
/// with `--only`.
fn selecting_gg() -> Value {
    let script =
        "f() (printf x >> .git/runs; for f in 1:A1 2:B2 3:C3; do printf 'app.txt:%s:told %s\\n' $f \"$*\"; done); f";
    let findings = json!({
        "lines": ["^(?P<path>[^:]+):(?P<line>[0-9]+):(?P<code>[A-Z0-9]+):\\s*(?P<message>.*)$"], "exits": {"ok": [0]}
    });
    let mut tool = gg_out(script, Some(findings));
    tool["operations"]["out"]["select"] = json!(["--only", "{codes}"]);
    tool
}

fn switches_on(code: &str) -> Value {
    json!({"description": "One code of gg.", "enforce": [{"tool": "gg", "codes": [code]}]})
}

/// Rules that switch codes on share one run, which is told them all; the project's own run is another.
#[test]
fn s06_173_a_the_codes_of_every_rule_are_on_the_command_line_of_one_run() {
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .tool("gg", selecting_gg())
            .rule("a", switches_on("A1"))
            .rule("b", switches_on("B2"))
            .rule("own", run_rule("gg", "out")),
    );
    p.file("app.txt", "x\ny\nz\n").commit("init");

    let run = p.check_all();

    let found = |line: u64, told: &str| ("app.txt".to_string(), line, format!("told {told}").trim().to_string());
    assert_eq!(finding_tuples(&run, "t/a"), [found(1, "--only A1,B2")], "{run:?}");
    assert_eq!(finding_tuples(&run, "t/b"), [found(2, "--only A1,B2")], "{run:?}");
    assert_eq!(finding_tuples(&run, "t/own"), [found(1, ""), found(2, ""), found(3, "")], "{run:?}");
    assert_eq!(std::fs::read_to_string(p.path(".git/runs")).expect("runs"), "xx");
}

/// A run that takes codes is told them too; `--rules` leaves the others' out, and a pack that switches a code off.
#[test]
fn s06_173_b_a_run_is_told_the_codes_of_the_rules_it_serves_alone() {
    let mut taking = run_rule("gg", "out");
    taking["enforce"][0]["codes"] = json!(["B2"]);
    let mut both = switches_on("A1");
    both["enforce"][0]["codes"] = json!(["A1", "C3"]);
    let p = Project::new();
    p.pack(&Pack::new("off").field("tool_off", json!({"gg": {"C3": "Not here."}})));
    p.pack(
        &Pack::new("t").tool("gg", selecting_gg()).rule("a", both).rule("b", taking).rule("own", run_rule("gg", "out")),
    );
    p.file("app.txt", "x\n").commit("init");
    let messages = |args: &[&str], rule: &str| p.forge(args).finding_messages(rule);

    let all = ["check", "--all", "--json"];
    assert_eq!(messages(&all, "t/b"), ["told --only A1,B2"]);
    assert_eq!(messages(&all, "t/a"), ["told --only A1,B2"]);
    assert_eq!(messages(&["check", "--all", "--json", "--rules", "t/a"], "t/a"), ["told --only A1"]);
}

/// A rule that switches codes on where no rule runs the tool for all its findings says that nothing says how.
#[test]
fn s06_173_c_codes_no_rule_says_how_to_run_are_said() {
    let p = Project::new();
    p.pack(&Pack::new("t").tool("gg", selecting_gg()).rule("a", switches_on("A1")));
    p.file("app.txt", "x\n").commit("init");

    let run = p.check_all();

    run.success();
    assert_note_starts(&run, "not-enforced", "skipped: no rule says how gg runs");
}

#[test]
fn s06_72_c_a_finding_without_a_code_is_said_once_by_a_rule_it_blocks_for() {
    let tool = gg_out(
        "printf 'app.txt:1::cannot read it\\n'",
        Some(json!({
            "lines": ["^(?P<path>[^:]+):(?P<line>[0-9]+):(?P<code>[A-Z0-9]*):\\s*(?P<message>.*)$"],
            "exits": {"ok": [0]}
        })),
    );
    let taking = |code: &str, severity: &str| {
        let mut rule = run_rule("gg", "out");
        rule["severity"] = json!(severity);
        rule["enforce"][0]["codes"] = json!([code]);
        rule
    };
    let p = Project::new();
    let pack = Pack::new("t").tool("gg", tool);
    p.pack(&pack.rule("a", taking("A1", "advice")).rule("b", taking("B2", "error")).rule("c", taking("C3", "error")));
    p.file("app.txt", "x\n").commit("init");

    let run = p.check_all();

    run.exit(1).no_finding("t/a").no_finding("t/c");
    assert_eq!(finding_tuples(&run, "t/b"), vec![("app.txt".to_string(), 1, "cannot read it".to_string())], "{run:?}");
}

/// The tool says which of its findings mean that it could not read the file; one of them that has no code may mean
/// something else.
#[test]
fn s06_72_e_the_findings_that_say_a_file_could_not_be_read_are_those_the_tool_file_names() {
    let tool = gg_out(
        "printf 'bad.txt:1:P9:cannot read it\\nok.txt:1::a comment that does nothing\\nok.txt:1:B2:another rule\\n'",
        Some(json!({
            "lines": ["^(?P<path>[^:]+):(?P<line>[0-9]+):(?P<code>[A-Z0-9]*):\\s*(?P<message>.*)$"],
            "exits": {"ok": [0]},
            "unreadable": {"code": "P9", "message": ["cannot *", "could not *"]}
        })),
    );
    let mut rule = run_rule("gg", "out");
    rule["enforce"][0]["codes"] = json!(["A1"]);
    let p = Project::new();
    p.pack(&Pack::new("t").tool("gg", tool).rule("a", rule));
    p.file("bad.txt", "x\n").file("ok.txt", "x\n").commit("init");

    let run = p.check_all();

    assert_eq!(finding_tuples(&run, "t/a"), vec![("bad.txt".to_string(), 1, "cannot read it".to_string())], "{run:?}");
    assert_eq!(run.findings_of("t/a")[0]["code"], json!("P9"), "{run:?}");
}

#[test]
fn s06_76_b_the_lines_beside_a_json_document_are_read_too() {
    let tool = gg_out(
        "printf '[{\"f\": \"ok.txt\", \"l\": 1, \"c\": \"A1\", \"m\": \"wrong\"}]\\n'; printf 'ERROR bad.txt:2 cannot read it\\n' >&2",
        Some(json!({
            "json": "*",
            "fields": {"path": "f", "line": "l", "code": "c", "message": "m"},
            "lines": "^ERROR (?P<path>[^:]+):(?P<line>[0-9]+) (?P<message>.*)$",
            "exits": {"ok": [0]}
        })),
    );
    let mut rule = run_rule("gg", "out");
    rule["enforce"][0]["codes"] = json!(["B2"]);
    let p = Project::new();
    p.pack(&Pack::new("t").tool("gg", tool).rule("all", run_rule("gg", "out")).rule("b", rule));
    p.file("bad.txt", "x\ny\n").file("ok.txt", "x\n").commit("init");

    let run = p.check_all();

    let mut said: Vec<_> = finding_tuples(&run, "t/all");
    said.sort();
    let want = [("bad.txt", 2, "cannot read it"), ("ok.txt", 1, "wrong")];
    assert_eq!(said, want.map(|(f, l, m)| (f.to_string(), l, m.to_string())), "{run:?}");
    run.no_finding("t/b");
}

#[test]
fn s06_73_a_a_status_outside_ok_and_found_is_a_note_that_the_tool_could_not_run() {
    let p = out_project("printf 'app.txt:1:half\\n'; exit 3", Some(out_findings()));

    let run = p.check_all();

    run.success().no_finding(RULE);
    run.has_note_with("forge-failure", "not checked: gg could not run (exit 3: ");
}

#[test]
fn s06_73_c_a_found_status_with_nothing_read_could_not_run() {
    let p = out_project("exit 5", Some(findings(json!({"exits": {"ok": [0], "found": [5]}}))));

    let run = p.check_all();

    run.success().no_finding(RULE);
    run.has_note_with("forge-failure", "not checked: gg could not run (exit 5: ");
}

#[test]
fn s06_73_d_a_failure_says_what_its_error_output_says() {
    // condor's shape on element-web: an empty result on stdout, the reason on stderr
    let p = out_project(
        "printf '[]\\n'; printf 'reading src\\nno such path: lib\\n' >&2; exit 4",
        Some(findings(json!({}))),
    );

    let run = p.check_all();

    run.has_note_with("forge-failure", "reading src | no such path: lib");
    assert!(!note_texts(&run, "forge-failure").iter().any(|t| t.contains("([])")), "{run:?}");
}

#[test]
fn s06_73_e_a_tool_declares_the_lines_that_say_why_it_failed() {
    let mut tool = gg_out("printf 'step 1\\nfatal: bad config\\nstep 2\\n'; exit 4", Some(findings(json!({}))));
    tool["errors"] = json!("^fatal: ");
    let p = Project::new();
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "out")));
    p.file("app.txt", "a\n");

    let run = p.check_all();

    run.has_note_with("forge-failure", "(exit 4: fatal: bad config)");
}

#[test]
fn s06_73_f_the_debug_log_holds_a_failure_s_whole_output() {
    let p = out_project("printf 'first\\n' >&2; printf 'second\\n' >&2; exit 4", Some(findings(json!({}))));
    let log = p.debug_log();

    p.check_all().success();

    let lines = log.take();
    assert!(lines.iter().any(|l| l["stderr"] == "first\nsecond\n"), "{lines:#?}");
}

#[test]
fn s06_74_output_that_says_the_machine_is_not_ready_is_a_machine_note() {
    let mut tool = gg_out("printf 'no network here\\n'; exit 2", Some(out_findings()));
    tool["operations"]["out"]["not_ready"] =
        json!([{"matches": "^no network", "says": "{tool} needs the network ({why})"}]);
    let p = Project::new();
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "out")));
    p.file("app.txt", "a\n");

    let run = p.check_all();

    run.success().no_finding(RULE);
    run.has_note_with("machine", "gg needs the network (no network here)");
}

#[test]
fn s06_75_a_lines_are_matched_stdout_first_and_the_first_form_takes_a_line() {
    let p = out_project(
        "printf 'other.txt:2:to stderr\\n' >&2; printf 'app.txt:1:first\\n'",
        Some(json!({
            "lines": [
                "^(?P<path>app\\.txt):(?P<line>[0-9]+):(?P<message>.*)$",
                "^(?P<path>(?P<other>[a-z.]+)):(?P<line>[0-9]+):(?P<message>.*)$"
            ],
            "says": {"by": "other", "cases": {"": "{message}", "*": "other: {message}"}},
            "exits": {"ok": [0]}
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
fn s06_75_b_a_form_over_several_lines_takes_them_all() {
    let p = out_project(
        "printf 'error: bad value\\n  at app.txt:2\\nerror: alone\\n'",
        Some(json!({
            "lines": ["^error: (?P<message>.+)\\n\\s+at (?P<path>.+):(?P<line>[0-9]+)$", "^error: (?P<message>.+)$"],
            "exits": {"ok": [0]}
        })),
    );

    let run = p.check_all();

    let mut messages = run.finding_messages(RULE);
    messages.sort();
    assert_eq!(messages, ["alone", "bad value"], "{run:?}");
    assert!(run.findings_of(RULE).iter().any(|f| f["path"] == "app.txt" && f["line"] == 2), "{run:?}");
}

#[test]
fn s06_76_json_output_is_read_from_the_first_document_of_its_shape() {
    let p = out_project(
        r#"printf 'starting\n[\173"f":"app.txt","l":2,"m":"bad"\175,\173"f":"other.txt","m":"whole"\175]\n'"#,
        Some(json!({
            "json": "*", "fields": {"path": "f", "line": ["at", "l"], "message": "m"}, "exits": {"ok": [0]}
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
fn s06_76_c_a_document_per_line_is_read_as_a_list_of_them() {
    // three objects among lines that are none: only the first is of the kind asked and has places, each one a finding
    let spans = |at: &str| json!([{"main": false, "f": "other.txt", "l": 1}, {"main": true, "f": "app.txt", "l": 2}, {"main": true, "f": "app.txt", "l": 3}, {"at": at}]);
    let said = [
        json!({"kind": "message", "said": {"m": "a \"bad\" one", "spans": spans("x")}}),
        json!({"kind": "message", "said": {"m": "1 error", "spans": []}}),
        json!({"kind": "built", "said": {"m": "ignored", "spans": spans("y")}}),
    ];
    let p = Project::new();
    p.pack(&Pack::new("t").rule("no-todo", run_rule("gg", "out")).tool(
        "gg",
        gg_out(
            "echo building; cat out.jsonl; echo '{broken'",
            Some(json!({
                "json": "*[kind=message].said.spans.*[main=true]",
                "fields": {"path": "f", "line": "l", "message": "^m"},
                "exits": {"ok": [0]}
            })),
        ),
    ));
    p.file("app.txt", "x\ny\nz\n").file("out.jsonl", &said.map(|s| format!("{s}\n")).concat());

    let run = p.check_all();

    let at = |line| ("app.txt".to_string(), line, "a \"bad\" one".to_string());
    assert_eq!(finding_tuples(&run, RULE), [at(2), at(3)], "{run:?}");
}

#[test]
fn s06_76_d_a_tool_that_prints_no_line_found_nothing() {
    let read = json!({"json": "*[kind=message]", "fields": {"message": "m"}, "exits": {"ok": [0], "found": [1]}});
    let run = out_project("exit 0", Some(read.clone())).check_all();
    run.success().no_finding(RULE);
    assert!(!format!("{run:?}").contains("not checked"), "{run:?}");

    out_project("exit 1", Some(read)).check_all().has_note_with("forge-failure", "could not run (exit 1");
}

#[test]
fn s06_76_e_a_finding_takes_the_key_it_is_found_under() {
    // the errors of each file under its path, those of no file beside them, as texts
    let p = out_project(
        "cat out.json",
        Some(json!({
            "json": ["files.*.messages.*", "errors.*"],
            "fields": {"path": "{key}", "line": "l", "message": ["m", "."]},
            "exits": {"ok": [0]}
        })),
    );
    let of = |l: u32, m: &str| json!({"l": l, "m": m});
    let files =
        json!({"app.txt": {"messages": [of(1, "one"), of(2, "two")]}, "other.txt": {"messages": [of(1, "three")]}});
    p.file("out.json", &json!({"files": files, "errors": ["a pattern matches nothing"]}).to_string());

    let run = p.check_all();

    let mut found = finding_tuples(&run, RULE);
    found.sort();
    let want =
        [("", 0, "a pattern matches nothing"), ("app.txt", 1, "one"), ("app.txt", 2, "two"), ("other.txt", 1, "three")];
    assert_eq!(found, want.map(|(f, l, m)| (f.to_string(), l, m.to_string())), "{run:?}");
}

#[test]
fn s06_77_paths_are_made_relative_to_the_repository() {
    let p = out_project(r#"printf '%s/app.txt:1:absolute\n./other.txt:2:dotted\n' "$(pwd -P)""#, Some(out_findings()));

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
    let mut tool = gg_out(script, Some(out_findings()));
    // its own config makes the member run on its own (08.67)
    tool["config"] = json!({"files": ["gg.toml"]});
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "out")));
    p.file("pyproject.toml", PYPROJECT);
    p.file("pkgs/b/pyproject.toml", &pyproject("b")).file("pkgs/b/gg.toml", "\n");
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
    let p =
        out_project(r#"printf './docs/../other.txt:2:climbed\n/elsewhere/x.txt:1:outside\n'"#, Some(out_findings()));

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

#[test]
fn s06_78_a_tool_that_counts_from_0_is_read_from_1() {
    let p = out_project("printf 'app.txt:0:first\\n'", Some(findings(json!({"counts_from": 0}))));

    let run = p.check_all();

    assert_eq!(finding_tuples(&run, RULE), vec![("app.txt".to_string(), 1, "first".to_string())], "{run:?}");
}

#[test]
fn s06_79_levels_map_to_error_advice_or_nothing() {
    let p = out_project(
        "printf 'app.txt:1:warning:w\\napp.txt:2:error:e\\napp.txt:3:note:n\\n'",
        Some(findings_by_level()),
    );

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
fn s06_80_a_without_exits_any_other_status_than_0_fails_the_check() {
    let located =
        out_project("printf 'app.txt:2:5: bad thing\\nFound 1 error.\\n'; exit 1", Some(json!({"gnu": true})));
    let unread = out_project("printf 'Found 2 errors.\\n'; exit 1", Some(json!({"gnu": true})));

    let run = located.check_all();
    run.exit(1);
    assert_eq!(finding_tuples(&run, RULE), vec![("app.txt".to_string(), 2, "bad thing".to_string())], "{run:?}");

    // nothing in it is a finding: what it printed is
    let run = unread.check_all();
    run.exit(1);
    let messages = run.finding_messages(RULE);
    assert!(messages.len() == 1 && messages[0].contains("Found 2 errors."), "{run:?}");
}

#[test]
fn s06_80_b_an_operation_without_findings_fails_with_what_it_printed() {
    let p = out_project("printf 'app.txt:2: bad\\n'; exit 1", None);

    let run = p.check_all();

    run.exit(1);
    let messages = run.finding_messages(RULE);
    assert!(messages.len() == 1 && messages[0].contains("app.txt:2: bad"), "{run:?}");
}

#[test]
fn s06_81_the_note_about_a_fixed_file_names_the_codes_fixed() {
    let p = Project::new();
    let mut tool =
        gg_out("printf 'fixed\\n' >> app.txt; printf 'Fixed 1 error:\\n- app.txt:\\n    1 x X100 (thing)\\n'", None);
    tool["operations"]["out"]["fixed"] = json!("^ .*?(?P<code>[A-Z]+[0-9]+) \\(");
    p.pack(&Pack::new("t").tool("gg", tool).rule(
        "no-todo",
        json!({
            "description": "No TODO is left.",
            "scope": {"files": ["**/*.txt"]},
            "enforce": [{"grep": "TODO"}],
            "fix": {"run": "gg/out"},
            "tests": {"match": [file_case("a.txt", "TODO\n")], "no_match": [file_case("a.txt", "fine\n")]}
        }),
    ));
    p.apply();
    let s = p.session().prompted("tidy the notes");

    // The note the agent reads about the fixed file (04.80) names the codes the fix summary named.
    let edit = s.write_through("app.txt", "x\n");

    edit.batch.has_context("X100");
}

#[test]
fn s06_83_only_new_drops_what_the_base_also_had() {
    let p = Project::new();
    let mut rule = run_rule("gg", "lint");
    rule["enforce"][0]["only_new"] = json!(true);
    p.pack(&Pack::new("t").tool("gg", gg()).rule("no-todo", rule));
    let run = p.check_edit("app.txt", "TODO old\n", "new first line\nTODO old\nTODO new\n");

    assert_eq!(finding_tuples(&run, RULE), vec![("app.txt".to_string(), 3, "TODO new".to_string())], "{run:?}");
}

#[test]
fn s06_83_b_new_file_advice_makes_a_new_finding_about_a_file_the_base_did_not_have_advice() {
    let p = Project::new();
    let mut rule = run_rule("gg", "lint");
    rule["enforce"][0]["only_new"] = json!(true);
    rule["enforce"][0]["new_file"] = json!("advice");
    p.pack(&Pack::new("t").tool("gg", gg()).rule("no-todo", rule));
    p.file("app.txt", "x\n").commit("init");
    p.file("app.txt", "TODO here\n").file("new.txt", "TODO there\n").stage(&["app.txt", "new.txt"]);

    let run = p.check_changed();

    let severity = |path: &str| {
        let found = run.findings_of(RULE);
        found.iter().find(|f| f["path"] == path).map(|f| f["severity"].clone())
    };
    assert_eq!(severity("app.txt"), Some(json!("error")), "{run:?}");
    assert_eq!(severity("new.txt"), Some(json!("advice")), "{run:?}");
}

#[test]
fn s06_83_c_a_fix_with_findings_says_what_is_new_as_the_lint_does() {
    let p = Project::new();
    let mut rule = run_rule("gg", "lint");
    rule["enforce"][0]["on_files"] = json!({"run": "gg/lint", "only_new": true, "new_file": "advice"});
    rule["fix"] = json!({"run": "gg/lint"});
    p.pack(&Pack::new("t").tool("gg", gg()).rule("no-todo", rule));
    p.file("app.txt", "x\n").commit("init");
    p.apply();
    let s = p.session().prompted("write the notes");

    s.write_through("new.txt", "TODO there\n").batch.has_context("new.txt:1 Advice: TODO there");
}

/// A Dockerfile whose second line is no instruction, in a project with these rules of the docker pack on.
fn unparsed_dockerfile(on: &[&str]) -> Project {
    const RULES: &[&str] =
        &["copy-not-add", "exec-form", "hadolint-correctness", "image-size", "pin-base-image", "pipefail", "workdir"];
    let off = |name: &&&str| !on.contains(*name);
    let off: Vec<String> =
        RULES.iter().filter(off).map(|name| format!("  docker/{name}: {{off: \"not here\"}}\n")).collect();
    let p = Project::new();
    p.forge_yaml(format!("decisions:\n{}", off.concat()));
    p.file("Dockerfile", "FROM debian:13-slim\nRUNN x\n");
    p
}

#[rstest::rstest]
#[case::one_rule(&["workdir"])]
#[case::several(&["exec-form", "hadolint-correctness", "workdir"])]
fn s06_72_b_a_file_the_tool_cannot_read_is_said_once_whichever_rules_take_its_codes(#[case] on: &[&str]) {
    let p = unparsed_dockerfile(on);

    let run = p.check_all();

    run.exit(1);
    let said: Vec<_> = run
        .findings()
        .into_iter()
        .filter(|f| f["message"].as_str().is_some_and(|m| m.contains("missing whitespace")))
        .collect();
    assert_eq!(said.len(), 1, "{run:?}");
    assert_eq!((&said[0]["path"], &said[0]["line"]), (&json!("Dockerfile"), &json!(2)), "{run:?}");
}

/// A rule of the codes that read hadolint's settings, beside one the project ignores.
fn hadolint_settings() -> Project {
    let p = Project::new();
    p.pack(&Pack::new("t").rule(
        "images",
        json!({
            "description": "Images come from our registry and say their version.",
            "scope": {"files": ["@dockerfile"]},
            "enforce": [{
                "run": "hadolint/lint", "codes": ["DL3000", "DL3026", "DL3050", "DL3056"], "phase": "lint",
            }],
            "tests": {"match": [{"files": {"Dockerfile": "FROM debian:13-slim\nWORKDIR app\n"}}]},
        }),
    ));
    p
}

const HADOLINT: &str = "# ours\nformat: json\nignored: [DL3000]\ntrustedRegistries:\n  - registry.example.com\nlabel-schema:\n  version: semver\nstrict-labels: true\n";
const IMAGE: &str = "FROM docker.io/library/debian:13-slim\nLABEL version=\"one\" other=\"x\"\nWORKDIR app\n";

#[rstest::rstest]
#[case::here(".hadolint.yaml", "Dockerfile")]
#[case::its_other_name(".hadolint.yml", "Dockerfile")]
#[case::above_the_unit(".hadolint.yaml", "api/Dockerfile")]
fn s06_72_f_hadolint_keeps_the_settings_of_the_project_beside_forge_s(#[case] config: &str, #[case] image: &str) {
    let p = hadolint_settings();
    p.file("package.json", r#"{"name": "app", "private": true, "workspaces": ["api"]}"#);
    p.file("api/package.json", r#"{"name": "api", "version": "0.0.0"}"#);
    p.file(config, HADOLINT).file(image, IMAGE);

    let run = p.check_all();

    let mut said: Vec<String> =
        run.findings_of("t/images").iter().map(|f| f["message"].as_str().unwrap_or_default().to_owned()).collect();
    said.sort();
    let codes: Vec<&str> = said.iter().map(|m| m.split(':').next().unwrap_or_default()).collect();
    assert_eq!(codes, ["DL3000", "DL3026", "DL3050", "DL3056"], "{run:?}");
}

/// A file a linter cannot parse has nothing its codes say: a rule of some of them run alone says so.
#[rstest::rstest]
#[case::ruff("ruff", "S307")]
#[case::ty("ty", "unresolved-reference")]
fn s06_72_d_a_rule_of_codes_run_alone_says_the_file_its_tool_cannot_parse(#[case] tool: &str, #[case] code: &str) {
    let p = Project::new();
    p.pack(&Pack::new("t").rule("codes", ruff_rule(&[code], json!({"tool": tool}))));
    p.file(&format!("{tool}.toml"), "").file("app.py", "x = (1\n").file("ok.py", "y = 1\n");
    p.apply();

    let run = p.forge(["check", "--all", "--json", "--rules", "t/codes"]);

    run.exit(1);
    let said = run.findings_of("t/codes");
    assert!(!said.is_empty() && said.iter().all(|f| f["path"] == json!("app.py")), "{run:?}");
    assert!(said.iter().all(|f| f["code"] == json!("invalid-syntax")), "{run:?}");
}

#[test]
fn s06_72_b_a_workflow_zizmor_cannot_read_is_said_beside_the_findings_of_the_others() {
    let p = Project::new();
    p.file(".github/workflows/bad.yml", "on: push\njobs: [\n");
    p.file(
        ".github/workflows/ok.yml",
        "on: push\npermissions: {}\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n",
    );

    let run = p.check_all();

    let all = run.json().to_string();
    assert!(all.contains("unpinned-uses"), "{run:?}");
    assert!(all.contains("not checked: zizmor could not run on .github/workflows/bad.yml"), "{run:?}");
}

#[test]
fn s06_72_b_a_migration_squawk_cannot_read_is_said_and_does_not_block() {
    let p = Project::new();
    p.file("supabase/config.toml", "project_id = \"shop\"\n").commit("init");
    p.file(
        "supabase/migrations/20260102000000_x.sql",
        "ALTER TABLE orders RENAME COLUMN email TO mail;\nCREAT TABLE x (id bigint PRIMARY KEY);\n",
    );
    p.git(["add", "-A"]);

    let run = p.check_changed();

    let said: Vec<_> = run.findings().into_iter().filter(|f| f["rule"] == json!("sql/migration-lint")).collect();
    assert!(!said.is_empty(), "{run:?}");
    assert!(said.iter().all(|f| f["severity"] == json!("advice") && f["line"] == json!(2)), "{run:?}");
    assert!(run.json().to_string().contains("squawk cannot read this file"), "{run:?}");
}

/// What `bun test --reporter=junit` 1.4.3 wrote for three tests of `t/a.test.ts`, two of which fail in a `describe`.
const BUN_JUNIT: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<testsuites name="bun test" tests="3" assertions="2" failures="2" skipped="0" time="0.071032">
  <testsuite name="t/a.test.ts" file="t/a.test.ts" tests="3" assertions="2" failures="2" skipped="0" time="0.03449">
    <testsuite name="sums" file="t/a.test.ts" line="2" tests="3" assertions="2" failures="2" skipped="0" time="0.012">
      <testcase name="adds" classname="sums" time="0.012583" file="t/a.test.ts" line="3" assertions="1">
        <failure type="AssertionError" message="expect(received).toBe(expected)&#10;&#10;Expected: 3&#10;Received: 2&#10;">AssertionError: expect(received).toBe(expected)&#10;&#10;Expected: 3&#10;Received: 2&#10;&#10;      at t/a.test.ts:3:38&#10;</failure>
      </testcase>
      <testcase name="works" classname="sums" time="0.000055" file="t/a.test.ts" line="4" assertions="1" />
      <testcase name="throws" classname="sums" time="0.000715" file="t/a.test.ts" line="5" assertions="0">
        <failure type="Error" message="no &lt;way&gt;">Error: no &lt;way&gt;&#10;      at t/a.test.ts:5:52&#10;</failure>
      </testcase>
    </testsuite>
  </testsuite>
</testsuites>
"#;

#[test]
fn s06_169_a_a_reader_kept_in_a_data_file_reads_a_real_sarif_report() {
    let mut ruff = bundled_for_a_project(RUFF);
    ruff["operations"]["scan"] = json!({
        "args": ["check", "--isolated", "--no-cache", "--output-format", "sarif", "--select", "F401", "{files}"],
        "findings": {"data": "sarif", "says": "{code}: {message}", "exits": {"ok": [0, 1]}}
    });
    let mut rule = run_rule("ruff", "scan");
    rule["scope"] = json!({"files": ["**/*.py"]});
    rule["tests"] = json!({"match": [file_case("app.py", "import os\n")]});
    let p = Project::new();
    p.pack(&Pack::new("t").tool("ruff", ruff).rule("no-todo", rule));
    // the report writes this path with %20
    p.file("my code/app.py", "x = 1\nimport os\n");

    let run = p.check_all();

    let found = [("my code/app.py".to_string(), 2, "F401: `os` imported but unused".to_string())];
    assert_eq!(finding_tuples(&run, RULE), found, "{run:?}");
}

#[test]
fn s06_169_b_a_result_without_a_level_has_that_of_its_rule() {
    let result = |rule: &str, line: u32| {
        json!({"ruleId": rule, "message": {"text": rule}, "locations": [{"physicalLocation": {
            "artifactLocation": {"uri": "app.txt"}, "region": {"startLine": line}
        }}]})
    };
    let rule = |id: &str, level: &str| json!({"id": id, "defaultConfiguration": {"level": level}});
    let report = json!({"version": "2.1.0", "runs": [{
        "tool": {"driver": {"name": "scan", "rules": [rule("bad", "error"), rule("so-so", "note"), {"id": "plain"}]}},
        "results": [result("bad", 1), result("so-so", 2), result("plain", 3)]
    }]});
    let p = out_project("cat out.sarif", Some(json!({"data": "sarif", "exits": {"ok": [0]}})));
    p.file("out.sarif", &report.to_string());

    let run = p.check_all();

    let severity =
        |f: &Value| (f["code"].as_str().unwrap_or("").to_owned(), f["severity"].as_str().unwrap_or("").to_owned());
    let mut found: Vec<_> = run.findings_of(RULE).iter().map(severity).collect();
    found.sort();
    let want = [("bad", "error"), ("plain", "error"), ("so-so", "advice")];
    assert_eq!(found, want.map(|(c, s)| (c.to_owned(), s.to_owned())), "{run:?}");
}

#[test]
fn s06_170_the_reports_a_run_writes_in_the_project_are_read_and_no_older_one() {
    // the build's folder holds a report of a module that this run does not test
    let script = "mkdir -p web/target/test-reports && cp bun.xml web/target/test-reports/a.xml; exit 1";
    let findings =
        json!({"data": "junit", "report": "**/target/test-reports/*.xml", "exits": {"ok": [0], "found": [1]}});
    let mut rule = run_rule("gg", "out");
    rule["scope"] = json!({"files": ["**/*.ts"]});
    let p = Project::new();
    p.pack(&Pack::new("t").tool("gg", gg_out(script, Some(findings))).rule("no-todo", rule));
    p.file("t/a.test.ts", "\n\n\n\n\n");
    let old = BUN_JUNIT.replace("adds", "adds, long ago");
    p.file(".gitignore", "target\n").file("bun.xml", BUN_JUNIT).file("api/target/test-reports/b.xml", &old);
    let status = std::process::Command::new("touch")
        .args(["-t", "202001010000"])
        .arg(p.path("api/target/test-reports/b.xml"))
        .status();
    assert!(status.expect("touch runs").success());

    let run = p.check_all();

    let mut found = finding_tuples(&run, RULE);
    found.sort();
    let at = |line: u64, text: &str| ("t/a.test.ts".to_string(), line, text.to_string());
    let failed = "adds: expect(received).toBe(expected)\n\nExpected: 3\nReceived: 2";
    assert_eq!(found, [at(3, failed), at(5, "throws: no <way>")], "{run:?}");
}

#[test]
fn s06_170_b_a_shell_command_is_read_by_a_reader_too() {
    let p = Project::new();
    let mut rule = shell_rule("test", &or_broken("cat bun.xml; ! test -s bun.xml"));
    rule["scope"] = json!({"files": ["**/*.ts"]});
    rule["enforce"][0]["findings"] = json!({"data": "junit"});
    rule["tests"] = json!({"match": [{"files": {"t/a.test.ts": "x\n", "bun.xml": BUN_JUNIT}}]});
    p.pack(&Pack::new("t").rule("no-todo", rule));
    p.file("t/a.test.ts", "\n\n\n\n\n").file("bun.xml", BUN_JUNIT);

    let run = p.check_all();

    assert_eq!(run.findings_of(RULE).len(), 2, "{run:?}");
}
