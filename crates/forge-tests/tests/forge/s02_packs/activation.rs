//! 02.1–02.19, 02.69: sources and identity, nesting and activation, levels.

use forge_tests::{Pack, Project, json};

use forge_tests::fixtures::*;

// ----- Sources and identity -----

#[test]
fn s02_1_bundled_and_project_packs_load_together() {
    let p = Project::new();
    p.pack(&marked("acme"));
    // the bundled `code` pack has no condition: its debug-tag rule holds everywhere
    p.file("notes.txt", "MARK\n").file("app.py", "print(\"[DEBUG-a4f2] total\")\n");

    let run = p.check();

    assert_eq!(run.finding_paths("acme/marker"), ["notes.txt"]);
    assert_eq!(run.finding_paths("code/no-debug-tags-left"), ["app.py"]);
}

#[test]
fn s02_2_a_packs_id_is_its_directory_path() {
    let p = Project::new();
    p.pack(&Pack::new("acme").child(marked("api")));
    p.file("notes.txt", "MARK\n");
    p.check().has_finding_at("acme/api/marker", "notes.txt");

    let q = Project::new();
    q.pack(&Pack::new("acme").field("id", json!("other")));
    q.assert_refused_at(".forge/packs/acme/pack.yaml", "/id");
}

#[test]
fn s02_3_item_ids_are_pack_id_and_file_stem() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule("no-mark", marker_rule())
            .policy("no-rm", deny_policy("Recursive deletes are not run here."))
            .capability("helper", capability("A helper procedure.", "Do it this way.\n"))
            .role(ANY_FILE, any_file_role())
            .setup("ignores", ignore_setup("acme", "build/")),
    );
    p.file("notes.txt", "MARK\n");

    p.check().has_finding_at("acme/no-mark", "notes.txt");
    for id in ["acme/no-mark", "acme/no-rm", "acme/helper", "acme/ignores"] {
        p.forge(["explain", id, "--json"]).success();
    }
}

#[test]
fn s02_4_roles_tools_and_command_models_are_defined_once_per_kind() {
    let p = Project::new();
    let role = json!({"description": "Shared files.", "files": ["shared/**"]});
    p.pack(&Pack::new("one").role("shared", role.clone()));
    p.pack(&Pack::new("two").role("shared", role));
    p.assert_refused_at("roles/shared.yaml", "");

    // a role, a tool and a command model may share a stem
    let q = Project::new();
    q.pack(
        &Pack::new("acme")
            .role("thing", json!({"description": "Thing files.", "files": ["thing/**"]}))
            .tool("thing", json!({"description": "The thing tool.", "source": ["path"]}))
            .command("thing", json!({"options": {"value": ["-c"]}})),
    );
    q.assert_loads();
}

#[test]
fn s02_5_a_rule_and_a_policy_share_one_namespace() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule("guard", marker_rule())
            .policy("guard", deny_policy("Recursive deletes are not run here.")),
    );
    p.assert_refused_saying("acme/guard");
}

#[test]
fn s02_6_ids_and_stems_are_lower_kebab_case() {
    let p = Project::new();
    p.pack(&marked("Acme"));
    p.assert_refused_at("Acme", "");

    let q = Project::new();
    q.pack(&Pack::new("acme").rule("No_Mark", marker_rule()));
    q.assert_refused_at("No_Mark.yaml", "");
}

#[test]
fn s02_7_a_project_pack_cannot_take_a_bundled_packs_id() {
    let p = Project::new();
    p.pack(&Pack::new("gitlab-ci"));
    p.assert_refused_at(".forge/packs/gitlab-ci/pack.yaml", "");
}

#[test]
fn s02_69_a_pack_id_cannot_equal_an_item_id() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("uv", marker_rule()).child(Pack::new("uv")));
    p.assert_refused_saying("acme/uv");
}

#[test]
fn s02_8_project_children_of_a_bundled_pack() {
    let p = Project::new();
    // `.forge/packs/gitlab-ci/` holds no pack.yaml: `acme` is a child of the bundled gitlab-ci pack
    marked("acme").write_into(&p.path(".forge/packs/gitlab-ci"));
    p.file("notes.txt", "MARK\n");
    p.check().no_finding("gitlab-ci/acme/marker");

    p.file(".gitlab-ci.yml", "test:\n  script: [\"true\"]\n");
    p.check().has_finding_at("gitlab-ci/acme/marker", "notes.txt");
}

// ----- Nesting and activation -----

