//! 03.39–03.52, 03.62: languages and file roles.

use forge_tests::{Pack, Project, Value, json};

use crate::s02_packs::support::*;

/// A rule flagging `MARK` lines in the files of `@role`, its cases written at `path` (a file of the role).
fn in_role(role: &str, path: &str) -> Value {
    grep_rule_at("No MARK in these files.", "MARK", &[&format!("@{role}")], path, "MARK\n")
}

/// A grep rule over the files of `language`.
fn in_language(language: &str) -> Value {
    json!({
        "description": "No MARK in these sources.",
        "scope": {"language": language},
        "enforce": [{"grep": {"pattern": "MARK"}}],
        "tests": {"match": [{"files": {"a.one": "MARK\n"}}], "no_match": [{"files": {"a.one": "fine\n"}}]},
    })
}

/// A role `name` with `fields` over the description.
fn role(fields: Value) -> Value {
    let mut role = json!({"description": "Some files."});
    if let (Value::Object(base), Value::Object(more)) = (&mut role, fields) {
        base.extend(more);
    }
    role
}

// ----- Languages -----

#[test]
fn s03_39_a_file_is_of_every_language_matching_it() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .ecosystem(json!({"languages": {
                "acmeone": {"description": "One.", "files": ["*.one"]},
                "acmeboth": {"description": "Both.", "files": ["*.one", "*.two"]},
            }}))
            .rule("in-one", in_language("acmeone"))
            .rule("in-both", in_language("acmeboth")),
    );
    p.file("a.one", "MARK\n").file("b.two", "MARK\n").file("c.txt", "MARK\n");

    let run = check(&p);

    assert_eq!(finding_paths(&run, "acme/in-one"), ["a.one"]);
    assert_eq!(finding_paths(&run, "acme/in-both"), ["a.one", "b.two"]);
}

#[test]
fn s03_40_a_file_parses_with_the_grammar_listing_its_extension() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .ecosystem(json!({"languages": {
                "acmepy": {"description": "Python by another name.", "files": ["*.apy"], "grammar": "python", "parses": ["apy"], "example": "apy"},
            }}))
            .rule(
                "no-eval",
                json!({
                    "description": "No eval calls.",
                    "scope": {"language": "acmepy"},
                    "enforce": [{"ast-grep": {"rule": {"pattern": "eval($X)"}}}],
                    "tests": {"match": [{"files": {"a.apy": "eval(x)\n"}}], "no_match": [{"files": {"a.apy": "evaluate(x)\n"}}]},
                }),
            ),
    );
    p.file("app.apy", "x = 1\nresult = eval(x)\n");

    let run = check(&p);

    let findings = run.findings_of("acme/no-eval");
    assert_eq!(findings.len(), 1, "{run:?}");
    assert_eq!((&findings[0]["path"], &findings[0]["line"]), (&json!("app.apy"), &json!(2)));
}

#[test]
fn s03_41_an_unknown_grammar_is_refused() {
    let p = Project::new();
    p.pack(&Pack::new("acme").ecosystem(json!({"languages": {
        "acmelang": {"description": "A language.", "files": ["*.acme"], "grammar": "no-such-grammar", "parses": ["acme"]},
    }})));
    assert_rejected(&p, ".forge/packs/acme/ecosystem.yaml", "/languages/acmelang");
}

// ----- File roles -----

#[test]
fn s03_43_effective_patterns_are_files_parts_add_or_set() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .role("umbrella", role(json!({"files": ["a/**"]})))
            .role("part", role(json!({"files": ["b/**"], "part_of": ["umbrella"]})))
            .rule("in-umbrella", in_role("umbrella", "a/a.txt")),
    );
    for dir in ["a", "b", "c", "d"] {
        p.file(&format!("{dir}/x.txt"), "MARK\n");
    }
    p.forge_yaml(json!({"roles": {"umbrella": {"add": ["c/**"]}}}));
    assert_eq!(finding_paths(&check(&p), "acme/in-umbrella"), ["a/x.txt", "b/x.txt", "c/x.txt"]);

    p.forge_yaml(json!({"roles": {"umbrella": {"set": ["d/**"]}}}));
    assert_eq!(finding_paths(&check(&p), "acme/in-umbrella"), ["d/x.txt"]);
}

