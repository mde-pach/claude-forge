//! 02.20–02.46: replacement, project overrides, tools and commands placement, layout, data, code binding.

use forge_tests::{LoadIssues, Pack, Project, Value, json};

use forge_tests::fixtures::*;

/// A grep rule over `.txt` files reading the data table `words`: each record whose `kind` is `bad` is a word to flag.
fn words_rule() -> Value {
    json!({
        "description": "No bad word in text files.",
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"grep": {"table": "words", "patterns": [{"pattern": "\\b{key}\\b", "rows": {"kind": "bad"}}]}}],
        "tests": {"match": [{"files": {"a.txt": "darn\n"}}], "no_match": [{"files": {"a.txt": "fine\n"}}]},
    })
}

// ----- Replacement and overrides -----

#[test]
fn s02_20_a_replacement_holds_where_the_replacing_pack_is_active() {
    let p = Project::new();
    p.pack(&units_pack());
    p.pack(&marked("base").child(
        Pack::new("strict").when(json!({"files": ["strict.flag"]})).rule("strict-marker", replacing(&["base/marker"])),
    ));
    unit(&p, "api");
    unit(&p, "web");
    p.file("api/strict.flag", "").file("api/a.txt", "MARK\n").file("web/a.txt", "MARK\n");

    let run = p.check();

    assert_eq!(run.finding_paths("base/strict/strict-marker"), ["api/a.txt"]);
    assert_eq!(run.finding_paths("base/marker"), ["web/a.txt"]);
}

#[test]
fn s02_20_b_a_policy_and_a_setup_are_replaced_as_a_rule_is() {
    let mut policy = guard("Production is deployed by its pipeline.", "deny", "deploy prod", "deploy prod");
    policy["replaces"] = json!(["base/deploys"]);
    let mut setup = ignore_setup("Strict", "strict/");
    setup["replaces"] = json!(["base/ignore"]);
    let p = Project::new();
    p.pack(
        &Pack::new("base")
            .role(ANY_FILE, any_file_role())
            .policy("deploys", guard("Nothing is deployed from here.", "deny", "deploy", "deploy any"))
            .setup("ignore", ignore_setup("Base", "base/"))
            .child(Pack::new("strict").policy("deploys", policy).setup("ignore", setup)),
    );
    p.file("app.txt", "x\n").commit("init");
    p.apply();

    p.assert_file_has(".gitignore", "strict/").assert_file_lacks(".gitignore", "base/");
    let s = p.session();
    s.pre_tool(&s.bash("deploy prod")).denies("Production is deployed by its pipeline.");
    s.pre_tool(&s.bash("deploy staging")).not_refused();
}

#[test]
fn s02_21_only_composed_or_project_items_may_replace() {
    let p = Project::new();
    p.pack(&marked("one"));
    p.pack(&Pack::new("two").rule("strict-marker", replacing(&["one/marker"])));
    p.assert_refused_at(".forge/packs/two/rules/strict-marker.yaml", "/replaces");

    // a project-owned rule replaces any rule
    let q = Project::new();
    q.pack(&marked("one"));
    q.rule("strict-marker", replacing(&["one/marker"]));
    q.file("a.txt", "MARK\n");
    let run = q.check();
    run.no_finding("one/marker").has_finding_at("strict-marker", "a.txt");
}

#[test]
fn s02_23_status_shows_replaced_and_replacing_items() {
    let p = Project::new();
    p.pack(&marked("base").child(Pack::new("strict").rule("strict-marker", replacing(&["base/marker"]))));

    let text = p.status_text();

    assert!(text.contains("replaced by base/strict/strict-marker"), "{text}");
    assert!(text.contains("replaces base/marker"), "{text}");
}

#[test]
fn s02_24_a_project_rules_id_is_its_path() {
    let p = Project::new();
    p.pack(&Pack::new("acme"));
    p.rule("acme/extra", marker_rule());
    p.rule("mine", marker_rule());
    p.file("a.txt", "MARK\n");

    let run = p.check();

    run.has_finding_at("acme/extra", "a.txt").has_finding_at("mine", "a.txt");
}

#[test]
fn s02_26_a_project_rule_overrides_a_pack_rule_whole() {
    let p = Project::new();
    p.pack(&marked("acme"));
    p.rule("acme/marker", grep_rule_in("No OTHER in text files.", "OTHER", &["**/*.txt"], "OTHER\n"));
    p.file("a.txt", "MARK\n").file("b.txt", "OTHER\n");

    assert_eq!(p.check().finding_paths("acme/marker"), ["b.txt"]);
    let text = p.status_text();
    assert!(text.contains("overridden by .forge/rules/acme/marker.yaml"), "{text}");
}

#[test]
fn s02_27_a_project_rule_is_active_where_its_owner_is() {
    let p = Project::new();
    p.pack(&Pack::new("acme").when(json!({"files": ["on.flag"]})));
    p.rule("acme/extra", marker_rule());
    let mut mine = marker_rule();
    mine["when"] = json!({"files": ["mine.flag"]});
    p.rule("mine", mine);
    p.file("a.txt", "MARK\n");

    p.check().no_finding("acme/extra").no_finding("mine");
    // `forge status` says why the pack's project rule is not active: its pack is not
    let text = p.status_text();
    let line = text.lines().find(|l| l.contains("acme/extra")).unwrap_or_else(|| panic!("{text}"));
    assert!(line.contains("pack acme is not active"), "{line}");

    p.file("on.flag", "").file("mine.flag", "");
    p.check().has_finding_at("acme/extra", "a.txt").has_finding_at("mine", "a.txt");
}

