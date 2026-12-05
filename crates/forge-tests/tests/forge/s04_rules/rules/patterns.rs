//! 04.21–04.42: the pattern enforcements, `ast-grep` and `grep`.

use forge_tests::{Pack, Project, Value, json};

use super::{base, drop_field, notes_text, push_enforce, without_python};
use crate::s02_packs::support::*;

/// An `ast-grep` rule on python finding `print(…)` calls, with `extra` merged into the entry.
fn print_rule(extra: Value) -> Value {
    let mut entry = json!({"rule": {"pattern": "print($$$A)"}});
    if let (Some(entry), Value::Object(extra)) = (entry.as_object_mut(), extra) {
        entry.extend(extra);
    }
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

/// The sorted messages of `rule`'s findings.
fn sorted_messages(run: &forge_tests::Run, rule: &str) -> Vec<String> {
    let mut messages = finding_messages(run, rule);
    messages.sort();
    messages
}

// ----- ast-grep -----

#[test]
fn s04_21_ast_grep_needs_a_language_with_a_grammar() {
    let p = Project::new();
    let mut rule = print_rule(json!({}));
    drop_field(&mut rule, "scope");
    p.pack(&Pack::new("acme").rule("no-print", rule));
    assert_rejected(&p, "acme/rules/no-print.yaml", "");

    let p = Project::new();
    let mut rule = print_rule(json!({}));
    rule["scope"] = json!({"language": "acme-notes"});
    p.pack(
        &Pack::new("acme")
            .ecosystem(json!({"languages": {"acme-notes": {"description": "Notes.", "files": ["*.note"]}}}))
            .rule("no-print", rule),
    );
    assert_rejected(&p, "acme/rules/no-print.yaml", "");
}

#[test]
fn s04_22_an_ast_grep_rule_that_does_not_compile_is_refused() {
    let p = Project::new();
    let mut rule = print_rule(json!({}));
    rule["enforce"][0]["ast-grep"]["rule"] = json!({"kind": "no_such_node_kind"});
    p.pack(&Pack::new("acme").rule("no-print", rule));
    assert_rejected(&p, "acme/rules/no-print.yaml", "/enforce/0");
}

#[test]
fn s04_23_forbid_reports_each_match_at_its_first_line() {
    let p = Project::new();
    without_python(&p);
    p.pack(&Pack::new("acme").rule("no-print", print_rule(json!({}))));
    p.file("a.py", "x = 1\n\nprint(\n    x,\n)\nprint(2)\n");

    let run = check(&p);
    let lines: Vec<Value> = run
        .findings_of("acme/no-print")
        .iter()
        .map(|f| f["line"].clone())
        .collect();
    assert_eq!(lines, [json!(3), json!(6)]);
}

#[test]
fn s04_24_a_ratchet_counts_matches_over_the_change() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "few",
        grep_entry_rule(
            "No more MARK.",
            json!({"pattern": "MARK", "mode": "no-increase"}),
        ),
    ));
    p.file("a.txt", "MARK\n").file("b.txt", "ok\n");
    base(&p);

    // Moving a match from one file to another changes nothing.
    p.file("a.txt", "ok\n").file("b.txt", "MARK\n").stage_all();
    check_changed(&p).no_finding("acme/few");

    p.file("b.txt", "MARK\nMARK\n").stage_all();
    check_changed(&p).has_finding("acme/few");

    // no-decrease counts a deleted file at its base copy.
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "keep",
        grep_entry_rule(
            "Keep every MARK.",
            json!({"pattern": "MARK", "mode": "no-decrease"}),
        ),
    ));
    p.file("a.txt", "MARK\n").file("b.txt", "ok\n");
    base(&p);
    p.remove("a.txt").stage_all();
    check_changed(&p).has_finding("acme/keep");
}

#[test]
fn s04_25_a_ratchet_finding_names_both_counts_and_the_files_that_moved() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "few",
        grep_entry_rule(
            "No more MARK.",
            json!({"pattern": "MARK", "mode": "no-increase"}),
        ),
    ));
    p.file("a.txt", "MARK\n").file("b.txt", "ok\n");
    base(&p);
    p.file("a.txt", "MARK\nMARK\n")
        .file("b.txt", "MARK\n")
        .stage_all();

    let run = check_changed(&p);
    let findings = run.findings_of("acme/few");
    assert_eq!(findings.len(), 1, "{run:?}");
    assert_eq!(findings[0]["message"], "No more MARK. (1 -> 3)");
    assert_eq!(findings[0]["path"], "a.txt");
    assert_eq!(findings[0]["related"][0]["path"], "b.txt");
}

