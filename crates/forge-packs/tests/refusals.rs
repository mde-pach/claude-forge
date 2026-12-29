//! Load refusals (spec 02–06), each a set of pack files loaded from a repository beside the bundled packs, with the code
//! this Forge is built with: what `forge pack validate` reports, without a process or a sandbox per case. The behaviour
//! suite (crates/forge-tests/tests/forge) keeps what needs a command: the message as printed, the exit code, the
//! commands a load issue stops, the positive halves.

use forge_sdk::action::{ActionRequest, ActionResponse, CheckFn};
use forge_sdk::{Ports, kind};
use forge_test_packs::{Load, registry};
use forge_tests::fixtures::*;
use forge_tests::gg::*;
use forge_tests::{LoadIssues, Pack, Value, json, merge};
use rstest::rstest;

/// A file whose path contains this, at a JSON pointer starting with the other.
struct Place<'a>(&'a str, &'a str);

fn in_file<'a>(file: &'a str, pointer: &'a str) -> Place<'a> {
    Place(file, pointer)
}

impl Place<'_> {
    /// Asserts that `pack`, alone beside the bundled ones, is refused there.
    #[track_caller]
    fn refuses(self, pack: &Pack) {
        Load::new().pack(pack).assert_refused_at(self.0, self.1);
    }
}

/// 02.47: what is wrong with the code compiled into Forge stops the load, whichever pack a repository loads.
#[test]
fn s02_47_a_registry_that_disagrees_with_the_packs_is_refused() {
    let mut registry = registry();
    let check = |_: &ActionRequest, _: &Ports<'_>| ActionResponse::skipped("a test");
    registry.add::<kind::Check>("condor", CheckFn::Tree(check)).data::<Vec<String>>("docker");
    registry.add::<kind::Check>("nobody", CheckFn::Tree(check));
    let loaded = Load::new().catalog_with(&registry);
    let said: Vec<String> = loaded.err().into_iter().flat_map(|i| i.into_vec()).map(|i| i.message).collect();
    for issue in [
        "the check code condor is registered twice (02.47)",
        "the data docker is given two different schemas (02.47)",
        "the check code condor reads the data docker, which its code entry does not declare (02.47)",
        "the check extension nobody is compiled into Forge but no bundled pack declares it (02.47)",
    ] {
        assert!(said.iter().any(|m| m == issue), "{issue}: {said:#?}");
    }
}

// ----- 02: identity, nesting -----

#[test]
fn s02_4_roles_tools_and_command_models_are_defined_once_per_kind() {
    let p = Load::new();
    let role = json!({"description": "Shared files.", "files": ["shared/**"]});
    p.pack(&Pack::new("one").role("shared", role.clone()));
    p.pack(&Pack::new("two").role("shared", role));
    p.assert_refused_at("roles/shared.yaml", "");

    // a role, a tool and a command model may share a stem
    let q = Load::new();
    q.pack(
        &Pack::new("acme")
            .role("thing", json!({"description": "Thing files.", "files": ["thing/**"]}))
            .tool("thing", json!({"description": "The thing tool.", "source": ["path"]}))
            .command("thing", json!({"options": {"<value>": ["-c"]}})),
    );
    q.assert_loads();
}
#[test]
fn s02_5_a_rule_and_a_policy_share_one_namespace() {
    let p = Load::new();
    p.pack(&Pack::new("acme").rule("guard", marker_rule()).policy("guard", no_rm_policy()));
    p.assert_refused_saying("acme/guard");
}
#[test]
fn s02_7_a_project_pack_cannot_take_a_bundled_packs_id() {
    in_file(".forge/packs/gitlab-ci/pack.yaml", "").refuses(&Pack::new("gitlab-ci"));
}
#[test]
fn s02_69_a_pack_id_cannot_equal_an_item_id() {
    let p = Load::new();
    p.pack(&Pack::new("acme").rule("uv", marker_rule()).child(Pack::new("uv")));
    p.assert_refused_saying("acme/uv");
}
#[test]
fn s02_15_mirrored_nestings_are_refused() {
    let p = Load::new();
    p.pack(
        &Pack::new("acme")
            .child(Pack::new("flask").child(Pack::new("sqlalchemy")))
            .child(Pack::new("sqlalchemy").child(Pack::new("flask"))),
    );
    let issue = p.assert_refused_saying("sqlalchemy");
    let message = issue["message"].as_str().unwrap_or_default();
    assert!(message.contains("flask"), "{issue:#}");
}
#[test]
fn s02_6_ids_and_stems_are_lower_kebab_case() {
    in_file("Acme", "").refuses(&marked("Acme"));

    in_file("No_Mark.yaml", "").refuses(&Pack::new("acme").rule("No_Mark", marker_rule()));
}
#[test]
fn s02_16_a_packs_atom_naming_the_pack_itself_or_its_subtree_is_refused() {
    in_file(".forge/packs/one/pack.yaml", "/when").refuses(&Pack::new("one").when(json!({"packs": ["one"]})));

    in_file(".forge/packs/one/pack.yaml", "/when")
        .refuses(&Pack::new("one").when(json!({"packs": ["one/sub"]})).child(Pack::new("sub")));
}

// ----- 02: items, layout, data, code binding -----

#[test]
fn s02_22_a_replacement_names_a_known_item_of_its_kind() {
    in_file(".forge/packs/acme/rules/strict-marker.yaml", "/replaces")
        .refuses(&Pack::new("acme").rule("strict-marker", replacing(&["acme/nothing"])));

    in_file(".forge/packs/acme/sub/rules/strict-marker.yaml", "/replaces").refuses(
        &Pack::new("acme")
            .capability("helper", capability("A helper procedure.", "Do it this way.\n"))
            .child(Pack::new("sub").rule("strict-marker", replacing(&["acme/helper"]))),
    );

    // rules and policies count as one kind
    let policy = Load::new();
    policy.pack(
        &Pack::new("acme")
            .policy("no-rm", no_rm_policy())
            .child(Pack::new("sub").rule("strict-marker", replacing(&["acme/no-rm"]))),
    );
    policy.assert_loads();
}
#[test]
fn s02_25_a_project_rule_names_a_loaded_pack_and_no_pack_id() {
    let p = Load::new();
    p.items(Pack::new("").rule("nowhere/extra", marker_rule()));
    p.assert_refused_at(".forge/rules/nowhere/extra.yaml", "");

    let q = Load::new();
    q.pack(&Pack::new("acme"));
    q.items(Pack::new("").rule("acme", marker_rule()));
    q.assert_refused_at(".forge/rules/acme.yaml", "");
}
#[test]
fn s02_30_a_project_tool_overrides_a_bundled_one_and_is_defined_once() {
    let p = Load::new();
    p.pack(
        &Pack::new("acme").tool("ast-grep", json!({"description": "The project's own ast-grep.", "source": ["path"]})),
    );
    p.assert_loads();

    let q = Load::new();
    q.pack(&Pack::new("one").tool("thing", json!({"description": "The thing tool.", "source": ["path"]})));
    q.pack(&Pack::new("two").tool("thing", json!({"description": "The thing tool.", "source": ["path"]})));
    q.assert_refused_at("tools/thing.yaml", "");
}
#[test]
fn s02_33_a_tool_and_a_command_model_may_share_an_id_but_not_two_models() {
    let p = Load::new();
    p.pack(
        &Pack::new("acme")
            .tool("thing", json!({"description": "The thing tool.", "source": ["path"]}))
            .command("thing", json!({"options": {"<value>": ["-c"]}})),
    );
    p.assert_loads();

    let q = Load::new();
    q.pack(&Pack::new("one").command("thing", json!({"options": {"<value>": ["-c"]}})));
    q.pack(&Pack::new("two").command("thing", json!({"options": {"<value>": ["-c"]}})));
    q.assert_refused_at("commands/thing.yaml", "");
}
#[test]
fn s02_34_a_pack_holds_only_its_file_kinds() {
    in_file(".forge/packs/acme/README.md", "").refuses(&Pack::new("acme").file("README.md", "# acme\n"));
}
#[test]
fn s02_35_subdirectories_are_child_packs_with_unreserved_names() {
    in_file(".forge/packs/acme/misc", "").refuses(&Pack::new("acme").file("misc/notes.yaml", "a: 1\n"));

    in_file(".forge/packs/acme/rules", "").refuses(&Pack::new("acme").child(Pack::new("rules")));
}
#[test]
fn s02_38_data_is_read_by_a_consumer_in_its_schema() {
    in_file(".forge/packs/acme/data/orphan.yaml", "")
        .refuses(&Pack::new("acme").data("orphan", json!({"a": {"b": 1}})));

    // `config-formats` is engine data (03.56): its entries are formats
    in_file(".forge/packs/acme/data/config-formats.yaml", "/thing")
        .refuses(&Pack::new("acme").data("config-formats", json!({"thing": "no-format"})));
}
#[test]
fn s02_42_a_project_pack_declares_no_code() {
    in_file(".forge/packs/acme/pack.yaml", "/code")
        .refuses(&Pack::new("acme").field("code", json!({"check": {"my-check": {"description": "Checks things."}}})));
}
#[test]
fn s02_43_a_code_reference_resolves_to_a_declared_entry_of_its_kind() {
    let p = Load::new();
    let mut rule = nonroot_rule();
    rule["enforce"][0]["run"] = json!("forge/no-such-check");
    p.pack(&Pack::new("acme").when(json!({"packs": ["docker"]})).rule("checked", rule));
    p.assert_refused_at(".forge/packs/acme/rules/checked.yaml", "/enforce/0");

    // `pnpm-lock` is there, and reads a lock: it is no check
    let q = Load::new();
    let mut rule = nonroot_rule();
    rule["enforce"][0]["run"] = json!("forge/pnpm-lock");
    q.pack(&Pack::new("acme").when(json!({"packs": ["typescript"]})).rule("checked", rule));
    q.assert_refused_at(".forge/packs/acme/rules/checked.yaml", "/enforce/0");
}

// ----- 02: validation -----

#[test]
fn s02_54_a_reference_to_something_unknown_is_refused() {
    let pack = Load::new();
    pack.pack(&marked("acme").when(json!({"packs": ["nowhere"]})));
    pack.assert_refused_at(".forge/packs/acme/pack.yaml", "/when");

    in_file(".forge/packs/acme/rules/in-role.yaml", "/scope").refuses(
        &Pack::new("acme").rule("in-role", grep_rule_at("No MARK.", "MARK", &["@no-such-role"], "a.txt", "MARK\n")),
    );

    in_file(".forge/packs/acme/pack.yaml", "/when")
        .refuses(&marked("acme").when(json!({"facts": {"no.such.fact": "x"}})));

    in_file(".forge/packs/acme/rules/tooled.yaml", "/enforce/0").refuses(&Pack::new("acme").rule(
        "tooled",
        json!({
            "description": "Runs a tool nobody defines.",
            "enforce": [{"run": "no-such-tool/lint", "phase": "lint"}],
            "tests": {"match": [{"files": {"a.txt": "x\n"}}]},
        }),
    ));
}
#[test]
fn s02_55_bad_regexes_and_ranges_are_refused() {
    in_file(".forge/packs/acme/rules/broken.yaml", "/enforce/0")
        .refuses(&Pack::new("acme").rule("broken", grep_rule_in("No MARK.", "MARK(", &["**/*.txt"], "MARK(\n")));

    in_file(".forge/packs/acme/pack.yaml", "/when")
        .refuses(&marked("acme").when(json!({"dep": "npm:react >>>18 nope"})));
}
/// A value its type refuses is reported at its field, not at the file (02.52).
#[test]
fn s02_55_a_bad_regex_in_a_role_is_reported_at_its_field() {
    let p = Load::new();
    let part =
        json!({"from": "acme.toml", "values": {"dirs": {"steps": [{"keep": "MARK("}]}}, "patterns": ["{dirs}/**"]});
    p.pack(&Pack::new("acme").role("notes", json!({"description": "Notes.", "files": ["notes/**"], "config": [part]})));
    let issue = p.assert_refused_at(".forge/packs/acme/roles/notes.yaml", "/config/0/values/dirs/steps/0/keep");
    let message = issue["message"].as_str().unwrap_or_default();
    assert!(message.contains("the regular expression \"MARK(\" does not compile"), "{message}");
}
#[test]
fn s02_68_a_marker_is_true_or_absent() {
    in_file(".forge/packs/acme/roles/notes.yaml", "/prose").refuses(
        &Pack::new("acme").role("notes", json!({"description": "Notes.", "files": ["notes/**"], "prose": false})),
    );

    let q = Load::new();
    q.pack(
        &Pack::new("acme").role("notes", json!({"description": "Notes.", "files": ["notes/**"], "marks": ["prose"]})),
    );
    q.assert_loads();
}
#[test]
fn s02_56_settings_is_one_shape_of_the_subset() {
    let p = Load::new();
    p.pack(&Pack::new("acme").field(
        "settings",
        // an object with `properties` takes no other key, `type` included
        json!({"properties": {"level": {"type": "string", "enum": ["low", "high"]}}}),
    ));
    p.assert_loads();

    in_file(".forge/packs/acme/pack.yaml", "/settings").refuses(
        &Pack::new("acme").field("settings", json!({"type": "object", "properties": {"ratio": {"type": "number"}}})),
    );

    in_file(".forge/packs/acme/pack.yaml", "/settings").refuses(
        &Pack::new("acme")
            .field("settings", json!({"type": "object", "properties": {"a": {"type": "string"}}, "required": ["a"]})),
    );
}
#[test]
fn s02_48_yaml_is_plain_core_schema() {
    in_file(".forge/packs/acme/rules/anchored.yaml", "").refuses(&Pack::new("acme").rule(
        "anchored",
        "description: &d No MARK.\nhint: *d\nenforce:\n  - grep: MARK\ntests: {match: [{files: {a.txt: \"MARK\\n\"}}]}\n",
    ));

    in_file(".forge/packs/acme/rules/tagged.yaml", "").refuses(&Pack::new("acme").rule(
        "tagged",
        "description: !custom No MARK.\nenforce:\n  - grep: MARK\ntests: {match: [{files: {a.txt: \"MARK\\n\"}}]}\n",
    ));

    in_file(".forge/packs/acme/rules/twice.yaml", "").refuses(&Pack::new("acme").rule(
        "twice",
        "description: No MARK.\ndescription: No MARK again.\nenforce:\n  - grep: MARK\ntests: {match: [{files: {a.txt: \"MARK\\n\"}}]}\n",
    ));

    // core schema: `yes` is a string, so it is not the marker value `true`
    in_file(".forge/packs/acme/rules/yes.yaml", "/enforce/0/stand_in").refuses(&Pack::new("acme").rule(
        "yes",
        "description: No MARK.\nenforce:\n  - ast-grep: {rule: {pattern: a}}\n    stand_in: yes\ntests: {match: [{files: {a.txt: \"MARK\\n\"}}]}\n",
    ));
}
#[test]
fn s02_49_an_undefined_field_is_refused() {
    for field in ["id", "name", "tool", "colour"] {
        let p = Load::new();
        let mut rule = marker_rule();
        rule[field] = json!("x");
        p.pack(&Pack::new("acme").rule("marker", rule));
        p.assert_refused_at(".forge/packs/acme/rules/marker.yaml", &format!("/{field}"));
    }
}

