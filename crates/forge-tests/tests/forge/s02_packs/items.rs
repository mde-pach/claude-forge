//! 02.20–02.46: replacement, project overrides, tools and commands placement, layout, data, code binding.

use forge_tests::{Pack, Project, Value, json};

use super::support::*;

/// A marker rule (`MARK` in `.txt` files) that replaces `ids`.
fn replacing(ids: &[&str]) -> Value {
    let mut rule = grep_rule("No STRICT-MARK in text files.", "MARK", &["**/*.txt"], "MARK\n");
    rule["replaces"] = json!(ids);
    rule
}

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

    let run = check(&p);

    assert_eq!(finding_paths(&run, "base/strict/strict-marker"), ["api/a.txt"]);
    assert_eq!(finding_paths(&run, "base/marker"), ["web/a.txt"]);
}

#[test]
fn s02_21_only_composed_or_project_items_may_replace() {
    let p = Project::new();
    p.pack(&marked("one"));
    p.pack(&Pack::new("two").rule("strict-marker", replacing(&["one/marker"])));
    assert_rejected(&p, ".forge/packs/two/rules/strict-marker.yaml", "/replaces");

    // a project-owned rule replaces any rule
    let q = Project::new();
    q.pack(&marked("one"));
    q.rule("strict-marker", replacing(&["one/marker"]));
    q.file("a.txt", "MARK\n");
    let run = check(&q);
    run.no_finding("one/marker").has_finding_at("strict-marker", "a.txt");
}

#[test]
fn s02_22_a_replacement_names_a_known_item_of_its_kind() {
    let unknown = Project::new();
    unknown.pack(&Pack::new("acme").rule("strict-marker", replacing(&["acme/nothing"])));
    assert_rejected(&unknown, ".forge/packs/acme/rules/strict-marker.yaml", "/replaces");

    let other_kind = Project::new();
    other_kind.pack(
        &Pack::new("acme")
            .capability("helper", capability("A helper procedure.", "Do it this way.\n"))
            .child(Pack::new("sub").rule("strict-marker", replacing(&["acme/helper"]))),
    );
    assert_rejected(&other_kind, ".forge/packs/acme/sub/rules/strict-marker.yaml", "/replaces");

    // rules and policies count as one kind
    let policy = Project::new();
    policy.pack(
        &Pack::new("acme")
            .policy("no-rm", deny_policy("Recursive deletes are not run here."))
            .child(Pack::new("sub").rule("strict-marker", replacing(&["acme/no-rm"]))),
    );
    policy.assert_loads();
}

#[test]
fn s02_23_status_shows_replaced_and_replacing_items() {
    let p = Project::new();
    p.pack(&marked("base").child(Pack::new("strict").rule("strict-marker", replacing(&["base/marker"]))));

    let text = status_text(&p);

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

    let run = check(&p);

    run.has_finding_at("acme/extra", "a.txt").has_finding_at("mine", "a.txt");
}

#[test]
fn s02_25_a_project_rule_names_a_loaded_pack_and_no_pack_id() {
    let p = Project::new();
    p.rule("nowhere/extra", marker_rule());
    assert_rejected(&p, ".forge/rules/nowhere/extra.yaml", "");

    let q = Project::new();
    q.pack(&Pack::new("acme"));
    q.rule("acme", marker_rule());
    assert_rejected(&q, ".forge/rules/acme.yaml", "");
}

#[test]
fn s02_26_a_project_rule_overrides_a_pack_rule_whole() {
    let p = Project::new();
    p.pack(&marked("acme"));
    p.rule("acme/marker", grep_rule("No OTHER in text files.", "OTHER", &["**/*.txt"], "OTHER\n"));
    p.file("a.txt", "MARK\n").file("b.txt", "OTHER\n");

    assert_eq!(finding_paths(&check(&p), "acme/marker"), ["b.txt"]);
    let text = status_text(&p);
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

    check(&p).no_finding("acme/extra").no_finding("mine");
    // `forge status` says why the pack's project rule is not active: its pack is not
    let text = status_text(&p);
    let line = text.lines().find(|l| l.contains("acme/extra")).unwrap_or_else(|| panic!("{text}"));
    assert!(line.contains("acme"), "{text}");

    p.file("on.flag", "").file("mine.flag", "");
    check(&p).has_finding_at("acme/extra", "a.txt").has_finding_at("mine", "a.txt");
}