#[test]
fn s02_9_a_root_pack_is_active_where_its_condition_holds() {
    let p = Project::new();
    p.pack(&units_pack());
    p.pack(&marked("acme").when(json!({"files": ["on.flag"]})));
    unit(&p, "api");
    unit(&p, "web");
    p.file("api/on.flag", "").file("api/a.txt", "MARK\n").file("web/a.txt", "MARK\n").file("a.txt", "MARK\n");
    assert_eq!(p.check().finding_paths("acme/marker"), ["api/a.txt"]);

    // holding in the root unit makes it active in every unit
    p.file("on.flag", "");
    assert_eq!(p.check().finding_paths("acme/marker"), ["a.txt", "api/a.txt", "web/a.txt"]);
}

#[test]
fn s02_10_a_child_is_active_where_its_parent_is_and_its_condition_holds() {
    let p = Project::new();
    p.pack(&units_pack());
    p.pack(
        &Pack::new("acme")
            .when(json!({"files": ["parent.flag"]}))
            .child(marked("sub").when(json!({"files": ["child.flag"]}))),
    );
    unit(&p, "api");
    unit(&p, "web");
    p.file("api/parent.flag", "").file("api/child.flag", "").file("web/child.flag", "");
    p.file("api/a.txt", "MARK\n").file("web/a.txt", "MARK\n");

    assert_eq!(p.check().finding_paths("acme/sub/marker"), ["api/a.txt"]);
}

#[test]
fn s02_11_a_pack_without_condition_follows_its_parent() {
    let p = Project::new();
    p.pack(&units_pack());
    p.pack(&Pack::new("acme").when(json!({"files": ["on.flag"]})).child(marked("sub")));
    p.pack(&marked("everywhere"));
    unit(&p, "api");
    unit(&p, "web");
    p.file("api/on.flag", "").file("api/a.txt", "MARK\n").file("web/a.txt", "MARK\n").file("a.txt", "MARK\n");

    let run = p.check();

    assert_eq!(run.finding_paths("acme/sub/marker"), ["api/a.txt"]);
    assert_eq!(run.finding_paths("everywhere/marker"), ["a.txt", "api/a.txt", "web/a.txt"]);
}

#[test]
fn s02_12_a_child_inherits_nothing_from_its_parent() {
    let p = Project::new();
    p.pack(&units_pack());
    p.pack(&marked("acme").child(Pack::new("sub").when(json!({"files": ["sub.flag"]}))));
    unit(&p, "api");
    p.file("api/sub.flag", "").file("api/a.txt", "MARK\n").file("a.txt", "MARK\n");

    let run = p.check();

    // the parent's rule is the parent's, in the parent's units; the child holds no rule
    assert_eq!(run.finding_paths("acme/marker"), ["a.txt", "api/a.txt"]);
    assert!(run.findings().iter().all(|f| { !f["rule"].as_str().unwrap_or_default().starts_with("acme/sub/") }));
}