#[test]
fn s03_62_role_globs_are_relative_to_the_unit_unless_in_project() {
    // the root declares `api` as a member, so the root is api's project root (03, Definitions); an undeclared
    // package would be its own project root
    let p = Project::new();
    p.pack(&Pack::new("units").ecosystem(json!({"workspaces": {
        "packages": ["unit.toml"],
        "members": [{"file": "ws.json", "json": "members"}],
    }})));
    p.file("ws.json", r#"{"members": ["api"]}"#);
    p.pack(
        &Pack::new("acme")
            .role("unit-src", role(json!({"files": ["src/**"]})))
            .role("root-src", role(json!({"files": ["src/**"], "in": "project"})))
            .rule("in-unit-src", in_role("unit-src", "src/a.txt"))
            .rule("in-root-src", in_role("root-src", "src/a.txt")),
    );
    unit(&p, "api");
    p.file("api/src/a.txt", "MARK\n").file("src/a.txt", "MARK\n");

    let run = check(&p);

    assert_eq!(finding_paths(&run, "acme/in-unit-src"), ["api/src/a.txt", "src/a.txt"]);
    assert_eq!(finding_paths(&run, "acme/in-root-src"), ["src/a.txt"]);
}

#[test]
fn s03_44_a_roles_patterns_never_name_a_role() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .role("base", role(json!({"files": ["a/**"]})))
            .role("other", role(json!({"files": ["@base"]}))),
    );
    assert_rejected(&p, ".forge/packs/acme/roles/other.yaml", "/files");
}

#[test]
fn s03_45_part_of_names_a_known_role_without_cycles() {
    let unknown = Project::new();
    unknown.pack(&Pack::new("acme").role("part", role(json!({"files": ["a/**"], "part_of": ["nowhere"]}))));
    assert_rejected(&unknown, ".forge/packs/acme/roles/part.yaml", "/part_of");

    let cycle = Project::new();
    cycle.pack(
        &Pack::new("acme")
            .role("one", role(json!({"files": ["a/**"], "part_of": ["two"]})))
            .role("two", role(json!({"files": ["b/**"], "part_of": ["one"]}))),
    );
    assert_rejected(&cycle, ".forge/packs/acme/roles/", "/part_of");
}

/// A role reading its patterns from `acme.toml`'s `[acme] dirs` (each a glob), else `default/**`; `invalid` says what
/// a non-repository value does.
fn configured_role(invalid: &str) -> Value {
    role(json!({
        "config": [{
            "from": [{"file": "acme.toml", "toml": "acme"}],
            "values": {"dirs": {"key": "dirs", "invalid": invalid, "note": "{value} is not in the repository"}},
            "patterns": ["{dirs}/**"],
            "needs": ["dirs"],
            "otherwise": ["default/**"],
        }],
    }))
}

#[test]
fn s03_46_a_tool_config_is_read_as_data() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .role("configured", configured_role("drop"))
            .rule("in-configured", in_role("configured", "default/a.txt")),
    );
    p.file("acme.toml", "[acme]\ndirs = [\"spec\", \"checks\"]\n");
    for dir in ["spec", "checks", "default", "other"] {
        p.file(&format!("{dir}/a.txt"), "MARK\n");
    }

    assert_eq!(finding_paths(&check(&p), "acme/in-configured"), ["checks/a.txt", "spec/a.txt"]);
}