#[test]
fn s04_26_an_ast_grep_ignore_comment_suppresses_its_match() {
    let p = Project::new();
    without_python(&p);
    p.pack(&Pack::new("acme").rule("no-print", print_rule(json!({}))));
    p.file("a.py", "# ast-grep-ignore\nprint(1)\nprint(2)\n");

    let run = check(&p);
    let lines: Vec<Value> = run
        .findings_of("acme/no-print")
        .iter()
        .map(|f| f["line"].clone())
        .collect();
    assert_eq!(lines, [json!(3)]);
}

#[test]
fn s04_27_where_refuses_ratchets_and_needs_requires_where() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "no-print",
        print_rule(json!({"mode": "no-increase", "where": {"A": {"type": {"name": "str"}}}})),
    ));
    assert_rejected(&p, "acme/rules/no-print.yaml", "/enforce/0");

    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "no-print",
        print_rule(json!({"needs": [{"ecosystem": "pypi", "name": "attrs"}]})),
    ));
    assert_rejected(&p, "acme/rules/no-print.yaml", "/enforce/0");
}

#[test]
fn s04_28_where_without_the_type_service_is_skipped_with_a_note() {
    let p = Project::new();
    without_python(&p);
    p.pack(&Pack::new("acme").rule(
        "no-print",
        print_rule(json!({"where": {"A": {"type": {"name": "str"}}}})),
    ));
    p.file("a.py", "print('x')\n");

    let run = p
        .forge_cmd()
        .args(["check", "--json"])
        .env("FORGE_SERVERS", "off")
        .run();
    run.no_finding("acme/no-print");
    assert!(notes_text(&run).contains("type service"), "{run:?}");
}

#[test]
fn s04_29_a_rule_has_at_most_one_ast_grep_enforcement() {
    let p = Project::new();
    let mut rule = print_rule(json!({}));
    let second = rule["enforce"][0].clone();
    push_enforce(&mut rule, second);
    p.pack(&Pack::new("acme").rule("no-print", rule));
    assert_rejected(&p, "acme/rules/no-print.yaml", "/enforce");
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

    let run = check(&p);
    let lines: Vec<Value> = run
        .findings_of("acme/words")
        .iter()
        .map(|f| f["line"].clone())
        .collect();
    assert_eq!(lines, [json!(1), json!(3)]);
}

#[test]
fn s04_31_grep_never_reads_a_binary_file() {
    let p = Project::new();
    p.pack(&marked("acme"));
    p.file("bin.txt", "MARK\0\n").file("text.txt", "MARK\n");
    assert_eq!(finding_paths(&check(&p), "acme/marker"), ["text.txt"]);
}

#[test]
fn s04_32_grep_skips_prose_files_unless_it_says_prose() {
    let p = Project::new();
    p.role(
        "acme-prose",
        json!({"description": "Prose.", "files": ["prose/**"], "prose": true}),
    );
    let mut reads_prose = marker_rule();
    reads_prose["enforce"][0]["grep"]["prose"] = json!(true);
    p.pack(
        &Pack::new("acme")
            .rule("plain", marker_rule())
            .rule("prose", reads_prose),
    );
    p.file("prose/a.txt", "MARK\n");

    let run = check(&p);
    run.no_finding("acme/plain");
    run.has_finding_at("acme/prose", "prose/a.txt");
}

#[test]
fn s04_33_a_table_renders_each_selected_record_escaped() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .data(
                "acme-calls",
                json!({"a.b": {"kind": "bad"}, "ok": {"kind": "good"}}),
            )
            .rule(
                "calls",
                grep_entry_rule(
                    "No banned calls.",
                    json!({"table": "acme-calls", "patterns": [
                        {"pattern": "{key}\\(", "rows": {"kind": "bad"}, "says": "{key} is {kind}"},
                    ]}),
                ),
            ),
    );
    p.file("a.txt", "a.b(1)\naXb(2)\nok(3)\n");
    let run = check(&p);
    assert_eq!(finding_messages(&run, "acme/calls"), ["a.b is bad"]);

    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .data("acme-calls", json!({"x": {"kind": "bad"}}))
            .data("acme-recs", json!({"head": "^(\\w+)"}))
            .rule(
                "calls",
                grep_entry_rule(
                    "Both.",
                    json!({"table": "acme-calls", "records": "acme-recs", "pattern": "x"}),
                ),
            ),
    );
    assert_rejected(&p, "acme/rules/calls.yaml", "/enforce/0");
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
                        {"pattern": "^{key}$", "rows": {"kind": {"not": "x"}}, "says": "not-x {key}"},
                        {"pattern": "^{key}$", "rows": {"kind": ["x", "z"]}, "says": "list {key}"},
                        {"pattern": "^{key}$", "rows": {"alt": {"present": true}}, "says": "present {key}"},
                        {"pattern": "^{key}$", "rows": {"alt": {"present": false}}, "says": "absent {key}"},
                    ]}),
                ),
            ),
    );
    p.file("a.txt", "alpha\nbeta\ngamma\n");

    assert_eq!(
        sorted_messages(&check(&p), "acme/words"),
        [
            "absent beta",
            "absent gamma",
            "list alpha",
            "list gamma",
            "not-x beta",
            "not-x gamma",
            "present alpha",
        ]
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

    let run = check(&p);
    assert_eq!(
        finding_messages(&run, "acme/uses"),
        ["drop foo", "No use statements."]
    );
}