/// Each mistake of a file is said once, at its place, with what may be written there.
#[rstest]
#[case::misspelt(json!({"operations": {"lint": {"formts": "check"}}}), &[
    ("/operations/lint/formts", "formts is not a field here (02.49): did you mean formats?"),
])]
#[case::unknown(json!({"releases": {"covers": "1.0.0", "tested": "99.0.0", "colour": 1}}), &[
    ("/releases/colour", "colour is not a field here (02.49): it takes covers, not_covered, tested, sources"),
])]
#[case::no_form(json!({"config": {"files": [3]}}), &[
    ("/config/files/0", "none of the accepted forms: a text or a mapping with files and key"),
])]
#[case::a_word_of_a_list(json!({"operations": {"lint": {"formats": true}}}), &[
    ("/operations/lint/formats", "true is not one of"),
])]
#[case::texts_that_do_not_parse(
    json!({
        "operations": {"lint": {"findings": {"json": "a..b", "lines": ["(", "(?P<path>x)", "["]}}},
        "usage": {"exit": [1], "matches": "("},
    }),
    &[
        ("/operations/lint/findings/json", "an empty segment"),
        ("/operations/lint/findings/lines/0", ""),
        ("/operations/lint/findings/lines/2", ""),
        ("/usage/matches", ""),
    ],
)]
#[case::what_a_project_cannot_say(json!({"on_path": 3}), &[("/on_path", "gg says `on_path`")])]
fn s02_52_each_mistake_is_said_once_with_what_may_be_written(#[case] with: Value, #[case] said: &[(&str, &str)]) {
    let p = Load::new();
    p.pack(&Pack::new("t").tool("gg", merge(gg(), with)));

    says_only(&p, said);
}

/// An entry is told by its check: what is wrong with one is said of that check, or which there are.
#[rstest]
#[case::misspelt(json!({"grpe": "MARK"}), &[("/enforce/0/grpe", "did you mean grep?")])]
#[case::none(json!({"says": "No."}), &[("/enforce/0", "one of these is written here: ast-grep, grep, installs, tool")])]
#[case::of_two_forms(json!({"grep": "MARK", "tool": "ruff"}), &[("/enforce/0", "grep and tool are written here: only one of")])]
#[case::of_one_form(json!({"forbidden": true, "needs": [{"files": "a"}]}), &[("/enforce/0", "forbidden and needs are written here")])]
#[case::two_of_a_field(json!({"beside": {"first": ["a"], "every": ["b"]}}), &[("/enforce/0/beside", "first and every are written here: only one of first, every can be")])]
#[case::none_of_a_field(json!({"beside": {"content": "x"}}), &[("/enforce/0/beside", "one of these is written here: first, every")])]
#[case::a_mapping_for_a_text(json!({"grep": {"pattern": "MARK"}}), &[("/enforce/0/grep", r#"{"pattern":"MARK"} is not a text"#)])]
#[case::a_list_for_a_content(json!({"grep": "MARK", "content": ["x"]}), &[("/enforce/0/content", "none of the accepted forms: a text, a mapping with data")])]
#[case::a_mapping_of_no_content(json!({"grep": "MARK", "content": {"pattern": "x"}}), &[("/enforce/0/content", "none of the accepted forms: a text, a mapping with data")])]
#[case::a_text_for_a_test(json!({"grep": "MARK", "not": "x"}), &[("/enforce/0/not", "a list or a mapping of content, key, equals, matches")])]
fn s04_4_b_what_is_wrong_with_an_entry(#[case] entry: Value, #[case] said: &[(&str, &str)]) {
    let p = Load::new();
    let mut rule = marker_rule();
    rule["enforce"] = json!([entry]);
    p.pack(&Pack::new("acme").rule("marker", rule));
    says_only(&p, said);
}

/// Of a form that shares its fields with others too: a wrong value makes no other field unknown.
#[rstest]
#[case::a_shared_field(json!({"files": 3}), &[("/enforce/0/files", "none of the accepted forms: a text or a list")])]
#[case::and_an_unknown_one(json!({"files": 3, "colour": 1}), &[
    ("/enforce/0/colour", "colour is not a field here (02.49): it takes"),
    ("/enforce/0/files", "none of the accepted forms: a text or a list"),
])]
#[case::misspelt(json!({"contnt": "a"}), &[("/enforce/0/contnt", "did you mean content?")])]
#[case::inside(json!({"not": {"key": "a", "matchs": "b"}}), &[("/enforce/0/not/matchs", "did you mean matches?")])]
fn s02_52_a_mistake_in_a_shared_field_is_said_once(#[case] with: Value, #[case] said: &[(&str, &str)]) {
    let p = Load::new();
    let mut rule = marker_rule();
    rule["enforce"] = json!([merge(json!({"grep": "MARK", "content": "x", "says": "No."}), with)]);
    p.pack(&Pack::new("acme").rule("marker", rule));
    says_only(&p, said);
}

/// Asserts that the packs are refused at these places alone, each message holding its text.
#[track_caller]
fn says_only(p: &Load, said: &[(&str, &str)]) {
    let mut errors = p.load_errors();
    errors.sort_by_key(|e| e["pointer"].to_string());
    let found: Vec<_> = errors
        .iter()
        .map(|e| (e["pointer"].as_str().unwrap_or_default(), e["message"].as_str().unwrap_or_default()))
        .collect();
    let as_said = found.len() == said.len()
        && found.iter().zip(said).all(|((at, message), (place, text))| at == place && message.contains(text));
    assert!(as_said, "{found:#?}");
}

// ----- 03: conditions -----

#[test]
fn s03_6_a_plan_time_site_refuses_run_atoms_and_machine_facts() {
    let p = Load::new();
    p.pack(&marked_when("acme", json!({"env": {"ACME_X": "."}})));
    let issue = p.assert_refused_at(".forge/packs/acme/pack.yaml", "/when");
    assert!(issue["message"].as_str().unwrap_or_default().contains("env"), "{issue:#}");

    let q = Load::new();
    q.pack(&facts_pack());
    q.pack(&marked_when("acme", json!({"facts": {"acme.mode": "on"}})));
    let issue = q.assert_refused_at(".forge/packs/acme/pack.yaml", "/when");
    assert!(issue["message"].as_str().unwrap_or_default().contains("acme.mode"), "{issue:#}");
}
#[test]
fn s03_7_an_atom_a_site_does_not_allow_is_refused() {
    // `rules` is allowed only in a setup's and a setup action's `when`
    in_file(".forge/packs/acme/pack.yaml", "/when").refuses(&marked_when("acme", json!({"rules": ["acme/marker"]})));

    // a signal's `when` takes no `packs` atom
    in_file(".forge/packs/acme/ecosystem.yaml", "/signals").refuses(&Pack::new("acme").ecosystem(json!({
        "facts": {"acme.kind": "none"},
        "signals": {"acme.kind": [{"rank": 10, "value": "a", "when": {"packs": ["code"]}}]},
    })));
}
#[test]
fn s03_8_a_fact_atom_names_a_value_the_fact_can_take() {
    let p = Load::new();
    p.pack(&facts_pack());
    p.pack(&marked_when("acme", json!({"facts": {"acme.kind": "purple"}})));
    p.assert_refused_at(".forge/packs/acme/pack.yaml", "/when");

    let q = Load::new();
    q.pack(&facts_pack());
    q.pack(&marked_when("acme", json!({"facts": {"acme.kind": ["a", "none"]}})));
    q.assert_loads();
}

#[rstest]
#[case::content(json!({"content": "x"}), "/when/content", "content is written beside files")]
#[case::on_disk(json!({"facts": {"acme.kind": "a"}, "on_disk": true}), "/when/on_disk", "beside files")]
#[case::equals(json!({"files": ["a"], "equals": 1}), "/when/equals", "equals is written beside key")]
#[case::nothing_to_look_for(json!({"packs": ["python"], "in": "project"}), "/when/in", "files, dep, installed and facts")]
#[case::two_to_look_for(json!({"files": ["a"], "dep": "npm:x", "in": "project"}), "/when/in", "one of files")]
#[case::no_file(json!({"key": "a"}), "/when/key", "key is written beside files")]
#[case::anchored(json!({"files": ["b", "/a"]}), "/when/files/1", "in: repository")]
#[case::no_role(json!({"files": ["@acme-nothing"]}), "/when/files/0", "no role acme-nothing is loaded")]
fn s03_38_what_says_more_of_a_key_stands_beside_it(#[case] when: Value, #[case] at: &str, #[case] says: &str) {
    let p = Load::new();
    p.pack(&marked_when("acme", when));
    let issue = p.assert_refused_at(".forge/packs/acme/pack.yaml", at);
    assert!(issue["message"].as_str().unwrap_or_default().contains(says), "{issue:#}");
}

#[rstest]
#[case::no_ecosystem(json!("react"), "", "write <ecosystem>:<name>")]
#[case::no_name(json!("npm:"), "", "write <ecosystem>:<name>")]
#[case::range(json!("npm:react >>>18 nope"), "", "the version range \">>>18 nope\" does not parse")]
#[case::undeclared(json!(["npm:react", "nowhere:x"]), "/1", "no ecosystem or dependency source nowhere is loaded")]
fn s03_73_a_package_that_cannot_be_read_is_refused(#[case] dep: Value, #[case] at: &str, #[case] says: &str) {
    let p = Load::new();
    p.pack(&marked_when("acme", json!({"dep": dep})));
    let issue = p.assert_refused_at(".forge/packs/acme/pack.yaml", &format!("/when/dep{at}"));
    assert!(issue["message"].as_str().unwrap_or_default().contains(says), "{issue:#}");
}

// ----- 03: ecosystem data -----

