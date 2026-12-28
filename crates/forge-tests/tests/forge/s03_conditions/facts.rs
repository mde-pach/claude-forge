//! 03.24–03.38: dependencies, facts and signals, libraries.

use forge_tests::{LoadIssues, Pack, Project, Value, json};

use super::fixtures::*;
use forge_tests::fixtures::*;
use forge_tests::report::{entry, note_texts};

// ----- Dependencies -----

/// A project whose `deps.toml` declares the requirement `declared`, and whose pack `acme` is active where the
/// dependency `name` is in `range`; its `a.txt` holds a `MARK`.
fn dep_project(name: &str, range: &str, declared: &str) -> Project {
    let p = Project::new();
    p.pack(&deps_ecosystem(json!({}))).pack(&needs_dep("acme", name, range));
    p.file("a.txt", "MARK\n").file("deps.toml", &deps_toml(&[declared]));
    p
}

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
}

#[test]
fn s03_24_b_uvs_dev_dependencies_win_over_the_projects() {
    let p = Project::new();
    p.pack(&marked_when("acme", json!({"dep": "pypi:left-pad >=2"})));
    let manifest = |dev: &str| {
        format!(
            "[project]\nname = \"app\"\nversion = \"0\"\ndependencies = [\"left-pad>=1.0\"]\n\n\
             [tool.uv]\ndev-dependencies = [{dev}]\n"
        )
    };
    p.file("a.txt", "MARK\n").file("pyproject.toml", &manifest(""));
    assert!(!active_at_root(&p, "acme"));

    p.file("pyproject.toml", &manifest("\"left-pad>=2.0\""));

    assert!(active_at_root(&p, "acme"));
}

#[test]
fn s03_24_c_a_manifest_is_read_in_the_format_of_its_name() {
    // package.json is JSONC for every reader: a comment in it does not hide its dependencies
    let p = Project::new();
    p.pack(&marked_when("acme", json!({"dep": "npm:left-pad"})));
    p.file("a.txt", "MARK\n");

    p.file("package.json", "{\n  // ours\n  \"name\": \"app\",\n  \"dependencies\": {\"left-pad\": \"1.0.0\"}\n}\n");

    assert!(active_at_root(&p, "acme"));
}

#[test]
fn s03_24_d_the_python_of_a_poetry_group_is_no_dependency() {
    // in the main table it is the Python the project runs on; in a group it says where the group installs
    let p = Project::new();
    p.pack(&marked_when("python-dep", json!({"dep": "pypi:python"})));
    p.pack(&marked_when("six-dep", json!({"dep": "pypi:six"})));
    p.file("a.txt", "MARK\n");

    for (table, declared) in [("dependencies", true), ("dev-dependencies", false), ("group.docs.dependencies", false)] {
        p.file(
            "pyproject.toml",
            &format!("[tool.poetry]\nname = \"app\"\n\n[tool.poetry.{table}]\npython = \"^3.11\"\nsix = \"^1.16\"\n"),
        );
        assert!(active_at_root(&p, "six-dep"), "{table}");
        assert_eq!(active_at_root(&p, "python-dep"), declared, "{table}");
    }
}

#[test]
fn s03_25_a_version_is_the_first_locks_else_the_lowest_allowed() {
    let p = dep_project("left-pad", ">=2", "left-pad>=1.5");

    // no lock: 1.5, the lowest the declaration allows
    assert!(!active_at_root(&p, "acme"));

    // other.lock alone: 2.0.0
    p.file("other.lock", &lock(&[("left-pad", "2.0.0")]));
    assert!(active_at_root(&p, "acme"));

    // deps.lock, listed first by the manager, holds it too and wins: 1.9.0
    p.file("deps.lock", &lock(&[("left-pad", "1.9.0")]));
    assert!(!active_at_root(&p, "acme"));
}

#[test]
fn s03_55_c_the_locks_of_the_manager_detected_first_are_read_first() {
    // the fact's signals give bpm before apm; their names and their place in the file say the reverse
    let p = Project::new();
    let manager = |lock: &str| {
        json!({"ecosystem": "acmedeps", "says": "Use it.", "manifest": "deps.toml",
               "locks": [{"file": lock, "read": {"key": "package.*"}}]})
    };
    p.pack(&deps_ecosystem(json!({
        "facts": {"acmedeps.pm": "none"},
        "signals": {"acmedeps.pm": [
            {"rank": 20, "value": "apm", "when": {"files": ["apm.lock"]}},
            {"rank": 10, "value": "bpm", "when": {"files": ["bpm.lock"]}},
        ]},
        "managers": {"apm": manager("apm.lock"), "bpm": manager("bpm.lock")},
    })));
    p.pack(&needs_dep("acme", "left-pad", ">=2"));
    p.file("a.txt", "MARK\n").file("deps.toml", &deps_toml(&["left-pad>=1.0"]));

    p.file("apm.lock", &lock(&[("left-pad", "1.0.0")])).file("bpm.lock", &lock(&[("left-pad", "2.0.0")]));

    assert!(active_at_root(&p, "acme"));
}

#[test]
fn s03_75_b_a_projects_manager_replaces_the_bundled_one_with_its_locks() {
    let p = Project::new();
    p.pack(&marked_when("acme", json!({"dep": "pypi:left-pad >=2"})));
    p.file("a.txt", "MARK\n");
    p.file("pyproject.toml", "[project]\nname = \"app\"\nversion = \"0\"\ndependencies = [\"left-pad>=1.0\"]\n");
    p.file("uv.lock", &lock(&[("left-pad", "1.0.0")])).file("acme.lock", &lock(&[("left-pad", "2.0.0")]));
    assert!(!active_at_root(&p, "acme"), "uv's lock is uv.lock");

    p.pack(
        &Pack::new("own")
            .ecosystem(json!({"managers": {"uv": {
                "ecosystem": "pypi",
                "says": "This project uses a uv of its own.",
                "manifest": "pyproject.toml",
                "locks": [{"file": "acme.lock", "read": {"key": "package.*"}}],
            }}}))
            .data("config-formats", json!({"acme.lock": "toml"})),
    );

    assert!(active_at_root(&p, "acme"), "the project's uv locks in acme.lock, and uv.lock is read no more");
}

