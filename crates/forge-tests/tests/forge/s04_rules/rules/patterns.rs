//! 04.21–04.42: the pattern enforcements, `ast-grep` and `grep`.

use forge_tests::{Pack, Project, Value, json};

use forge_tests::fixtures::*;

/// An `ast-grep` rule on python finding `print(…)` calls, with `extra` merged into the entry.
fn print_rule(extra: Value) -> Value {
    let entry = forge_tests::merge(json!({"rule": {"pattern": "print($$$A)"}}), extra);
    json!({
        "description": "No print calls.",
        "scope": {"language": "python"},
        "enforce": [{"ast-grep": entry}],
        "tests": {"match": [{"files": {"app.py": "print(1)\n"}}], "no_match": [{"files": {"app.py": "log(1)\n"}}]},
    })
}

/// A grep rule over `.txt` files with this `grep` entry.
fn grep_entry_rule(description: &str, grep: Value) -> Value {
    json!({
        "description": description,
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"grep": grep}],
        "tests": {"match": [{"files": {"a.txt": "MARK\n"}}]},
    })
}

// ----- ast-grep -----

#[test]
fn s04_23_forbid_reports_each_match_at_its_first_line() {
    let p = Project::new();
    p.forge_yaml(bundled_off());
    p.pack(&Pack::new("acme").rule("no-print", print_rule(json!({}))));
    p.file("a.py", "x = 1\n\nprint(\n    x,\n)\nprint(2)\n");

    let run = p.check();
    let lines: Vec<Value> = run.findings_of("acme/no-print").iter().map(|f| f["line"].clone()).collect();
    assert_eq!(lines, [json!(3), json!(6)]);
}

#[test]
fn s04_24_a_ratchet_counts_matches_over_the_change() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule("few", grep_entry_rule("No more MARK.", json!({"pattern": "MARK", "mode": "no-increase"}))),
    );
    p.file("a.txt", "MARK\n").file("b.txt", "ok\n");
    p.commit("base");

    // Moving a match from one file to another changes nothing.
    p.file("a.txt", "ok\n").file("b.txt", "MARK\n").stage_all();
    p.check_changed().no_finding("acme/few");

    p.file("b.txt", "MARK\nMARK\n").stage_all();
    p.check_changed().has_finding("acme/few");

    // no-decrease counts a deleted file at its base copy.
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule("keep", grep_entry_rule("Keep every MARK.", json!({"pattern": "MARK", "mode": "no-decrease"}))),
    );
    p.file("a.txt", "MARK\n").file("b.txt", "ok\n");
    p.commit("base");
    p.remove("a.txt").stage_all();
    p.check_changed().has_finding("acme/keep");
}

#[test]
fn s04_25_a_ratchet_finding_names_both_counts_and_the_files_that_moved() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule("few", grep_entry_rule("No more MARK.", json!({"pattern": "MARK", "mode": "no-increase"}))),
    );
    p.file("a.txt", "MARK\n").file("b.txt", "ok\n");
    p.commit("base");
    p.file("a.txt", "MARK\nMARK\n").file("b.txt", "MARK\n").stage_all();

    let run = p.check_changed();
    let findings = run.findings_of("acme/few");
    assert_eq!(findings.len(), 1, "{run:?}");
    assert_eq!(findings[0]["message"], "No more MARK. (1 -> 3)");
    assert_eq!(findings[0]["path"], "a.txt");
    assert_eq!(findings[0]["related"][0]["path"], "b.txt");
}

#[test]
fn s04_26_an_ast_grep_ignore_comment_suppresses_its_match() {
    let p = Project::new();
    p.forge_yaml(bundled_off());
    p.pack(&Pack::new("acme").rule("no-print", print_rule(json!({}))));
    p.file("a.py", "# ast-grep-ignore\nprint(1)\nprint(2)\n");

    let run = p.check();
    let lines: Vec<Value> = run.findings_of("acme/no-print").iter().map(|f| f["line"].clone()).collect();
    assert_eq!(lines, [json!(3)]);
}

#[test]
fn s04_28_where_without_the_type_service_is_skipped_with_a_note() {
    let p = Project::new();
    p.forge_yaml(bundled_off());
    p.pack(&Pack::new("acme").rule("no-print", print_rule(json!({"where": {"A": {"type": {"name": "str"}}}}))));
    p.file("a.py", "print('x')\n");

    let run = p.check_with("FORGE_SERVERS", "off");
    run.no_finding("acme/no-print");
    assert!(run.notes().iter().any(|n| n["text"].as_str().is_some_and(|t| t.contains("type service"))), "{run:?}");
}