#[test]
fn s03_53_an_ecosystem_is_declared_once_and_referenced_declared() {
    let twice = Load::new();
    twice.pack(&Pack::new("one").ecosystem(json!({"ecosystems": {"acmeeco": {}}})));
    twice.pack(&Pack::new("two").ecosystem(json!({"ecosystems": {"acmeeco": {}}})));
    twice.assert_refused_saying("acmeeco");

    in_file(".forge/packs/acme/pack.yaml", "/when").refuses(&marked_when("acme", json!({"dep": "nowhere:x"})));
}
#[test]
fn s03_54_an_ecosystems_code_resolves_to_known_code() {
    in_file(".forge/packs/acme/ecosystem.yaml", "/ecosystems/acmeeco/code")
        .refuses(&Pack::new("acme").ecosystem(json!({"ecosystems": {"acmeeco": {"code": "no-such-code"}}})));

    // code of another kind is no ecosystem's
    in_file(".forge/packs/acme/ecosystem.yaml", "/ecosystems/acmeeco/code")
        .refuses(&Pack::new("acme").ecosystem(json!({"ecosystems": {"acmeeco": {"code": "pnpm-lock"}}})));

    // a project pack names python's code
    let q = Load::new();
    q.pack(&deps_ecosystem(json!({})));
    q.assert_loads();
}
/// A dependency source of `acmedeps` reading `files` by `read`.
fn source(files: &Value, read: &Value) -> Value {
    json!({"dependencies": [{"rank": 10, "ecosystem": "acmedeps", "files": files, "read": read}]})
}
#[test]
fn s03_55_forms_and_readers_are_code_of_their_kind() {
    in_file("acmedeps/ecosystem.yaml", "/dependencies/0")
        .refuses(&deps_ecosystem(source(&json!("deps.toml"), &json!([{"key": "deps", "read_by": "python"}]))));

    in_file("acmedeps/ecosystem.yaml", "/managers/acmepm/locks/0/read/read_by").refuses(&deps_ecosystem(
        json!({"managers": {"acmepm": {
            "ecosystem": "acmedeps", "says": "Use acmepm.", "manifest": "deps.toml",
            "locks": [{"file": "deps.lock", "read": {"key": ".", "read_by": "python"}}],
        }}}),
    ));
}
#[test]
fn s03_55_b_a_managers_locks_name_the_manifest_they_derive_from() {
    let p = Load::new();
    let manager = json!({"ecosystem": "acmedeps", "says": "Use acmepm.", "locks": [{"file": "deps.lock"}]});
    p.pack(&deps_ecosystem(json!({"managers": {"acmepm": manager}})));
    p.assert_refused_at("acmedeps/ecosystem.yaml", "/managers/acmepm/locks");
}
#[rstest]
#[case::a_name_of_no_format(json!("deps.acme"), json!({"key": "deps.*"}), "/files")]
#[case::two_formats(json!(["deps.toml", "deps.json"]), json!({"key": "deps.*"}), "/files")]
#[case::a_key_and_a_whole_text(
    json!("deps.toml"), json!([{"key": "deps.*"}, {"lines": "^(?P<name>.+)$"}]), "/read"
)]
fn s03_59_a_dependency_source_reads_files_of_one_format(#[case] files: Value, #[case] read: Value, #[case] at: &str) {
    in_file("acmedeps/ecosystem.yaml", &format!("/dependencies/0{at}")).refuses(&deps_ecosystem(source(&files, &read)));

    // a whole text has no format to know
    let q = Load::new();
    q.pack(&deps_ecosystem(source(&json!("deps.acme"), &json!({"lines": "^(?P<name>.+)$"}))));
    q.assert_loads();
}
#[rstest]
#[case::nothing(json!({}), "", "`key` or `lines` says where the packages are")]
#[case::code_and_words(json!({"key": "deps", "read_by": "pnpm-lock", "lines": "^(?P<name>.+)$"}), "/lines", "beside it")]
#[case::a_group_of_another_thing(json!({"lines": "^(?P<name>.+) (?P<extra>.+)$"}), "/lines", "the group extra")]
#[case::no_name(json!({"lines": "^x (?P<version>.+)$"}), "/lines", "nothing names the package")]
#[case::nothing_in_a_list(json!([]), "", "less than 1 item")]
#[case::a_key_no_wildcard_gives(
    json!({"key": "deps.left", "fields": {"name": "{key}", "version": "."}}), "/fields", "no wildcard"
)]
#[case::a_key_of_one_path_only(
    json!({"key": ["deps.*", "deps.left"], "fields": {"name": "{key}", "version": "."}}), "/fields", "no wildcard"
)]
#[case::a_key_of_a_line(
    json!({"lines": "^(?P<version>.+)$", "fields": {"name": "{key}"}}), "/fields", "no wildcard"
)]
#[case::another_entry_of_no_key(
    json!({"lines": "^(?P<name>.+)$", "refers": {"files": "deps.toml", "key": "shared.{key}"}}), "/refers", "no wildcard"
)]
#[case::another_entry_by_a_name_nothing_gives(
    json!({"key": "deps.*", "refers": {"matches": "^at:(?P<at>.+)$", "files": "deps.toml", "key": "{of}.{key}"}}),
    "/refers", "{of} is neither"
)]
#[case::another_entry_of_a_file_of_no_format(
    json!({"key": "deps.*", "refers": {"files": "deps.acme", "key": "shared.{key}"}}), "/refers", "deps.acme"
)]
#[case::blocks_of_no_lines(json!({"key": "deps.*", "within": {"from": "a", "until": "b"}}), "/within", "there are none")]
fn s03_77_the_words_of_a_read_go_together(#[case] read: Value, #[case] at: &str, #[case] says: &str) {
    let p = Load::new();
    p.pack(&deps_ecosystem(source(&json!("deps.toml"), &read)));
    let issue = p.assert_refused_at("acmedeps/ecosystem.yaml", &format!("/dependencies/0/read{at}"));
    assert!(issue["message"].as_str().is_some_and(|m| m.contains(says)), "{issue}");
}
#[test]
fn s03_78_an_ecosystem_reads_its_ranges_by_steps_or_by_code() {
    let ranges = json!([{"replace": ["^v", ""]}]);
    in_file("acmedeps/ecosystem.yaml", "/ecosystems/acmedeps/ranges")
        .refuses(&deps_ecosystem(json!({"ecosystems": {"acmedeps": {"code": "python", "ranges": ranges}}})));

    // one range is one text: what cuts it in several, of which one would be read, is refused
    in_file(".forge/packs/acme/ecosystem.yaml", "/ecosystems/acmeeco/ranges/1").refuses(
        &Pack::new("acme").ecosystem(
            json!({"ecosystems": {"acmeeco": {"ranges": [{"replace": ["^v", ""]}, {"capture": "[0-9.]+"}]}}}),
        ),
    );
}
#[test]
fn s03_59_b_a_manifest_or_a_declaration_of_no_known_format_is_refused() {
    in_file(".forge/packs/acme/ecosystem.yaml", "/workspaces/members/0/files").refuses(
        &Pack::new("acme").ecosystem(json!({"workspaces": {"members": [{"files": "ws.acme", "key": "members"}]}})),
    );

    in_file(".forge/packs/acme/ecosystem.yaml", "/ecosystems/acmeeco/environment/package_manifest").refuses(
        &Pack::new("acme").ecosystem(json!({
            "ecosystems": {"acmeeco": {"environment": {"bin": "bin", "package_manifest": "package.acme"}}},
        })),
    );
}
/// The ecosystem `acmeeco` found by `find`, and its manager `none` with `environment`.
fn found_by(find: &Value, environment: &Value) -> Load {
    let p = Load::new();
    p.pack(&Pack::new("t").ecosystem(json!({
        "ecosystems": {"acmeeco": {"manager": "acme.pm", "environment": {"find": find, "bin": "bin"}}},
        "facts": {"acme.pm": "none"},
        "managers": {"none": {"ecosystem": "acmeeco", "says": "Use pm.", "environment": environment}},
    })));
    p
}
#[test]
fn s03_66_h_default_is_a_way_of_a_manager_only() {
    let own = json!([{"dir": "acme-env"}]);
    found_by(&json!([{"dir": "acme-env"}, "default"]), &json!({}))
        .assert_refused_at(".forge/packs/t/ecosystem.yaml", "/ecosystems/acmeeco/environment/find/1");
    found_by(&own, &json!({"find": ["default", {"dir": "other-env"}]})).assert_loads();
}
#[test]
fn s03_67_g_a_way_that_is_no_variable_and_no_mapping_is_refused() {
    let file = ".forge/packs/t/ecosystem.yaml";
    for way in ["ACME_ENV", "$", "$1ENV", "$ACME-ENV", "$ACME_*"] {
        found_by(&json!([way]), &json!({})).assert_refused_at(file, "/ecosystems/acmeeco/environment/find");
    }
    found_by(&json!(["$ACME_ENV"]), &json!({"find": [{"run": ["pm", "env"], "kept_by": ["$ACME-ENV"]}]}))
        .assert_refused_at(file, "/managers/none/environment/find");
    // the environment is found before any tool is
    found_by(&json!(["$ACME_ENV"]), &json!({"find": [{"run": "uv/sync"}]}))
        .assert_refused_at(file, "/managers/none/environment/find/0/run");
}
#[test]
fn s03_71_b_one_file_activates_an_environment_and_names_its_variable() {
    for activate in [json!({}), json!({"acme.cfg": "ACME_ENV"}), json!({"a": "$A", "b": "$B"})] {
        in_file(".forge/packs/t/ecosystem.yaml", "/ecosystems/acmeeco/environment/activate").refuses(
            &Pack::new("t").ecosystem(json!({"ecosystems": {"acmeeco": {"environment": {"activate": activate}}}})),
        );
    }
}
#[rstest]
#[case::nowhere(json!({"files": "ws.toml"}), "", "one of them says where")]
#[case::twice(json!({"files": "ws.toml", "key": "members", "lines": "^(?P<path>.+)$"}), "", "one of them says where")]
#[case::a_line_without_a_path(json!({"files": "ws", "lines": "^(.+)$"}), "/lines", "`path`")]
#[case::parts_of_no_lines(json!({"files": "ws.toml", "key": "members", "within": {"from": "^use"}}), "/within", "there are none")]
fn s03_19_what_lists_a_workspaces_members_says_where(#[case] members: Value, #[case] at: &str, #[case] says: &str) {
    let p = Load::new();
    p.pack(&Pack::new("t").ecosystem(json!({"workspaces": {"members": [members]}})));
    let said = p.assert_refused_at(".forge/packs/t/ecosystem.yaml", &format!("/workspaces/members/0{at}"));
    assert!(said["message"].as_str().is_some_and(|m| m.contains(says)), "{said}");
}
#[test]
fn s06_21_b_what_an_environment_runs_on_is_a_tool_that_its_launch_runs() {
    let own = json!([{"dir": "acme-env"}]);
    let launch = json!(["pm", "run", "{program}"]);
    for refused in [json!({"runs_on": "bun"}), json!({"runs_on": "no-such-tool", "launch": launch})] {
        found_by(&own, &refused)
            .assert_refused_at(".forge/packs/t/ecosystem.yaml", "/managers/none/environment/runs_on");
    }
    found_by(&own, &json!({"runs_on": "bun", "launch": launch})).assert_loads();
}

#[test]
fn s06_21_c_what_a_tool_runs_on_is_a_tool() {
    let mut tool = gg();
    tool["runs_on"] = json!(["node", "no-such-tool"]);
    in_file(".forge/packs/t/tools/gg.yaml", "/runs_on/1").refuses(&Pack::new("t").tool("gg", tool));
}

// ----- 03: languages and roles -----

#[test]
fn s03_41_an_unknown_grammar_is_refused() {
    in_file(".forge/packs/acme/ecosystem.yaml", "/languages/acmelang").refuses(&Pack::new("acme").ecosystem(
        json!({"languages": {
            "acmelang": {"files": ["*.acme"], "grammar": "no-such-grammar", "parses": ["acme"]},
        }}),
    ));
}
#[test]
fn s03_44_a_roles_patterns_never_name_a_role() {
    in_file(".forge/packs/acme/roles/other.yaml", "/files").refuses(
        &Pack::new("acme")
            .role("base", role(json!({"files": ["a/**"]})))
            .role("other", role(json!({"files": ["@base"]}))),
    );
}
#[test]
fn s03_45_part_of_names_a_known_role_without_cycles() {
    in_file(".forge/packs/acme/roles/part.yaml", "/part_of")
        .refuses(&Pack::new("acme").role("part", role(json!({"files": ["a/**"], "part_of": ["nowhere"]}))));

    in_file(".forge/packs/acme/roles/", "/part_of").refuses(
        &Pack::new("acme")
            .role("one", role(json!({"files": ["a/**"], "part_of": ["two"]})))
            .role("two", role(json!({"files": ["b/**"], "part_of": ["one"]}))),
    );
}
/// A cycle is one mistake, said once, at the first of what it goes through.
#[rstest]
#[case::whens(
    [Pack::new("one").when(json!({"packs": ["two"]})), Pack::new("two").when(json!({"packs": ["one"]}))],
    ("form a cycle", "one → two → one (02.14)")
)]
#[case::roles(
    [
        Pack::new("acme").role("one", role(json!({"files": ["a/**"], "part_of": ["two"]}))),
        Pack::new("other").role("two", role(json!({"files": ["b/**"], "part_of": ["one"]}))),
    ],
    ("forms a cycle", "one → two → one (03.45)")
)]
fn s02_a_cycle_is_said_once(#[case] packs: [Pack; 2], #[case] (what, says): (&str, &str)) {
    let load = Load::new();
    packs.iter().for_each(|pack| {
        load.pack(pack);
    });

    let mut said = load.load_errors();
    said.retain(|i| i["message"].as_str().is_some_and(|m| m.contains(what)));

    assert!(said.len() == 1 && said[0]["message"].as_str().is_some_and(|m| m.ends_with(says)), "{said:?}");
}

/// A package written alone is where it is written, not an item of a list.
#[test]
fn s06_158_a_single_requires_without_a_version_is_refused_where_it_is() {
    let mut tool = gg();
    tool["requires"] = json!("pypi:acme");
    let load = Load::new();
    load.pack(&Pack::new("t").tool("gg", tool));

    let said = load.load_errors();

    assert!(said.len() == 1 && said[0]["pointer"] == "/requires", "{said:?}");
}

/// A source is a file, read by its keys only in a format its name has (03.59).
#[rstest]
#[case::no_format(json!({"files": "acme.conf", "key": "dirs"}), "/config/0/from", "acme.conf has no format")]
#[case::a_later_one(json!({"first": ["a.json", {"files": "acme.conf", "key": "dirs"}]}), "/config/0/from/first/1", "acme.conf has no format")]
#[case::no_file(json!({"key": "dirs"}), "/config/0/from", "files")]
#[case::a_format(json!({"files": "a.json", "format": "json"}), "/config/0/from/format", "format is not a field")]
#[case::a_list(json!(["a.json", "b.json"]), "/config/0/from", "")]
fn s03_46_what_a_role_reads(#[case] from: Value, #[case] at: &str, #[case] says: &str) {
    let p = Load::new();
    p.pack(
        &Pack::new("acme")
            .role("notes", role(json!({"files": ["a/**"], "config": [{"from": from, "patterns": ["b/**"]}]}))),
    );
    let said = p.assert_refused_at(".forge/packs/acme/roles/notes.yaml", at);
    assert!(said["message"].as_str().is_some_and(|m| m.contains(says)), "{said}");
}
/// A role's patterns name the values its part reads, and an environment's launch the tool (03.44, 03.66).
#[test]
fn s03_44_b_a_placeholder_no_value_gives_is_refused() {
    let config = |part: Value| {
        let p = Load::new();
        p.pack(&Pack::new("acme").role("notes", role(json!({"files": ["a/**"], "config": [part]}))));
        p
    };
    let from = json!("a.json");
    let values = json!({"dir": {"key": "dir"}});
    let file = ".forge/packs/acme/roles/notes.yaml";
    let pattern = config(json!({"from": from, "values": values, "patterns": ["{folder}/**"]}));
    let said = pattern.assert_refused_at(file, "/config/0/patterns/0");
    assert!(said["message"].as_str().is_some_and(|m| m.contains("{folder}")), "{said}");

    in_file(".forge/packs/t/ecosystem.yaml", "/managers/none/environment/launch/2").refuses(&Pack::new("t").ecosystem(
        json!({
            "ecosystems": {"acmeeco": {"manager": "acme.pm"}},
            "facts": {"acme.pm": "none"},
            "managers": {"none": {
                "ecosystem": "acmeeco", "says": "Use pm.", "environment": {"launch": ["pm", "run", "{name}"]},
            }},
        }),
    ));
}
/// The ecosystem `acmeeco`, its manager fact `acme.pm` taking `none`, and `managers`.
fn managed(managers: &Value) -> Value {
    json!({
        "ecosystems": {"acmeeco": {"manager": "acme.pm"}},
        "facts": {"acme.pm": "none"},
        "managers": managers,
    })
}
#[rstest]
#[case::a_value_the_fact_cannot_take(json!({"pm": {"ecosystem": "acmeeco", "says": "Use pm."}}), "/managers/pm")]
#[case::an_unknown_ecosystem(json!({"none": {"ecosystem": "nowhere", "says": "x"}}), "/managers/none/ecosystem")]
#[case::a_placeholder_of_no_value(
    json!({"none": {"ecosystem": "acmeeco", "says": "x", "declare": "add {pinned}"}}), "/managers/none/declare"
)]
fn s03_8_a_manager_is_a_value_of_its_ecosystems_manager_fact(#[case] managers: Value, #[case] at: &str) {
    in_file(".forge/packs/t/ecosystem.yaml", at).refuses(&Pack::new("t").ecosystem(managed(&managers)));
}
#[test]
fn s03_75_c_packages_are_declared_by_hand_only_where_no_command_adds_them() {
    let managers = json!({"none": {"ecosystem": "acmeeco", "says": "x", "declare": "add {packages}"}});
    let adds = json!({"subcommands": [{"names": ["add"], "does": "add"}]});
    let pack = || Pack::new("t").ecosystem(managed(&managers));
    let by_hand = Load::new();
    by_hand.pack(&pack());
    by_hand.assert_loads();
    in_file(".forge/packs/t/ecosystem.yaml", "/managers/none/declare").refuses(&pack().command("none", adds));
}
#[test]
fn s03_75_a_manager_is_declared_once_and_a_projects_replaces_the_bundled_one() {
    let own = json!({"none": {"ecosystem": "acmeeco", "says": "Ask before adding a package."}});
    let twice = Load::new();
    twice.pack(&Pack::new("one").ecosystem(managed(&own)));
    twice.pack(&Pack::new("two").ecosystem(json!({"managers": own})));
    twice.assert_refused_at(".forge/packs/two/ecosystem.yaml", "/managers/none");

    let replaced = Load::new();
    let uv = json!({"managers": {"uv": {"ecosystem": "pypi", "says": "Use uv."}}});
    replaced.pack(&Pack::new("t").ecosystem(uv));
    replaced.assert_loads();
}
#[test]
fn s03_51_role_markers_are_a_closed_list() {
    in_file(".forge/packs/acme/roles/gen.yaml", "/marks/0")
        .refuses(&Pack::new("acme").role("gen", role(json!({"files": ["gen/**"], "marks": ["generated"]}))));

    let q = Load::new();
    let markers = ["vendored", "excluded", "tests", "prose", "tool_cache", "type_environment", "packaging"];
    let mut pack = Pack::new("acme");
    for (i, marker) in markers.iter().enumerate() {
        let mut fields = json!({"files": [format!("m{i}/**")]});
        fields["marks"] = json!([marker]);
        pack = pack.role(&format!("marked-{i}"), role(fields));
    }
    q.pack(&pack);
    q.assert_loads();
}

// ----- 04: policies -----

#[test]
fn s04_111_a_decider_has_its_own_decision() {
    let p = Load::new();
    p.pack(
        &Pack::new("acme")
            .policy(
                "deny-ephemeral",
                decider_policy("Fetched packages are refused.", "deny", "ephemeral-exec", "npx cowsay"),
            )
            .policy(
                "ask-manager",
                json!({
                    "description": "Packages go through the manager.",
                    "ask": {"run": "forge/package-manager"},
                    "tests": {"match": ["pip install requests"], "no_match": ["true"]},
                }),
            ),
    );
    p.assert_refused_at("acme/policies/deny-ephemeral.yaml", "/deny/run");
    p.assert_refused_at("acme/policies/ask-manager.yaml", "/ask/run");
}

