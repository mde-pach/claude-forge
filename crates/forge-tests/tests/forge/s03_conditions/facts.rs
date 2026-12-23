//! 03.24–03.38: dependencies, facts and signals, libraries.

use forge_tests::{Pack, Project, json};

use super::fixtures::*;
use forge_tests::fixtures::*;
use forge_tests::report::{entry, note_texts};

/// Whether the probe pack `id` finds `a.txt` (it is active at the root).
#[track_caller]
fn active_at_root(p: &Project, id: &str) -> bool {
    !p.check().findings_of(&format!("{id}/marker")).is_empty()
}

// ----- Dependencies -----

#[test]
fn s03_24_sources_are_read_in_rank_order() {
    let p = Project::new();
    p.pack(&deps_ecosystem(json!({})));
    p.pack(&needs_dep("acme", "left-pad", ">=2"));
    p.file("a.txt", "MARK\n");

    // within a file, the last declaration of a name wins
    p.file("deps.toml", &deps_toml(&["left-pad>=2.0", "left-pad>=1.0"]));
    assert!(!active_at_root(&p, "acme"));

    // across sources, the first stays: extra.toml (rank 20) does not change deps.toml's (rank 10)
    p.file("deps.toml", &deps_toml(&["left-pad>=1.0"])).file("extra.toml", &deps_toml(&["left-pad>=2.0"]));
    assert!(!active_at_root(&p, "acme"));

    // unless the later source has `replaces: true`
    let q = Project::new();
    q.pack(&deps_ecosystem(json!({"dependencies": [
            {"rank": 10, "ecosystem": "acmedeps", "files": "deps.toml", "format": "toml", "read": [{"key": "deps", "form": "requirements"}]},
            {"rank": 20, "ecosystem": "acmedeps", "files": "extra.toml", "format": "toml", "replaces": true, "read": [{"key": "deps", "form": "requirements"}]},
        ]})));
    q.pack(&needs_dep("acme", "left-pad", ">=2"));
    q.file("a.txt", "MARK\n")
        .file("deps.toml", &deps_toml(&["left-pad>=1.0"]))
        .file("extra.toml", &deps_toml(&["left-pad>=2.0"]));
    assert!(active_at_root(&q, "acme"));
}

#[test]
fn s03_25_a_version_is_the_first_locks_else_the_lowest_allowed() {
    let p = Project::new();
    p.pack(&deps_ecosystem(json!({})));
    p.pack(&needs_dep("acme", "left-pad", ">=2"));
    p.file("a.txt", "MARK\n").file("deps.toml", &deps_toml(&["left-pad>=1.5"]));

    // no lock: 1.5, the lowest the declaration allows
    assert!(!active_at_root(&p, "acme"));

    // other.lock (rank 20) alone: 2.0.0
    p.file("other.lock", &lock(&[("left-pad", "2.0.0")]));
    assert!(active_at_root(&p, "acme"));

    // deps.lock (rank 10) holds it too and wins: 1.9.0
    p.file("deps.lock", &lock(&[("left-pad", "1.9.0")]));
    assert!(!active_at_root(&p, "acme"));
}