#[test]
fn s02_28_project_policies_capabilities_and_setups_follow_the_same_ids() {
    let p = Project::new();
    p.pack(&Pack::new("acme").when(json!({"files": ["on.flag"]})));
    p.capability("notes", capability("Project notes.", "Read NOTES.md first.\n"));
    p.capability("acme/helper", capability("A helper procedure.", "Do it this way.\n"));
    p.policy("acme/no-rm", no_rm_policy());
    p.role(ANY_FILE, any_file_role());
    p.setup("acme/ignores", ignore_setup("acme", "build/"));

    p.forge(["use", "notes"]).success().stdout_has("Read NOTES.md first.");
    p.forge(["use", "helper"]).exit(1);
    for id in ["notes", "acme/helper", "acme/no-rm", "acme/ignores"] {
        p.forge(["explain", id, "--json"]).success();
    }

    p.file("on.flag", "");
    p.forge(["use", "helper"]).success().stdout_has("Do it this way.");
}

#[test]
fn s02_29_project_roles_and_command_models_add_or_override() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .role("stuff", json!({"description": "Stuff files.", "files": ["old/**"]}))
            .rule("in-stuff", grep_rule_at("No MARK in stuff.", "MARK", &["@stuff"], "new/a.txt", "MARK\n"))
            .rule("in-extra", grep_rule_at("No MARK in extra.", "MARK", &["@extra"], "extra/a.txt", "MARK\n")),
    );
    p.role("stuff", json!({"description": "Stuff files.", "files": ["new/**"]}));
    p.role("extra", json!({"description": "Extra files.", "files": ["extra/**"]}));
    p.command("thing", json!({"options": {"<value>": ["-c"]}}));
    p.file("old/a.txt", "MARK\n").file("new/a.txt", "MARK\n").file("extra/a.txt", "MARK\n");

    let run = p.check();

    assert_eq!(run.finding_paths("acme/in-stuff"), ["new/a.txt"]);
    assert_eq!(run.finding_paths("acme/in-extra"), ["extra/a.txt"]);
}

#[test]
fn s02_31_project_data_overrides_a_key_whole() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .data("words", json!({"darn": {"kind": "bad"}, "heck": {"kind": "bad"}}))
            .rule("no-bad-words", words_rule()),
    );
    p.data("words", json!({"darn": {"kind": "good"}}));
    p.file("a.txt", "darn\n").file("b.txt", "heck\n");

    assert_eq!(p.check().finding_paths("acme/no-bad-words"), ["b.txt"]);
}

// ----- Layout -----

#[test]
fn s02_36_a_setups_other_files_are_the_texts_it_writes() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .setup(
                "editor",
                json!({
                    "title": "acme",
                    "actions": [{"create": ".editorconfig", "from": "editorconfig", "what": "create .editorconfig"}],
                }),
            )
            .file("setups/editor/editorconfig", "root = true\n"),
    );
    p.commit("init");

    p.apply();

    p.assert_file_eq(".editorconfig", "root = true\n");
}

#[test]
fn s02_37_data_merges_by_key_and_each_key_is_defined_once() {
    let p = Project::new();
    p.pack(&Pack::new("one").data("words", json!({"darn": {"kind": "bad"}})).rule("no-bad-words", words_rule()));
    p.pack(&Pack::new("two").data("words", json!({"heck": {"kind": "bad"}})));
    p.file("a.txt", "darn\n").file("b.txt", "heck\n");
    assert_eq!(p.check().finding_paths("one/no-bad-words"), ["a.txt", "b.txt"]);

    let q = Project::new();
    q.pack(&Pack::new("one").data("words", json!({"darn": {"kind": "bad"}})).rule("no-bad-words", words_rule()));
    q.pack(&Pack::new("two").data("words", json!({"darn": {"kind": "good"}})));
    q.assert_refused_saying("darn");
}

#[test]
fn s02_39_every_ecosystem_file_is_read_active_or_not() {
    let p = Project::new();
    // the pack declaring units is never active; its ecosystem.yaml still makes `api` a unit
    p.pack(&units_pack().when(json!({"files": ["never.flag"]})));
    p.pack(&marked("acme").when(json!({"files": ["unit.toml"]})));
    unit(&p, "api");
    p.file("api/a.txt", "MARK\n").file("a.txt", "MARK\n");

    assert_eq!(p.check().finding_paths("acme/marker"), ["api/a.txt"]);
}

// ----- Code binding -----

#[test]
fn s02_44_code_of_a_composed_pack_only() {
    // the composition limit binds bundled packs only: a project pack's item may name any bundled code entry,
    // whether or not its pack composes the declaring pack (02.44)
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("nonroot", nonroot_rule()));
    p.assert_loads();

    let q = Project::new();
    q.pack(&Pack::new("acme").when(json!({"packs": ["docker"]})).rule("nonroot", nonroot_rule()));
    q.assert_loads();
}

#[test]
fn s02_46_a_shell_string_naming_code_is_no_reference() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule(
        "echo",
        json!({
            "description": "Says the name of a check.",
            "enforce": [{"run": {"phase": "lint", "whole": {"shell": "echo docker-nonroot >/dev/null"}}}],
            "tests": {"match": [{"files": {"a.txt": "x\n"}}]},
        }),
    ));
    p.assert_loads();
}