#[test]
fn s04_111_an_unknown_decider_is_refused() {
    refused_policy(json!({"deny": {"run": "forge/no-such-thing"}}), "/deny/run", "the engine has no decider");
}

/// A policy holding `fields` is refused at `pointer`, saying `says`.
fn refused_policy(fields: Value, pointer: &str, says: &str) {
    let p = Load::new();
    let policy = forge_tests::merge(
        json!({"description": "Not here.", "tests": {"match": ["x"], "no_match": ["true"]}}),
        fields,
    );
    p.pack(&Pack::new("acme").policy("told", policy));
    let issue = p.assert_refused_at("acme/policies/told.yaml", pointer);
    assert!(issue.to_string().contains(says), "{issue}");
}

#[rstest]
#[case::nothing(json!({}), "/deny", "a call is told by")]
#[case::a_command_of_the_settings(json!({"command": "make", "via": "settings"}), "/deny/command", "Bash(<first words>:*)")]
#[case::a_tool_on_files_of_the_settings(json!({"tool": "Read", "read": "a", "via": "settings"}), "/deny/tool", "not both at once")]
#[case::a_role_of_the_settings(json!({"read": ["a", "@prose"], "via": "settings"}), "/deny/read/1", "know no role")]
#[case::another_key(json!({"command": "pip", "with": {"fact": "python.pm"}}), "/deny/with", "is not a field")]
#[case::a_word_without_a_command(json!({"tool": "Grep", "word": "x"}), "/deny/word", "says more of a `command`")]
#[case::a_word_beside_a_count(json!({"repeated": {"times": 2, "of": "make"}, "word": "x"}), "/deny/word", "is not a field")]
#[case::two_counts(json!([{"repeated": {"times": 2, "of": "make"}}, {"repeated": {"times": 2, "of": "x"}}]), "/deny/1", "one `repeated`")]
#[case::a_word_is_no_option(json!({"command": "x", "without": "force"}), "/deny/without", "starting with a dash")]
#[case::no_regex(json!({"command": "x", "word": "("}), "/deny/word", "(")]
#[case::one_of_the_commands(json!({"command": ["x", "git 'a'"]}), "/deny/command/1", "no quotes here")]
#[case::an_empty_command(json!(""), "/deny", "shorter than 1 character")]
#[case::an_empty_command_with_keys(json!({"command": ""}), "/deny/command", "no command is given")]
#[case::no_entry(json!([]), "/deny", "the list is empty")]
#[case::no_call_to_judge(json!({"run": "forge/package-manager", "of": []}), "/deny/of", "the list is empty")]
#[case::code_that_judges_no_tool(json!({"run": "forge/package-manager", "of": {"tool": "Read"}}), "/deny/of", "judges commands")]
#[case::no_call(json!({"repeated": {"times": 2, "of": []}}), "/deny/repeated/of", "the list is empty")]
#[case::a_count_that_never_decides(json!({"repeated": {"of": "make"}}), "/deny/repeated", "times")]
#[case::a_tools_path(json!({"repeated": {"times": 2, "of": {"tool": "Read(a)"}}}), "/deny/repeated/of/tool", "a tool's name alone")]
fn s04_87_an_entry_that_tells_no_one_thing(#[case] entry: Value, #[case] pointer: &str, #[case] says: &str) {
    refused_policy(json!({"deny": entry}), pointer, says);
}

#[rstest]
#[case::a_quote("git commit -m 'a b'", "no quotes here")]
#[case::two_dashes("git checkout -- x", "options end at `--`")]
#[case::open_braces("git {push,pull", "a choice of words")]
#[case::one_choice("git {push}", "a name of `let`")]
#[case::options_and_words("git {-f,push}", "a choice holds options or other words")]
#[case::a_regex_in_a_choice("git {re:a,b}", "stands outside of")]
#[case::a_words_value("git push=re:x", "only an option has a value here")]
#[case::a_regex_that_is_none("git re:(", "(")]
#[case::an_option_first("-f git", "not an option")]
#[case::a_pipe_first("| sh", "no command is given")]
#[case::a_pipe_into_nothing("curl |", "one word stands after |")]
#[case::two_pipes("curl | sh | sh", "one word stands after |")]
#[case::two_files("make > a > b", "one word stands after >")]
#[case::words_after_a_pipe("curl | sh -c", "one word stands after |")]
#[case::two_laters("docker ** a ** b", "then only options")]
#[case::an_option_later("docker ** -f", "not an option")]
#[case::words_after_a_later("docker ** a b", "then only options")]
fn s04_110_a_command_that_cannot_be_read(#[case] command: &str, #[case] says: &str) {
    refused_policy(json!({"deny": command}), "/deny", says);
    refused_policy(json!({"ask": ["make", {"command": command}]}), "/ask/1/command", says);
}

#[test]
fn s04_133_a_name_is_lowercase() {
    refused_policy(json!({"let": {"Hosts": "a"}, "deny": "make"}), "/let/Hosts", "lowercase letters");
}

#[rstest]
#[case::unclosed(json!({"tool": "Grep(docs/**"}), "/deny/tool", "is no permission rule: write Tool or Tool(specifier) (04.96)")]
#[case::a_glob_that_does_not_compile(json!({"read": ["a", "docs/[a"]}), "/deny/read/1", "docs/[a")]
#[case::no_role(json!({"edit": ["a", "@no-such-role"]}), "/deny/edit/1", "no role no-such-role")]
#[case::a_role_of_forge_in_the_settings(json!({"edit": "@lockfiles", "via": "settings"}), "/deny/edit", "know no role")]
fn s04_96_a_malformed_tool_or_path_is_refused(#[case] entry: Value, #[case] pointer: &str, #[case] says: &str) {
    let p = Load::new();
    p.pack(&Pack::new("acme").policy(
        "paths",
        json!({
            "description": "These files are the person's.",
            "deny": entry,
            "tests": {"match": ["Read(docs/a.md)"], "no_match": ["Read(a.md)"]},
        }),
    ));
    p.assert_refused("acme/policies/paths.yaml", says);
    p.assert_refused_at("acme/policies/paths.yaml", pointer);
}

// ----- 04: the rule file -----

#[test]
fn s04_3_a_rule_without_enforcement_is_refused() {
    for enforce in [Some(json!([])), None] {
        let p = Load::new();
        let mut rule = marker_rule();
        match enforce {
            Some(empty) => rule["enforce"] = empty,
            None => {
                drop_field(&mut rule, "enforce");
            }
        }
        p.pack(&Pack::new("acme").rule("marker", rule));
        p.assert_refused_at("acme/rules/marker.yaml", "");
    }
}
#[test]
fn s04_4_an_entry_has_exactly_one_kind_and_no_unknown_field() {
    let p = Load::new();
    let mut rule = marker_rule();
    rule["enforce"] = json!([{"grep": "MARK", "forbidden": true, "says": "x"}]);
    p.pack(&Pack::new("acme").rule("marker", rule));
    p.assert_refused_at("acme/rules/marker.yaml", "/enforce/0");

    let p = Load::new();
    let mut rule = marker_rule();
    rule["enforce"] = json!([{}]);
    p.pack(&Pack::new("acme").rule("marker", rule));
    p.assert_refused_at("acme/rules/marker.yaml", "/enforce/0");

    let p = Load::new();
    let mut rule = marker_rule();
    rule["enforce"][0]["colour"] = json!("red");
    p.pack(&Pack::new("acme").rule("marker", rule));
    p.assert_refused_at("acme/rules/marker.yaml", "/enforce/0/colour");
}
#[test]
fn s04_20_review_is_accepted_only_with_test_edits() {
    let p = Load::new();
    let mut rule = marker_rule();
    rule["review"] = json!("Is this change intended?");
    p.pack(&Pack::new("acme").rule("marker", rule));
    p.assert_refused_at("acme/rules/marker.yaml", "/review");

    let p = Load::new();
    p.pack(&Pack::new("acme").rule(
        "kept-tests",
        json!({
            "description": "Existing tests are kept.",
            "review": "Did the task ask to change these tests?",
            "enforce": [{"run": "forge/test-edits", "phase": "test"}],
            "tests": {"match": [{"head": {"tests/a.txt": "one\n"}, "files": {"tests/a.txt": "two\n"}}]},
        }),
    ));
    p.assert_loads();
}

// ----- 04: `files` and `run` -----

#[test]
fn s04_68_an_action_is_exactly_one_kind() {
    in_file("acme/rules/lint.yaml", "/enforce/0").refuses(&Pack::new("acme").rule(
        "lint",
        rule_with("Two actions in one.", json!({"shell": "true", "run": "forge/lock-sync", "phase": "lint"}), "x\n"),
    ));
}

/// What stands beside `run` is of a tool's operation or of Forge's own code, and `findings` of a shell command.
#[rstest]
#[case::with_of_an_operation(json!({"run": "ruff/lint", "args": ["."], "with": {"a": 1}}), "with", "forge/<name>")]
#[case::args_of_code(json!({"run": "forge/lock-sync", "args": ["."]}), "args", "a tool's operation")]
#[case::codes_of_code(json!({"run": "forge/lock-sync", "codes": ["E1"]}), "codes", "a tool's operation")]
#[case::findings_of_an_operation(json!({"shell": "true", "on_files": {"run": "ruff/lint", "findings": {"gnu": true}}}), "on_files/findings", "shell")]
#[case::findings_of_a_whole_operation(json!({"run": "ruff/lint", "args": ["."], "findings": {"gnu": true}}), "findings", "goes beside shell")]
#[case::args_of_a_shell_command(json!({"shell": "true", "args": ["a"]}), "args", "goes beside run")]
#[case::codes_of_a_shell_command(json!({"shell": "true", "codes": ["E1"]}), "codes", "goes beside run")]
#[case::with_of_a_shell_command(json!({"shell": "true", "with": {"a": 1}}), "with", "goes beside run")]
#[case::a_field_of_none(json!({"run": "ruff/lint", "args": ["."], "colour": "red"}), "colour", "not a field")]
#[case::no_name(json!({"run": "ruff"}), "run", "does not match")]
#[case::the_fields_under_the_key(json!({"run": {"phase": "lint", "whole": {"shell": "true"}}}), "run", "is not a text")]
fn s04_68_b_an_action(#[case] mut action: Value, #[case] at: &str, #[case] says: &str) {
    action["phase"] = json!("lint");
    refused(action, at, says);
}

/// What an action does not act on where it stands is refused there: a fix's findings are not judged.
#[rstest]
#[case::new_ones_of_a_fix(json!({"fix": {"run": "ruff/fix", "only_new": true}}), "/fix/only_new", "not a field")]
#[case::new_files_of_a_fix(json!({"fix": {"run": "ruff/fix", "new_file": "advice"}}), "/fix/new_file", "not a field")]
#[case::codes_of_a_fix(json!({"fix": {"run": "ruff/fix", "codes": ["E1"]}}), "/fix/codes", "not told the codes")]
#[case::two_codes_in_one(json!({"fix": {"run": "rubocop/fix", "codes": ["Style/Not,Layout"]}}), "/fix/codes/0", "one word")]
#[case::an_option_for_a_code(json!({"fix": {"run": "rubocop/fix", "codes": ["Style", "--fix"]}}), "/fix/codes/1", "one word")]
#[case::new_ones_of_a_shell_command(json!({"on_files": {"shell": "true {files}", "only_new": true}}), "/enforce/0/on_files/only_new", "goes beside run")]
#[case::new_files_alone(json!({"on_files": {"run": "ruff/lint", "new_file": "advice"}}), "/enforce/0/on_files/new_file", "goes beside only_new")]
fn s04_68_c_what_does_nothing_in_a_place(#[case] given: Value, #[case] at: &str, #[case] says: &str) {
    let p = Load::new();
    let mut rule = rule_with("Lints.", json!({"shell": "true", "phase": "lint"}), "x\n");
    for (field, value) in given.as_object().into_iter().flatten() {
        let holder = if field == "fix" { &mut rule } else { &mut rule["enforce"][0] };
        holder[field] = value.clone();
    }
    p.pack(&Pack::new("acme").rule("lint", rule));
    let issue = p.assert_refused_at("acme/rules/lint.yaml", at);
    assert!(issue.to_string().contains(says), "{says:?} is not said: {issue}");
}

/// A fix may name its codes where it is told them, whatever it says of what it finds (06.173).
#[test]
fn s04_68_d_a_fix_told_its_codes_names_them() {
    let p = Load::new();
    let mut rule = rule_with("Lints.", json!({"shell": "true", "phase": "lint"}), "x\n");
    rule["fix"] = json!({"run": "rubocop/fix", "codes": ["Style/StringLiterals"]});
    p.pack(&Pack::new("acme").rule("lint", rule)).assert_loads();
}

#[rstest]
#[case::none("")]
#[case::the_folder_itself("/")]
#[case::no_glob("[x.unit")]
fn s03_28_what_makes_a_unit_is_a_file_or_a_folder(#[case] unit: &str) {
    let p = Load::new();
    p.pack(&Pack::new("t").ecosystem(json!({"workspaces": {"units": ["go.unit", unit]}})));
    p.assert_refused_at("t/ecosystem.yaml", "/workspaces/units/1");
}

/// A code is told on a command line, or it is only compared (06.173).
#[test]
fn s06_173_a_code_is_one_word_where_an_operation_is_told_it() {
    let rule = |codes: Value| {
        json!({
            "description": "No.", "scope": {"files": ["*.txt"]}, "enforce": [{"run": "gg/lint", "codes": codes}],
            "tests": {"match": [{"files": {"a.txt": "x\n"}}]},
        })
    };
    let pack = |told: bool, codes: Value| {
        let mut tool = gg();
        tool["operations"]["lint"]["findings"] =
            json!({"lines": ["^(?P<path>[^:]+): (?P<code>[^:]+): (?P<message>.*)$"]});
        if told {
            tool["operations"]["lint"]["select"] = json!(["--only", "{codes}"]);
        }
        let pack = Pack::new("t").tool("gg", tool).rule("r", rule(codes.clone()));
        if codes.is_array() { pack } else { pack.data("words", json!({"codes": ["SQL Injection"]})) }
    };
    let listed = || json!({"data": "words.codes"});
    Load::new().pack(&pack(false, json!(["SQL Injection"]))).assert_loads();
    Load::new().pack(&pack(false, listed())).assert_loads();
    in_file("t/rules/r.yaml", "/enforce/0/codes/0").refuses(&pack(true, json!(["SQL Injection"])));
    in_file("t/rules/r.yaml", "/enforce/0/codes/data").refuses(&pack(true, listed()));
}