#[test]
fn s03_25_c_npm_s_versions_are_read_from_its_shrinkwrap_before_its_lock() {
    let p = Project::new();
    p.pack(&marked_when("acme", json!({"dep": {"ecosystem": "npm", "name": "left-pad", "version": ">=2"}})));
    let locked = |version: &str| {
        json!({"lockfileVersion": 3, "packages": {"node_modules/left-pad": {"version": version}}}).to_string()
    };
    p.file("a.txt", "MARK\n").file("package.json", r#"{"name": "app", "dependencies": {"left-pad": ">=1"}}"#);
    p.file("npm-shrinkwrap.json", &locked("2.1.0")).file("package-lock.json", &locked("1.0.0"));

    assert!(active_at_root(&p, "acme"));
}

#[test]
fn s03_25_b_a_locked_prerelease_sorts_below_its_release() {
    let p = Project::new();
    p.pack(&deps_ecosystem(json!({})));
    p.pack(&needs_dep("acme", "left-pad", ">=2.0.0"));
    p.pack(&needs_dep("beta", "left-pad", ">=1.9"));
    p.file("a.txt", "MARK\n").file("deps.toml", &deps_toml(&["left-pad>=1.5"]));
    p.file("deps.lock", &lock(&[("left-pad", "2.0.0-rc.1")]));

    assert!(!active_at_root(&p, "acme"), "2.0.0-rc.1 is before 2.0.0");
    assert!(active_at_root(&p, "beta"), "2.0.0-rc.1 is after 1.9.0");
}

#[test]
fn s03_26_an_unreadable_version_satisfies_every_range() {
    let p = Project::new();
    p.pack(&deps_ecosystem(json!({})));
    p.pack(&needs_dep("acme", "left-pad", ">=99"));
    p.file("a.txt", "MARK\n").file("deps.toml", &deps_toml(&["left-pad @ https://example.invalid/left-pad.tar.gz"]));

    assert!(active_at_root(&p, "acme"));
}

#[test]
fn s03_26_b_an_unreadable_locked_version_satisfies_every_range() {
    let p = Project::new();
    p.pack(&deps_ecosystem(json!({})));
    p.pack(&needs_dep("acme", "left-pad", ">=99"));
    p.file("a.txt", "MARK\n").file("deps.toml", &deps_toml(&["left-pad>=1.5"]));
    p.file("deps.lock", &lock(&[("left-pad", "git+https://example.invalid/left-pad")]));

    assert!(active_at_root(&p, "acme"), "the lock's version, unreadable, not the declaration's 1.5");
}

#[test]
fn s03_27_names_compare_as_the_ecosystem_normalises_them() {
    let p = Project::new();
    p.pack(&deps_ecosystem(json!({})));
    p.pack(&needs_dep("acme", "zope.interface", ">=1"));
    p.file("a.txt", "MARK\n").file("deps.toml", &deps_toml(&["Zope_Interface>=5"]));

    assert!(active_at_root(&p, "acme"));
}

/// 03.72: a manifest that cannot be read declares nothing, and status names it.
#[test]
fn s03_72_a_lock_that_does_not_parse_is_a_note_of_status() {
    let p = Project::new();
    p.file("pyproject.toml", "[project]\nname = \"app\"\nversion = \"0\"\n").file("uv.lock", "[[package\n");

    let run = p.forge(["status", "--json"]);

    run.success();
    let notes = note_texts(&run, "config");
    assert!(notes.iter().any(|n| n.starts_with("uv.lock: ")), "{notes:#?}");
}

#[test]
fn s03_28_a_strict_manifest_that_does_not_parse_stops_planning() {
    let p = Project::new();
    p.pack(&deps_ecosystem(json!({})));
    p.file("deps.toml", "deps = [\n").commit("init");

    p.forge(["check", "--json"]).exit(2).stderr_has("deps.toml");
    p.forge(["status", "--json"]).exit(2).stderr_has("deps.toml");
}

// ----- Facts -----

#[test]
fn s03_30_a_fact_takes_its_first_holding_signal_else_otherwise() {
    let p = Project::new();
    p.pack(&facts_pack());
    for kind in ["a", "b", "none"] {
        p.pack(&marked_when(&format!("kind-{kind}"), json!({"facts": {"acme.kind": kind}})));
    }
    p.file("a.txt", "MARK\n");
    let kinds = |p: &Project| -> Vec<String> {
        let run = p.check();
        ["a", "b", "none"]
            .iter()
            .filter(|k| !run.findings_of(&format!("kind-{k}/marker")).is_empty())
            .map(|k| k.to_string())
            .collect()
    };

    assert_eq!(kinds(&p), ["none"]);
    p.file("b.flag", "");
    assert_eq!(kinds(&p), ["b"]);
    p.file("a.flag", "");
    assert_eq!(kinds(&p), ["a"], "rank 10 decides first");
}

#[test]
fn s03_31_signals_may_name_facts_but_not_in_a_cycle() {
    let p = Project::new();
    p.pack(&facts_pack());
    p.pack(&Pack::new("derived").ecosystem(json!({
        "facts": {"acme.derived": {"description": "Follows acme.kind.", "otherwise": "no"}},
        "signals": {"acme.derived": [{"rank": 10, "value": "yes", "when": {"facts": {"acme.kind": "a"}}}]},
    })));
    p.pack(&marked_when("acme", json!({"facts": {"acme.derived": "yes"}})));
    p.file("a.txt", "MARK\n").file("a.flag", "");
    assert!(active_at_root(&p, "acme"));

    let q = Project::new();
    q.pack(&Pack::new("cycle").ecosystem(json!({
        "facts": {
            "acme.one": {"description": "One.", "otherwise": "no"},
            "acme.two": {"description": "Two.", "otherwise": "no"},
        },
        "signals": {
            "acme.one": [{"rank": 10, "value": "yes", "when": {"facts": {"acme.two": "yes"}}}],
            "acme.two": [{"rank": 10, "value": "yes", "when": {"facts": {"acme.one": "yes"}}}],
        },
    })));
    q.assert_refused_at(".forge/packs/cycle/ecosystem.yaml", "/signals");
}

#[test]
fn s03_32_a_machine_fact_is_computed_at_run_time() {
    let p = Project::new();
    p.pack(&facts_pack());
    p.pack(&Pack::new("acme").rule("marker", marker_when(json!({"facts": {"acme.mode": "on"}}))));
    p.file("a.txt", "MARK\n");

    // at plan time it is unknown: the rule stays active
    assert!(entry(&p.status_json()["rules"], "acme/marker").is_some());
    p.check().no_finding("acme/marker");
    let run = p.forge_cmd().args(["check", "--json"]).env("ACME_MODE", "1").run();
    run.exit(1).has_finding_at("acme/marker", "a.txt");
}

#[test]
fn s03_33_a_repo_fact_is_the_same_at_plan_and_run_time() {
    let p = Project::new();
    p.pack(&facts_pack());
    p.pack(&Pack::new("acme").rule("marker", marker_when(json!({"facts": {"acme.kind": "a"}}))));
    p.file("a.txt", "MARK\n").file("a.flag", "");

    assert!(entry(&p.status_json()["rules"], "acme/marker").is_some());
    p.check().has_finding_at("acme/marker", "a.txt");

    p.remove("a.flag");
    assert!(entry(&p.status_json()["rules"], "acme/marker").is_none());
    p.check().no_finding("acme/marker");
}

#[test]
fn s03_34_a_machine_facts_value_is_marked_this_machine() {
    let p = Project::new();
    p.pack(&facts_pack());
    p.pack(&Pack::new("acme").rule("marker", marker_when(json!({"facts": {"acme.mode": "on"}}))));

    let explained = p.forge_cmd().args(["explain", "acme/marker"]).env("ACME_MODE", "1").run();
    explained.success().stdout_has("(this machine)");
    p.forge_cmd().args(["status"]).env("ACME_MODE", "1").run().success().stdout_has("(this machine)");
}

#[test]
fn s03_35_ranks_are_unique_but_a_project_pack_replaces_a_bundled_rank() {
    let p = Project::new();
    p.pack(&facts_pack());
    p.pack(&Pack::new("more").ecosystem(json!({
        "signals": {"acme.kind": [{"rank": 10, "value": "b", "when": {"files": ["c.flag"]}}]},
    })));
    p.assert_refused_saying("acme.kind");

    // python/uv's rank-10 signal (uv.lock → uv), replaced by the project's: uv.lock now means poetry
    let q = Project::new();
    q.pack(&Pack::new("mine").ecosystem(json!({
        "signals": {"python.pm": [{"rank": 10, "value": "poetry", "when": {"files": ["uv.lock"]}}]},
    })));
    q.file("pyproject.toml", "[project]\nname = \"x\"\nversion = \"0\"\n").file("uv.lock", "version = 1\n");
    let report = q.status_json();
    assert!(pack_active(&report, "python/poetry"), "{report:#}");
    assert!(!pack_active(&report, "python/uv"), "{report:#}");
}

#[test]
fn s03_36_a_source_signal_gives_a_package_the_source_declares() {
    let p = Project::new();
    // a project pack may name typescript's `pin` form (02.44)
    p.pack(&Pack::new("acmepin").when(json!({"files": ["never.flag"]})).ecosystem(json!({
        "ecosystems": {"acmepin": {"description": "Test pins.", "manager": "acme.pm"}},
        "dependencies": [{"rank": 10, "name": "acme-pm", "ecosystem": "acmepin", "files": "tool.json",
                          "format": "json", "read": [{"key": "packageManager", "form": "pin"}]}],
        "facts": {"acme.pm": {"description": "The pinned manager.", "otherwise": "none"}},
        "signals": {"acme.pm": [
            {"rank": 10, "source": "acme-pm"},
            {"rank": 50, "value": "pnpm", "when": {"files": ["never.pnpm"]}},
            {"rank": 51, "value": "yarn", "when": {"files": ["never.yarn"]}},
        ]},
    })));
    p.pack(&marked_when("on-pnpm", json!({"facts": {"acme.pm": "pnpm"}})));
    p.file("a.txt", "MARK\n").file("tool.json", r#"{"packageManager": "pnpm@9.1.0"}"#);

    assert!(active_at_root(&p, "on-pnpm"));
}

// ----- Libraries -----

#[test]
fn s03_37_a_unit_publishes_a_library_where_an_entry_holds() {
    let p = Project::new();
    p.pack(&deps_ecosystem(json!({"libraries": [{"ecosystem": "acmedeps", "file": "deps.toml", "when": {"key": {"at": "library", "equals": true}}}]})));
    p.pack(&marked_when("acme", json!({"library": "acmedeps"})));
    p.file("lib/deps.toml", "library = true\ndeps = []\n").file("lib/a.txt", "MARK\n");
    p.file("app/deps.toml", "deps = []\n").file("app/a.txt", "MARK\n");

    assert_eq!(p.check().finding_paths("acme/marker"), ["lib/a.txt"]);
}

#[test]
fn s03_38_published_needs_evidence_in_ci_or_a_file() {
    let p = Project::new();
    p.pack(&deps_ecosystem(json!({"publish": [{"ecosystem": "acmedeps", "ci": [".ci/*.yml"], "matches": "acme publish", "files": ["PUBLISHED"]}]})));
    p.pack(&marked_when("acme", json!({"published": "acmedeps"})));
    p.file("a.txt", "MARK\n").file(".ci/release.yml", "steps:\n  - run: acme build\n");
    assert!(!active_at_root(&p, "acme"));

    p.file(".ci/release.yml", "steps:\n  - run: acme publish --token x\n");
    assert!(active_at_root(&p, "acme"));

    p.file(".ci/release.yml", "steps: []\n").file("PUBLISHED", "");
    assert!(active_at_root(&p, "acme"));
}