#[test]
fn s02_28_project_policies_capabilities_and_setups_follow_the_same_ids() {
    let p = Project::new();
    p.pack(&Pack::new("acme").when(json!({"files": ["on.flag"]})));
    p.capability("notes", capability("Project notes.", "Read NOTES.md first.\n"));
    p.capability("acme/helper", capability("A helper procedure.", "Do it this way.\n"));
    p.policy("acme/no-rm", deny_policy("Recursive deletes are not run here."));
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
    p.command("thing", json!({"options": {"value": ["-c"]}}));
    p.file("old/a.txt", "MARK\n").file("new/a.txt", "MARK\n").file("extra/a.txt", "MARK\n");

    let run = check(&p);

    assert_eq!(finding_paths(&run, "acme/in-stuff"), ["new/a.txt"]);
    assert_eq!(finding_paths(&run, "acme/in-extra"), ["extra/a.txt"]);
}

#[test]
fn s02_30_a_project_tool_overrides_a_bundled_one_and_is_defined_once() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme").tool("ast-grep", json!({"description": "The project's own ast-grep.", "source": ["path"]})),
    );
    p.assert_loads();

    let q = Project::new();
    q.pack(&Pack::new("one").tool("thing", json!({"description": "The thing tool.", "source": ["path"]})));
    q.pack(&Pack::new("two").tool("thing", json!({"description": "The thing tool.", "source": ["path"]})));
    assert_rejected(&q, "tools/thing.yaml", "");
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

    assert_eq!(finding_paths(&check(&p), "acme/no-bad-words"), ["b.txt"]);
}

// ----- Tools and commands placement -----

#[test]
fn s02_33_a_tool_and_a_command_model_may_share_an_id_but_not_two_models() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .tool("thing", json!({"description": "The thing tool.", "source": ["path"]}))
            .command("thing", json!({"options": {"value": ["-c"]}})),
    );
    p.assert_loads();

    let q = Project::new();
    q.pack(&Pack::new("one").command("thing", json!({"options": {"value": ["-c"]}})));
    q.pack(&Pack::new("two").command("thing", json!({"options": {"value": ["-c"]}})));
    assert_rejected(&q, "commands/thing.yaml", "");
}

// ----- Layout -----

#[test]
fn s02_34_a_pack_holds_only_its_file_kinds() {
    let p = Project::new();
    p.pack(&Pack::new("acme").file("README.md", "# acme\n"));
    assert_rejected(&p, ".forge/packs/acme/README.md", "");
}

#[test]
fn s02_35_subdirectories_are_child_packs_with_unreserved_names() {
    let p = Project::new();
    p.pack(&Pack::new("acme").file("misc/notes.yaml", "a: 1\n"));
    assert_rejected(&p, ".forge/packs/acme/misc", "");

    let q = Project::new();
    q.pack(&Pack::new("acme").child(Pack::new("rules")));
    assert_rejected(&q, ".forge/packs/acme/rules", "");
}

#[test]
fn s02_36_a_setups_other_files_are_its_templates() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .setup(
                "editor",
                json!({
                    "title": "acme",
                    "actions": [{"template": {"file": ".editorconfig", "template": "editorconfig"}, "what": "create .editorconfig"}],
                }),
            )
            .file("setups/editor/editorconfig", "root = true\n"),
    );
    p.commit("init");

    p.forge(["apply", "--yes"]).success();

    p.assert_file_eq(".editorconfig", "root = true\n");
}