/// In a pattern of PHP `$_POST` stands for any code: written so, the rule is not the one that was meant (04.22).
#[test]
fn s04_22_c_a_variable_of_php_in_a_pattern_is_refused() {
    let p = Load::new();
    let rule = |search: Value| {
        json!({
            "description": "Not that.", "scope": {"language": "acme"}, "enforce": [{"ast-grep": search}],
            "tests": {"match": [{"files": {"a.php": "<?php extract($_POST);"}}]},
        })
    };
    let languages = json!({"languages": {"acme": {"files": ["*.php"], "grammar": "php", "parses": ["php"]}}});
    let pack = |search| Pack::new("t").ecosystem(languages.clone()).rule("no-extract", rule(search));
    p.pack(&pack(json!({"rule": {"any": [{"pattern": "extract($_POST)"}]}})));
    let issue = p.assert_refused_at("t/rules/no-extract.yaml", "/enforce/0");
    assert!(issue.to_string().contains("`$_POST` in a pattern of PHP does not stand for the variable"), "{issue}");

    // `$_x` and `$Name` start as a wildcard and are none: no code would match
    for variable in ["$GLOBALS[$K]", "extract($_x)", "extract($Name)"] {
        let p = Load::new();
        p.pack(&pack(json!({"rule": {"pattern": variable}})));
        p.assert_refused_at("t/rules/no-extract.yaml", "/enforce/0");
    }

    // a wildcard may be called as no variable of PHP is
    for wild in ["extract($_A, $_A)", "extract($$$_REST)"] {
        Load::new().pack(&pack(json!({"rule": {"pattern": wild}}))).assert_loads();
    }

    let p = Load::new();
    p.pack(&pack(json!({"rule": {"pattern": "extract($A)"}, "constraints": {"A": {"regex": "^\\$_POST$"}}})))
        .assert_loads();
}

#[test]
fn s04_69_a_files_action_must_receive_files() {
    refused(json!({"shell": "true", "on_files": {"shell": "true"}}), "on_files/shell", "{files}");
}

#[rstest]
#[case::each_dir(json!({"shell": "true", "in_each": "dir"}), "in_each", "write `directory`")]
#[case::each_files(json!({"shell": "true", "in_each": "files"}), "in_each", "write `file`")]
#[case::the_folder_of_a_run(json!({"shell": "x > {tmp}/a"}), "shell", "{scratch}")]
#[case::the_one_file_of_a_run(json!({"shell": "cat {file}"}), "shell", "in_each: file")]
#[case::code_given_all_its_files(json!({"run": "forge/lock-sync", "in_each": "file"}), "in_each", "Forge's own code")]
#[case::each_file_of_none(json!({"run": "ruff/list-files", "in_each": "file"}), "in_each", "given no files")]
#[case::each_directory_of_one_file(json!({"run": "ruff/settings", "in_each": "directory"}), "in_each", "takes one file")]
#[case::a_part_of_no_document(json!({"shell": "true", "findings": {"lines": ["^(?P<path>.*)$"], "fields": {"at": "x"}}}), "findings/fields", "json")]
fn s04_75_what_a_run_is_given(#[case] action: Value, #[case] at: &str, #[case] says: &str) {
    refused(action, at, says);
}

#[rstest]
#[case::a_linter(json!({"format": "mypy"}), "format", "no formatter")]
#[case::no_tool(json!({"format": "no-such-tool"}), "format", "no-such-tool")]
#[case::other_words(json!({"format": "ruff", "args": ["x"]}), "args", "is not a field")]
fn s04_79_a_format_entry_names_a_formatter(#[case] entry: Value, #[case] at: &str, #[case] says: &str) {
    refused(entry, at, says);
}

#[test]
fn s04_71_an_extension_must_be_a_check_bound_in_a_composed_pack() {
    in_file("acme/rules/ext.yaml", "/enforce/0/run").refuses(
        &Pack::new("acme").rule(
            "ext",
            rule_with("Unknown extension.", json!({"run": "forge/no-such-check", "phase": "lint"}), "x\n"),
        ),
    );
}
#[test]
fn s04_73_b_a_setting_placeholder_names_a_key_the_packs_settings_declare() {
    let shell = |script: &str| rule_with("Reads a setting.", json!({"shell": script, "phase": "lint"}), "x\n");
    let pack = || {
        Pack::new("acme")
            .field("settings", json!({"properties": {"lint": {"properties": {"level": {"type": "string"}}}}}))
    };
    Load::new().pack(&pack().rule("lint", shell("echo {setting.lint.level}"))).assert_loads();

    in_file("acme/rules/lint.yaml", "/enforce/0/shell")
        .refuses(&pack().rule("lint", shell("echo {setting.lint.other}")));

    in_file("acme/rules/lint.yaml", "/enforce/0/shell")
        .refuses(&Pack::new("acme").rule("lint", shell("echo {setting.level}")));
}
#[test]
fn s04_72_a_function_names_an_engine_function() {
    in_file("acme/rules/fn.yaml", "/enforce/0/run").refuses(
        &Pack::new("acme")
            .rule("fn", rule_with("Unknown function.", json!({"run": "forge/make-coffee", "phase": "lint"}), "x\n")),
    );
}

// ----- 04: fixes and tests -----

#[test]
fn s04_82_tests_are_required_but_for_tool_only_rules() {
    let p = Load::new();
    let mut rule = marker_rule();
    drop_field(&mut rule, "tests");
    p.pack(&Pack::new("acme").rule("marker", rule));
    p.assert_refused_at("acme/rules/marker.yaml", "");

    let p = Load::new();
    let mut rule = marker_rule();
    rule["tests"] = json!({"no_match": [{"files": {"a.txt": "fine\n"}}]});
    p.pack(&Pack::new("acme").rule("marker", rule));
    p.assert_refused_at("acme/rules/marker.yaml", "/tests");

    let p = Load::new();
    p.pack(
        &Pack::new("acme")
            .rule("no-eval", json!({"description": "No eval.", "enforce": [{"tool": "ruff", "codes": ["S307"]}]})),
    );
    p.assert_loads();
}

// ----- 04: `ast-grep` and `grep` -----

#[test]
fn s04_21_ast_grep_needs_a_language_with_a_grammar() {
    let p = Load::new();
    let mut rule = print_rule(json!({}));
    drop_field(&mut rule, "scope");
    p.pack(&Pack::new("acme").rule("no-print", rule));
    p.assert_refused_at("acme/rules/no-print.yaml", "");

    let p = Load::new();
    let mut rule = print_rule(json!({}));
    rule["scope"] = json!({"language": "acme-notes"});
    p.pack(
        &Pack::new("acme")
            .ecosystem(json!({"languages": {"acme-notes": {"files": ["*.note"]}}}))
            .rule("no-print", rule),
    );
    p.assert_refused_at("acme/rules/no-print.yaml", "");
}
#[test]
fn s04_22_an_ast_grep_rule_that_does_not_compile_is_refused() {
    let p = Load::new();
    let mut rule = print_rule(json!({}));
    rule["enforce"][0]["ast-grep"]["rule"] = json!({"kind": "no_such_node_kind"});
    p.pack(&Pack::new("acme").rule("no-print", rule));
    p.assert_refused_at("acme/rules/no-print.yaml", "/enforce/0");
}
#[rstest]
#[case::a_version(json!(["pypi:attrs >=25"]))]
#[case::no_ecosystem(json!(["attrs"]))]
#[case::unknown_ecosystem(json!(["cobol:attrs"]))]
fn s04_27_typed_by_names_packages_of_any_version(#[case] typed_by: Value) {
    let p = Load::new();
    let entry = json!({"ast-grep": {"where": {"A": {"type": {"name": "str"}}}, "typed_by": typed_by}});
    p.pack(&Pack::new("acme").rule("no-print", print_rule(entry)));
    p.assert_refused_at("acme/rules/no-print.yaml", "/enforce/0/ast-grep/typed_by/0");
}

#[rstest]
#[case::no_version(json!(["pypi:attrs"]))]
#[case::a_range(json!(["pypi:attrs >=25"]))]
#[case::unknown_ecosystem(json!(["cobol:attrs 25.1.0"]))]
fn s04_83_a_tests_package_is_of_one_version(#[case] deps: Value) {
    let p = Load::new();
    let mut rule = print_rule(json!({}));
    rule["tests"]["deps"] = deps;
    p.pack(&Pack::new("acme").rule("no-print", rule));
    p.assert_refused_at("acme/rules/no-print.yaml", "/tests/deps/0");
}

#[test]
fn s04_27_where_refuses_ratchets_and_typed_by_requires_where() {
    let typed = json!({"mode": "no-increase", "ast-grep": {"where": {"A": {"type": {"name": "str"}}}}});
    in_file("acme/rules/no-print.yaml", "/enforce/0/ast-grep/where")
        .refuses(&Pack::new("acme").rule("no-print", print_rule(typed)));

    in_file("acme/rules/no-print.yaml", "/enforce/0/ast-grep")
        .refuses(&Pack::new("acme").rule("no-print", print_rule(json!({"ast-grep": {"typed_by": ["pypi:attrs"]}}))));
}

#[rstest]
#[case::with_a_mode(json!({"fix": "log($A)", "mode": "no-increase"}), "fix", "mode")]
#[case::a_name_without_a_fix(json!({"ast-grep": {"transform": {"B": {"replace": {"source": "$A", "replace": "a", "by": "b"}}}}}),
                             "ast-grep/transform", "fix")]
#[case::a_name_of_nothing(json!({"fix": "log($NOPE)"}), "ast-grep", "NOPE")]
fn s04_135_what_replaces_a_match(#[case] extra: Value, #[case] at: &str, #[case] says: &str) {
    let p = Load::new();
    p.pack(&Pack::new("acme").rule("no-print", print_rule(extra)));
    let issue = p.assert_refused_at("acme/rules/no-print.yaml", &format!("/enforce/0/{at}"));
    assert!(issue["message"].as_str().is_some_and(|m| m.contains(says)), "{says:?} is not said: {issue:#}");
}

// ----- 04: `tool` -----

#[test]
fn s04_43_a_tool_enforcement_needs_a_tool_with_an_audit() {
    in_file("acme/rules/no-eval.yaml", "/enforce/0")
        .refuses(&Pack::new("acme").rule("no-eval", ruff_rule(&["X1"], json!({"tool": "ast-grep"}))));

    let p = Load::new();
    p.pack(&Pack::new("acme").rule("no-eval", ruff_rule(&["S307"], json!({}))));
    p.assert_loads();
}
#[test]
fn s04_44_a_rule_has_one_tool_enforcement_per_tool() {
    let p = Load::new();
    let mut rule = ruff_rule(&["S307"], json!({}));
    push_enforce(&mut rule, json!({"tool": "ruff", "codes": ["S102"]}));
    p.pack(&Pack::new("acme").rule("no-eval", rule));
    p.assert_refused_at("acme/rules/no-eval.yaml", "/enforce/1/tool");
}
#[test]
fn s04_46_codes_are_never_switched_on_through_settings() {
    in_file("acme/rules/no-eval.yaml", "/enforce/0/settings").refuses(
        &Pack::new("acme")
            .rule("no-eval", ruff_rule(&["S307"], json!({"settings": {"lint": {"extend-select": ["S102"]}}}))),
    );
}
#[test]
fn s04_50_b_the_other_file_of_a_check_is_one_path() {
    let rule = |file: &str| {
        json!({
            "description": "The versions agree.",
            "enforce": [{
                "files": ["app.json"],
                "check": [{
                    "key": "node", "must": {"be_in_range_of": {"files": file, "key": "engines.node"}}, "missing": "allowed",
                    "says": "{value} is not in {range}",
                }],
            }],
            "tests": {"match": [{"files": {"app.json": "{}\n"}}]},
        })
    };
    Load::new().pack(&Pack::new("acme").rule("agree", rule("pkg/package.json"))).assert_loads();
    let p = Load::new();
    p.pack(&Pack::new("acme").rule("agree", rule("pkg/*.json")));
    p.assert_refused_saying("no path of one file");
}
#[test]
fn s04_50_c_an_ini_files_key_is_one_section() {
    let rule = |key: &str| {
        json!({
            "description": "Strict.",
            "enforce": [{
                "settings": [{"files": "setup.ini", "key": key}],
                "check": [{"key": "strict", "must": "be_set", "says": "not strict"}],
            }],
            "tests": {"match": [{"files": {"setup.ini": "[mypy]\n"}}]},
        })
    };
    Load::new().pack(&Pack::new("acme").rule("strict", rule("mypy"))).assert_loads();
    in_file("acme/rules/strict.yaml", "/enforce/0/settings/0/key")
        .refuses(&Pack::new("acme").rule("strict", rule("tool.mypy")));
}
#[test]
fn s04_127_options_go_with_codes_of_tools_that_place_them() {
    // A code in `options` that is not in `codes`.
    in_file("acme/rules/no-console.yaml", "/enforce/0/options").refuses(
        &Pack::new("acme").rule(
            "no-console",
            ruff_rule(&["no-console"], json!({"tool": "eslint", "options": {"eqeqeq": ["always"]}})),
        ),
    );

    // Options for a tool that places no options (no `options_at` in `config.codes`).
    in_file("acme/rules/no-eval.yaml", "/enforce/0/options")
        .refuses(&Pack::new("acme").rule("no-eval", ruff_rule(&["S307"], json!({"options": {"S307": true}}))));
}

// ----- 06: config -----

#[rstest]
#[case::no_codes(json!({"extends": "extend"}), json!(["--only"]))]
#[case::two_places(json!({"extends": "extend", "codes": [{"on_at": "select+"}]}), json!(["--only", "{codes}"]))]
#[case::no_words(json!({}), json!([]))]
#[case::findings_without_a_code(json!({}), json!(["--only", "{codes}"]))]
fn s06_173_words_that_switch_codes_on_name_them_and_are_their_one_place(#[case] config: Value, #[case] select: Value) {
    let p = Load::new();
    let mut tool = gg();
    tool["config"] = merge(json!({"files": ["gg.toml"]}), config);
    tool["operations"]["lint"]["select"] = select;
    p.pack(&Pack::new("t").tool("gg", tool));

    p.assert_refused_at("tools/gg.yaml", "/operations/lint/select");
}

#[test]
fn s06_145_b_codes_for_a_tool_that_places_none_are_refused() {
    let p = Load::new();
    let mut tool = gg();
    // audited, its config saying no place for codes: the tool file loads
    tool["config"] = json!({"files": ["gg.toml"]});
    tool["audit"] = json!("lint");
    p.pack(
        &Pack::new("t")
            .tool("gg", tool)
            .rule("codes", json!({"description": "X1 is on.", "enforce": [{"tool": "gg", "codes": ["X1"]}]})),
    );

    p.assert_refused_at("rules/codes.yaml", "");
}
/// What Forge writes in a config is taken out knowing its file's name alone.
#[test]
fn s06_149_a_written_config_whose_name_does_not_say_its_dialect_is_refused() {
    let config = |file: &str, more: Value| {
        let mut tool = gg();
        tool["config"] = merge(json!({"files": [file]}), more);
        let p = Load::new();
        p.pack(&Pack::new("t").tool("gg", tool));
        p
    };
    let include = json!({"extends": "extends"});

    config(".ggrc", include.clone()).assert_refused_at("tools/gg.yaml", "/config/files/0");
    config("gg.yaml", merge(include.clone(), json!({"create": ".ggrc"})))
        .assert_refused_at("tools/gg.yaml", "/config/create");
    config("gg.yaml", include.clone()).assert_loads();
    config(".ggrc", json!({})).assert_loads();
    config("gg.yaml", merge(include, json!({"create": "gg.toml"})))
        .assert_refused_at("tools/gg.yaml", "/config/create");
}
/// Where codes are written says one thing: a level at a key, or a list of Forge's own file they are added to.
#[rstest]
#[case::no_level(json!({"extends": "extend", "codes": [{"on_at": "rules.{code}"}]}), "/config/codes")]
#[case::a_list_of_the_projects(json!({"codes": [{"on_at": "select+"}]}), "/config/codes/0/on_at")]
#[case::options_in_the_projects(json!({"on_when": "error", "codes": [{"on_at": "a.{code}", "options_at": "b.{code}"}]}),
                                "/config/codes/0/options_at")]
