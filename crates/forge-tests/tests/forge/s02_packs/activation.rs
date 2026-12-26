//! 02.1–02.16, 02.69: sources and identity, nesting and activation.

use forge_tests::{LoadIssues, Pack, Project, json};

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
            .policy("no-rm", no_rm_policy())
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
fn s02_8_project_children_of_a_bundled_pack() {
    let p = Project::new();
    // `.forge/packs/gitlab-ci/` holds no pack.yaml: `acme` is a child of the bundled gitlab-ci pack
    p.pack_in(".forge/packs/gitlab-ci", &marked("acme"));
    p.file("notes.txt", "MARK\n");
    p.check().no_finding("gitlab-ci/acme/marker");

    p.file(".gitlab-ci.yml", "test:\n  script: [\"true\"]\n");
    p.check().has_finding_at("gitlab-ci/acme/marker", "notes.txt");
}

// ----- Nesting and activation -----

/// A pack's condition; a rule's own is judged per unit in 03.3's test.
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

/// The bundled packs about a package of Go, Cargo, Bundler or Composer are active where a manifest declares it, and not
/// where its text only names it.
#[test]
fn s02_13_b_a_pack_about_a_package_is_active_where_a_manifest_declares_it() {
    let packs = [
        "go/grpc",
        "go/uber-fx",
        "go/gqlgen",
        "go/go-swagger",
        "go/charm",
        "datadog",
        "solana",
        "mcp",
        "ruby/rubocop",
        "php/laravel",
        "php/magento",
        "php/wordpress",
    ];
    let project = |files: [(&str, &str); 4]| {
        let p = Project::new();
        files.into_iter().fold(&p, |p, (path, text)| p.file(path, text));
        let status = p.status_json();
        packs.into_iter().filter(|id| pack_active(&status, id)).collect::<Vec<_>>()
    };

    let declared = project([
        (
            "go.mod",
            "module example.com/app\n\ngo 1.24\n\nrequire go.uber.org/fx v1.23.0\n\nrequire (\n\tgoogle.golang.org/grpc v1.70.0\n\tgithub.com/99designs/gqlgen v0.17.63\n\tgithub.com/go-swagger/go-swagger v0.31.0\n\tcharm.land/bubbletea/v2 v2.0.0\n\tgithub.com/DataDog/dd-trace-go/v2 v2.0.0\n)\n",
        ),
        (
            "Cargo.toml",
            "[package]\nname = \"app\"\n\n[dependencies]\nanchor-lang = \"0.31\"\n\n[dependencies.rmcp]\nversion = \"0.8\"\n",
        ),
        ("Gemfile", "source \"https://rubygems.org\"\n\ngroup :development do\n  gem 'rubocop', require: false\nend\n"),
        (
            "composer.json",
            r#"{"require": {"laravel/framework": "^12.0", "magento/framework": "*", "wpackagist-plugin/akismet": "^5.0"}}"#,
        ),
    ]);
    assert_eq!(declared, packs);

    let named = project([
        (
            "go.mod",
            "module example.com/app\n\ngo 1.24\n\nrequire (\n\tgoogle.golang.org/grpc v1.70.0 // indirect\n\t// go.uber.org/fx v1.23.0\n)\n",
        ),
        ("Cargo.toml", "[package]\nname = \"app\"\n\n[dependencies]\n# rmcp = \"0.8\"\n"),
        ("Gemfile", "source \"https://rubygems.org\"\n\n# gem \"rubocop\"\n"),
        (
            "composer.json",
            r#"{"require": {"php": ">=8.2"}, "suggest": {"laravel/framework": "to use it with Laravel"}}"#,
        ),
    ]);
    assert!(named.is_empty(), "{named:?}");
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

    // naming itself or its own subtree: crates/forge-packs/tests/refusals.rs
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