#[test]
fn s02_37_data_merges_by_key_and_each_key_is_defined_once() {
    let p = Project::new();
    p.pack(&Pack::new("one").data("words", json!({"darn": {"kind": "bad"}})).rule("no-bad-words", words_rule()));
    p.pack(&Pack::new("two").data("words", json!({"heck": {"kind": "bad"}})));
    p.file("a.txt", "darn\n").file("b.txt", "heck\n");
    assert_eq!(finding_paths(&check(&p), "one/no-bad-words"), ["a.txt", "b.txt"]);

    let q = Project::new();
    q.pack(&Pack::new("one").data("words", json!({"darn": {"kind": "bad"}})).rule("no-bad-words", words_rule()));
    q.pack(&Pack::new("two").data("words", json!({"darn": {"kind": "good"}})));
    assert_rejected_saying(&q, "darn");
}

#[test]
fn s02_38_data_is_read_by_a_consumer_in_its_schema() {
    let unread = Project::new();
    unread.pack(&Pack::new("acme").data("orphan", json!({"a": {"b": 1}})));
    assert_rejected(&unread, ".forge/packs/acme/data/orphan.yaml", "");

    // `locks` is engine data (03.57): its entries need `files`, `default`, `manifest` and `command`
    let malformed = Project::new();
    malformed.pack(&Pack::new("acme").data("locks", json!({"thing": {"files": "not-a-list"}})));
    assert_rejected(&malformed, ".forge/packs/acme/data/locks.yaml", "/thing");
}

#[test]
fn s02_39_every_ecosystem_file_is_read_active_or_not() {
    let p = Project::new();
    // the pack declaring units is never active; its ecosystem.yaml still makes `api` a unit
    p.pack(&units_pack().when(json!({"files": ["never.flag"]})));
    p.pack(&marked("acme").when(json!({"files": ["unit.toml"]})));
    unit(&p, "api");
    p.file("api/a.txt", "MARK\n").file("a.txt", "MARK\n");

    assert_eq!(finding_paths(&check(&p), "acme/marker"), ["api/a.txt"]);
}

// ----- Code binding -----

/// A rule whose `run` enforcement calls the bundled `check` extension `docker-nonroot` (declared by `docker`).
fn nonroot_rule() -> Value {
    json!({
        "description": "Images run as a non-root user.",
        "scope": {"files": ["**/Dockerfile"]},
        "enforce": [{"run": {"phase": "lint", "whole": {"extension": "docker-nonroot"}}}],
        "tests": {"match": [{"files": {"Dockerfile": "FROM alpine:3.20\n"}}]},
    })
}

#[test]
fn s02_42_a_project_pack_declares_no_code() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .field("code", json!([{"kind": "check", "name": "my-check", "description": "Checks things."}])),
    );
    assert_rejected(&p, ".forge/packs/acme/pack.yaml", "/code");
}

#[test]
fn s02_43_a_code_reference_resolves_to_a_declared_entry_of_its_kind() {
    let p = Project::new();
    let mut rule = nonroot_rule();
    rule["enforce"][0]["run"]["whole"]["extension"] = json!("no-such-check");
    p.pack(&Pack::new("acme").when(json!({"packs": ["docker"]})).rule("checked", rule));
    assert_rejected(&p, ".forge/packs/acme/rules/checked.yaml", "/enforce/0");

    // `toml-packages` is a lock reader, not a check
    let q = Project::new();
    let mut rule = nonroot_rule();
    rule["enforce"][0]["run"]["whole"]["extension"] = json!("toml-packages");
    q.pack(&Pack::new("acme").when(json!({"packs": ["python"]})).rule("checked", rule));
    assert_rejected(&q, ".forge/packs/acme/rules/checked.yaml", "/enforce/0");
}

#[test]
fn s02_44_code_of_a_composed_pack_only() {
    // the composition limit binds bundled packs only: a project pack's item may name any bundled code entry,
    // whether or not its pack composes the declaring pack (02.44, R125)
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
    let run = validate(&p);
    assert!(
        load_issues(&run).iter().all(|i| !i["message"].as_str().unwrap_or_default().contains("docker-nonroot")),
        "{run:?}"
    );
}