#[test]
fn s02_13_react_and_astro_activate_their_packs() {
    // the packs' own conditions: `typescript` needs a tsconfig.json (or the typescript dependency),
    // `typescript/react` React 19, `typescript/astro/react` Astro's React integration
    let react = Project::new();
    react.file("tsconfig.json", "{}\n");
    react.file("package.json", r#"{"name": "app", "dependencies": {"react": "^19.0.0"}}"#);
    assert!(pack_active(&react.status_json(), "typescript/react"));

    let astro = Project::new();
    astro.file("tsconfig.json", "{}\n");
    astro.file("package.json", r#"{"name": "site", "dependencies": {"astro": "^5.0.0"}}"#);
    let report = astro.status_json();
    assert!(pack_active(&report, "typescript/astro"));
    assert!(!pack_active(&report, "typescript/astro/react"));

    let both = Project::new();
    both.file("tsconfig.json", "{}\n");
    both.file(
        "package.json",
        r#"{"name": "site", "dependencies": {"astro": "^5.0.0", "@astrojs/react": "^4.0.0", "react": "^19.0.0"}}"#,
    );
    let report = both.status_json();
    for id in ["typescript/react", "typescript/astro", "typescript/astro/react"] {
        assert!(pack_active(&report, id), "{id} is not active:\n{report:#}");
    }
}

#[test]
fn s02_14_packs_atoms_order_evaluation_and_cycles_are_refused() {
    let p = Project::new();
    p.pack(&units_pack());
    p.pack(&Pack::new("base").when(json!({"files": ["on.flag"]})));
    p.pack(&marked("follower").when(json!({"packs": ["base"]})));
    unit(&p, "api");
    unit(&p, "web");
    p.file("api/on.flag", "").file("api/a.txt", "MARK\n").file("web/a.txt", "MARK\n");
    assert_eq!(p.check().finding_paths("follower/marker"), ["api/a.txt"]);

    let cycle = Project::new();
    cycle.pack(&Pack::new("one").when(json!({"packs": ["two"]})));
    cycle.pack(&Pack::new("two").when(json!({"packs": ["one"]})));
    cycle.assert_refused_at("pack.yaml", "/when");

    let itself = Project::new();
    itself.pack(&Pack::new("one").when(json!({"packs": ["one"]})));
    itself.assert_refused_at(".forge/packs/one/pack.yaml", "/when");

    let subtree = Project::new();
    subtree.pack(&Pack::new("one").when(json!({"packs": ["one/sub"]})).child(Pack::new("sub")));
    subtree.assert_refused_at(".forge/packs/one/pack.yaml", "/when");
}

#[test]
fn s02_15_mirrored_nestings_are_refused() {
    let p = Project::new();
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
fn s02_16_status_shows_why_each_pack_is_or_is_not_active() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .when(json!({"files": ["on.flag"]}))
            .child(Pack::new("sub").when(json!({"files": ["never.flag"]}))),
    );
    p.file("on.flag", "");

    let text = p.status_text();

    let active = text.lines().find(|l| l.trim_start().starts_with("acme (")).unwrap_or_else(|| panic!("{text}"));
    assert!(active.contains("on.flag"), "{active}");
    let inactive =
        text.lines().find(|l| l.trim_start().starts_with("acme/sub: not active (")).unwrap_or_else(|| panic!("{text}"));
    assert!(inactive.contains("never.flag"), "{inactive}");
}

// ----- Levels -----

#[test]
fn s02_17_a_childs_level_is_its_roots() {
    let p = Project::new();
    p.pack(&Pack::new("acme").child(Pack::new("sub").field("level", json!("project"))));
    p.assert_refused_at(".forge/packs/acme/sub/pack.yaml", "/level");

    // the child of a user-level root is a user-level pack: listed by the user level, not by the project's
    let q = Project::new();
    q.pack(&Pack::new("mine").user_level().child(Pack::new("sub")));
    let report = q.status_json();
    assert!(!pack_active(&report, "mine/sub"), "{report:#}");
}

#[test]
fn s02_18_a_user_level_pack_is_active_only_in_user_plans() {
    let p = Project::new();
    p.pack(&Pack::new("mine").user_level().when(json!({"files": ["x"]})));
    p.assert_refused_at(".forge/packs/mine/pack.yaml", "/when");

    // the bundled user-level pack `safety`
    let q = Project::new();
    assert!(!pack_active(&q.status_json(), "safety"));
    let user = q.forge(["status", "--user", "--json"]);
    user.success();
    assert!(pack_active(&user.json(), "safety"), "{user:?}");
}

#[test]
fn s02_19_a_user_level_pack_holds_no_project_kinds() {
    let rules = Project::new();
    rules.pack(&Pack::new("mine").user_level().rule("marker", marker_rule()));
    // the issue may be about the pack (its `rules/`) or the rule file: the spec names no file
    rules.assert_refused_at(".forge/packs/mine/", "");

    let norms = Project::new();
    norms.pack(&Pack::new("mine").user_level().norm("Be kind."));
    norms.assert_refused_at(".forge/packs/mine/pack.yaml", "/norms");

    let roles = Project::new();
    roles.pack(&Pack::new("mine").user_level().role("stuff", json!({"description": "Stuff.", "files": ["s/**"]})));
    roles.assert_refused_at(".forge/packs/mine/", "");

    let capability_when = Project::new();
    let mut helper = capability("A helper procedure.", "Do it this way.\n");
    helper["when"] = json!({"files": ["x"]});
    capability_when.pack(&Pack::new("mine").user_level().capability("helper", helper));
    capability_when.assert_refused_at(".forge/packs/mine/capabilities/helper.yaml", "/when");

    // a `packs` atom is the one a user-level capability may use
    let packs_atom = Project::new();
    let mut helper = capability("A helper procedure.", "Do it this way.\n");
    helper["when"] = json!({"packs": ["safety"]});
    packs_atom.pack(&Pack::new("mine").user_level().capability("helper", helper));
    packs_atom.assert_loads();
}
