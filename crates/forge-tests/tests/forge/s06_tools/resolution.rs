//! 06.11–06.32: source and resolution.

use forge_tests::{Pack, Project, json};

use super::support::*;

/// A project whose pack `t` has `tool` as `gg` and the rule `t/no-todo`, and a text file with a TODO at line 2.
fn with_tool(tool: forge_tests::Value) -> Project {
    let p = Project::new();
    p.pack(&Pack::new("t").tool("gg", tool).rule("no-todo", run_rule("gg", "lint")));
    p.file("app.txt", "x\nTODO here\n");
    p
}

/// `gg` whose source is the repository's own install only.
fn project_only(options: forge_tests::Value) -> forge_tests::Value {
    let mut tool = gg();
    tool["source"] = if options.is_null() { json!(["project"]) } else { json!([{"project": options}]) };
    tool
}

/// A Python project root with a virtual environment holding a copy of git as `.venv/bin/gg`.
fn venv_with_gg(p: &Project) {
    venv_with_app(p, ".venv");
    copy_exe(p, &real_git(), ".venv/bin/gg");
}

/// A virtual environment at `dir` with the project `app` (setup.py) installed in it, editable.
fn venv_with_app(p: &Project, dir: &str) {
    p.file("setup.py", "from setuptools import setup\n\nsetup(name=\"app\", py_modules=[])\n");
    p.uv(["venv", "--quiet", "--python", "3.12", dir]).run().success();
    p.uv(["pip", "install", "--quiet", "--python", dir, "-e", "."]).run().success();
}

#[test]
fn s06_12_a_version_is_kept_in_the_facts_cache_across_runs() {
    let p = with_tool(gg());

    p.check_all().exit(1);

    assert!(some_file_has(&p.facts_dir(), &git_version()), "{} holds git's version", p.facts_dir().display());
}

#[test]
fn s06_13_an_uncached_version_is_never_kept() {
    let mut tool = gg();
    tool["version"] = json!({"cached": false});
    let p = with_tool(tool);

    p.check_all().exit(1);

    assert!(!some_file_has(&p.facts_dir(), &git_version()), "the facts cache keeps a version marked cached: false");
}