#[test]
fn s04_27_an_enforcement_whose_needs_are_not_installed_is_not_in_effect() {
    let p = Project::new();
    p.forge_yaml(bundled_off());
    let stubs = json!([{"ecosystem": "pypi", "name": "Acme_Stubs"}]);
    let entry = json!({"where": {"A": {"type": {"name": "str"}}}, "needs": stubs});
    p.pack(&Pack::new("acme").rule("no-print", print_rule(entry)));
    p.file("pyproject.toml", PYPROJECT).file("a.py", "print('x')\n").commit("init");
    let why = "the type service needs Acme_Stubs, not installed in the project's environment";

    let run = p.check();
    let enforcement = status_entry(&p, "rules", "acme/no-print")["enforcements"][0].clone();

    run.no_finding("acme/no-print").has_note_with("not-enforced", why);
    assert_eq!(enforcement["enforced"], json!(false), "{enforcement:#}");
    assert!(enforcement["why"].to_string().contains(why), "{enforcement:#}");
}

// ----- grep -----

#[test]
fn s04_30_grep_matches_each_line_with_patterns_and_ignore_case() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "words",
        grep_entry_rule(
            "No foo or bar.",
            json!({"patterns": [{"pattern": "foo"}, {"pattern": "bar"}], "ignore_case": true}),
        ),
    ));
    p.file("a.txt", "FOO\nfine\nBar\n");

    let run = p.check();
    let lines: Vec<Value> = run.findings_of("acme/words").iter().map(|f| f["line"].clone()).collect();
    assert_eq!(lines, [json!(1), json!(3)]);
}

#[test]
fn s04_31_grep_never_reads_a_binary_file() {
    let p = Project::new();
    p.pack(&marked("acme"));
    p.file("bin.txt", "MARK\0\n").file("text.txt", "MARK\n");
    assert_eq!(p.check().finding_paths("acme/marker"), ["text.txt"]);
}

#[test]
fn s04_32_grep_skips_prose_files_unless_it_says_prose() {
    let p = Project::new();
    p.role("acme-prose", json!({"description": "Prose.", "files": ["prose/**"], "marks": ["prose"]}));
    let mut reads_prose = marker_rule();
    reads_prose["enforce"][0]["grep"]["prose"] = json!(true);
    p.pack(&Pack::new("acme").rule("plain", marker_rule()).rule("prose", reads_prose));
    p.file("prose/a.txt", "MARK\n");

    let run = p.check();
    run.no_finding("acme/plain");
    run.has_finding_at("acme/prose", "prose/a.txt");
}

#[test]
fn s04_33_a_table_renders_each_selected_record_escaped() {
    let p = Project::new();
    p.pack(&Pack::new("acme").data("acme-calls", json!({"a.b": {"kind": "bad"}, "ok": {"kind": "good"}})).rule(
        "calls",
        grep_entry_rule(
            "No banned calls.",
            json!({"table": "acme-calls", "patterns": [
                {"pattern": "{key}\\(", "rows": {"kind": "bad"}, "says": "{key} is {kind}"},
            ]}),
        ),
    ));
    p.file("a.txt", "a.b(1)\naXb(2)\nok(3)\n");
    let run = p.check();
    assert_eq!(run.finding_messages("acme/calls"), ["a.b is bad"]);

    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .data("acme-calls", json!({"x": {"kind": "bad"}}))
            .data("acme-recs", json!({"head": "^(\\w+)"}))
            .rule(
                "calls",
                grep_entry_rule("Both.", json!({"table": "acme-calls", "records": "acme-recs", "pattern": "x"})),
            ),
    );
    p.assert_refused_at("acme/rules/calls.yaml", "/enforce/0");
}

#[test]
fn s04_34_rows_select_records_by_field() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .data(
                "acme-words",
                json!({
                    "alpha": {"kind": "x", "alt": "y"},
                    "beta": {"kind": "y", "alt": null},
                    "gamma": {"kind": "z", "alt": null},
                }),
            )
            .rule(
                "words",
                grep_entry_rule(
                    "Selected words.",
                    json!({"table": "acme-words", "patterns": [
                        {"pattern": "^{key}$", "rows": {"kind": ["x", "z"]}, "says": "list {key}"},
                        {"pattern": "^{key}$", "rows": {"alt": {"present": true}}, "says": "present {key}"},
                        {"pattern": "^{key}$", "rows": {"alt": {"present": false}}, "says": "absent {key}"},
                    ]}),
                ),
            ),
    );
    p.file("a.txt", "alpha\nbeta\ngamma\n");

    assert_eq!(
        p.check().sorted_messages("acme/words"),
        ["absent beta", "absent gamma", "list alpha", "list gamma", "present alpha"]
    );
}

