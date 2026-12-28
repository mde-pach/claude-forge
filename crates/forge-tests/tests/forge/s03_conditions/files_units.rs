//! 03.14–03.23: repository files, globs, units.

use forge_tests::{Pack, Project, json};

use super::fixtures::*;
use forge_tests::fixtures::*;

/// A marker pack active where the unit itself holds `unit.flag`: a directory is a unit when its own `a.txt` is found.
fn unit_probe() -> Pack {
    marked_when("probe", json!({"files": ["unit.flag"]}))
}

/// Writes `<dir>/unit.flag` and `<dir>/a.txt` for [`unit_probe`].
fn probe(p: &Project, dir: &str) {
    p.file(&format!("{dir}/unit.flag"), "").file(&format!("{dir}/a.txt"), "MARK\n");
}

/// A pack whose ecosystem makes units of `unit.toml` directories, of the members `ws.json` lists (`exclude` the
/// ones it excludes), and never of a directory named `skipme`.
fn workspace_pack() -> Pack {
    Pack::new("ws").ecosystem(json!({
        "workspaces": {
            "units": ["unit.toml"],
            "skip": ["skipme"],
            "members": [
                {"files": "ws.json", "key": "members"},
                {"files": "ws.json", "key": "exclude", "exclude": true},
            ],
        },
    }))
}

/// 03.19: a root's declaration is a list at a key, or the lines of a text that name a member.
#[test]
fn s03_19_c_a_workspace_names_its_members_on_lines() {
    let p = Project::new();
    p.pack(&Pack::new("ws").ecosystem(json!({"workspaces": {
        "units": ["unit.toml"],
        "members": [{
            "files": ["ws.list", "*.members"],
            "within": {"from": "^use", "balance": "()"},
            "lines": ["^use\\s+(?P<path>[^(\\s]+)", "^\\s+(?P<path>[^)\\s]+)"],
        }],
    }})));
    p.pack(&Pack::new("acme").rule("member", forge_tests::merge(marker_rule(), json!({"when": {"unit": "member"}}))));
    p.file("ws.list", "name app\nuse (\n\t./libs/one\n)\n").file("more.members", "use ./libs/two\n");
    for dir in ["libs/one", "libs/two", "libs/three"] {
        p.file(&format!("{dir}/unit.toml"), "").file(&format!("{dir}/a.txt"), "MARK\n");
    }

    assert_eq!(p.check().finding_paths("acme/member"), ["libs/one/a.txt", "libs/two/a.txt"]);
}

// ----- Repository files -----

#[test]
fn s03_14_repository_files_are_tracked_and_untracked_unignored() {
    let p = Project::new();
    p.pack(&marked_when("tracked", json!({"files": ["tracked.flag"]})));
    p.pack(&marked_when("untracked", json!({"files": ["untracked.flag"]})));
    p.pack(&marked_when("ignored", json!({"files": ["ignored.flag"]})));
    p.file(".gitignore", "ignored.flag\n").file("tracked.flag", "").file("a.txt", "MARK\n").commit("init");
    p.file("untracked.flag", "").file("ignored.flag", "");

    let run = p.check();

    run.has_finding("tracked/marker").has_finding("untracked/marker").no_finding("ignored/marker");
}

#[test]
fn s03_15_wildcards_never_reach_hidden_or_vendored_paths() {
    let p = Project::new();
    p.pack(&marked("acme"));
    for path in ["ok/a.txt", ".hidden/a.txt", "ok/.b.txt", "vendor/lib/a.txt", "src/third_party/a.txt"] {
        p.file(path, "MARK\n");
    }

    assert_eq!(p.check().finding_paths("acme/marker"), ["ok/a.txt"]);
}

#[test]
fn s03_16_a_literal_segment_reaches_a_hidden_or_vendored_path() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .rule("marker", grep_rule_in("No MARK.", "MARK", &[".hidden/*.txt", "vendor/*.txt", "**/*.txt"], "MARK\n")),
    );
    p.file(".hidden/a.txt", "MARK\n").file("vendor/a.txt", "MARK\n").file(".hidden/deeper/a.txt", "MARK\n");

    assert_eq!(p.check().finding_paths("acme/marker"), [".hidden/a.txt", "vendor/a.txt"]);
}