#[test]
fn s03_47_a_value_outside_the_repository_is_dropped_or_fails_its_part() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .role("configured", configured_role("drop"))
            .rule("in-configured", in_role("configured", "default/a.txt")),
    );
    p.file("acme.toml", "[acme]\ndirs = [\"/etc\", \"../elsewhere\", \"spec\"]\n");
    p.file("spec/a.txt", "MARK\n").file("default/a.txt", "MARK\n");
    assert_eq!(finding_paths(&check(&p), "acme/in-configured"), ["spec/a.txt"]);
    let roles = status(&p)["roles"].clone();
    assert!(text_of(&roles).contains("/etc is not in the repository"), "{roles:#}");

    let q = Project::new();
    q.pack(
        &Pack::new("acme")
            .role("configured", configured_role("fail"))
            .rule("in-configured", in_role("configured", "default/a.txt")),
    );
    q.file("acme.toml", "[acme]\ndirs = [\"/etc\", \"spec\"]\n");
    q.file("spec/a.txt", "MARK\n").file("default/a.txt", "MARK\n");
    assert_eq!(finding_paths(&check(&q), "acme/in-configured"), ["default/a.txt"]);
}

#[test]
fn s03_49_a_role_of_an_inactive_pack_is_defined() {
    let p = Project::new();
    p.pack(
        &Pack::new("idle").when(json!({"files": ["never.flag"]})).role("stuff", role(json!({"files": ["stuff/**"]}))),
    );
    p.pack(&Pack::new("acme").rule("in-stuff", in_role("stuff", "stuff/a.txt")));
    p.file("stuff/a.txt", "MARK\n").file("other/a.txt", "MARK\n");

    assert_eq!(finding_paths(&check(&p), "acme/in-stuff"), ["stuff/a.txt"]);
}

#[test]
fn s03_50_status_lists_named_roles_with_their_sources() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .role("used", role(json!({"files": ["used/**"]})))
            .role("empty", role(json!({"files": ["nothing/**"]})))
            .rule("in-used", in_role("used", "used/a.txt"))
            .rule("in-empty", in_role("empty", "nothing/a.txt")),
    );
    p.forge_yaml(json!({"roles": {"used": {"add": ["more/**"]}}}));
    p.file("used/a.txt", "x\n").file("more/a.txt", "x\n");

    let text = status_text(&p);

    let used = text.lines().find(|l| l.trim_start().starts_with("used: ")).unwrap_or_else(|| panic!("{text}"));
    assert!(used.contains("used/**") && used.contains("default"), "{used}");
    assert!(used.contains("more/**") && used.contains("forge.yaml"), "{used}");
    let empty = text.lines().find(|l| l.trim_start().starts_with("empty: ")).unwrap_or_else(|| panic!("{text}"));
    assert!(empty.contains("matches no file here"), "{empty}");
}

#[test]
fn s03_51_role_markers_are_a_closed_list() {
    let p = Project::new();
    p.pack(&Pack::new("acme").role("gen", role(json!({"files": ["gen/**"], "generated": true}))));
    assert_rejected(&p, ".forge/packs/acme/roles/gen.yaml", "/generated");

    let q = Project::new();
    let markers = [
        "vendored",
        "non_source",
        "excluded",
        "tests",
        "prose",
        "tool_cache",
        "type_environment",
        "packaging",
        "formatter_config",
    ];
    let mut pack = Pack::new("acme");
    for (i, marker) in markers.iter().enumerate() {
        let mut fields = json!({"files": [format!("m{i}/**")]});
        fields[*marker] = json!(true);
        pack = pack.role(&format!("marked-{i}"), role(fields));
    }
    q.pack(&pack);
    q.assert_loads();
}

#[test]
fn s03_52_forge_git_and_claude_are_never_sources() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule("marker", grep_rule("No MARK.", "MARK", &[".forge/*.txt", ".claude/*.txt", "*.txt"], "MARK\n")),
    );
    p.file(".forge/a.txt", "MARK\n").file(".claude/a.txt", "MARK\n").file("a.txt", "MARK\n");

    assert_eq!(finding_paths(&check(&p), "acme/marker"), ["a.txt"]);
}