#[test]
fn s04_35_says_gives_the_message_with_groups_once_per_distinct_message() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "uses",
        grep_entry_rule(
            "No use statements.",
            json!({"patterns": [
                {"pattern": "use (\\w+)", "says": "drop {1}"},
                {"pattern": "use (\\w+)\\b", "says": "drop {1}"},
                {"pattern": "plain"},
            ]}),
        ),
    ));
    p.file("a.txt", "use foo\nplain\n");

    let run = p.check();
    assert_eq!(run.finding_messages("acme/uses"), ["drop foo", "No use statements."]);
}

#[test]
fn s04_36_unless_drops_a_match_by_its_group() {
    let p = Project::new();
    p.pack(&Pack::new("acme").data("acme-allowed", json!({"okname": {"note": "allowed"}})).rule(
        "calls",
        grep_entry_rule(
            "No calls.",
            json!({"table": "acme-allowed", "patterns": [
                {"pattern": "use (\\w+)", "says": "use {1}", "unless": {"group": 1}},
            ]}),
        ),
    ));
    p.file("a.txt", "use okname\nuse other\n");

    assert_eq!(p.check().sorted_messages("acme/calls"), ["use other"]);
}

/// Record syntax of a small script language: `\` continues, `#` comments, a word heads a record, `FROM` a stage.
fn records_pack(grep: Value) -> Pack {
    Pack::new("acme")
        .data(
            "acme-script",
            json!({"continued": "\\\\[ \\t]*$", "comment": "^[ \\t]*#", "head": "^([A-Za-z]+)[ \\t]*", "stage": "FROM"}),
        )
        .rule(
            "script",
            json!({
                "description": "No MARK in scripts.",
                "scope": {"files": ["**/*.script"]},
                "enforce": [{"grep": grep}],
                "tests": {"match": [{"files": {"a.script": "RUN MARK\n"}}]},
            }),
        )
}

#[test]
fn s04_38_records_read_logical_records() {
    let p = Project::new();
    p.pack(&records_pack(
        // the continued line keeps its indentation: the joined body reads `echo a ` + ` ` + `    MARK`
        json!({"records": "acme-script", "pattern": "a\\s+MARK"}),
    ));
    p.file("build.script", "# a MARK in a comment\nRUN echo a \\\n    MARK\nCOPY x\n");

    let run = p.check();
    let findings = run.findings_of("acme/script");
    assert_eq!(findings.len(), 1, "{run:?}");
    assert_eq!(findings[0]["path"], "build.script");
}

#[test]
fn s04_39_records_keep_keys_after_a_record_of_the_stage() {
    let p = Project::new();
    p.pack(&records_pack(json!({
        "records": "acme-script",
        "key": ["RUN"],
        "after": {"key": ["COPY"], "pattern": "^\\.\\s"},
        "patterns": [{"pattern": "MARK", "says": "{key} after the copy"}],
    })));
    p.file("build.script", "FROM a\nRUN MARK one\nCOPY . .\nRUN MARK two\nENV MARK\nFROM b\nRUN MARK three\n");

    let run = p.check();
    let findings = run.findings_of("acme/script");
    assert_eq!(findings.len(), 1, "{run:?}");
    assert_eq!(findings[0]["line"], 4);
    assert_eq!(findings[0]["message"], "RUN after the copy");
}

#[test]
fn s04_40_records_report_installs_as_the_guard_reads_them() {
    let p = Project::new();
    p.pack(&records_pack(json!({
        "records": "acme-script",
        "key": ["RUN"],
        "installs": {"which": "unlocked", "says": {
            "option": "{command}: add {options}",
            "instead": "{command}: use {instead}",
            "packages": "{command}: declare packages in the manifest",
        }},
    })));
    p.file("build.script", "FROM node\nRUN npm ci\nRUN npm install\n");

    let run = p.check();
    let findings = run.findings_of("acme/script");
    assert_eq!(findings.len(), 1, "{run:?}");
    assert_eq!(findings[0]["line"], 3);
    assert!(findings[0]["message"].as_str().unwrap_or("").starts_with("npm install: "), "{run:?}");
}

#[test]
fn s04_42_a_stand_in_applies_only_where_the_tool_enforcement_is_not_in_effect() {
    let rule = json!({
        "description": "No eval.",
        "scope": {"language": "python"},
        "enforce": [
            {"tool": {"tool": "ruff", "codes": ["S307"]}},
            {"ast-grep": {"rule": {"pattern": "eval($$$A)"}, "stand_in": true}},
        ],
        "tests": {"match": [{"files": {"app.py": "eval('1')\n"}}]},
    });
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("no-eval", rule.clone()));
    p.file("a.py", "eval('1')\n");
    p.check().has_finding_at("acme/no-eval", "a.py");

    p.file("ruff.toml", "line-length = 100\n");
    p.check().no_finding("acme/no-eval");

    let p = Project::new();
    p.pack(&Pack::new("acme").rule("print", print_rule(json!({"stand_in": true}))));
    p.assert_refused_at("acme/rules/print.yaml", "/enforce/0");
}