#[case::unquoted(json!({"extends": "extend", "on_when": "error", "codes": [{"on_at": "rules.a*{code}"}]}),
                 "/config/codes/0/on_at")]
#[case::selected_by_default_without_a_selection(json!({"extends": "extend", "codes": [{"on_at": "select+", "by_default": "lint"}]}),
                                                "/config/codes/0/by_default")]
#[case::a_word_for_all_without_a_selection(json!({"extends": "extend", "codes": [{"on_at": "select+", "all": "ALL"}]}),
                                           "/config/codes/0/all")]
fn s06_145_c_a_place_for_codes_forge_cannot_write_at_is_refused(#[case] config: Value, #[case] pointer: &str) {
    let p = Load::new();
    let mut tool = gg();
    tool["config"] = merge(json!({"files": ["gg.toml"]}), config);
    p.pack(&Pack::new("t").tool("gg", tool));

    p.assert_refused_at("tools/gg.yaml", pointer);
}
#[test]
fn s04_46_b_settings_for_a_tool_whose_config_extends_no_file_are_refused() {
    let p = Load::new();
    let rule = ruff_rule(
        &["unresolved-reference"],
        json!({"tool": "ty", "settings": {"terminal": {"error-on-warning": true}}}),
    );
    p.pack(&Pack::new("t").rule("typed", rule));

    p.assert_refused_at("rules/typed.yaml", "/enforce/0/settings");
}
#[test]
fn s06_146_options_for_a_tool_placing_no_options_are_refused() {
    let p = Load::new();
    p.pack(&Pack::new("t").rule("eval", ruff_rule(&["S307"], json!({"options": {"S307": {"strict": true}}}))));

    p.assert_refused_at("rules/eval.yaml", "");
}

// ----- 06: tool files -----

#[rstest]
fn s06_1_a_tool_file_naming_itself_is_refused(#[values("id", "name", "tool")] field: &str) {
    let p = Load::new();
    let mut tool = gg();
    tool[field] = json!("gg");
    p.pack(&Pack::new("t").tool("gg", tool));

    p.assert_refused_at(".forge/packs/t/tools/gg.yaml", &format!("/{field}"));
}
#[rstest]
fn s06_4_a_project_tool_with_a_pin_or_a_server_is_refused(
    #[values("pin", "on_path", "installer", "language_server", "mcp")] section: &str,
) {
    let p = Load::new();
    let mut tool = gg();
    tool[section] = json!({"version": "1.0.0"});
    p.pack(&Pack::new("t").tool("gg", tool));

    p.assert_refused(
        "tools/gg.yaml",
        &format!("invalid tool: gg says `{section}`; Forge downloads and serves only what its bundled packs declare"),
    );
}
#[test]
fn s06_44_the_folder_of_a_server_is_named_by_an_mcp_server_only() {
    let mut tool = gg();
    tool["env"] = json!({"GG_HOME": "{home}/x"});
    in_file(".forge/packs/t/tools/gg.yaml", "/env/GG_HOME").refuses(&Pack::new("t").tool("gg", tool));
}

#[rstest]
#[case::a_default("${GG_TOKEN:-none}")]
#[case::no_name("${}")]
#[case::not_closed("a${GG_TOKEN")]
#[case::no_variables_name("x${GG TOKEN}")]
fn s06_44_c_a_variable_is_written_by_its_name_alone(#[case] value: &str) {
    let mut tool = gg();
    tool["env"] = json!({"GG_OF": value});
    in_file(".forge/packs/t/tools/gg.yaml", "/env/GG_OF").refuses(&Pack::new("t").tool("gg", tool));
}

/// A project's file cannot declare an MCP server (06.4); a bundled one would be refused with these words.
#[rstest]
#[case::no_dot_directory("serena.yml", "x\n", "below a dot directory")]
#[case::this_machines_program(".gg/a.yml", "{command}\n", "`{command}` is a program of this machine")]
#[case::the_repositorys_name("{home}/a.yml", "{name}\n", "the server's folder is shared by them all")]
#[case::out_of_its_folder("{home}/../a.yml", "x\n", "it is no file in `{home}`")]
#[case::the_folder_itself("{home}/", "x\n", "it is no file in `{home}`")]
fn s06_139_a_servers_file_is_the_repositorys_or_its_folders(#[case] path: &str, #[case] text: &str, #[case] why: &str) {
    let p = Load::new();
    let mut tool = gg();
    tool["mcp"] = json!({"files": {path: text}});
    p.pack(&Pack::new("t").tool("gg", tool));

    let issues = p.assert_refused("tools/gg.yaml", why).load_errors();
    assert!(!json!(issues).to_string().contains("without Forge"), "a mistake that is not made: {issues:?}");
}

/// A project's file cannot declare a server either (06.4); a bundled one would be refused with these words.
#[rstest]
#[case::another_package("npm:typescript", "typescript-language-server")]
#[case::another_ecosystem("npm:serena-agent", "serena")]
#[case::a_download("npm:hadolint", "hadolint")]
fn s06_123_a_server_whose_pin_is_no_copy_of_its_package_is_refused(#[case] package: &str, #[case] pin: &str) {
    let p = Load::new();
    let mut tool = gg();
    let run = json!({"package": package, "file": "cli.js", "pinned_by": pin});
    tool["language_server"] = json!({"language": "typescript", "servers": {"gg": {"run": run}}});
    p.pack(&Pack::new("t").tool("gg", tool));

    p.assert_refused("tools/gg.yaml", &format!("invalid tool: {pin}'s pin is no copy of {package}"));
}

#[test]
fn s06_123_f_a_server_run_from_no_place_is_refused() {
    let mut tool = gg();
    tool["language_server"] = json!({"language": "typescript", "servers": {"gg": {"run": []}}});

    in_file(".forge/packs/t/tools/gg.yaml", "/language_server/servers/gg/run")
        .refuses(&Pack::new("t").tool("gg", tool));
}

#[rstest]
#[case::two_files(json!({"a.json": "{file}", "b.json": "{file}"}), "/audit/example_config", "more than 1 property")]
#[case::no_file(json!({}), "/audit/example_config", "less than 1 property")]
#[case::an_unknown_hole(json!({"{unik}.json": "{file}"}), "/audit", "unik")]
fn s06_109_an_example_config_is_one_file_and_its_text(#[case] config: Value, #[case] at: &str, #[case] says: &str) {
    let mut tool = gg();
    tool["audit"] = json!({"op": "lint", "example_config": config});
    let p = Load::new();
    p.pack(&Pack::new("t").tool("gg", tool));

    let issue = p.assert_refused_at(".forge/packs/t/tools/gg.yaml", at);
    assert!(issue["message"].as_str().is_some_and(|m| m.contains(says)), "{says:?} is not said: {issue:#}");
}
#[test]
fn s06_5_a_project_pin_no_bundled_tool_pins_is_refused() {
    let p = Load::new();
    let mut tool = gg();
    tool["source"] = json!(["pinned"]);
    p.pack(&Pack::new("t").tool("gg", tool));

    p.assert_refused("tools/gg.yaml", "invalid tool: gg pins a release no bundled pack pins");
}
#[test]
fn s06_9_a_command_model_naming_an_unknown_ecosystem_is_refused() {
    let p = Load::new();
    p.pack(&Pack::new("t").command("mytool", json!({"ecosystem": "nowhere"})));

    p.assert_refused_at("commands/mytool.yaml", "/ecosystem");
}
#[rstest]
#[case::option_kind(json!({"options": {"<valeu>": ["-c"]}}), "/options/<valeu>", "is not a field")]
#[case::option_kind_of_a_subcommand(
    json!({"subcommands": [{"names": ["x"], "options": {"value": ["-c"]}}]}), "/subcommands/0/options/value", "is not a field"
)]
#[case::ends_of_a_nested_command(json!({"options": {"<command>... (;|)": ["-x"]}}), "/options/<command>... (;|)", "is not a field")]
#[case::operand(json!({"operands": ["<file>"]}), "/operands/0", "<path>...")]
#[case::after_a_command(json!({"operands": ["<command>", "<value>"]}), "/operands/1", "nothing is read here")]
#[case::after_paths(json!({"operands": ["<path>...", "of=<output>"]}), "/operands/1", "nothing is read here")]
#[case::other_name(json!({"names": ["thing", "{version}thing"]}), "/names/1", "{version}")]
#[case::environment(json!({"environment": ["VIRTUAL_ENV"]}), "/environment/0", "its-folder")]
#[case::downloads(json!({"downloads": "sometimes"}), "/downloads", "")]
fn s06_166_a_command_model_in_no_notation_is_refused(#[case] model: Value, #[case] at: &str, #[case] says: &str) {
    let p = Load::new();
    p.pack(&Pack::new("t").command("mytool", model));

    let issue = p.assert_refused_at("commands/mytool.yaml", at);

    assert!(issue["message"].as_str().unwrap_or_default().contains(says), "{issue:#}");
}
#[rstest]
#[case::operation(json!({"test_install": "uv/nope"}), "/test_install", "uv has no operation nope: it has ")]
#[case::argument(json!({"test_install": "check-jsonschema/schema"}), "/test_install", "takes")]
#[case::tool(json!({"test_install": "nope/install"}), "/test_install", "nope")]
#[case::kept_by(json!({"environment": {"folder": "x", "find": [{"run": ["where"], "kept_by": ["{config}/x.toml"]}]}}),
                "/environment/find/0/kept_by/0", "only {config_dir} can stand here")]
fn s03_an_ecosystem_that_names_what_is_not_there_is_refused(
    #[case] ecosystem: Value,
    #[case] at: &str,
    #[case] says: &str,
) {
    let p = Load::new();
    p.pack(&Pack::new("t").ecosystem(json!({"ecosystems": {"acmeeco": ecosystem}})));

    let issue = p.assert_refused_at("t/ecosystem.yaml", &format!("/ecosystems/acmeeco{at}"));

    assert!(issue["message"].as_str().unwrap_or_default().contains(says), "{issue:#}");
}
#[test]
fn s06_9_b_two_command_models_answering_to_one_alias_are_refused() {
    // the bundled `fly` answers to `flyctl` too
    let p = Load::new();
    p.pack(&Pack::new("t").command("airfly", json!({"names": ["af", "flyctl"]})));

    let issue = p.assert_refused_at("t/commands/airfly.yaml", "/names/1");
    let said = issue["message"].as_str().unwrap_or_default();
    assert!(said.contains("airfly") && said.contains("fly") && said.contains("flyctl"), "{said}");
}
#[test]
fn s06_151_a_provider_that_is_the_tool_itself_or_leads_back_to_it_is_refused() {
    let value = |from: &str| json!({"v": {"run": format!("{from}/lint")}});
    let own = Load::new();
    let mut gg_own = gg();
    gg_own["values"] = value("gg");
    own.pack(&Pack::new("t").tool("gg", gg_own));
    own.assert_refused("tools/gg.yaml", "invalid tool: gg leads back to itself: gg takes v from gg");

    let cycle = Load::new();
    let (mut one, mut two) = (gg(), gg());
    one["values"] = value("hh");
    two["values"] = value("gg");
    cycle.pack(&Pack::new("t").tool("gg", one).tool("hh", two));
    cycle.assert_refused(
        "tools/gg.yaml",
        "invalid tool: gg leads back to itself: gg takes v from hh, hh takes v from gg",
    );
}
#[test]
fn s06_18_b_a_launcher_that_leads_back_to_the_tool_it_launches_is_refused() {
    // hh, a project tool of acmeeco, is launched by gg, and gg's value comes from hh: resolving hh
    // resolves gg, which runs hh
    let p = Load::new();
    let mut launcher = gg();
    launcher["values"] = json!({"v": {"run": "hh/lint"}});
    let mut launched = gg();
    launched["source"] = json!(["project"]);
    launched["package"] = json!("acmeeco:hh");
    p.pack(&Pack::new("t").tool("gg", launcher).tool("hh", launched).ecosystem(json!({
        "ecosystems": {"acmeeco": {"manager": "acme.pm"}},
        "facts": {"acme.pm": "acmepm"},
        "managers": {"acmepm": {
            "ecosystem": "acmeeco", "says": "Use acmepm.", "environment": {"launch": ["gg", "run", "{program}"]},
        }},
    })));

    p.assert_refused(
        "tools/gg.yaml",
        "invalid tool: gg leads back to itself: gg takes v from hh, hh is launched (acmeeco acmepm) by gg",
    );
    // it is one mistake
    assert_eq!(p.load_errors().len(), 1, "{:#?}", p.load_errors());
}
#[test]
fn s06_148_an_operation_that_formats_its_standard_input_takes_a_file() {
    let p = Load::new();
    let mut tool = gg();
    tool["operations"]["lint"]["formats"] = json!("stdin");
    p.pack(&Pack::new("t").tool("gg", tool));

    p.assert_refused(
        "tools/gg.yaml",
        "an operation that formats what it reads on its standard input takes one file (`{file}`)",
    );
}

// ----- 06: versions -----

#[test]
fn s06_33_a_change_without_its_changelog_or_an_operation_without_words_is_refused() {
    let unsaid = Load::new();
    let mut tool = released("1.0.0", json!({"1.0.0": LINT_TODO, "2.0.0": LINT_TODO}));
    tool["releases"]["sources"] = json!({"1.0.0": "a"});
    unsaid.pack(&Pack::new("t").tool("gg", tool));
    let missing = Load::new();
    let mut tool = gg();
    tool["operations"]["other"] = json!({});
    missing.pack(&Pack::new("t").tool("gg", tool));

    unsaid.assert_refused_at("tools/gg.yaml", "/operations/lint/args/2.0.0");
    missing.assert_refused_at("tools/gg.yaml", "/operations/other");
}
#[test]
fn s06_38_a_an_undeclared_placeholder_or_words_that_take_other_things_on_another_release_are_refused() {
    let unknown = Load::new();
    let mut tool = gg();
    tool["operations"]["lint"]["args"] = json!(["grep", "{bogus}", "{files}"]);
    unknown.pack(&Pack::new("t").tool("gg", tool));
    let without = Load::new();
    let tool = released("1.0.0", json!({"1.0.0": LINT_TODO, "2.0.0": ["grep", "-e", "TODO"]}));
    without.pack(&Pack::new("t").tool("gg", tool));

    unknown.assert_refused("tools/gg.yaml", "{bogus}");
    without.assert_refused("tools/gg.yaml", "lint does not take from a call what it takes on its other releases");
}
/// What a tool file's texts name is known at load: a placeholder of the place it is written in, a field its findings
/// are read with, a data entry, an operation of the tool.
#[rstest]
#[case("/operations/lint/args/0", "x{args}", "/operations/lint/args/0", "{args}")]
#[case("/operations/lint/not_ready", json!([{"matches": "^no network", "says": "gg said {whyy}"}]),
       "/operations/lint/not_ready/0/says", "{whyy}")]
