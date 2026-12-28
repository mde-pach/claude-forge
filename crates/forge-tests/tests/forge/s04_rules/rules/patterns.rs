//! 04.21–04.42: the pattern enforcements, `ast-grep` and `grep`.

use forge_tests::{LoadIssues, Pack, Project, Value, json};

use forge_tests::fixtures::*;
use forge_tests::report::finding_tuples;
use rstest::rstest;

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
        &Pack::new("acme").rule("few", entry_rule("No more MARK.", json!([{"grep": "MARK", "mode": "no-increase"}]))),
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
            .rule("keep", entry_rule("Keep every MARK.", json!([{"grep": "MARK", "mode": "no-decrease"}]))),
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
        &Pack::new("acme").rule("few", entry_rule("No more MARK.", json!([{"grep": "MARK", "mode": "no-increase"}]))),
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
    p.pack(
        &Pack::new("acme")
            .rule("no-print", print_rule(json!({"ast-grep": {"where": {"A": {"type": {"name": "str"}}}}}))),
    );
    p.file("a.py", "print('x')\n");

    let run = p.check_with("FORGE_SERVERS", "off");
    run.no_finding("acme/no-print");
    assert!(run.notes().iter().any(|n| n["text"].as_str().is_some_and(|t| t.contains("type service"))), "{run:?}");
}

#[test]
fn s04_27_an_entry_whose_types_are_not_installed_is_not_in_effect() {
    let p = Project::new();
    p.forge_yaml(bundled_off());
    let stubs = json!(["pypi:Acme_Stubs"]);
    let entry = json!({"ast-grep": {"where": {"A": {"type": {"name": "str"}}}, "typed_by": stubs}});
    p.pack(&Pack::new("acme").rule("no-print", print_rule(entry)));
    p.file("pyproject.toml", PYPROJECT).file("a.py", "print('x')\n").commit("init");
    let why = "the type service needs Acme_Stubs, not installed in the project's environment";

    let run = p.check();
    let enforcement = status_entry(&p, "rules", "acme/no-print")["enforcements"][0].clone();

    run.no_finding("acme/no-print").has_note_with("not-enforced", why);
    assert_eq!(enforcement["enforced"], json!(false), "{enforcement:#}");
    assert!(enforcement["why"].to_string().contains(why), "{enforcement:#}");
}

/// A match is written as `fix` says before it is judged, with a name `transform` makes; of two that overlap, the outer
/// one; and a match the edit leaves is a finding.
#[test]
fn s04_135_a_match_is_replaced_as_its_fix_says() {
    let p = Project::new();
    p.forge_yaml(bundled_off());
    let entry = json!({
        "ast-grep": {
            "rule": {"pattern": "print($A)"},
            "transform": {"LOUD": {"convert": {"source": "$A", "toCase": "upperCase"}}},
        },
        "fix": "log($LOUD)",
    });
    p.pack(&Pack::new("acme").rule("no-print", print_rule(entry)));
    p.file("a.py", "x = 1\n").commit("init");

    p.apply();
    let s = p.session().started().prompted("print x");

    let edit = s.write_through("a.py", "x = 1\nprint(x)\nprint(print(x))\n");

    p.assert_file_eq("a.py", "x = 1\nlog(X)\nlog(PRINT(X))\n");
    edit.batch.has_context("Forge applied its fix to a.py.");
}

/// An entry reads the files it names, of those of the scope; a counted one, the deleted ones too.
#[test]
fn s04_4_b_an_entry_reads_the_files_it_names() {
    let p = Project::new();
    let entries = json!([
        {"grep": "MARK", "files": ["a/**"], "says": "in a"},
        {"grep": "MARK", "content": "^strict", "says": "strict"},
        {"grep": "MARK", "files": ["b/**"], "mode": "no-decrease", "says": "fewer in b"},
    ]);
    p.pack(&Pack::new("acme").rule("marks", entry_rule("No MARK.", entries)));
    p.file("a/x.txt", "x\n").file("b/x.txt", "MARK\n").file("b/y.txt", "MARK\n").commit("base");
    p.remove("b/x.txt").file("a/x.txt", "MARK\n").file("b/y.txt", "strict\nMARK\n").stage_all();

    // the ratchets are judged first, and a change that fails them stops there (08.19)
    assert_eq!(p.check_changed().sorted_messages("acme/marks"), ["fewer in b (2 -> 1)"]);
    assert_eq!(p.check().sorted_messages("acme/marks"), ["in a", "strict"]);
}

// ----- grep -----

