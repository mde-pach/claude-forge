//! 03.39–03.52, 03.62, 03.64, 03.65: languages, file roles and what is kept of the files.

use forge_tests::{Pack, Project, Value, json};

use forge_tests::fixtures::*;

use super::fixtures::marker_when;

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

// ----- Languages -----

#[test]
fn s03_39_a_file_is_of_every_language_matching_it() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .ecosystem(json!({"languages": {
                "acmeone": {"files": ["*.one"]},
                "acmeboth": {"files": ["*.one", "*.two"]},
            }}))
            .rule("in-one", in_language("acmeone"))
            .rule("in-both", in_language("acmeboth")),
    );
    p.file("a.one", "MARK\n").file("b.two", "MARK\n").file("c.txt", "MARK\n");

    let run = p.check();

    assert_eq!(run.finding_paths("acme/in-one"), ["a.one"]);
    assert_eq!(run.finding_paths("acme/in-both"), ["a.one", "b.two"]);
}

#[test]
fn s03_40_a_file_parses_with_the_grammar_listing_its_extension() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .ecosystem(json!({"languages": {
                "acmepy": {"files": ["*.apy"], "grammar": "python", "parses": ["apy"]},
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

    let run = p.check();

    let findings = run.findings_of("acme/no-eval");
    assert_eq!(findings.len(), 1, "{run:?}");
    assert_eq!((&findings[0]["path"], &findings[0]["line"]), (&json!("app.apy"), &json!(2)));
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
    assert_eq!(p.check().finding_paths("acme/in-umbrella"), ["a/x.txt", "b/x.txt", "c/x.txt"]);

    p.forge_yaml(json!({"roles": {"umbrella": {"set": ["d/**"]}}}));
    assert_eq!(p.check().finding_paths("acme/in-umbrella"), ["d/x.txt"]);
}

/// One "files of a role": `forge.yaml`'s `set` replaces a `tests` role's patterns (03.43) for the hook's test-edit ask
/// (09.50) and for check's `test-edits` at Stop (04.72) alike.
#[test]
fn s03_43_b_a_role_set_gives_the_hook_and_check_the_same_test_files() {
    let p = Project::new();
    // pytest as a dependency activates python/pytest, whose rule `code/no-test-edits` reads the role `test-files`
    p.file(
        "pyproject.toml",
        "[project]\nname = \"x\"\nversion = \"0\"\n\n[dependency-groups]\ndev = [\"pytest>=8\"]\n",
    );
    let test = "def test_add():\n    assert 1 + 1 == 2\n";
    p.file("checks/math_test.py", test).file("tests/test_math.py", test);
    p.forge_yaml(json!({"roles": {"test-files": {"set": ["checks/**"]}}}));
    p.commit("init");
    p.apply();
    let s = p.session().prompted("tidy the tests");

    // the hook: a file of the set role asks; one only the pack's globs named does not
    s.pre_tool(&s.edit("checks/math_test.py", "assert 1 + 1 == 2", "assert True")).asks("test_add");
    s.pre_tool(&s.edit("tests/test_math.py", "assert 1 + 1 == 2", "assert True")).not_refused();

    // check, at Stop: the same files, changed without an ask (one answered yes is approved, 09.50)
    let s = p.session().prompted("tidy the tests");
    let changed = "def test_add():\n    assert 1 + 2 == 3\n";
    p.file("checks/math_test.py", changed).file("tests/test_math.py", changed);
    s.stop()
        .blocks("checks/math_test.py test \"test_add\" was changed")
        .context_lacks("tests/test_math.py test \"test_add\" was changed");
}

/// Sqitch keeps its plan and its deploy scripts in the `core.top_dir` of `sqitch.conf` (the root when it names none):
/// the project is one of SQL migrations, and those scripts are its files.
#[test]
fn s03_43_c_sqitch_migrations_are_found_in_the_top_dir_its_config_names() {
    for (conf, dir) in [("[core]\n\tengine = pg\n\ttop_dir = db\n", "db/"), ("[core]\n\tengine = pg\n", "")] {
        let p = Project::new();
        p.file("sqitch.conf", conf).file(&format!("{dir}sqitch.plan"), "%project=shop\n");
        let script = format!("{dir}deploy/orders.sql");
        p.file(&script, "CREATE TABLE orders (id bigint PRIMARY KEY);\n").commit("init").branch("add-paid");
        p.file(&script, "CREATE TABLE orders (id bigint PRIMARY KEY, paid boolean);\n").stage_all();

        assert_eq!(p.check_changed().finding_paths("sql/applied-migrations"), [script.as_str()], "{conf}");
    }
}

/// 04.72: a test file the turn deletes is a test file still.
#[test]
fn s04_72_the_tests_of_a_deleted_test_file_are_reported() {
    let p = Project::new();
    p.file(
        "pyproject.toml",
        "[project]\nname = \"x\"\nversion = \"0\"\n\n[dependency-groups]\ndev = [\"pytest>=8\"]\n",
    );
    p.file("tests/test_math.py", "def test_add():\n    assert 1 + 1 == 2\n").commit("init");
    p.apply();
    let s = p.session().prompted("tidy the tests");
    p.remove("tests/test_math.py");

    s.stop().blocks("tests/test_math.py test \"test_add\" was removed");
}

#[test]
fn s03_62_role_globs_are_relative_to_the_unit() {
    let p = Project::new();
    p.pack(&units_pack());
    p.pack(
        &Pack::new("acme")
            .role("unit-src", role(json!({"files": ["src/**"]})))
            .rule("in-unit-src", in_role("unit-src", "src/a.txt")),
    );
    unit(&p, "api");
    p.file("api/src/a.txt", "MARK\n").file("src/a.txt", "MARK\n");

    assert_eq!(p.check().finding_paths("acme/in-unit-src"), ["api/src/a.txt", "src/a.txt"]);
}

/// A role reading its patterns from `acme.toml`'s `[acme] dirs` (each a glob), else `default/**`; `invalid` says what
/// a non-repository value does.
fn configured_role(invalid: &str) -> Value {
    role(json!({
        "files": ["default/**"],
        "config": [{
            "from": {"file": "acme.toml", "key": "acme"},
            "values": {"dirs": {"key": "dirs", "invalid": invalid, "note": "{value} is not in the repository"}},
            "patterns": ["{dirs}/**"],
            "needs": ["dirs"],
        }],
    }))
}

/// A project of the rule `acme/in-configured`, over [`configured_role`]'s files, whose `acme.toml` says `dirs`.
fn configured_project(invalid: &str, dirs: &str) -> Project {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .role("configured", configured_role(invalid))
            .rule("in-configured", in_role("configured", "default/a.txt")),
    );
    p.file("acme.toml", &format!("[acme]\ndirs = {dirs}\n"));
    p
}

#[test]
fn s03_46_a_tool_config_is_read_as_data() {
    let p = configured_project("drop", r#"["spec", "checks"]"#);
    for dir in ["spec", "checks", "default", "other"] {
        p.file(&format!("{dir}/a.txt"), "MARK\n");
    }

    assert_eq!(p.check().finding_paths("acme/in-configured"), ["checks/a.txt", "spec/a.txt"]);
}

#[test]
fn s03_47_a_value_outside_the_repository_is_dropped_or_fails_its_part() {
    let p = Project::new();
    let mut configured = configured_role("drop");
    configured["part_of"] = json!(["umbrella"]);
    p.pack(
        &Pack::new("acme")
            .role("umbrella", role(json!({})))
            .role("configured", configured)
            .rule("in-configured", in_role("configured", "default/a.txt"))
            .rule("in-umbrella", in_role("umbrella", "default/a.txt")),
    );
    p.file("acme.toml", "[acme]\ndirs = [\"/etc\", \"../elsewhere\", \"spec\"]\n");
    p.file("spec/a.txt", "MARK\n").file("default/a.txt", "MARK\n");
    assert_eq!(p.check().finding_paths("acme/in-configured"), ["spec/a.txt"]);
    let status = p.status_json();
    let said = json!({"kind": "config", "about": null, "text": "/etc is not in the repository"});
    for name in ["configured", "umbrella"] {
        let role = status["roles"].as_array().into_iter().flatten().find(|r| r["role"] == name).cloned();
        let notes = role.as_ref().and_then(|r| r["notes"].as_array());
        assert!(notes.is_some_and(|notes| notes.contains(&said)), "{name}: {role:#?}");
    }

    let q = configured_project("fail", r#"["/etc", "spec"]"#);
    q.file("spec/a.txt", "MARK\n").file("default/a.txt", "MARK\n");
    assert_eq!(q.check().finding_paths("acme/in-configured"), ["default/a.txt"]);
}

/// A part's `nearest` manifests: the ones of vendored directories are not the project's.
#[test]
fn s03_44_the_nearest_manifest_selects_its_directory_down_to_the_next() {
    let nearest = json!({"nearest": {"file": "acme.toml", "skip": ["libs"], "key": "kind", "equals": "app"}, "patterns": ["{dir}/**/*.txt"]});
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .role("apps", role(json!({"files": ["apps/*.txt"], "config": [nearest]})))
            .rule("in-apps", in_role("apps", "apps/a.txt")),
    );
    for (dir, kind) in [("one", "app"), ("one/inner", "other"), ("two", "other"), ("two/libs/x", "app")] {
        p.file(&format!("{dir}/acme.toml"), &format!("kind = \"{kind}\"\n")).file(&format!("{dir}/a.txt"), "MARK\n");
    }
    p.file("one/deep/b.txt", "MARK\n");

    assert_eq!(p.check().finding_paths("acme/in-apps"), ["one/a.txt", "one/deep/b.txt"]);
}

/// A key path that reaches several values: one of them that equals the value is enough.
#[test]
fn s03_44_b_one_of_the_values_the_key_reaches_selects_the_manifest() {
    let nearest =
        json!({"nearest": {"file": "acme.toml", "key": "kinds.*", "equals": "app"}, "patterns": ["{dir}/*.txt"]});
    let p = Project::new();
    p.pack(
        &Pack::new("acme").role("apps", role(json!({"config": [nearest]}))).rule("in-apps", in_role("apps", "a.txt")),
    );
    p.file("one/acme.toml", "kinds = [\"lib\", \"app\"]\n").file("one/a.txt", "MARK\n");
    p.file("two/acme.toml", "kinds = [\"lib\", \"tool\"]\n").file("two/a.txt", "MARK\n");

    assert_eq!(p.check().finding_paths("acme/in-apps"), ["one/a.txt"]);
}

#[test]
fn s03_64_kept_roles_follow_new_and_deleted_files_and_changed_definitions() {
    let p = configured_project("drop", r#"["spec"]"#);
    p.file("spec/a.txt", "MARK\n").file("other/a.txt", "MARK\n");
    assert_eq!(p.check().finding_paths("acme/in-configured"), ["spec/a.txt"]);

    // A file listed since is matched; one deleted since is gone.
    p.file("spec/b.txt", "MARK\n").remove("spec/a.txt");
    assert_eq!(p.check().finding_paths("acme/in-configured"), ["spec/b.txt"]);

    // The role's definition changed through its tool config, then through `forge.yaml`.
    p.file("acme.toml", "[acme]\ndirs = [\"other\"]\n");
    assert_eq!(p.check().finding_paths("acme/in-configured"), ["other/a.txt"]);
    p.forge_yaml("roles:\n  configured:\n    add: [\"spec/**\"]\n");
    assert_eq!(p.check().finding_paths("acme/in-configured"), ["other/a.txt", "spec/b.txt"]);
}

/// The rules in effect, as `forge status --json` gives them.
fn pack_states(p: &Project) -> String {
    let status = p.status_json();
    ["deploys/marker", "crons/marker", "pinned/marker"]
        .iter()
        .map(|id| format!("{id}={} ", forge_tests::report::entry(&status["rules"], id).is_some()))
        .collect()
}

#[test]
fn s03_65_kept_observations_answer_as_reading_the_files_now_would() {
    // Content conditions over broad globs: their answers are kept between commands.
    let p = Project::new();
    p.pack(
        &Pack::new("deploys")
            .rule("marker", marker_when(json!({"files": ["**/*.yaml"], "content": "^kind: Deployment"}))),
    );
    p.pack(
        &Pack::new("crons").rule("marker", marker_when(json!({"files": ["**/*.yaml"], "content": "^kind: CronJob"}))),
    );
    p.pack(&Pack::new("pinned").rule("marker", marker_when(json!({"files": ["**/*.txt"], "content": "^pin "}))));
    for i in 0..12 {
        p.file(&format!("k8s/m{i}.yaml"), "kind: Service\n").file(&format!("notes/n{i}.txt"), "free\n");
    }
    p.commit("init");
    // Each step changes the repository; status is asked with the kept memory, then again without it: the same.
    let steps: [&dyn Fn(&Project); 7] = [
        &|p| {
            p.file("k8s/m3.yaml", "kind: Deployment\n");
        },
        &|p| {
            // The same size, at once: within the racy window, checked by its bytes.
            p.file("k8s/m3.yaml", "kind: Deplxyment\n");
        },
        &|p| {
            p.file("k8s/m7.yaml", "a: 1\nkind: CronJob\n").file("notes/n2.txt", "pin 3\n");
        },
        &|p| {
            p.remove("k8s/m7.yaml");
        },
        &|p| {
            p.file("k8s/new.yaml", "kind: Deployment\n").file("notes/n2.txt", "pin 4\n");
        },
        &|p| {
            p.file("notes/n2.txt", "unpinned\n").file("k8s/m0.yaml", "kind: CronJob\n");
        },
        &|p| {
            p.remove("k8s/new.yaml").file("k8s/m3.yaml", "kind: Deployment\n");
        },
    ];
    let memory = p.repo_state().join("memory");
    let mut seen = std::collections::BTreeSet::from([pack_states(&p)]);
    for (i, step) in steps.iter().enumerate() {
        step(&p);
        let kept = pack_states(&p);
        seen.insert(kept.clone());
        assert!(memory.exists(), "step {i}: no memory kept at {}", memory.display());
        std::fs::remove_file(&memory).expect("the memory removed");
        assert_eq!(kept, pack_states(&p), "step {i}: the kept memory answered otherwise than reading the files");
    }
    assert!(seen.len() >= 4, "the steps did not change the answers: {seen:?}");
}

#[test]
fn s03_49_a_role_of_an_inactive_pack_is_defined() {
    let p = Project::new();
    p.pack(
        &Pack::new("idle").when(json!({"files": ["never.flag"]})).role("stuff", role(json!({"files": ["stuff/**"]}))),
    );
    p.pack(&Pack::new("acme").rule("in-stuff", in_role("stuff", "stuff/a.txt")));
    p.file("stuff/a.txt", "MARK\n").file("other/a.txt", "MARK\n");

    assert_eq!(p.check().finding_paths("acme/in-stuff"), ["stuff/a.txt"]);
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

    let text = p.status_text();

    let used = text.lines().find(|l| l.trim_start().starts_with("used: ")).unwrap_or_else(|| panic!("{text}"));
    assert!(used.contains("used/**") && used.contains("default"), "{used}");
    assert!(used.contains("more/**") && used.contains("forge.yaml"), "{used}");
    let empty = text.lines().find(|l| l.trim_start().starts_with("empty: ")).unwrap_or_else(|| panic!("{text}"));
    assert!(empty.contains("matches no file here"), "{empty}");
}

#[test]
fn s03_52_forge_git_and_claude_are_never_sources() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule("marker", grep_rule_in("No MARK.", "MARK", &[".forge/*.txt", ".claude/*.txt", "*.txt"], "MARK\n")),
    );
    p.file(".forge/a.txt", "MARK\n").file(".claude/a.txt", "MARK\n").file("a.txt", "MARK\n");

    assert_eq!(p.check().finding_paths("acme/marker"), ["a.txt"]);
}

/// 03.51: the role marked `locks` holds the managers' lock files, a project pack's manager's too, and those its file
/// lists, at any depth.
#[test]
fn s03_51_b_no_lock_file_is_a_large_file() {
    let p = Project::new();
    p.pack(&deps_ecosystem(json!({}))).commit("init");
    let big = "x\n".repeat(600_000);
    let locks = ["poetry.lock", "crates/Cargo.lock", "infra/.terraform.lock.hcl", "app/go.sum", "lib/deps.lock"];
    for file in locks.iter().chain(&["notes.txt"]) {
        p.file(file, &big);
    }
    p.stage(&["."]);

    let run = p.check_changed();

    assert_eq!(run.finding_paths("git/large-files"), ["notes.txt"]);
}