#[test]
fn s03_25_d_a_lock_git_ignores_is_not_read() {
    let p = dep_project("left-pad", ">=2", "left-pad>=1.5");
    p.file(".gitignore", "deps.lock\n").file("deps.lock", &lock(&[("left-pad", "2.0.0")]));

    // the declared range decides, as on a clone that holds no lock
    assert!(!active_at_root(&p, "acme"));
}

#[test]
fn s03_25_e_a_lock_whose_name_varies_is_read_after_the_managers_own() {
    let p = Project::new();
    p.pack(&marked_when("acme", json!({"dep": "pypi:left-pad >=2"})));
    p.file("a.txt", "MARK\n");
    p.file("pyproject.toml", "[project]\nname = \"app\"\nversion = \"0\"\ndependencies = [\"left-pad>=1.0\"]\n");
    let packages = |version: &str| format!("[[packages]]\nname = \"left-pad\"\nversion = \"{version}\"\n");

    p.file("pylock.dev.toml", &packages("2.0.0"));
    assert!(active_at_root(&p, "acme"));

    p.file("pylock.toml", &packages("1.0.0"));
    assert!(!active_at_root(&p, "acme"), "the first of its names is read first");
}

#[test]
fn s03_25_c_npm_s_versions_are_read_from_its_shrinkwrap_before_its_lock() {
    let p = Project::new();
    p.pack(&marked_when("acme", json!({"dep": "npm:left-pad >=2"})));
    let locked = |version: &str| {
        json!({"lockfileVersion": 3, "packages": {"node_modules/left-pad": {"version": version}}}).to_string()
    };
    p.file("a.txt", "MARK\n").file("package.json", r#"{"name": "app", "dependencies": {"left-pad": ">=1"}}"#);
    p.file("npm-shrinkwrap.json", &locked("2.1.0")).file("package-lock.json", &locked("1.0.0"));

    assert!(active_at_root(&p, "acme"));
}

#[test]
fn s03_25_b_a_locked_prerelease_sorts_below_its_release() {
    let p = dep_project("left-pad", ">=2.0.0", "left-pad>=1.5");
    p.pack(&needs_dep("beta", "left-pad", ">=1.9"));
    p.file("deps.lock", &lock(&[("left-pad", "2.0.0-rc.1")]));

    assert!(!active_at_root(&p, "acme"), "2.0.0-rc.1 is before 2.0.0");
    assert!(active_at_root(&p, "beta"), "2.0.0-rc.1 is after 1.9.0");
}

/// `left` is installed from the package `@acme/left6`: `"left": "npm:@acme/left6@^6.0.2"`.
#[rstest::rstest]
#[case::declared_alone(None)]
#[case::npm(Some(("package-lock.json", r#"{"lockfileVersion": 3, "packages": {"node_modules/left": {"name": "@acme/left6", "version": "6.0.2"}}}"#)))]
#[case::pnpm(Some(("pnpm-lock.yaml", "lockfileVersion: '9.0'\nimporters:\n  .:\n    dependencies:\n      left:\n        specifier: npm:@acme/left6@^6.0.2\n        version: '@acme/left6@6.0.2(peer@7.0.0)'\n")))]
#[case::pnpm_8(Some(("pnpm-lock.yaml", "lockfileVersion: '6.0'\ndependencies:\n  left:\n    specifier: npm:@acme/left6@^6.0.2\n    version: /@acme/left6@6.0.2\n")))]
#[case::pnpm_7(Some(("pnpm-lock.yaml", "lockfileVersion: 5.4\nspecifiers:\n  left: npm:@acme/left6@^6.0.2\ndependencies:\n  left: /@acme/left6/6.0.2_peer@7.0.0\n")))]
#[case::yarn(Some(("yarn.lock", "# yarn lockfile v1\n\n\n\"left@npm:@acme/left6@^6.0.2\":\n  version \"6.0.2\"\n")))]
#[case::yarn_berry(Some(("yarn.lock", "__metadata:\n  version: 8\n\n\"left@npm:@acme/left6@^6.0.2\":\n  version: 6.0.2\n  resolution: \"@acme/left6@npm:6.0.2\"\n")))]
#[case::bun(Some(("bun.lock", r#"{"lockfileVersion": 1, "packages": {"left": ["@acme/left6@6.0.2", "", {}, "sha512-x"]}}"#)))]
fn s03_25_e_an_npm_alias_has_the_version_of_the_package_it_names(#[case] lock: Option<(&str, &str)>) {
    let p = Project::new();
    p.pack(&marked_when("six", json!({"dep": "npm:left >=6.0.0 <7.0.0"})));
    p.pack(&marked_when("seven", json!({"dep": "npm:left >=7.0.0"})));
    p.file("a.txt", "MARK\n");
    p.file("package.json", r#"{"name": "app", "dependencies": {"left": "npm:@acme/left6@^6.0.2"}}"#);
    if let Some((file, text)) = lock {
        p.file(file, text);
    }

    assert!(active_at_root(&p, "six"));
    assert!(!active_at_root(&p, "seven"));
}

#[rstest::rstest]
#[case::pnpm(
    "lockfileVersion: '9.0'\nimporters:\n  .:\n    dependencies:\n      left:\n        specifier: ^6.0.2\n        version: 6.0.2(peer@7.0.0)\n"
)]
#[case::pnpm_7("lockfileVersion: 5.4\nspecifiers:\n  left: ^6.0.2\ndependencies:\n  left: 6.0.2_peer@7.0.0\n")]
fn s03_25_f_a_version_pnpm_locks_is_not_its_peer_s(#[case] lock: &str) {
    let p = Project::new();
    p.pack(&marked_when("exact", json!({"dep": "npm:left 6.0.2"})));
    p.file("a.txt", "MARK\n").file("pnpm-lock.yaml", lock);
    p.file("package.json", r#"{"name": "app", "dependencies": {"left": "^6.0.0"}}"#);

    assert!(active_at_root(&p, "exact"));
}

#[test]
fn s03_26_an_unreadable_version_satisfies_every_range() {
    let p = dep_project("left-pad", ">=99", "left-pad @ https://example.invalid/left-pad.tar.gz");

    assert!(active_at_root(&p, "acme"));
}

#[test]
fn s03_26_b_an_unreadable_locked_version_satisfies_every_range() {
    let p = dep_project("left-pad", ">=99", "left-pad>=1.5");
    p.file("deps.lock", &lock(&[("left-pad", "git+https://example.invalid/left-pad")]));

    assert!(active_at_root(&p, "acme"), "the lock's version, unreadable, not the declaration's 1.5");
}

#[test]
fn s03_27_names_compare_as_the_ecosystem_normalises_them() {
    let p = dep_project("zope.interface", ">=1", "Zope_Interface>=5");

    assert!(active_at_root(&p, "acme"));
}

#[test]
fn s03_72_a_lock_that_does_not_parse_is_a_note_of_status() {
    let p = Project::new();
    p.file("pyproject.toml", PYPROJECT).file("uv.lock", "[[package\n");

    let run = p.forge(["status", "--json"]);

    run.success();
    let notes = note_texts(&run, "config");
    assert!(notes.iter().any(|n| n.starts_with("uv.lock: ")), "{notes:#?}");
}

#[test]
fn s03_72_b_any_file_a_fact_is_read_from_that_does_not_parse_is_a_note_of_status() {
    // a workspace declaration, a condition's key, a role's source: each is read by one reader
    let p = Project::new();
    p.pack(&marked_when("keyed", json!({"key": "on", "files": "acme.toml"})));
    p.pack(&Pack::new("acme-roles").role(
        "acme-src",
        json!({
            "description": "The sources acme names.",
            "config": [{"from": "acme.json", "values": {"src": {"key": "src"}}, "patterns": ["{src}/**"]}]
        }),
    ));
    p.file("package.json", "{\"name\": \"app\"}\n").file("pnpm-workspace.yaml", "packages: [\n");
    p.file("acme.toml", "on = [\n").file("acme.json", "{\"src\": \n");

    let run = p.forge(["status", "--json"]);

    let notes = note_texts(run.success(), "config");
    for file in ["pnpm-workspace.yaml", "acme.toml", "acme.json"] {
        let of = notes.iter().filter(|n| n.starts_with(&format!("{file}: "))).count();
        assert_eq!(of, 1, "one note for {file}: {notes:#?}");
    }
}

#[test]
fn s03_14_a_key_is_not_read_from_an_ignored_file() {
    let p = Project::new();
    p.pack(&marked_when("keyed", json!({"key": "on", "files": "acme.toml"})));
    p.file("a.txt", "MARK\n").file("acme.toml", "on = true\n");
    assert!(active_at_root(&p, "keyed"));

    p.file(".gitignore", "acme.toml\n");

    assert!(!active_at_root(&p, "keyed"), "what git ignores differs from a machine to the next (01.7)");
}

/// 03.38: a path with a wildcard holds where one value it reaches passes, not where it reaches none.
#[test]
fn s03_38_b_a_key_with_a_wildcard_holds_where_a_value_it_reaches_passes() {
    let p = Project::new();
    p.pack(&marked_when("there", json!({"key": "tools.\"re:^acme-\"", "files": "acme.toml"})));
    p.pack(&marked_when("on", json!({"key": "tools.*", "files": "acme.toml", "equals": "on"})));
    p.file("a.txt", "MARK\n").file("acme.toml", "[tools]\nother = \"off\"\n");
    assert!(!active_at_root(&p, "there"));
    assert!(!active_at_root(&p, "on"));

    p.file("acme.toml", "[tools]\nother = \"off\"\nacme-lint = \"on\"\n");

    assert!(active_at_root(&p, "there"));
    assert!(active_at_root(&p, "on"));
}

/// 03.38: a number and a boolean are read as their text, alone or in a list; `null` and a table's values have none.
#[rstest::rstest]
#[case::number("v: 2\n", true)]
#[case::text("v: \"2\"\n", true)]
#[case::fraction("v: 2.1\n", true)]
#[case::boolean("v: true\n", true)]
#[case::in_a_list("v: [1, 2]\n", true)]
#[case::another_number("v: 12\n", false)]
#[case::null("v: null\n", false)]
#[case::in_a_table("v: {a: 2}\n", false)]
fn s03_38_c_an_expression_reads_a_number_and_a_boolean_as_their_text(#[case] file: &str, #[case] holds: bool) {
    let p = Project::new();
    p.pack(&marked_when("second", json!({"key": "v", "files": "acme.yaml", "matches": "^(2|true$)"})));
    p.file("a.txt", "MARK\n").file("acme.yaml", file);

    assert_eq!(active_at_root(&p, "second"), holds, "{file}");
}

#[test]
fn s03_28_a_manifest_that_makes_a_package_and_does_not_parse_stops_planning() {
    let p = Project::new();
    p.pack(&deps_ecosystem(json!({})));
    p.file("deps.toml", "deps = [\n").commit("init");

    p.forge(["check", "--json"]).exit(2).stderr_has("deps.toml");
    p.forge(["status", "--json"]).exit(2).stderr_has("deps.toml");

    // extra.toml makes no directory a package: it is skipped
    p.file("deps.toml", &deps_toml(&["left-pad>=2"])).file("extra.toml", "deps = [\n").file("a.txt", "MARK\n");
    p.pack(&needs_dep("acme", "left-pad", ">=2"));
    assert!(active_at_root(&p, "acme"));
}

/// 03.77: the version each lock format resolves is the one that decides, not the declared `>=1`.
#[rstest::rstest]
#[case::uv(
    "uv.lock",
    "version = 1\n\n[[package]]\nname = \"left-pad\"\nversion = \"2.4.0\"\nsource = {registry = \"https://pypi.org/simple\"}\n"
)]
#[case::poetry("poetry.lock", "[[package]]\nname = \"left-pad\"\nversion = \"2.4.0\"\nfiles = []\n")]
#[case::pdm(
    "pdm.lock",
    "[metadata]\nlock_version = \"4.5\"\n\n[[package]]\nname = \"left_pad\"\nversion = \"2.4.0\"\n"
)]
#[case::pipenv(
    "Pipfile.lock",
    r#"{"_meta": {}, "default": {"left-pad": {"hashes": [], "version": "==2.4.0"}}, "develop": {}}"#
)]
#[case::npm("package-lock.json", r#"{"lockfileVersion": 3, "packages": {"": {"version": "9.0.0"}, "node_modules/left-pad": {"version": "2.4.0"}, "node_modules/x/node_modules/left-pad": {"version": "1.0.0"}}}"#)]
#[case::npm_6("package-lock.json", r#"{"lockfileVersion": 1, "dependencies": {"left-pad": {"version": "2.4.0"}}}"#)]
#[case::pnpm(
    "pnpm-lock.yaml",
    "lockfileVersion: '9.0'\nimporters:\n  .:\n    devDependencies:\n      left-pad: {specifier: '>=1', version: 2.4.0(peer@1.0.0)}\n"
)]
#[case::yarn_1(
    "yarn.lock",
    "# yarn lockfile v1\n\n\nleft-pad@>=1, left-pad@^2.0.0:\n  version \"2.4.0\"\n  dependencies:\n    other \"^1.0.0\"\n"
)]
#[case::yarn_berry(
    "yarn.lock",
    "__metadata:\n  version: 8\n\n\"left-pad@npm:>=1, left-pad@npm:^2.0.0\":\n  version: 2.4.0\n  resolution: \"left-pad@npm:2.4.0\"\n"
)]
#[case::bun(
    "bun.lock",
    "{\n  \"packages\": {\n    \"left-pad\": [\"left-pad@2.4.0\", \"https://registry.example/left-pad.tgz\", {}, \"sha512-x\"],\n    \"x/left-pad\": [\"left-pad@1.0.0\", \"\", {}, \"sha512-y\"],\n  },\n}\n"
)]
fn s03_77_a_lock_gives_the_version_it_resolves(#[case] lock: &str, #[case] text: &str) {
    let python = lock.ends_with(".lock") && !["yarn.lock", "bun.lock"].contains(&lock);
    let ecosystem = if python { "pypi" } else { "npm" };
    let p = Project::new();
    p.pack(&marked_when("locked", json!({"dep": format!("{ecosystem}:left-pad 2.4.0")})));
    p.pack(&marked_when("older", json!({"dep": format!("{ecosystem}:left-pad <2.4.0")})));
    p.file("a.txt", "MARK\n").file(lock, text);
    if lock == "Pipfile.lock" {
        p.file("Pipfile", "[packages]\nleft-pad = \">=1\"\n");
    } else if python {
        p.file("pyproject.toml", "[project]\nname = \"app\"\nversion = \"0\"\ndependencies = [\"left-pad>=1\"]\n");
    } else {
        p.file("package.json", r#"{"name": "app", "dependencies": {"left-pad": ">=1"}}"#);
    }

    assert!(active_at_root(&p, "locked"));
    assert!(!active_at_root(&p, "older"));
}

/// 03.25: of the versions a lock holds of one package, the one the project declares.
#[test]
fn s03_25_g_of_several_locked_versions_the_declared_one_is_resolved() {
    let p = Project::new();
    p.pack(&deps_ecosystem(json!({})));
    p.pack(&needs_dep("ranged", "syn", "2.x")).pack(&needs_dep("exact", "quote", "1.0.0"));
    p.pack(&needs_dep("none-allowed", "left-pad", "1.1.0"));
    p.file("a.txt", "MARK\n").file("deps.toml", &deps_toml(&["syn>=2,<3", "quote==1.0.0", "left-pad>=9"]));
    p.file(
        "deps.lock",
        &lock(&[
            ("syn", "1.0.109"),
            ("syn", "2.0.90"),
            ("quote", "0.6.13"),
            ("quote", "1.0.0"),
            ("left-pad", "1.1.0"),
            ("left-pad", "1.3.0"),
        ]),
    );

    for id in ["ranged", "exact", "none-allowed"] {
        assert!(active_at_root(&p, id), "{id}");
    }
}

/// The units of `p` where `dep` holds, its root aside, by a rule of a pack always active.
fn members_with(p: &Project, dep: &str) -> Vec<String> {
    // one that names no kind of unit would hold in every unit once it holds in the root (03.3)
    p.pack(&marked_with("asked", json!({"when": {"unit": "member", "dep": dep}})));
    let run = p.check();
    let at = run.findings_of("asked/marker").iter().filter_map(|f| f["path"].as_str().map(str::to_owned)).collect();
    std::fs::remove_dir_all(p.path(".forge/packs/asked")).expect("the pack");
    at
}

/// 03.24, 03.26: a member's version nobody can read is that, whatever its project root declares of the package.
#[test]
fn s03_24_f_a_member_does_not_borrow_the_range_of_its_project_root() {
    let p = Project::new();
    p.pack(&deps_ecosystem(json!({"workspaces": {"members": [{"files": "deps.toml", "key": "members"}]}})));
    let root = format!("members = [\"url\", \"bare\", \"own\"]\n{}", deps_toml(&["left-pad>=2,<3"]));
    p.file("deps.toml", &root);
    for (dir, requirement) in
        [("url", "left-pad @ https://example.com/left-pad"), ("bare", "left-pad"), ("own", "left-pad==1.0.0")]
    {
        p.file(&format!("{dir}/deps.toml"), &deps_toml(&[requirement])).file(&format!("{dir}/a.txt"), "MARK\n");
    }

    assert_eq!(members_with(&p, "acmedeps:left-pad <2"), ["bare/a.txt", "own/a.txt", "url/a.txt"]);
    assert_eq!(members_with(&p, "acmedeps:left-pad >=2"), ["bare/a.txt", "url/a.txt"]);
}

/// 03.77: a declaration that refers to one of its project root is that one, by its name and its version.
#[test]
fn s03_77_d_a_crate_of_the_workspace_is_the_one_the_workspace_declares() {
    let p = Project::new();
    p.file(
        "Cargo.toml",
        "[workspace]\nmembers = [\"a\", \"b\"]\n\n[workspace.dependencies]\nleft = \"1.2\"\n\
         other = {package = \"real-other\", version = \"3\"}\n\n[package]\nname = \"root\"\n\n\
         [dependencies]\nleft = \"2\"\n",
    );
    p.file(
        "a/Cargo.toml",
        "[package]\nname = \"a\"\n\n[dependencies]\nleft.workspace = true\nother = {workspace = true}\n",
    );
    p.file("b/Cargo.toml", "[package]\nname = \"b\"\n\n[dependencies]\nleft = {git = \"https://example.com/left\"}\n");
    p.file("a/a.txt", "MARK\n").file("b/a.txt", "MARK\n");

    assert_eq!(members_with(&p, "cargo:left >=1.2 <2"), ["a/a.txt", "b/a.txt"]);
    assert_eq!(members_with(&p, "cargo:left >=2"), ["b/a.txt"]);
    assert_eq!(members_with(&p, "cargo:real-other >=3 <4"), ["a/a.txt"]);
    assert!(members_with(&p, "cargo:other").is_empty());
}

/// 03.77: a lock's entry is read like a manifest's: it can leave its version to a file of the project root.
#[test]
fn s03_77_f_a_lock_refers_to_the_files_of_its_project_root() {
    let read = json!({"key": "package.*", "refers": {"by": "version.ref", "files": "versions.toml", "key": "all.{at}",
                      "matches": "^(?P<at>.+)$"}});
    let p = Project::new();
    p.pack(&deps_ecosystem(json!({"managers": {"acmepm": {
        "ecosystem": "acmedeps", "says": "Use acmepm.", "manifest": "deps.toml",
        "locks": [{"file": "deps.*.lock", "read": read}],
    }}})));
    p.pack(&needs_dep("acme", "left-pad", ">=2"));
    p.file("a.txt", "MARK\n").file("deps.toml", &deps_toml(&["left-pad>=1.0"]));
    p.file("deps.main.lock", "[[package]]\nname = \"left-pad\"\nversion = {ref = \"pad\"}\n");
    assert!(!active_at_root(&p, "acme"), "no entry says the version: the declared range decides");

    p.file("versions.toml", "all.pad = \"2.1.0\"\n");

    assert!(active_at_root(&p, "acme"));
}

/// 03.25: a manager's lock can hold the packages of another ecosystem.
#[test]
fn s03_25_f_a_lock_says_whose_packages_it_holds() {
    let p = Project::new();
    let requirements = json!({"key": "deps.*", "lines": "^(?P<name>[a-z-]+)(?P<version>.*)$"});
    p.pack(
        &Pack::new("acme-deps")
            .when(json!({"files": ["never.flag"]}))
            .ecosystem(json!({
                "ecosystems": {"acmeown": {"manager": "acme.pm"}, "acmeother": {}},
                "facts": {"acme.pm": "acmepm"},
                "dependencies": [
                    {"rank": 1, "ecosystem": "acmeown", "files": "own.toml", "read": requirements},
                    {"rank": 1, "ecosystem": "acmeother", "files": "other.toml", "read": requirements},
                ],
                "managers": {"acmepm": {
                    "ecosystem": "acmeown", "says": "Use acmepm.", "manifest": "own.toml",
                    "locks": [{"file": "both.lock", "ecosystem": "acmeother", "read": {"key": "package.*"}}],
                }},
            }))
            .data("config-formats", json!({"both.lock": "toml"})),
    );
    for of in ["own", "other"] {
        p.pack(&marked_when(of, json!({"dep": format!("acme{of}:left-pad >=2 <3")})));
        p.file(&format!("{of}.toml"), &deps_toml(&["left-pad>=1.0"]));
    }
    p.file("a.txt", "MARK\n");
    let active = |version: &str| {
        p.file("both.lock", &lock(&[("left-pad", version)]));
        ["own", "other"].map(|of| active_at_root(&p, of))
    };

    // the lock's version decides for the one it holds, the declared range for the other
    let [own, other] = active("2.0.0");
    assert!(other);
    assert_eq!(active("3.0.0"), [own, false]);
}

/// 03.77: the name of the file, or its path, says what the document does not; and an entry a value names is looked for on
/// the lines of a text without keys.
#[test]
fn s03_77_g_a_package_is_read_by_its_files_name_and_by_the_line_it_refers_to() {
    let through = |key: &str, capture: &str| json!({"key": key, "steps": [{"capture": capture}]});
    let p = Project::new();
    p.pack(&Pack::new("acme-deps").when(json!({"files": ["never.flag"]})).ecosystem(json!({
        "ecosystems": {"acme": {}},
        "dependencies": [
            {"rank": 1, "ecosystem": "acme", "files": "held/*.json",
             "read": {"key": ".", "fields": {"name": "{stem}", "version": through("v", "^v(.+)$")}}},
            {"rank": 2, "ecosystem": "acme", "files": "in/*/pkg.json",
             "read": {"key": ".", "fields": {"name": through("{path}", "^in/([a-z]+)/"), "version": "v"}}},
            {"rank": 3, "ecosystem": "acme", "files": "acme.json", "read": {
                "key": "deps.*", "fields": {"name": "{key}", "version": ["version", "."]},
                "refers": {"matches": "^shared$", "files": "versions.txt", "lines": r"^{key} = (?P<version>\S+)$"},
            }},
        ],
    })));
    let declared = ["stem 1.0.0", "path 2.0.0", "referring 3.0.0", "own 4.0.0"];
    let not = ["stem 2.x", "referring 5.x"];
    for (i, package) in declared.iter().chain(&not).enumerate() {
        p.pack(&marked_when(&format!("p{i}"), json!({"dep": format!("acme:{package}")})));
    }
    p.file("a.txt", "MARK\n")
        .file("held/stem.json", r#"{"v": "v1.0.0"}"#)
        .file("in/path/pkg.json", r#"{"v": "2.0.0"}"#);
    p.file("acme.json", r#"{"deps": {"referring": "shared", "own": "4.0.0"}}"#);
    p.file("versions.txt", "own = 5.0.0\nreferring = 3.0.0\n");

    for (i, package) in declared.iter().chain(&not).enumerate() {
        assert_eq!(active_at_root(&p, &format!("p{i}")), i < declared.len(), "{package}");
    }
}

/// 03.77: the catalogs of a JavaScript workspace, where each package manager writes them.
#[rstest::rstest]
#[case::pnpm("{}", ("pnpm-workspace.yaml", "packages: [a]\ncatalog: {left.pad: ^1.2.0}\ncatalogs: {old: {left.pad: ^0.9.0}}\n"))]
#[case::bun(
    r#"{"workspaces": {"packages": ["a"], "catalog": {"left.pad": "^1.2.0"}, "catalogs": {"old": {"left.pad": "^0.9.0"}}}}"#,
    ("bunfig.toml", "")
)]
#[case::yarn(
    r#"{"workspaces": ["a"]}"#,
    (".yarnrc.yml", "catalog: {left.pad: ^1.2.0}\ncatalogs: {old: {left.pad: ^0.9.0}}\n")
)]
fn s03_77_e_a_package_of_a_catalog_has_its_range(#[case] root: &str, #[case] (file, text): (&str, &str)) {
    let p = Project::new();
    p.file("package.json", root).file(file, text).file("a/a.txt", "MARK\n");
    let declares = |what: &str| p.file("a/package.json", &format!(r#"{{"dependencies": {{"left.pad": "{what}"}}}}"#));

    // Bun documents no other name for its default catalog
    let default = if file == "bunfig.toml" { "catalog:" } else { "catalog:default" };
    for (what, range, other) in [("catalog:", "1", "0"), (default, "1", "0"), ("catalog:old", "0", "1")] {
        declares(what);
        assert_eq!(members_with(&p, &format!("npm:left.pad {range}.x")), ["a/a.txt"], "{what}");
        assert!(members_with(&p, &format!("npm:left.pad {other}.x")).is_empty(), "{what}");
    }
    // a name no catalog holds
    declares("catalog:none");
    assert_eq!(members_with(&p, "npm:left.pad 7.x"), ["a/a.txt"]);
}

/// 03.78: a lock's version is read as the ecosystem writes one, by the steps its ranges take.
#[rstest::rstest]
#[case::a_gems_pre_release("rubygems:left", "Gemfile", "gem \"left\"\n", ("Gemfile.lock", "GEM\n  specs:\n    left (7.1.0.rc1)\n"), "<7.1.0")]
#[case::a_gems_fourth_number("rubygems:left", "Gemfile", "gem \"left\"\n", ("Gemfile.lock", "GEM\n  specs:\n    left (7.0.8.1)\n"), "7.0.8")]
#[case::gems_rb("rubygems:left", "gems.rb", "gem \"left\"\n", ("gems.locked", "GEM\n  specs:\n    left (1.2.3)\n"), "1.2.3")]
#[case::a_crates_build("cargo:left", "Cargo.toml", "[package]\nname = \"a\"\n[dependencies]\nleft = \"1\"\n", ("Cargo.lock", "[[package]]\nname = \"left\"\nversion = \"1.2.3+wasi-1\"\n"), "1.2.3")]
#[case::composers_fourth_number("composer:acme/left", "composer.json", r#"{"require": {"acme/left": "^1.0"}}"#, ("composer.lock", r#"{"packages": [{"name": "acme/left", "version": "v1.2.3.4"}]}"#), "1.2.3")]
fn s03_78_b_a_locked_version_is_in_its_ecosystems_notation(
    #[case] package: &str,
    #[case] manifest: &str,
    #[case] text: &str,
    #[case] (lock, locked): (&str, &str),
    #[case] range: &str,
) {
    let p = Project::new();
    p.pack(&marked_when("held", json!({"dep": format!("{package} {range}")})));
    p.pack(&marked_when("other", json!({"dep": format!("{package} >=7.1.0 || <1")})));
    p.file("a.txt", "MARK\n").file(manifest, text).file(lock, locked);

    assert!(active_at_root(&p, "held"));
    assert!(!active_at_root(&p, "other"));
}

/// 03.26, 03.78: a branch in a lock (`2.x-dev`) is no version.
#[test]
fn s03_78_c_a_branch_in_a_lock_cannot_be_read() {
    let p = Project::new();
    p.pack(&marked_when("three", json!({"dep": "composer:acme/left >=3"})));
    p.file("a.txt", "MARK\n").file("composer.json", r#"{"require": {"acme/left": "2.x-dev"}}"#);
    p.file("composer.lock", r#"{"packages": [{"name": "acme/left", "version": "2.x-dev"}]}"#);

    assert!(active_at_root(&p, "three"));
}

/// 03.25: a dependency of each ecosystem read from words alone: the range declared, then the version locked.
#[rstest::rstest]
#[case::go("go:example.com/left", ("go.mod", "module example.com/app\n\ngo 1.24\n\nrequire example.com/left v1.2.3\n"), None)]
#[case::cargo("cargo:left", ("Cargo.toml", "[package]\nname = \"app\"\n\n[dependencies]\nleft = \"1.2\"\n"), Some(("Cargo.lock", "version = 4\n\n[[package]]\nname = \"left\"\nversion = \"0.9.0\"\n\n[[package]]\nname = \"left\"\nversion = \"1.2.3\"\n")))]
#[case::ruby("rubygems:left", ("Gemfile", "source \"https://rubygems.org\"\n\ngem \"left\", \"~> 1.2\"\n"), Some(("Gemfile.lock", "GEM\n  remote: https://rubygems.org/\n  specs:\n    left (1.2.3-arm64-darwin)\n      right (>= 1.0)\n\nDEPENDENCIES\n  left (~> 1.2)\n")))]
#[case::php("composer:acme/left", ("composer.json", "{\"require\": {\"php\": \">=8.2\", \"acme/left\": \"^1.2\"}}\n"), Some(("composer.lock", "{\"packages\": [{\"name\": \"acme/left\", \"version\": \"v1.2.3\"}], \"packages-dev\": []}\n")))]
fn s03_77_c_a_dependency_is_its_range_then_its_locked_version(
    #[case] package: &str,
    #[case] (manifest, text): (&str, &str),
    #[case] lock: Option<(&str, &str)>,
) {
    let p = Project::new();
    p.pack(&marked_when("first", json!({"dep": format!("{package} >=1.2.0 <2")})));
    p.pack(&marked_when("exact", json!({"dep": format!("{package} 1.2.3")})));
    p.pack(&marked_when("later", json!({"dep": format!("{package} >=1.3.0")})));
    p.file("a.txt", "MARK\n").file(manifest, text);

    assert!(active_at_root(&p, "first"));
    // without a lock to say so, only go.mod names one version
    assert_eq!(active_at_root(&p, "exact"), lock.is_none());

    if let Some((lock, text)) = lock {
        p.file(lock, text);
        assert!(active_at_root(&p, "exact"));
    }
    assert!(!active_at_root(&p, "later"));
}

/// 03.77: a manifest that is no document is read by its lines, in its blocks only; a line names a package by itself,
/// by the key it is under, or not at all.
#[test]
fn s03_77_b_packages_are_read_by_lines_blocks_and_keys() {
    let p = Project::new();
    let source =
        |rank: u32, files: &str, read: Value| json!({"rank": rank, "ecosystem": "acme", "files": files, "read": read});
    p.pack(&Pack::new("acme-deps").when(json!({"files": ["never.flag"]})).ecosystem(json!({
        "ecosystems": {"acme": {}},
        "dependencies": [
            source(1, "acme.mod", json!([
                {"lines": r"^need (?P<name>\S+) (?P<version>\S+)$"},
                {"within": {"from": r"^need \(", "until": r"^\)"}, "lines": r"^\s+(?P<name>\S+) (?P<version>\S+)$"},
                {"lines": r"^acme (?P<version>\S+)$", "package": "acme-itself", "toolchain": true},
            ])),
            source(2, "acme.json", json!([
                {"key": "on.*", "fields": {"name": ["called", "{key}"], "version": ["v", "."]}},
                {"key": "also.*", "lines": r"^(?P<name>[a-z]+)=(?P<version>.+)$"},
            ])),
        ],
    })));
    let declared = [
        "alone 1.0.0",
        "inside 2.0.0",
        "acme-itself 3.0.0",
        "keyed 4.0.0",
        "tabled 5.0.0",
        "renamed 6.0.0",
        "listed 7.0.0",
    ];
    let not = ["outside *", "third *", "original *"];
    for package in declared.iter().chain(&not) {
        let name = package.split(' ').next().expect("a name");
        p.pack(&marked_when(name, json!({"dep": format!("acme:{package}")})));
    }
    p.file("a.txt", "MARK\n");
    p.file("acme.mod", "acme 3.0.0\nneed alone 1.0.0\nneed (\n\tinside 2.0.0\n)\nskip (\n\toutside 1.0.0\n)\n");
    let doc = json!({
        "on": {"keyed": "4.0.0", "tabled": {"v": "5.0.0"}, "original": {"called": "renamed", "v": "6.0.0"}},
        "also": ["listed=7.0.0", {"third": "1"}],
    });
    p.file("acme.json", &doc.to_string());

    for package in declared {
        let name = package.split(' ').next().expect("a name");
        assert!(active_at_root(&p, name), "{package}");
    }
    for package in not {
        let name = package.split(' ').next().expect("a name");
        assert!(!active_at_root(&p, name), "{package}");
    }
}

// ----- Facts -----

#[test]
fn s03_30_a_fact_takes_its_first_holding_signal_else_its_own_value() {
    let p = Project::new();
    p.pack(&facts_pack());
    for kind in ["a", "b", "none"] {
        p.pack(&marked_when(&format!("kind-{kind}"), json!({"facts": {"acme.kind": kind}})));
    }
    p.file("a.txt", "MARK\n");
    let kinds =
        || ["a", "b", "none"].into_iter().filter(|k| active_at_root(&p, &format!("kind-{k}"))).collect::<Vec<_>>();

    assert_eq!(kinds(), ["none"]);
    p.file("b.flag", "");
    assert_eq!(kinds(), ["b"]);
    p.file("a.flag", "");
    assert_eq!(kinds(), ["a"], "rank 10 decides first");
}

#[test]
fn s03_31_signals_may_name_facts_but_not_in_a_cycle() {
    let p = Project::new();
    p.pack(&facts_pack());
    p.pack(&Pack::new("derived").ecosystem(json!({
        "facts": {"acme.derived": "no"},
        "signals": {"acme.derived": [{"rank": 10, "value": "yes", "when": {"facts": {"acme.kind": "a"}}}]},
    })));
    p.pack(&marked_when("acme", json!({"facts": {"acme.derived": "yes"}})));
    p.file("a.txt", "MARK\n").file("a.flag", "");
    assert!(active_at_root(&p, "acme"));

    let q = Project::new();
    q.pack(&Pack::new("cycle").ecosystem(json!({
        "facts": {
            "acme.one": "no",
            "acme.two": "no",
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
    p.check_with("ACME_MODE", "1").has_finding_at("acme/marker", "a.txt");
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
    q.file("pyproject.toml", PYPROJECT).file("uv.lock", "version = 1\n");
    let report = q.status_json();
    assert!(pack_active(&report, "python/poetry"), "{report:#}");
    assert!(!pack_active(&report, "python/uv"), "{report:#}");
}

#[test]
fn s03_37_b_a_python_package_of_a_monorepo_is_a_library_where_the_repositorys_ci_publishes() {
    let p = Project::new();
    p.pack(&marked_when("library", json!({"facts": {"python.library": "yes"}})));
    let package = |name: &str, more: &str| {
        format!(
            "[project]\nname = \"{name}\"\nversion = \"1.0.0\"\n{more}\n[build-system]\nrequires = [\"hatchling\"]\n\
             build-backend = \"hatchling.build\"\n"
        )
    };
    p.file("pyproject.toml", "[tool.uv.workspace]\nmembers = [\"packages/*\"]\n");
    p.file("packages/lib/pyproject.toml", &package("acme-lib", ""));
    p.file("packages/tool/pyproject.toml", &package("acme-tool", "scripts = {acme = \"acme:main\"}\n"));
    for dir in ["packages/lib", "packages/tool"] {
        p.file(&format!("{dir}/a.txt"), "MARK\n");
    }
    // CI only reads the workflows of the repository's root: this one never runs
    p.file("packages/lib/.github/workflows/release.yml", "steps:\n  - run: uv publish\n");
    p.file(".github/workflows/ci.yml", "steps:\n  - run: uv build\n");
    p.check().no_finding("library/marker");

    p.file(".github/workflows/release.yml", "steps:\n  - run: uv publish\n");

    assert_eq!(p.check().finding_paths("library/marker"), ["packages/lib/a.txt"]);
}

#[test]
fn s03_37_c_an_npm_package_of_a_monorepo_is_a_library_where_the_repository_publishes() {
    for (published, text) in [
        (".github/workflows/release.yml", "steps:\n  - run: npm publish --workspaces\n"),
        (".changeset/config.json", "{\"access\": \"public\"}\n"),
    ] {
        let p = Project::new();
        p.pack(&marked_when("library", json!({"facts": {"js.library": "yes"}})));
        p.file("package.json", r#"{"name": "root", "private": true, "workspaces": ["packages/*"]}"#);
        p.file("packages/lib/package.json", r#"{"name": "@acme/lib", "exports": "./index.js"}"#);
        p.file("packages/app/package.json", r#"{"name": "@acme/app", "exports": "./index.js", "private": true}"#);
        for dir in ["packages/lib", "packages/app"] {
            p.file(&format!("{dir}/a.txt"), "MARK\n");
        }
        p.check().no_finding("library/marker");

        p.file(published, text);

        assert_eq!(p.check().finding_paths("library/marker"), ["packages/lib/a.txt"], "{published}");
    }
}

#[test]
fn s03_30_b_an_npm_library_has_an_api_and_is_published() {
    let library = |manifest: &str| {
        let p = Project::new();
        p.pack(&marked_when("library", json!({"facts": {"js.library": "yes"}})));
        p.file("package.json", manifest).file("a.txt", "MARK\n");
        active_at_root(&p, "library")
    };

    assert!(library(r#"{"name": "a", "main": "a.js", "types": "a.d.ts", "publishConfig": {"access": "public"}}"#));
    assert!(library(r#"{"name": "a", "module": "a.mjs", "files": ["dist"], "publishConfig": {}}"#));
    // an entry point alone is an application's too
    assert!(!library(r#"{"name": "a", "main": "a.js", "publishConfig": {}}"#));
    assert!(!library(r#"{"name": "a", "exports": "./a.js", "publishConfig": {}, "private": true}"#));
    assert!(!library(r#"{"exports": "./a.js", "publishConfig": {}}"#), "it has no name to publish");
    assert!(!library(r#"{"name": "a", "exports": "./a.js"}"#), "nothing publishes it");
    assert!(!library(r#"{"name": "a", "exports": "./a.js", "publishConfig": null}"#), "null configures nothing");
}

// ----- Where a condition looks -----

#[test]
fn s03_37_in_says_the_places_a_condition_looks_in() {
    let p = Project::new();
    p.pack(&deps_ecosystem(json!({})));
    p.pack(&Pack::new("libraries").ecosystem(json!({
        "facts": {"acme.library": "no"},
        "signals": {"acme.library": [
            {"rank": 10, "value": "yes", "when": {"key": "library", "files": "deps.toml", "equals": true}},
        ]},
    })));
    p.pack(&marked_when("own", json!({"facts": {"acme.library": "yes"}})));
    p.pack(&marked_when("either", json!({"facts": {"acme.library": "yes"}, "in": ["unit", "repository"]})));
    p.pack(&marked_when("shipped", json!({"files": [".ci/*.yml"], "content": "acme publish", "in": "repository"})));
    p.file("lib/deps.toml", "library = true\ndeps = []\n").file("lib/a.txt", "MARK\n");
    p.file("app/deps.toml", "deps = []\n").file("app/a.txt", "MARK\n");
    p.file(".ci/release.yml", "steps:\n  - run: acme build\n");

    let run = p.check();
    assert_eq!(run.finding_paths("own/marker"), ["lib/a.txt"]);
    assert_eq!(run.finding_paths("either/marker"), ["lib/a.txt"]);
    run.no_finding("shipped/marker");

    // the root's value and files stand for every unit where `in` names the repository
    p.file("deps.toml", "library = true\ndeps = []\n").file(".ci/release.yml", "steps:\n  - run: acme publish\n");
    let run = p.check();
    assert_eq!(run.finding_paths("own/marker"), ["lib/a.txt"]);
    assert_eq!(run.finding_paths("either/marker"), ["app/a.txt", "lib/a.txt"]);
    assert_eq!(run.finding_paths("shipped/marker"), ["app/a.txt", "lib/a.txt"]);
}

#[test]
fn s03_73_each_package_of_a_condition_has_its_versions() {
    let p = Project::new();
    p.pack(&deps_ecosystem(json!({})));
    p.pack(&marked_when("one", json!({"dep": ["acmedeps:one >=2", "acmedeps:two <2"]})));
    p.pack(&marked_when("extra", json!({"dep": "acme-extra:*"})));
    p.pack(&marked_when("extra-one", json!({"dep": "acme-extra:one"})));
    p.file("a.txt", "MARK\n").file("deps.toml", "deps = [\"one==1.0\", \"two==2.0\"]\n");
    // `one` and `two` are there, each outside its own range; the source declares nothing
    assert!(!active_at_root(&p, "one"));
    assert!(!active_at_root(&p, "extra"));

    p.file("deps.toml", "deps = [\"one==1.0\", \"two==1.0\"]\n").file("extra.toml", "deps = [\"three==1.0\"]\n");
    assert!(active_at_root(&p, "one"));
    assert!(active_at_root(&p, "extra"));
    assert!(!active_at_root(&p, "extra-one"));
}