#[test]
fn s04_30_each_grep_of_a_rule_reads_each_line() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule("words", entry_rule("No foo or bar.", json!([{"grep": "(?i)foo"}, {"grep": "(?i)bar"}]))),
    );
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
fn s04_32_prose_is_read_where_the_entry_or_the_scope_names_it() {
    let p = Project::new();
    p.role("acme-prose", json!({"description": "Prose.", "files": ["prose/**"], "marks": ["prose"]}));
    let mut reads_prose = marker_rule();
    reads_prose["enforce"][0]["files"] = json!(["@acme-prose"]);
    let mut scoped = marker_rule();
    scoped["scope"]["files"] = json!(["**/*.txt", "@acme-prose"]);
    p.pack(&Pack::new("acme").rule("plain", marker_rule()).rule("prose", reads_prose).rule("scoped", scoped));
    p.file("prose/a.txt", "MARK\n");

    let run = p.check();
    run.no_finding("acme/plain");
    run.has_finding_at("acme/prose", "prose/a.txt");
    run.has_finding_at("acme/scoped", "prose/a.txt");
}

#[test]
fn s04_33_a_pattern_is_looked_for_once_for_each_row_as_text() {
    let p = Project::new();
    p.pack(&Pack::new("acme").data("acme-calls", json!({"a.b": {"kind": "bad"}, "ok": {"kind": "good"}})).rule(
        "calls",
        entry_rule(
            "No banned calls.",
            json!([{"grep": "{key}\\(", "table": "acme-calls", "rows": {"kind": "bad"}, "says": "{key} is {kind}"}]),
        ),
    ));
    p.file("a.txt", "a.b(1)\naXb(2)\nok(3)\n");
    let run = p.check();
    assert_eq!(run.finding_messages("acme/calls"), ["a.b is bad"]);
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
                entry_rule(
                    "Selected words.",
                    json!([
                        {"grep": "^{key}$", "table": "acme-words", "rows": {"kind": "x"}, "says": "kind x: {key}"},
                        {"grep": "^{key}$", "table": "acme-words", "says": "{key} is {alt}"},
                        {"grep": "^{key}$", "table": "acme-words", "rows": {"alt": null}, "says": "no alt: {key}"},
                    ]),
                ),
            ),
    );
    p.file("a.txt", "alpha\nbeta\ngamma\n");

    assert_eq!(
        p.check().sorted_messages("acme/words"),
        ["alpha is y", "kind x: alpha", "no alt: beta", "no alt: gamma"]
    );
}

#[test]
fn s04_35_says_gives_the_message_with_groups_once_per_distinct_message() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "uses",
        entry_rule(
            "No use statements.",
            json!([
                {"grep": "use (\\w+)", "says": "drop {1}"},
                {"grep": "use (\\w+)\\b", "says": "drop {1}"},
                {"grep": "plain"},
            ]),
        ),
    ));
    p.file("a.txt", "use foo\nplain\n");

    let run = p.check();
    assert_eq!(run.finding_messages("acme/uses"), ["drop foo", "No use statements."]);
}

#[test]
fn s04_36_unless_key_drops_a_match_whose_group_is_a_key() {
    let p = Project::new();
    p.pack(&Pack::new("acme").data("acme-allowed", json!({"okname": {"note": "allowed"}})).rule(
        "calls",
        entry_rule(
            "No calls.",
            json!([{"grep": "use (\\w+)", "table": "acme-allowed", "unless_key": 1, "says": "use {1}"}]),
        ),
    ));
    p.file("a.txt", "use okname\nuse other\n");

    assert_eq!(p.check().sorted_messages("acme/calls"), ["use other"]);
}

/// Record syntax of a small script language: `\` continues, `#` comments, a word heads a record, `FROM` a stage.
fn records_pack(enforce: Value) -> Pack {
    Pack::new("acme")
        .data(
            "acme-script",
            json!({"continued": "\\\\[ \\t]*$", "comment": "^[ \\t]*#", "head": "^([A-Za-z]+)[ \\t]*",
                   "stage": "FROM", "commands": "RUN"}),
        )
        .rule(
            "script",
            json!({
                "description": "No MARK in scripts.",
                "scope": {"files": ["**/*.script"]},
                "enforce": enforce,
                "tests": {"match": [{"files": {"a.script": "RUN MARK\n"}}]},
            }),
        )
}

#[test]
fn s04_38_records_read_logical_records() {
    let p = Project::new();
    p.pack(&records_pack(
        // the continued line keeps its indentation: the joined body reads `echo a ` + ` ` + `    MARK`
        json!([{"grep": "a\\s+(MARK)", "records": "acme-script", "says": "{1}"}]),
    ));
    p.file("build.script", "# a MARK in a comment\nRUN echo a \\\n    MARK\nCOPY x\n");

    let run = p.check();
    let findings = run.findings_of("acme/script");
    assert_eq!(findings.len(), 1, "{run:?}");
    assert_eq!(findings[0]["path"], "build.script");
    assert_eq!(findings[0]["line"], 3, "the line of the group its message names");
}