#[test]
fn s06_17_a_project_entry_finds_the_tool_in_the_units_environment() {
    let p = with_tool(project_only(json!(null)));
    venv_with_gg(&p);

    let run = p.check_all();

    run.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s06_17_b_the_environment_is_the_virtual_environment_its_interpreter_runs_in() {
    let p = with_tool(project_only(json!(null)));
    venv_with_app(&p, "env");
    copy_exe(&p, &real_git(), "env/bin/gg");

    let run = p.check_all();

    run.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s06_19_a_project_entry_never_takes_a_machine_copy() {
    let p = Project::new();
    let tool = unavailable();
    p.pack(&Pack::new("t").tool("git", tool).rule("no-todo", run_rule("git", "lint")));
    p.file("app.txt", "TODO\n");

    let run = p.check_all();

    run.success().no_finding(RULE);
    assert_note_starts(&run, "missing-tool", "skipped: git is not installed (looked in ");
}

/// `gg` from the project only where the unit declares its PyPI package `gg` (06.20), then `rest`.
fn declared_gg(rest: &[forge_tests::Value]) -> forge_tests::Value {
    let mut tool = gg();
    let mut source = vec![json!({"project": {"declared": true}})];
    source.extend(rest.iter().cloned());
    tool["source"] = json!(source);
    tool["packages"] = json!({"pypi": "gg"});
    tool
}

const DECLARES_GG: &str = "[project]\nname = \"app\"\nversion = \"0\"\ndependencies = [\"gg\"]\n";

#[test]
fn s06_20_a_a_declared_project_entry_yields_nothing_where_the_unit_does_not_declare_the_tool() {
    let p = with_tool(declared_gg(&[]));
    venv_with_gg(&p);

    let undeclared = p.check_all();
    p.file("pyproject.toml", DECLARES_GG);
    let declared = p.check_all();

    // The bundled python pack is active too, and its type check fails on the made-up .venv: only `t` is judged.
    undeclared.no_finding(RULE);
    assert_note_starts(&undeclared, "missing-tool", "skipped: gg is not installed");
    declared.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s06_20_b_a_declared_tool_its_environment_lacks_runs_from_the_next_entry_with_a_note() {
    let p = with_tool(declared_gg(&[json!("path")]));
    p.file("pyproject.toml", DECLARES_GG);
    // the project's environment: the project installed in it, its declared gg not
    p.file("setup.py", "from setuptools import setup\n\nsetup(py_modules=[])\n");
    p.uv(["venv", "--quiet", "--python", "3.12", ".venv"]).run().success();
    p.uv(["pip", "install", "--quiet", "--no-deps", "--python", ".venv", "-e", "."]).run().success();
    on_path(&p, "extra-bin", "gg", &real_git());

    let run = p.check_all();

    run.exit(1).has_finding_at(RULE, "app.txt");
    assert_note_starts(
        &run,
        "machine",
        "the project declares gg but its environment (.venv) does not have it; Forge's gg ",
    );
}

#[test]
fn s06_22_a_path_entry_takes_the_first_of_its_path_names() {
    let mut tool = gg();
    tool["source"] = json!([{"path": {"path_names": ["forge-test-no-such-program", "git"]}}]);
    let p = with_tool(tool);

    let run = p.check_all();

    run.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s06_23_the_search_path_is_the_path_forge_started_with() {
    let mut tool = gg();
    tool["source"] = json!(["path"]);
    let p = with_tool(tool);
    on_path(&p, "extra-bin", "gg", &real_git());

    let run = p.check_all();

    run.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s06_24_a_an_absent_pin_is_installed_when_downloads_are_allowed() {
    let p = actionlint_project();

    let run = p.cold(["check", "--all", "--json"]).run();

    run.exit(1).has_finding_at("t/workflows", ".github/workflows/ci.yml");
}

#[test]
fn s06_24_b_without_downloads_a_pin_on_the_path_is_used() {
    let p = actionlint_project();
    on_path(&p, "extra-bin", "actionlint", &actionlint_exe());

    let run = p.cold(["check", "--all", "--json"]).env("FORGE_NO_DOWNLOAD", "1").run();

    run.exit(1).has_finding_at("t/workflows", ".github/workflows/ci.yml");
}

#[test]
fn s06_24_c_without_downloads_and_no_copy_a_pin_yields_nothing() {
    let p = actionlint_project();
    let pin = bundled_pin(ACTIONLINT);

    let run = p.cold(["check", "--all", "--json"]).env("FORGE_NO_DOWNLOAD", "1").run();

    run.success().no_finding("t/workflows");
    assert_one_note(
        &run,
        "missing-tool",
        "t/workflows",
        &format!("skipped: Forge's actionlint {pin} is not installed"),
    );
}

#[test]
fn s06_25_a_copy_of_another_version_on_the_path_is_pin_missing() {
    let p = actionlint_project();
    let pin = bundled_pin(ACTIONLINT);
    let link = on_path(&p, "extra-bin", "actionlint", &real_git());

    let run = p.cold(["check", "--all", "--json"]).env("FORGE_NO_DOWNLOAD", "1").run();

    run.success().no_finding("t/workflows");
    assert_one_note(
        &run,
        "missing-tool",
        "t/workflows",
        &format!(
            "skipped: Forge's actionlint {pin} is not installed; the actionlint on PATH ({}) is {}",
            link.display(),
            git_version()
        ),
    );
}

/// `gg2`: git again, whose lint looks for FIXME instead of TODO.
fn gg2() -> forge_tests::Value {
    let mut tool = gg();
    tool["versions"]["ranges"][0]["ops"]["lint"] = json!(["grep", "--no-index", "-n", "-e", "FIXME", "--", "{files}"]);
    tool
}

#[test]
fn s06_26_a_the_first_substitute_whose_condition_holds_replaces_the_tool() {
    let p = Project::new();
    let mut tool = gg();
    tool["substitutes"] = json!([{"tool": "gg2", "when": {"files": ["use-gg2"]}}]);
    p.pack(&Pack::new("t").tool("gg", tool).tool("gg2", gg2()).rule("no-todo", run_rule("gg", "lint")));
    p.file("app.txt", "TODO one\nFIXME two\n");
    p.file("use-gg2", "");

    let run = p.check_all();

    assert_eq!(finding_tuples(&run, RULE), vec![("app.txt".to_string(), 2, "FIXME two".to_string())], "{run:?}");
}

#[test]
fn s06_26_b_a_when_unavailable_substitute_stands_in_only_for_an_unavailable_tool() {
    let p = Project::new();
    let mut tool = unavailable();
    tool["substitutes"] = json!([{"tool": "gg2", "when_unavailable": true}]);
    p.pack(&Pack::new("t").tool("gg", tool).tool("gg2", gg2()).rule("no-todo", run_rule("gg", "lint")));
    p.file("app.txt", "TODO one\nFIXME two\n");

    let run = p.check_all();

    assert_eq!(finding_tuples(&run, RULE), vec![("app.txt".to_string(), 2, "FIXME two".to_string())], "{run:?}");
}

#[test]
fn s06_27_notes_name_the_substitute_that_runs() {
    let p = Project::new();
    let mut tool = gg();
    tool["substitutes"] = json!([{"tool": "gg2", "when": {"files": ["use-gg2"]}}]);
    let mut sub = gg2();
    sub["source"] = json!(["project"]);
    p.pack(&Pack::new("t").tool("gg", tool).tool("gg2", sub).rule("no-todo", run_rule("gg", "lint")));
    p.file("app.txt", "TODO\n");
    p.file("use-gg2", "");

    let run = p.check_all();

    run.success();
    assert_note_starts(&run, "missing-tool", "skipped: gg2 is not installed");
}

#[test]
fn s06_28_an_uncovered_version_with_uncovered_absent_is_not_covered() {
    let mut tool = gg();
    tool["version"] = json!({"uncovered": "absent"});
    tool["versions"]["ranges"][0]["from"] = json!("99.0.0");
    let p = with_tool(tool);
    let v = git_version();

    let run = p.check_all();

    run.success().no_finding(RULE);
    assert_one_note(
        &run,
        "not-enforced",
        RULE,
        &format!("not enforced: no Forge tool file covers gg {v} (Forge drives gg 99.0.0 and later)"),
    );
}

#[test]
fn s06_29_a_not_installed_gives_exactly_one_note() {
    let mut tool = gg();
    tool["source"] = json!([{"path": {"path_names": ["forge-test-no-such-program"]}}]);
    let p = with_tool(tool);

    let run = p.check_all();

    run.success();
    let notes = note_texts(&run, "missing-tool");
    assert_eq!(notes.len(), 1, "{run:?}");
    assert!(notes[0].starts_with("skipped: gg is not installed (looked in "), "{run:?}");
}

#[test]
fn s06_29_b_a_version_that_cannot_be_read_is_version_unreadable() {
    let mut tool = gg();
    tool["version"] = json!({"args": ["rev-parse", "--is-inside-work-tree"]});
    let p = with_tool(tool);

    let run = p.check_all();

    run.success().no_finding(RULE);
    assert_one_note(&run, "missing-tool", RULE, "skipped: the version of gg could not be read");
}

#[test]
fn s06_30_an_unavailable_tool_passes_its_rule_with_the_note_attached() {
    let tool = unavailable();
    let p = with_tool(tool);

    let run = p.check_all();

    run.success().no_finding(RULE);
    assert_eq!(run.json()["status"], "pass", "{run:?}");
    assert!(run.notes().iter().any(|n| n["kind"] == "missing-tool" && n["rule"] == RULE), "{run:?}");
}

#[test]
fn s06_31_a_missing_tool_is_named_by_its_label() {
    let mut tool = unavailable();
    tool["label"] = json!("gg 9 or later");
    let p = with_tool(tool);

    let run = p.check_all();

    assert_note_starts(&run, "missing-tool", "skipped: gg 9 or later is not installed (looked in ");
}

/// A project of the test ecosystem `acmeeco` (manager `acmepm`, by `acme.lock`) whose environment is `acme-env`,
/// holding gg, and whose manager's entry runs the project's tools with `launch`; gg is the project's own.
fn launched(launch: forge_tests::Value) -> Project {
    let mut tool = gg();
    tool["source"] = json!(["project"]);
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .ecosystem(json!({
                "ecosystems": {"acmeeco": {
                    "description": "Test packages.",
                    "manager": "acme.pm",
                    "environment": {"find": [{"dir": {"path": "acme-env"}}], "bin": "bin", "base": {"as": "link"}}
                }},
                "facts": {"acme.pm": {"description": "The package manager.", "otherwise": "none"}},
                "signals": {"acme.pm": [{"rank": 10, "value": "acmepm", "when": {"files": ["acme.lock"]}}]},
                "environments": [{"ecosystem": "acmeeco", "manager": "acmepm", "launch": launch}],
            }))
            .tool("gg", tool)
            .rule("no-todo", run_rule("gg", "lint")),
    );
    p.file("acme.lock", "").file("app.txt", "TODO\n");
    copy_exe(&p, &real_git(), "acme-env/bin/gg");
    p
}

#[test]
fn s06_18_a_managers_launch_runs_the_project_tool_it_has() {
    // the launch logs each run in .git (outside the tree Forge reads), then runs git as the tool
    let p = launched(json!(["sh", "-c", "echo \"$0\" >> .git/launched.log; exec git \"$@\"", "{tool}"]));

    let run = p.check_all();

    run.exit(1).has_finding_at(RULE, "app.txt");
    assert_eq!(p.read(".git/launched.log").lines().next(), Some("gg"));
}

/// `gg` matching the lines its provided `patterns` name (`-e <pattern>` each), which `lister` (git) reads from
/// `patterns.cfg`'s `acme.pattern` keys, one per line.
fn with_patterns() -> Project {
    let mut lister = gg();
    lister["versions"]["ranges"][0]["ops"] = json!({"list": ["config", "--file", "{1}", "--get-all", "acme.pattern"]});
    lister["operations"] = json!({"list": {"params": 1}});
    lister.as_object_mut().expect("a tool is a map").remove("read");
    let mut tool = gg();
    tool["versions"]["ranges"][0]["ops"] =
        json!({"lint": ["grep", "--no-index", "-n", "{patterns:-e}", "--", "{files}"]});
    tool["provided"] = json!({"patterns": {
        "from": {"tool": "lister", "op": "list", "args": ["patterns.cfg"]},
        "each": "line",
        "kept_by": ["patterns.cfg"]
    }});
    let p = Project::new();
    p.pack(&Pack::new("t").tool("gg", tool).tool("lister", lister).rule("no-todo", run_rule("gg", "lint")));
    p.file("app.txt", "x\nFIXME here\n");
    p
}

#[test]
fn s06_151_a_a_provided_value_is_its_providers_output_one_item_per_line() {
    let p = with_patterns();
    p.file("patterns.cfg", "[acme]\n\tpattern = FIXME\n");

    let run = p.check_all();

    run.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s06_151_b_a_provider_that_fails_gives_nothing_with_a_note() {
    let p = with_patterns();

    let run = p.check_all();

    assert_note_starts(&run, "machine", "gg: lister gave nothing (exit 1");
}

#[test]
fn s06_151_c_ty_resolves_modules_an_editable_installs_import_hook_serves() {
    // setuptools maps `mylib` to the folder `code`: no .pth path can serve that, so its editable install writes an
    // import hook (a finder), which ty cannot run; pep660-static gives ty the folder it serves
    let p = forge_tests::uv::six_project(
        "t",
        "\n[build-system]\nrequires = [\"setuptools>=64\"]\nbuild-backend = \"setuptools.build_meta\"\n\n\
         [tool.setuptools]\npackages = [\"mylib\"]\npackage-dir = {\"mylib\" = \"code\"}\n",
    );
    p.file("code/__init__.py", "thing = 1\n");
    p.file("app.py", "import six\nfrom mylib import thing\n\nsix.ensure_text(str(thing))\n")
        .stage(&["app.py", "code/__init__.py"]);
    p.uv(["sync", "--quiet", "--python", "3.12"]).run().success();
    let site = p.path(".venv/lib/python3.12/site-packages");
    let finder = std::fs::read_dir(&site).into_iter().flatten().flatten().any(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        name.starts_with("__editable__") && name.ends_with("_finder.py")
    });
    assert!(finder, "setuptools wrote no editable finder in {}", site.display());

    let run = p.check_changed();

    run.success().no_finding("t/types");
}

#[test]
fn s06_151_d_the_python_on_path_the_project_is_installed_in_is_its_environment() {
    // a pip project (setup.py), with no .venv and no VIRTUAL_ENV: installed (editable, through setuptools' import
    // hook) into a Python outside the repository that is first on PATH, as in a container's system Python
    let p = Project::new();
    p.pack(&forge_tests::Pack::new("t").rule("types", forge_tests::fixtures::ty_rule()));
    p.file("setup.py", "from setuptools import setup\n\nsetup(name=\"app\", packages=[\"mylib\"], package_dir={\"mylib\": \"code\"})\n");
    p.file("code/__init__.py", "thing = 1\n");
    p.file("app.py", "from mylib import thing\n\nprint(thing)\n").commit("init");
    p.file("app.py", "from mylib import thing\n\nprint(thing + 1)\n").stage(&["app.py"]);
    let python = p.tmp().join("system-python");
    let python_arg = python.display().to_string();
    p.uv(["venv", "--quiet", "--seed", "--python", "3.12", &python_arg]).run().success();
    p.uv(["pip", "install", "--quiet", "--python", &python_arg, "-e", "."]).run().success();
    let bin = python.join("bin");
    p.env("PATH", &format!("{}:{}:{}", bin.display(), p.sandbox_bin().display(), forge_tests::paths::base_path()));

    let run = p.check_changed();

    run.success().no_finding("t/types");
}

#[test]
fn s06_151_e_a_python_on_path_the_project_is_not_installed_in_is_no_environment() {
    let p = Project::new();
    p.file("setup.py", "from setuptools import setup\n\nsetup(name=\"app\", packages=[\"mylib\"])\n");
    p.file("mylib/__init__.py", "thing = 1\n").commit("init");
    let python = p.tmp().join("system-python");
    let python_arg = python.display().to_string();
    p.uv(["venv", "--quiet", "--python", "3.12", &python_arg]).run().success();
    p.env(
        "PATH",
        &format!("{}:{}:{}", python.join("bin").display(), p.sandbox_bin().display(), forge_tests::paths::base_path()),
    );

    let run = p.forge(["status"]);

    run.success().stdout_has(". (pypi): no environment found");
}

#[test]
fn s06_151_f_the_python_on_path_a_declared_package_is_installed_in_is_its_environment() {
    // a requirements.txt project never installed itself: its packages installed into the Python first on PATH, as
    // a container image's `pip install -r requirements.txt` does
    let p = Project::new();
    p.pack(&forge_tests::Pack::new("t").rule("types", forge_tests::fixtures::ty_rule()));
    p.file("requirements.txt", "six\n");
    p.file("app.py", "import six\n\nsix.ensure_text(b\"a\")\n").commit("init");
    p.file("app.py", "import six\n\nsix.ensure_text(b\"b\")\n").stage(&["app.py"]);
    let python = p.tmp().join("system-python");
    let python_arg = python.display().to_string();
    p.uv(["venv", "--quiet", "--python", "3.12", &python_arg]).run().success();
    p.uv(["pip", "install", "--quiet", "--python", &python_arg, "six"]).run().success();
    p.env(
        "PATH",
        &format!("{}:{}:{}", python.join("bin").display(), p.sandbox_bin().display(), forge_tests::paths::base_path()),
    );

    let run = p.check_changed();

    run.success().no_finding("t/types");
}

#[test]
fn s06_17_c_a_virtual_environment_the_project_is_not_installed_in_is_passed_over() {
    // `.venv` comes first by name but holds nothing of the project; `venv` holds it, whatever its name
    let p = with_tool(project_only(json!(null)));
    p.uv(["venv", "--quiet", "--python", "3.12", ".venv"]).run().success();
    venv_with_app(&p, "venv");
    copy_exe(&p, &real_git(), "venv/bin/gg");

    let run = p.forge(["status"]);

    run.success().stdout_has("found by venv");
}