#[test]
fn s03_17_build_dist_env_are_reachable_unless_vendored() {
    let p = Project::new();
    p.pack(&marked("acme"));
    p.file("build/a.txt", "MARK\n").file("dist/a.txt", "MARK\n").file("env/a.txt", "MARK\n");
    assert_eq!(p.check().finding_paths("acme/marker"), ["build/a.txt", "dist/a.txt", "env/a.txt"]);

    p.role("built", json!({"description": "Built output.", "files": ["build/**"], "marks": ["vendored"]}));
    assert_eq!(p.check().finding_paths("acme/marker"), ["dist/a.txt", "env/a.txt"]);
}

#[test]
fn s03_18_the_glob_rules_hold_at_every_site() {
    let p = Project::new();
    p.pack(&marked_when("atom", json!({"files": ["**/*.flag"]})));
    p.pack(
        &Pack::new("texty")
            .role("texts", json!({"description": "Text files.", "files": ["**/*.txt"]}))
            .rule("in-role", grep_rule_at("No MARK.", "MARK", &["@texts"], "a.txt", "MARK\n")),
    );
    p.file(".hidden/on.flag", "").file(".hidden/a.txt", "MARK\n").file("ok/a.txt", "MARK\n");

    let run = p.check();

    run.no_finding("atom/marker");
    assert_eq!(run.finding_paths("texty/in-role"), ["ok/a.txt"]);
}

/// 03.18, 04.7: what a run watches and a file set follow the glob rules a scope does, and a deleted file is of its role.
#[test]
fn s03_18_b_a_run_and_a_file_set_take_the_files_a_scope_does() {
    let noted = |files: &str| {
        let change = ["created", "modified", "deleted"];
        let needs = [json!({"files": "NOTES.md"})];
        let entry = json!({"files": files, "change": change, "needs": needs, "says": "{files}: not noted"});
        files_rule("Changes are noted.", entry)
    };
    let shell = json!({"shell": "echo ran; exit 1", "phase": "lint", "files": "**/*.cfg"});
    let watch = rule_with("Watches.", shell, "x\n");
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .role("notes", role(json!({"files": ["notes/*.txt"]})))
            .rule("watched", watch)
            .rule("noted", noted("**/*.cfg"))
            .rule("role-noted", noted("@notes")),
    );
    p.file("vendor/lib/a.cfg", "1\n").file("b.cfg", "1\n").file("notes/a.txt", "1\n").commit("base");

    p.file("vendor/lib/a.cfg", "2\n").stage_all();
    let run = p.check_changed();
    run.no_finding("acme/watched").no_finding("acme/noted");

    p.file("b.cfg", "2\n").remove("notes/a.txt").stage_all();
    let run = p.check_changed();
    assert_eq!(run.finding_messages("acme/watched"), ["ran"]);
    assert_eq!(run.finding_messages("acme/noted"), ["b.cfg: not noted"]);
    assert_eq!(run.finding_messages("acme/role-noted"), ["notes/a.txt: not noted"]);
}

// ----- Units -----