#[test]
fn s04_39_records_count_after_a_record_of_the_stage() {
    let p = Project::new();
    p.pack(&records_pack(json!([{
        "grep": "^(RUN) MARK",
        "records": "acme-script",
        "after": "^COPY \\.\\s",
        "says": "{1} after the copy",
    }])));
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
    p.pack(&records_pack(json!([
        {"installs": "any", "records": "acme-script", "says": "{command} installs"},
        {"installs": "unlocked", "records": "acme-script", "says": "{command}: use {locked}"},
        {"installs": "packages", "records": "acme-script", "says": "{command}: declare packages in the manifest"},
    ])));
    p.file("build.script", "FROM node\nRUN npm ci && npm install\nRUN npm install left-pad\nRUN uv sync --no-dev\n");

    let run = p.check();
    let findings = run.findings_of("acme/script");
    let said: Vec<_> = findings.iter().map(|f| (&f["line"], f["message"].as_str().unwrap_or_default())).collect();
    assert_eq!(
        said,
        [
            (&json!(2), "npm ci installs"),
            (&json!(3), "npm install left-pad installs"),
            (&json!(4), "uv sync --no-dev installs"),
            (&json!(2), "npm install: use npm ci"),
            (&json!(4), "uv sync --no-dev: use uv sync --locked or --frozen"),
            (&json!(3), "npm install left-pad: declare packages in the manifest"),
        ],
        "{run:?}"
    );
}

#[test]
fn s04_42_a_stand_in_applies_only_where_the_tool_enforcement_is_not_in_effect() {
    let rule = json!({
        "description": "No eval.",
        "scope": {"language": "python"},
        "enforce": [
            {"tool": "ruff", "codes": ["S307"]},
            {"ast-grep": {"rule": {"pattern": "eval($$$A)"}}, "stand_in": true},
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

/// A page of PHP is judged in its code alone, and what a fix writes leaves the text around it as it was (04.21).
#[test]
fn s04_21_d_the_text_of_a_php_page_is_no_code() {
    let rule = |fix: Option<&str>| {
        let mut entry = json!({"ast-grep": {"rule": {"pattern": "eval($A)"}}});
        if let Some(fix) = fix {
            entry["fix"] = json!(fix);
        }
        json!({
            "description": "No eval.",
            "scope": {"language": "acme"},
            "enforce": [entry],
            "tests": {"match": [{"files": {"a.php": "<?php eval($x);"}}], "no_match": [{"files": {"a.php": "eval($x)"}}]},
        })
    };
    let languages = json!({"languages": {"acme": {"files": ["*.php"], "grammar": "php", "parses": ["php"]}}});
    let page = "<p>Never call eval($x) here: it's bad</p>\n<?php if ($a): ?>\n<b>é</b> <?= eval($b) ?>\n<?php endif; eval('?>'); ?>\neval(1)\n";
    let p = Project::new();
    p.forge_yaml(bundled_off());
    p.pack(&Pack::new("acme").ecosystem(languages.clone()).rule("no-eval", rule(None)));
    p.file("a.php", page);
    let found = finding_tuples(&p.check(), "acme/no-eval");
    assert_eq!(found.iter().map(|(_, line, _)| *line).collect::<Vec<_>>(), [3, 4], "{found:?}");

    let p = ready(&[Pack::new("acme").ecosystem(languages).rule("no-eval", rule(Some("safe($A)")))]);
    p.session().write_through("a.php", page);
    p.assert_file_eq("a.php", &page.replace("<?= eval($b)", "<?= safe($b)").replace("; eval('?>')", "; safe('?>')"));
}

/// Each language this Forge parses is searched by its patterns: one of a pack, or a project's own (04.21).
#[rstest]
#[case::c("c", "c", "$X == NULL", "int f(char *p) {\n    return p == NULL;\n}\n")]
#[case::go("go", "go", "$H := http.FileServer($$$A)", "package a\n\nfunc f() {\n\th := http.FileServer(d)\n}\n")]
#[case::hcl("hcl", "tf", "ssl = false", "resource \"db\" \"a\" {\n  ssl = false\n}\n")]
#[case::java("java", "java", "Files.delete($P)", "class A {\n  void f() { Files.delete(p); }\n}\n")]
#[case::php("php", "php", "setcookie($$$A)", "<?php\nsetcookie('a', 'b');\n")]
#[case::ruby("ruby", "rb", "eval($A)", "def f\n  eval(x)\nend\n")]
#[case::rust("rust", "rs", "unsafe { $$$A }", "fn f() {\n    unsafe { g() }\n}\n")]
fn s04_21_c_a_pattern_reads_each_language_forge_parses(
    #[case] grammar: &str,
    #[case] ext: &str,
    #[case] pattern: &str,
    #[case] text: &str,
) {
    let p = Project::new();
    p.forge_yaml(bundled_off());
    let language = json!({"files": [format!("*.{ext}")], "grammar": grammar, "parses": [ext]});
    let rule = json!({
        "description": "Not that.",
        "scope": {"language": "acme"},
        "enforce": [{"ast-grep": {"rule": {"pattern": pattern}}}],
        "tests": {"match": [{"files": {format!("a.{ext}"): text}}], "no_match": [{"files": {format!("a.{ext}"): "\n"}}]},
    });
    p.pack(&Pack::new("acme").ecosystem(json!({"languages": {"acme": language}})).rule("not-that", rule));
    p.file(&format!("a.{ext}"), text);

    p.check().has_finding("acme/not-that");
    p.forge(["pack", "test", "acme/not-that"]).success();
}