#[test]
fn s04_36_unless_drops_a_match_by_its_group() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .data("acme-allowed", json!({"okname": {"note": "allowed"}}))
            .rule(
                "calls",
                grep_entry_rule(
                    "No calls.",
                    json!({"table": "acme-allowed", "patterns": [
                        {"pattern": "call (\\w+)", "says": "call {1}", "unless": {"group": 1, "matches": "^safe"}},
                        {"pattern": "use (\\w+)", "says": "use {1}", "unless": {"group": 1}},
                    ]}),
                ),
            ),
    );
    p.file("a.txt", "call safe_one\ncall foo\nuse okname\nuse other\n");

    assert_eq!(
        sorted_messages(&check(&p), "acme/calls"),
        ["call foo", "use other"]
    );
}

#[test]
fn s04_37_table_references_are_checked_at_load() {
    let cases = [
        // an unknown data name
        (
            json!({}),
            json!({"table": "acme-none", "patterns": [{"pattern": "{key}", "rows": {"kind": "x"}}]}),
        ),
        // a field no record has
        (
            json!({"a": {"kind": "x"}}),
            json!({"table": "acme-data", "patterns": [{"pattern": "{colour}", "rows": {"kind": "x"}}]}),
        ),
        // a placeholder in an entry without rows
        (
            json!({"a": {"kind": "x"}}),
            json!({"table": "acme-data", "patterns": [{"pattern": "{key}"}]}),
        ),
    ];
    for (data, grep) in cases {
        let p = Project::new();
        let mut pack = Pack::new("acme").rule("calls", grep_entry_rule("Calls.", grep));
        if data.as_object().is_some_and(|d| !d.is_empty()) {
            pack = pack.data("acme-data", data);
        }
        p.pack(&pack);
        assert_rejected(&p, "acme/rules/calls.yaml", "/enforce/0");
    }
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
    p.file(
        "build.script",
        "# a MARK in a comment\nRUN echo a \\\n    MARK\nCOPY x\n",
    );

    let run = check(&p);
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
    p.file(
        "build.script",
        "FROM a\nRUN MARK one\nCOPY . .\nRUN MARK two\nENV MARK\nFROM b\nRUN MARK three\n",
    );

    let run = check(&p);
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

    let run = check(&p);
    let findings = run.findings_of("acme/script");
    assert_eq!(findings.len(), 1, "{run:?}");
    assert_eq!(findings[0]["line"], 3);
    assert!(
        findings[0]["message"]
            .as_str()
            .unwrap_or("")
            .starts_with("npm install: "),
        "{run:?}"
    );
}

#[test]
fn s04_41_grep_shape_is_checked_at_load() {
    let cases = [
        json!({"pattern": "a", "patterns": [{"pattern": "b"}]}),
        json!({"ignore_case": true}),
    ];
    for grep in cases {
        let p = Project::new();
        p.pack(&Pack::new("acme").rule("words", grep_entry_rule("Words.", grep)));
        assert_rejected(&p, "acme/rules/words.yaml", "/enforce/0");
    }

    let p = Project::new();
    let mut rule = marker_rule();
    rule["enforce"] = json!([{"grep": {"pattern": "A"}}, {"grep": {"pattern": "B"}}]);
    p.pack(&Pack::new("acme").rule("words", rule));
    assert_rejected(&p, "acme/rules/words.yaml", "/enforce");
}

#[test]
fn s04_42_a_stand_in_applies_only_where_the_tool_enforcement_is_not_in_effect() {
    let rule = json!({
        "description": "No eval.",
        "scope": {"files": ["**/*.py"]},
        "enforce": [
            {"tool": {"tool": "ruff", "codes": ["S307"]}},
            {"grep": {"pattern": "eval\\(", "stand_in": true}},
        ],
        "tests": {"match": [{"files": {"app.py": "eval('1')\n"}}]},
    });
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("no-eval", rule.clone()));
    p.file("a.py", "eval('1')\n");
    check(&p).has_finding_at("acme/no-eval", "a.py");

    p.file("ruff.toml", "line-length = 100\n");
    check(&p).no_finding("acme/no-eval");

    let p = Project::new();
    let mut lone = marker_rule();
    lone["enforce"][0]["grep"]["stand_in"] = json!(true);
    p.pack(&Pack::new("acme").rule("marker", lone));
    assert_rejected(&p, "acme/rules/marker.yaml", "/enforce/0");
}