#[case("/operations/lint/findings/says", "{what}", "/operations/lint/findings", "what")]
#[case("/operations/lint/findings/same_as", json!(["resource"]), "/operations/lint/findings", "resource")]
#[case("/operations/lint/findings", json!({"data": "no-such"}), "/operations/lint/findings/data", "no-such")]
#[case("/operations/lint/findings", json!({"data": "config-formats"}), "/operations/lint/findings/data",
       "config-formats is no reader of findings")]
#[case("/operations/lint/findings", json!({"data": "sarif", "same_as": ["resource"]}), "/operations/lint/findings", "resource")]
#[case("/operations/lint/findings", json!({"json": "*", "fields": {"level": "rules[id={code}].level"}}),
       "/operations/lint/findings/fields/level", "`{code}` is the field `code`")]
#[case("/operations/lint/findings/json", "*", "/operations/lint/findings", "`fields` what they hold")]
#[case("/values/v", json!({"run": ["gg"], "kept_by": ["{nope}/*.pth"]}), "/values/v/kept_by/0", "{nope}")]
#[case("/values/v", json!({"run": "gitleaks/nope"}), "/values/v/run", "gitleaks has no operation nope: it has ")]
#[case("/values/v", json!({"run": ["gg"], "kept_by": ["{environment.package}/*.pth"]}), "/values/v/kept_by/0",
       "only {environment.interpreter}, {environment.packages}, {environment.version}, {v} can stand here")]
#[case(
    "/operations/lint/args/1",
    "{environment.interpeter}",
    "/operations/lint/args/1",
    "{environment.interpeter} is no placeholder here: only {1}, {args}, {file}, {files}, {base}, {scratch}, "
)]
#[case(
    "/operations/lint/args/1",
    "{environment.interpeter:--python}",
    "/operations/lint/args/1",
    "environment.interpeter"
)]
#[case("/audit", "nope", "/audit", "nope")]
#[case("/operations/lint/program", "nope", "/operations/lint/program", "nope is none of the tool's `programs`")]
#[case("/programs", json!(["git", "./gg"]), "/programs", "`source` names no `project`")]
#[case("/programs", json!([""]), "/programs/0", "is no program")]
#[case("/programs", json!(["git", "bin/gg"]), "/programs/1", "`./gradlew`")]
#[case("/programs", json!(["./"]), "/programs/0", "is no program")]
#[case("/operations/lint/in_each", "/", "/operations/lint/in_each", "`app/`")]
#[case("/operations/lint/in_each", "./app/", "/operations/lint/in_each", "`app/`")]
#[case("/operations/lint/in_each", "../app/", "/operations/lint/in_each", "`app/`")]
#[case("/operations/lint/in_each", "/app/", "/operations/lint/in_each", "`app/`")]
#[case("/operations/lint/findings/exits", json!({"ok": [0, 1], "found": [1]}), "/operations/lint/findings/exits/found",
       "1 is in `ok` too")]
#[case(
    "/operations/lint/findings/report",
    "{scratch}/a.json",
    "/operations/lint/findings/report",
    "a name alone is in `{scratch}`"
)]
#[case("/audit", json!({"op": "nope"}), "/audit/op", "nope")]
#[case("/config", json!({"files": ["gg.toml"], "shown_by": "nope"}), "/config/shown_by", "nope")]
#[case("/config", json!({"files": ["gg.toml"], "extends": "extend", "on_when": "error",
                         "codes": [{"matches": "^(?P<rule>.+)$", "on_at": ["rules.{name}"]}]}),
       "/config/codes/0/on_at/0", "{name}")]
#[case("/operations/lint/findings/unreadable", json!({"kind": "parse"}), "/operations/lint/findings", "kind")]
#[case("/operations/lint/findings/lines/0", "^(?<file>.+)$", "/operations/lint/findings", "file")]
#[case("/operations/lint/findings/lines/0", "(", "/operations/lint/findings/lines/0", "does not compile")]
fn s06_38_b_a_name_a_tool_file_s_text_cannot_give_is_refused_where_it_is_written(
    #[case] at: &str,
    #[case] value: impl Into<Value>,
    #[case] pointer: &str,
    #[case] says: &str,
) {
    let p = Load::new();
    let mut tool = gg();
    let (parent, key) = at.rsplit_once('/').expect("a pointer");
    if parent == "/values" {
        tool["values"] = json!({});
    }
    match tool.pointer_mut(parent).expect("the parent") {
        Value::Array(items) => items[key.parse::<usize>().expect("an index")] = value.into(),
        object => object[key] = value.into(),
    }
    p.pack(&Pack::new("t").tool("gg", tool));

    let issue = p.assert_refused_at("tools/gg.yaml", pointer);
    assert!(issue["message"].as_str().is_some_and(|m| m.contains(says)), "{issue}");
}
#[test]
fn s06_169_c_a_data_file_that_is_no_reader_says_so_where_it_is_wrong() {
    let p = Load::new();
    let mut tool = gg();
    tool["operations"]["lint"]["findings"] = json!({"data": "scan"});
    let scan = |reader: Value| Pack::new("t").tool("gg", tool.clone()).data("scan", reader);
    p.pack(&scan(json!({"json": "results.*", "fields": {"path": "file"}, "leves": {}})));
    let issue = p.assert_refused_at("t/data/scan.yaml", "/leves");
    assert!(issue["message"].as_str().is_some_and(|m| m.contains("leves")), "{issue}");

    // one that no bundled tool names is there for a project's
    let p = Load::new();
    p.pack(&Pack::new("t").data("scan", json!({"json": "results.*", "fields": {"path": "file"}}))).assert_loads();
}
#[test]
fn s06_40_a_call_with_fewer_arguments_than_its_placeholders_is_refused() {
    let p = Load::new();
    let mut tool = gg();
    tool["operations"]["lint"]["args"] = json!(["grep", "--no-index", "-n", "-e", "{1}", "--", "{files}"]);
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "lint")));

    p.assert_refused_at("rules/no-todo.yaml", "");
}
#[test]
fn s06_83_new_file_without_only_new_is_refused() {
    let p = Load::new();
    let mut rule = run_rule("gg", "lint");
    rule["enforce"][0]["new_file"] = json!("advice");
    p.pack(&Pack::new("t").tool("gg", gg()).rule("no-todo", rule));

    p.assert_refused("rules/no-todo.yaml", "only_new");
}
#[test]
fn s06_41_a_call_of_an_undeclared_operation_is_refused() {
    let p = Load::new();
    p.pack(&Pack::new("t").tool("gg", gg()).rule("no-todo", run_rule("gg", "nope")));

    p.assert_refused("rules/no-todo.yaml", "invalid rule: gg has no operation nope");
}

// ----- 02, 04: compiled texts -----
//
// Every text of an enforcement or of a condition is read once, at load, over the placeholders of its place: an unknown
// one, a pattern that does not compile or a reference to nothing is refused at its field.

/// A rule of one enforcement, beside a data `acme-data` with one record.
fn refused(enforcement: Value, pointer: &str, says: &str) {
    let p = Load::new();
    let rule = json!({
        "description": "Texts.",
        "enforce": [enforcement],
        "tests": {"match": [{"files": {"a.txt": "MARK\n"}}]},
    });
    p.pack(&Pack::new("acme").rule("texts", rule).data("acme-data", json!({"a": {"kind": "x", "none": null}})));
    let issue = p.assert_refused_at("acme/rules/texts.yaml", format!("/enforce/0/{pointer}").trim_end_matches('/'));
    assert!(issue["message"].as_str().is_some_and(|m| m.contains(says)), "{says:?} is not said: {issue:#}");
}

#[rstest]
#[case::no_pattern("grep", json!({"grep": "a("}), "does not compile")]
#[case::unknown_table("table", json!({"grep": "{key}", "table": "acme-none"}), "acme-none")]
#[case::unknown_field_of_the_pattern("grep", json!({"grep": "{colour}", "table": "acme-data"}), "colour")]
#[case::unknown_field("says", json!({"grep": "{key}", "table": "acme-data", "says": "{colour}"}), "colour")]
#[case::field_of_no_row("says", json!({"grep": "MARK", "table": "acme-data", "says": "{kind}"}), "names no field")]
#[case::rows_for_nothing("rows", json!({"grep": "MARK", "table": "acme-data", "rows": {"kind": "x"}}), "{key}")]
#[case::unknown_group("says", json!({"grep": "(M)ARK", "says": "{2}"}), "{2}")]
#[case::unless_group("unless_key", json!({"grep": "(M)ARK", "table": "acme-data", "unless_key": 2}), "group 2")]
#[case::a_match_of_a_count("says", json!({"grep": "(M)ARK", "mode": "no-increase", "says": "{1}"}), "counted")]
fn s04_37_a_a_grep(#[case] field: &str, #[case] entry: Value, #[case] says: &str) {
    refused(entry, field, says);
}

#[rstest]
#[case::rows_without_a_table(json!({"grep": "MARK", "rows": {"kind": "x"}}))]
#[case::unless_key_without_a_table(json!({"grep": "(M)ARK", "unless_key": 1}))]
#[case::after_without_records(json!({"grep": "MARK", "after": "x"}))]
#[case::installs_without_records(json!({"installs": "any"}))]
#[case::two(json!({"grep": "MARK", "installs": "any", "records": "dockerfile"}))]
fn s04_37_b_what_a_grep_s_fields_need(#[case] entry: Value) {
    refused(entry, "", "");
}

#[test]
fn s04_40_only_an_unlocked_install_has_a_form_that_is_locked() {
    let entry = json!({"installs": "packages", "records": "dockerfile", "says": "{command}: {locked}"});
    refused(entry, "says", "{locked}");
}

#[rstest]
#[case::near_a_name("cat {filez}", "{filez}")]
#[case::near_a_prefix("cat {rol:sources}", "{rol:sources}")]
#[case::escape("cat {filez}", "\\{filez} writes it")]
#[case::role("cat {role:no-such-role}", "no-such-role")]
#[case::fact("echo {fact:no.such-fact}", "no.such-fact")]
#[case::no_operation("{op:ruff}", "{op:ruff}")]
#[case::operation("{op:ruff/no-such-op}", "no-such-op")]
fn s04_73_a_shell_command(#[case] shell: &str, #[case] says: &str) {
    refused(json!({"shell": shell, "phase": "lint"}), "shell", says);
}

/// The braces of a shell and of the programs it runs are its own.
#[test]
fn s04_73_a_shells_braces_are_text() {
    for shell in [
        "awk '{print}' {files}",
        "jq '{name,version}' {files}",
        "jq '{name}' {files}",
        "jq -c '.[]|{name}' {files}",
        "cat {a,b}.txt",
        "git rev-parse HEAD^{commit}",
        "curl -w '%{http_code}' x",
        "echo \\{filez}",
    ] {
        let p = Load::new();
        p.pack(&Pack::new("acme").rule(
            "texts",
            json!({
                "description": "Texts.",
                "enforce": [{"shell": shell, "phase": "lint"}],
                "tests": {"match": [{"files": {"a.txt": "MARK\n"}}]},
            }),
        ));
        p.assert_loads();
    }
}

/// What a message can say is what its check gives for each finding it makes (04.60).
#[rstest]
#[case::once(json!({"needs": [{"files": "b"}], "says": "{files} {file}"}), "{file} is no placeholder here: said once for all files, only {files} can stand here")]
#[case::unknown(json!({"forbidden": true, "says": "{was}"}), "{was} is no placeholder here: only {file}; or {files} can stand here")]
#[case::group(json!({"needs": [{"files": "b"}], "nearest": {"files": "a.json"}, "says": "{dir} {what}"}), "{what} is no placeholder here: said once for each {dir}, only {dir} can stand here")]
#[case::no_group(json!({"forbidden": true, "says": "{groups}"}), "only {files} can stand here")]
#[case::beside(json!({"beside": {"first": ["b"]}, "says": "{missing}"}), "only {file}, {beside} can stand here")]
#[case::what(json!({"forbidden": true, "says": "{what}"}), "only {file} can stand here")]
#[case::fact(json!({"forbidden": true, "says": "{managers[no.such-fact].exec}"}), "no.such-fact")]
#[case::no_manager_fact(json!({"forbidden": true, "says": "{managers[js.library].exec}"}), "js.library is not the manager fact")]
#[case::data(json!({"forbidden": true, "says": "{no-data[js.pm].exec}"}), "no-data")]
#[case::manager_key(json!({"forbidden": true, "says": "{managers[js.pm].no-key}"}), "no-key")]
fn s04_60_what_a_message_of_files_says(#[case] entry: Value, #[case] says: &str) {
    refused(entry, "says", says);
}

/// What would find nothing, silently, is refused where it is written.
#[rstest]
#[case::two_checks("", json!({"forbidden": true, "needs": [{"files": "b"}]}), "one of")]
#[case::no_file("files", json!({"files": []}), "04.7")]
#[case::only_excluded("files", json!({"files": ["!a"]}), "04.7")]
#[case::which_glob("files/1", json!({"files": ["a", "[z-a]"]}), "[z-a]")]
#[case::which_glob_of_a_role("files/0", json!({"files": ["@tests/[z-a]"]}), "[z-a]")]
#[case::no_role("files/1", json!({"files": ["a", "@nope/x"]}), "no role nope")]
#[case::ignore_of_nothing("ignore", json!({"ignore": ["comments"]}), "change: modified")]
#[case::ignore_of_created("ignore", json!({"change": "created", "ignore": ["comments"]}), "change: modified")]
#[case::ignored_pattern("ignore/1", json!({"change": "modified", "ignore": ["comments", "re:("]}), "")]
#[case::not_nothing("not", json!({"not": {}}), "`content` or a `key`")]
#[case::matches_without_key("matches", json!({"matches": "x"}), "key")]
#[case::no_format("files", json!({"files": "a.zzz", "key": "a"}), "a.zzz has no format")]
#[case::nearest_of_no_format("nearest/files", json!({"nearest": {"files": "a.zzz", "key": "a"}}), "a.zzz has no format")]
#[case::nearest("nearest/files", json!({"nearest": {"files": "*.toml"}}), "*.toml")]
#[case::beside_a_pattern("forbidden/beside/first/1", json!({"forbidden": {"beside": {"first": ["b", "@role"]}}}), "@role")]
#[case::beside_hole("beside/first/0", json!({"beside": {"first": ["{modul}"]}}), "{modul}")]
#[case::beside_group("beside/first/0", json!({"beside": {"first": [{"replace": ["(a)", "$2"]}]}}), "2")]
#[case::beside_nothing("beside/first", json!({"beside": {"first": []}}), "less than 1 item")]
#[case::every_of_nothing("beside", json!({"beside": {"every": ["b"]}}), "every asks nothing by itself")]
#[case::mention_of_nothing("beside", json!({"beside": {"first": ["b"], "mention": "{stem}"}}), "names")]
#[case::names_nothing("beside/names", json!({"beside": {"first": ["b"], "names": [{"keep": "x"}]}}), "take no name")]
#[case::names_nothing_second("beside/names/first/1", json!({"beside": {"first": ["b"], "names": {"first": [[{"capture": "(x)"}], [{"keep": "x"}]]}}}), "take no name")]
#[case::group_dir("needs/0/files/0", json!({"needs": [{"files": ["{dir}/b"]}]}), "{dir}")]
#[case::need_of_no_file("needs/0", json!({"needs": [{"content": "x"}]}), "names its files")]
fn s04_65_files_that_match_nothing(#[case] at: &str, #[case] mut entry: Value, #[case] says: &str) {
    if ["needs", "beside", "forbidden"].iter().all(|check| entry.get(check).is_none()) {
        entry["forbidden"] = json!(true);
    }
    refused(entry, at, says);
}