#[test]
fn s03_19_units_are_declared_members_or_manifest_directories() {
    // no declaration: each directory holding a package manifest
    let p = Project::new();
    p.pack(&workspace_pack()).pack(&unit_probe());
    p.file("api/unit.toml", "").file("libs/one/unit.toml", "");
    probe(&p, "api");
    probe(&p, "libs/one");
    probe(&p, "plain");
    assert_eq!(p.check().finding_paths("probe/marker"), ["api/a.txt", "libs/one/a.txt"]);

    // a declaration of the root names its members
    let q = Project::new();
    q.pack(&workspace_pack()).pack(&unit_probe());
    q.file("ws.json", r#"{"members": ["libs/*"]}"#);
    probe(&q, "libs/one");
    probe(&q, "libs/two");
    assert_eq!(q.check().finding_paths("probe/marker"), ["libs/one/a.txt", "libs/two/a.txt"]);
}

/// 03.19: what makes a directory a unit is a file, by a glob of its name too, or a folder; a unit appears with it.
#[test]
fn s03_19_d_a_unit_is_known_by_a_glob_or_a_folder() {
    let p = Project::new();
    p.pack(&Pack::new("ws").ecosystem(json!({"workspaces": {"units": ["*.unit", "unit.mod/"]}}))).pack(&unit_probe());
    p.file("api/api.unit", "").file("libs/one/unit.mod/module.txt", "");
    for dir in ["api", "libs/one", "libs/two", "plain"] {
        probe(&p, dir);
    }
    assert_eq!(p.check().finding_paths("probe/marker"), ["api/a.txt", "libs/one/a.txt"]);

    p.file("libs/two/unit.mod/module.txt", "");
    assert_eq!(p.check().finding_paths("probe/marker"), ["api/a.txt", "libs/one/a.txt", "libs/two/a.txt"]);
}

#[test]
fn s03_20_an_undeclared_directory_is_no_unit() {
    let p = Project::new();
    p.pack(&workspace_pack()).pack(&unit_probe());
    p.file("ws.json", r#"{"members": ["libs/*"], "exclude": ["libs/old"]}"#);
    p.file("tools/unit.toml", "");
    probe(&p, "libs/one");
    probe(&p, "libs/old");
    probe(&p, "tools");

    assert_eq!(p.check().finding_paths("probe/marker"), ["libs/one/a.txt"]);
}

#[test]
fn s03_20_b_the_bundled_ecosystems_read_each_tools_own_declaration() {
    let named = |files: &[(&str, &str)], manifest: &str| {
        let p = Project::new();
        p.pack(&unit_probe());
        for (path, text) in files {
            p.file(path, text);
        }
        for dir in ["packages/one", "packages/old", "tools"] {
            p.file(
                &format!("{dir}/{manifest}"),
                if manifest == "package.json" { r#"{"name": "a"}"# } else { PYPROJECT },
            );
            probe(&p, dir);
        }
        p.check().finding_paths("probe/marker")
    };

    // uv: `exclude` takes a member out
    let uv = "[tool.uv.workspace]\nmembers = [\"packages/*\"]\nexclude = [\"packages/old\"]\n";
    assert_eq!(named(&[("pyproject.toml", uv)], "pyproject.toml"), ["packages/one/a.txt"]);
    // Lerna: packages/* where lerna.json names none
    assert_eq!(
        named(&[("package.json", r#"{"name": "root"}"#), ("lerna.json", r#"{"version": "1.0.0"}"#)], "package.json"),
        ["packages/old/a.txt", "packages/one/a.txt"]
    );
}

#[test]
fn s03_21_skipped_hidden_vendored_or_oddly_named_directories_are_no_units() {
    let p = Project::new();
    p.pack(&workspace_pack()).pack(&unit_probe());
    for dir in ["skipme/inner", ".hidden", "vendor/lib", "odd dir", "ok"] {
        p.file(&format!("{dir}/unit.toml"), "");
        probe(&p, dir);
    }

    assert_eq!(p.check().finding_paths("probe/marker"), ["ok/a.txt"]);
}

#[test]
fn s03_22_each_unit_is_judged_on_its_own() {
    let p = Project::new();
    p.pack(&deps_ecosystem(json!({})));
    p.pack(&needs_dep("acme", "left-pad", ">=2"));
    p.file("api/deps.toml", &deps_toml(&["left-pad>=2.1"])).file("api/a.txt", "MARK\n");
    p.file("web/deps.toml", &deps_toml(&["left-pad>=1.0"])).file("web/a.txt", "MARK\n");

    assert_eq!(p.check().finding_paths("acme/marker"), ["api/a.txt"]);
}

#[test]
fn s03_23_versions_come_from_the_project_roots_locks() {
    let p = Project::new();
    p.pack(&deps_ecosystem(
        json!({"workspaces": {"units": ["deps.toml"], "members": [{"files": "deps.toml", "key": "members"}]}}),
    ));
    p.pack(&needs_dep("acme", "left-pad", ">=2"));
    // the root declares `api` as its member; the root's lock resolves api's range
    p.file("deps.toml", "members = [\"api\"]\ndeps = []\n");
    p.file("deps.lock", &lock(&[("left-pad", "2.3.0")]));
    p.file("api/deps.toml", &deps_toml(&["left-pad>=1.0"])).file("api/a.txt", "MARK\n");
    // a lock inside the member is not its project root's
    p.file("api/deps.lock", &lock(&[("left-pad", "1.0.0")]));

    assert_eq!(p.check().finding_paths("acme/marker"), ["api/a.txt"]);
}

#[test]
fn s03_21_b_the_bundled_ecosystems_skip_test_data_directories() {
    // a project's test data (a sample project its tests install) is no unit; a package elsewhere is one
    let p = Project::new();
    p.pack(&unit_probe());
    p.file("pyproject.toml", PYPROJECT);
    p.file("package.json", r#"{"name": "app"}"#);
    for dir in ["test/integration/targets/pip/files/sample", "tests/fixtures/py", "src/testdata/py"] {
        p.file(&format!("{dir}/pyproject.toml"), &pyproject("sample"));
        probe(&p, dir);
    }
    for dir in ["tests/fixtures/web", "packages/web"] {
        p.file(&format!("{dir}/package.json"), r#"{"name": "web"}"#);
        probe(&p, dir);
    }

    assert_eq!(p.check().finding_paths("probe/marker"), ["packages/web/a.txt"]);
}

#[test]
fn s03_23_b_a_workspace_member_is_held_to_its_project_roots_lock_and_uv_settings() {
    // a uv workspace: one lock and uv's settings at its root (uv ignores a member's)
    let p = Project::new();
    p.file(
        "pyproject.toml",
        "[project]\nname = \"ws\"\nversion = \"0\"\nrequires-python = \">=3.12\"\ndependencies = []\n\n[tool.uv.workspace]\nmembers = [\"pkgs/*\"]\n",
    );
    let member = |deps: &str| {
        format!(
            "[project]\nname = \"a\"\nversion = \"0\"\nrequires-python = \">=3.12\"\ndependencies = [{deps}]\n\n[tool.uv.sources]\nb = {{ workspace = true }}\n"
        )
    };
    p.file("pkgs/a/pyproject.toml", &member(""));
    p.file(
        "pkgs/b/pyproject.toml",
        "[project]\nname = \"b\"\nversion = \"0\"\nrequires-python = \">=3.12\"\ndependencies = []\n",
    );
    p.uv(["lock", "--quiet"]).run().success();
    p.commit("init");

    let run = p.check_all();
    // exclude-newer and required-version, at the root only
    assert_eq!(run.finding_paths("python/uv/exclude-newer"), ["pyproject.toml", "pyproject.toml"]);
    run.no_finding("python/uv/lock-sync");

    p.apply();
    p.assert_file_has("pyproject.toml", "exclude-newer = \"7 days\"");
    p.assert_file_eq("pkgs/a/pyproject.toml", &member(""));
    p.assert_absent("pkgs/a/uv.lock").assert_absent("pkgs/b/uv.lock");
    p.commit("forge");

    // a member's new dependency is judged against the root's lock
    p.file("pkgs/a/pyproject.toml", &member("\"b\"")).stage(&["pkgs/a/pyproject.toml"]);
    let run = p.check_changed();
    assert_eq!(run.finding_paths("python/uv/lock-sync"), ["uv.lock"], "{run:?}");
}

#[test]
fn s03_3_c_a_project_beside_a_uv_root_keeps_its_own_manager() {
    // the root is uv's (its uv.lock); examples/demo is a project of its own that uv does not manage: the root's
    // manager does not stand for it, so it gets neither uv's settings nor a lock
    let p = Project::new();
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0\"\nrequires-python = \">=3.12\"\ndependencies = []\n",
    );
    p.uv(["lock", "--quiet"]).run().success();
    let demo = "[project]\nname = \"demo\"\nversion = \"0\"\nrequires-python = \">=3.12\"\ndependencies = []\n";
    p.file("examples/demo/pyproject.toml", demo);
    p.commit("init");

    let run = p.check_all();
    assert_eq!(run.finding_paths("python/uv/exclude-newer"), ["pyproject.toml", "pyproject.toml"], "{run:?}");

    p.apply();
    p.assert_file_has("pyproject.toml", "exclude-newer = \"7 days\"");
    p.assert_file_eq("examples/demo/pyproject.toml", demo);
    p.assert_absent("examples/demo/uv.lock");
    // the values the setup writes are ones the rule accepts: the least version of uv is written in both
    p.check_all().no_finding("python/uv/exclude-newer");
}