/// 04.65: all that is refused in an entry is said at once.
#[test]
fn s04_65_b_every_refusal_of_an_entry_is_said() {
    let entry = json!({"files": ["[z-a]", "@nope"], "content": "(", "needs": [{"files": "[y-b]"}], "says": "{what}"});
    let p = Load::new();
    p.pack(&Pack::new("acme").rule("many", files_rule("Many.", entry)));
    for at in ["files/0", "files/1", "content", "needs/0/files/0", "says"] {
        p.assert_refused_at("acme/rules/many.yaml", &format!("/enforce/0/{at}"));
    }
}

#[rstest]
#[case::never_and_must(json!({"never": "add", "must": "be_set"}), "", "one of them")]
#[case::neither(json!({}), "", "one of them")]
#[case::unknown_word(json!({"must": "be_set", "says": "{valeu}"}), "says", "{valeu}")]
#[case::word_of_another_test(json!({"must": "be_set", "says": "{range}"}), "says", "{range}")]
#[case::entry_of_a_value(json!({"never": "change", "says": "{entry.name}"}), "says", "{entry.name}")]
#[case::more_wildcards(json!({"key": "a.*", "never": "change", "says": "{2}"}), "says", "{2}")]
#[case::no_duration(json!({"must": {"at_least": "3 moons"}, "missing": "allowed"}), "must/at_least", "3 moons")]
#[case::under_a_second(json!({"must": {"at_least": "500ms"}, "numbers_are": "days", "missing": "allowed"}), "must/at_least", "500ms")]
#[case::unit_of_a_version(json!({"must": {"at_least": "0.9.17"}, "numbers_are": "days", "missing": "allowed"}), "numbers_are", "numbers_are says nothing")]
#[case::missing_unsaid(json!({"must": {"matches": "x"}}), "", "missing says whether")]
#[case::missing_of_be_set(json!({"must": "be_set", "missing": "reported"}), "missing", "missing says nothing")]
#[case::missing_of_a_never(json!({"never": "add", "missing": "allowed"}), "missing", "missing says nothing")]
#[case::missing_of_a_comparison(json!({"must": {"same_major_as": ["b"]}, "missing": "reported"}), "missing", "missing: allowed")]
#[case::no_levels(json!({"never": "lower"}), "", "needs levels")]
#[case::levels_of_another(json!({"never": "change", "levels": ["a", "b"]}), "levels", "levels says nothing")]
#[case::level_twice(json!({"never": "lower", "levels": ["off", ["on", "off"]]}), "levels", "off twice")]
#[case::entries_of_a_value(json!({"never": "change", "entries": "words"}), "entries", "entries says nothing")]
#[case::only_of_a_value(json!({"never": "change", "only": "re:x"}), "only", "only says nothing")]
#[case::value_at_of_a_must(json!({"must": "be_set", "value_at": "x"}), "value_at", "value_at says nothing")]
#[case::matches_without_only(json!({"never": "add", "entries": "matches"}), "entries", "matches stands alone")]
#[case::only_a_word(json!({"never": "add", "only": "x"}), "only", "re:.")]
#[case::matches_with_a_cut(json!({"never": "add", "entries": ["words", "matches"], "only": "re:x"}), "entries", "matches stands alone")]
#[case::no_selection(json!({"never": "add", "only": "selected"}), "only", "selected_by")]
#[case::listed_in_of_another(json!({"must": "be_set", "listed_in": {"files": "b.toml", "key": "b"}}), "listed_in", "listed_in says nothing")]
#[case::listed_in_without_a_name(json!({"must": {"matches": "x"}, "missing": "allowed", "listed_in": {"files": "b.toml", "key": "b"}}), "listed_in", "wildcard")]
#[case::other_format(json!({"must": {"be_in_range_of": {"files": "b.zzz", "key": "b"}}, "missing": "allowed"}), "must/be_in_range_of/files", "b.zzz")]
fn s04_49_a_check_of_settings(#[case] check: Value, #[case] field: &str, #[case] says: &str) {
    let mut whole = json!({"key": "a", "says": "x"});
    for (field, value) in check.as_object().into_iter().flatten() {
        whole[field] = value.clone();
    }
    let at = format!("check/0/{field}");
    refused(json!({"files": ["a.toml"], "check": [whole]}), at.trim_end_matches('/'), says);
}

#[rstest]
#[case::no_file("", json!({}), "write files, or settings")]
#[case::whole_files("settings", json!({"settings": ["a.toml"]}), "name them in files")]
#[case::both("settings", json!({"files": "a.toml", "settings": "ruff"}), "not both")]
#[case::first_of_a_pattern("settings/first", json!({"settings": {"first": ["a.toml", "*.toml"]}}), "*.toml")]
#[case::unknown_tool("settings", json!({"settings": "nope"}), "nope")]
#[case::no_format("files", json!({"files": "a.zzz"}), "config-formats")]
#[case::no_format_of_a_table("settings/0", json!({"settings": [{"files": "a.zzz", "key": "a"}]}), "config-formats")]
#[case::missing_file_of_a_must("missing_file", json!({"files": "a.toml", "missing_file": "empty"}), "goes with never")]
#[case::no_setup_action("new_file/setup", json!({"files": "a.toml", "new_file": {"setup": "acme/cfg"}}), "does not match")]
#[case::says_of_nothing("says", json!({"files": "a.toml", "says": "y"}), "nothing says this one")]
fn s04_50_a_settings_files(#[case] at: &str, #[case] mut settings: Value, #[case] says: &str) {
    settings["check"] = json!([{"key": "a", "must": "be_set", "says": "x"}]);
    refused(settings, at, says);
}

/// `/x/` is no regular expression of a key path: it is a name, and `"re:x"` the expression.
#[test]
fn s04_49_b_a_regex_of_a_key_is_written_in_quotes() {
    let check = |key: &str| json!({"files": ["a.toml"], "check": [{"key": key, "never": "change", "says": "{1}"}]});
    refused(check("a.re:x"), "check/0/key", "re:");
    refused(check("a./x/"), "check/0/says", "{1}");
}

#[test]
fn s04_52_only_selected_asks_of_a_tool_whose_file_says_what_selects_a_code() {
    let check = json!([{"key": "rules.*", "never": "remove", "only": "selected", "says": "x"}]);
    refused(json!({"settings": "ty", "check": check}), "check/0/only", "selected_by");
}

#[rstest]
#[case::two_ends(json!({"from": "a", "through": "b", "until": "c"}), "")]
#[case::balance(json!({"from": "a", "balance": "(x)"}), "(x)")]
fn s04_57_a_part(#[case] part: Value, #[case] says: &str) {
    refused(json!({"change": "modified", "ignore": [part], "forbidden": true}), "ignore", says);
}

#[rstest]
#[case::given_files(json!({"in_each": "go.mod", "args": ["x", "{files}"]}), "is given no files")]
#[case::beside_reads(json!({"in_each": "go.mod", "reads": ["*.go"]}), "is given no files")]
fn s06_168_an_operation_in_each_project(#[case] operation: Value, #[case] says: &str) {
    let mut tool = gg();
    tool["operations"]["out"] = merge(json!({"args": ["x"]}), operation);
    let p = Load::new();
    p.pack(&Pack::new("t").tool("gg", tool));
    let issue = p.assert_refused_at("tools/gg.yaml", "/operations/out/in_each");
    assert!(issue["message"].as_str().is_some_and(|m| m.contains(says)), "{says:?} is not said: {issue:#}");
}

/// Code data and engine data hold patterns and structural rules too: each is compiled with its file.
#[rstest]
#[case::code_pattern("docker", json!({"nonroot_images": "("}), "/nonroot_images")]
#[case::test_block("test-blocks", json!({"python": {"test": {"rule": {"kind": "no_such_kind"}}}}), "/python/test/rule")]
fn s02_38_a_data_file(#[case] name: &str, #[case] data: Value, #[case] pointer: &str) {
    let p = Load::new();
    p.items(Pack::new("").data(name, data));
    p.assert_refused_at(&format!("data/{name}.yaml"), pointer);
}

#[rstest]
#[case::what("what", json!("in {file}"), "/actions/0/what", "{file}")]
#[case::failed("failed", json!("{why}"), "/actions/0/failed", "{why}")]
#[case::lines("lines", json!({"file": "{dir}.gitignore", "add": "x"}), "/actions/0/lines/file", "`each`")]
#[case::added("lines", json!({"file": ".gitignore", "add": ["*.{js,ts}", "{dir}x"]}), "/actions/0/lines/add", "{dir}")]
fn s05_67_a_setups_text(#[case] field: &str, #[case] value: Value, #[case] pointer: &str, #[case] says: &str) {
    let mut action = json!({"lines": {"file": ".gitignore", "add": "x"}, "what": "ignore x"});
    action[field] = value;
    let p = Load::new();
    p.items(Pack::new("").setup("acme", json!({"label": "Acme", "actions": [action]})));
    let issue = p.assert_refused_at("setups/acme/setup.yaml", pointer);
    assert!(issue["message"].as_str().is_some_and(|m| m.contains(says)), "{says:?} is not said: {issue:#}");
}

/// One action of a setup, its `what` given.
#[rstest]
#[case::nothing(json!({}), "", "one of these is written here: set, lines")]
#[case::two_things(json!({"delete": "a.txt", "run": "uv/lock"}), "", "run and delete are written here: only one of")]
#[case::two_files(json!({"set": {"a.toml": {"a": 1}, "b.toml": {"a": 1}}}), "/set", "more than 1 property")]
#[case::no_value(json!({"set": {"a.toml": {}}}), "/set/a.toml", "no value")]
#[case::no_format(json!({"set": {"a.acme": {"a": 1}}}), "/set/a.acme", "a.acme has no format")]
#[case::each_elsewhere(json!({"set": {"a.toml": {"a.*.b": 1}}}), "/set/a.toml/a.*.b", "a list at the top of a YAML file")]
#[case::each_deeper(json!({"set": {"a.yaml": {"a.b.*.c": 1}}}), "/set/a.yaml/a.b.*.c", "a list at the top of a YAML file")]
#[case::several_keys(json!({"set": {"a.yaml": {"a.{b,c}": 1}}}), "/set/a.yaml/a.{b,c}", "names more than one key")]
#[case::whole_file(json!({"set": {"a.yaml": {".": 1}}}), "/set/a.yaml/.", "names no key")]
#[case::ini_no_section(json!({"set": {"a.ini": {"a": 1}}}), "/set/a.ini/a", "`<section>.<key>`")]
#[case::line_in_a_section(json!({"set": {".npmrc": {"a.b": 1}}}), "/set/.npmrc/a.b", "one key")]
#[case::toml_null(json!({"set": {"a.toml": {"a": null}}}), "/set/a.toml/a", "TOML has no null")]
#[case::ini_list(json!({"set": {"a.ini": {"a.b": [1]}}}), "/set/a.ini/a.b", "not lists or maps")]
#[case::lines_nothing(json!({"lines": {"file": "a", "add": []}}), "/lines/add", "is empty")]
#[case::lines_no_role(json!({"lines": {"file": "a", "add": "x", "each": "@no-such-role"}}), "/lines/each", "no role no-such-role")]
#[case::lines_no_glob(json!({"lines": {"file": "a", "add": "x", "each": "[a"}}), "/lines/each", "[a")]
#[case::lines_not_empty(json!({"lines": {"file": "a", "add": "x", "not": {}}}), "/lines/not", "`content`")]
#[case::add_no_tool(json!({"add": "no-such-tool"}), "/add", "no-such-tool")]
#[case::add_elsewhere(json!({"add": "npm:left-pad"}), "/add", "no package of pypi")]
#[case::add_no_versions(json!({"add": "pypi:attrs newest"}), "/add", "does not parse")]
#[case::create_no_text(json!({"create": "a.txt"}), "/create", "no a.txt beside setup.yaml")]
#[case::run_no_operation(json!({"run": "uv/no-such-op"}), "/run", "uv has no operation no-such-op")]
#[case::run_no_code(json!({"run": "forge/no-such-code"}), "/run", "no setup-action code entry no-such-code")]
#[case::with_a_tool(json!({"run": "uv/lock", "with": 1}), "/with", "`forge/<name>`")]
fn s05_110_a_setup_action_that_cannot_be_read(#[case] mut action: Value, #[case] at: &str, #[case] says: &str) {
    action["what"] = json!("do it");
    let p = Load::new();
    let setup = json!({"label": "Acme", "adds_to": {"pypi": "dev"}, "actions": [action]});
    p.items(Pack::new("").setup("acme", setup));
    let issue = p.assert_refused_at("setups/acme/setup.yaml", &format!("/actions/0{at}"));
    assert!(issue["message"].as_str().is_some_and(|m| m.contains(says)), "{says:?} is not said: {issue:#}");
}

#[test]
fn s05_84_a_setup_adds_to_the_dependencies_of_one_ecosystem() {
    let p = Load::new();
    let action = json!({"add": "ruff", "what": "add ruff"});
    let setup = json!({"label": "Acme", "adds_to": {"pypi": "dev", "npm": "dev"}, "actions": [action]});
    p.items(Pack::new("").setup("acme", setup));
    p.assert_refused_at("setups/acme/setup.yaml", "/adds_to");
}

#[test]
fn s04_54_a_settings_rule_names_a_setup_action_that_sets_values() {
    let p = Load::new();
    let setup = json!({"label": "Acme", "actions": [{"id": "lock", "run": "uv/lock", "what": "lock"}]});
    let enforcement = json!({
        "files": ["a.toml"],
        "new_file": {"setup": "acme/lock#lock"},
        "check": [{"key": "a", "must": "be_set", "says": "set a"}],
    });
    let rule = json!({
        "description": "a is set.",
        "enforce": [enforcement],
        "tests": {"match": [{"files": {"a.toml": "b = 1\n"}}]},
    });
    p.pack(&Pack::new("acme").setup("lock", setup).rule("set", rule));
    p.assert_refused_at(".forge/packs/acme/rules/set.yaml", "/enforce/0/new_file/setup");
}

#[rstest]
#[case::an_unknown_hole(json!({"hooks.forge": "run: {chek}"}))]
#[case::no_entry(json!({}))]
#[case::two_places(json!({"hooks.a": "x", "hooks.b": "y"}))]
#[case::no_key(json!({"+": "run: {check}"}))]
#[case::several_keys(json!({"hooks.*": "run: {check}"}))]
#[case::another_word(json!("bash"))]
fn s03_60_a_hook_managers_block(#[case] block: Value) {
    let p = Load::new();
    p.items(Pack::new("").data("hook-managers", json!({"acme": {"rank": 1, "files": [".acme"], "block": block}})));
    p.assert_refused_at("data/hook-managers.yaml", "/acme");
}
