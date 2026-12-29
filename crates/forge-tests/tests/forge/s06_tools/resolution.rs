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

/// A Python project root with a virtual environment holding a copy of git as `.venv/bin/gg`.
fn venv_with_gg(p: &Project) {
    venv_with_app(p, ".venv");
    copy_exe(&real_git(), &p.path(".venv/bin/gg"));
}

/// A virtual environment at `dir` with the project `app` (setup.py) installed in it, editable.
fn venv_with_app(p: &Project, dir: &str) {
    p.file("setup.py", "from setuptools import setup\n\nsetup(name=\"app\", py_modules=[])\n");
    p.venv_with_project(dir);
}

#[test]
fn s06_12_a_version_is_kept_in_the_facts_cache_across_runs() {
    let p = with_tool(gg());

    p.check_all().exit(1);

    assert!(some_file_has(&p.facts_dir(), &git_version()), "{} holds git's version", p.facts_dir().display());
}

/// That a tool prints no version is an answer like another: it is asked once, not at every run.
#[test]
fn s06_12_b_that_a_tool_prints_no_version_is_kept_too() {
    let mut tool = gg();
    tool["version"] = json!({"args": ["-c", "alias.v=!echo asked >> \"$HOME/asked\"", "v"]});
    let p = with_tool(tool);

    p.check_all().exit(1);
    p.check_all().exit(1);

    let asked = std::fs::read_to_string(p.home().join("asked")).unwrap_or_default();
    assert_eq!(asked, "asked\n");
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
    let p = with_tool(unavailable());
    venv_with_gg(&p);

    let run = p.check_all();

    run.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s06_17_b_the_environment_is_the_virtual_environment_its_interpreter_runs_in() {
    let p = with_tool(unavailable());
    venv_with_app(&p, "env");
    copy_exe(&real_git(), &p.path("env/bin/gg"));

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

/// `gg` from the project, its PyPI package `gg`, then from `rest`.
fn declared_gg(rest: &[&str]) -> forge_tests::Value {
    let mut tool = gg();
    forge_tests::gg::from(&mut tool, &[&["project"], rest].concat());
    tool["package"] = json!("pypi:gg");
    tool
}

const DECLARES_GG: &str = "[project]\nname = \"app\"\nversion = \"0\"\ndependencies = [\"gg\"]\n";

#[test]
fn s06_20_a_a_tool_installed_in_the_units_environment_is_the_projects_declared_or_not() {
    let p = with_tool(declared_gg(&[]));
    venv_with_gg(&p);

    let undeclared = p.check_all();
    p.file("pyproject.toml", DECLARES_GG);
    let declared = p.check_all();

    // The bundled python pack is active too, and its type check fails on the made-up .venv: only `t` is judged.
    undeclared.exit(1).has_finding_at(RULE, "app.txt");
    declared.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s06_20_b_a_declared_tool_its_environment_lacks_runs_from_the_next_entry_with_a_note() {
    let p = with_tool(declared_gg(&["path"]));
    p.file("pyproject.toml", DECLARES_GG);
    // the project's environment: the project installed in it, its declared gg not
    p.file("setup.py", "from setuptools import setup\n\nsetup(py_modules=[])\n");
    p.venv(".venv").uv(["pip", "install", "--quiet", "--no-deps", "--python", ".venv", "-e", "."]).run().success();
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
fn s06_20_c_a_workspace_member_declares_what_its_project_root_declares() {
    let p = with_tool(declared_gg(&["path"]));
    // the root declares gg, and its environment has it
    venv_with_gg(&p);
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0\"\n\n[dependency-groups]\ndev = [\"gg\"]\n\n[tool.uv.workspace]\nmembers = [\"pkgs/a\"]\n",
    );
    // the member declares nothing; its own environment has the member installed, not gg
    p.file("pkgs/a/pyproject.toml", &pyproject("a"));
    p.file("pkgs/a/setup.py", "from setuptools import setup\n\nsetup(name=\"a\", py_modules=[])\n");
    p.file("pkgs/a/app.txt", "x\nTODO here\n");
    p.venv("pkgs/a/.venv");
    p.uv(["pip", "install", "--quiet", "--no-deps", "--python", "pkgs/a/.venv", "-e", "pkgs/a"]).run().success();
    on_path(&p, "extra-bin", "gg", &real_git());

    let run = p.check_all();

    run.exit(1).has_finding_at(RULE, "pkgs/a/app.txt");
    assert_note_starts(
        &run,
        "machine",
        "the project declares gg but its environment (pkgs/a/.venv) does not have it; Forge's gg ",
    );
}

#[test]
fn s06_22_a_path_entry_takes_the_first_of_its_programs() {
    let mut tool = gg();
    tool["programs"] = json!(["forge-test-no-such-program", "git"]);
    let p = with_tool(tool);

    let run = p.check_all();

    run.exit(1).has_finding_at(RULE, "app.txt");
}

/// A program that starts with `./` is the repository's: the nearest from the unit up that can run.
#[test]
fn s06_171_a_program_of_the_repository_is_the_nearest_from_the_unit_up() {
    let mut tool = gg();
    forge_tests::gg::from(&mut tool, &["project"]);
    tool["programs"] = json!(["./tools/gg"]);
    let p = with_tool(tool);
    copy_exe(&real_git(), &p.path("tools/gg"));
    p.file("lib/pyproject.toml", "[project]\nname = \"lib\"\nversion = \"0\"\n");
    p.file("lib/tools/gg", "not a program\n").file("lib/b.txt", "TODO\n");

    let run = p.check_all();

    run.exit(1);
    assert_eq!(run.finding_paths(RULE), ["app.txt", "lib/b.txt"]);
}

/// `gg`, whose `lint` is of the package's other program, `git-grep`: git run by that name is `git grep`.
fn with_two_programs() -> Project {
    let mut tool = declared_gg(&[]);
    tool["programs"] = json!(["gg", "git-grep"]);
    tool["operations"]["lint"]["program"] = json!("git-grep");
    tool["operations"]["lint"]["args"] = json!(["--no-index", "-n", "-e", "TODO", "--", "{files}"]);
    let p = with_tool(tool);
    venv_with_gg(&p);
    p
}

#[test]
fn s06_172_an_operation_runs_the_program_it_names() {
    let p = with_two_programs();
    copy_exe(&real_git(), &p.path(".venv/bin/git-grep"));

    let run = p.check_all();

    run.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s06_172_b_a_program_that_is_not_beside_the_first_is_not_installed() {
    let p = with_two_programs();
    // there, and not to be executed
    p.file(".venv/bin/git-grep", "#!/bin/sh\n");

    let run = p.check_all();

    run.no_finding(RULE);
    assert_note_starts(&run, "missing-tool", "skipped: git-grep is not installed (looked in ");
}

#[test]
fn s06_23_the_search_path_is_the_path_forge_started_with() {
    let mut tool = gg();
    forge_tests::gg::from(&mut tool, &["path"]);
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
    on_path(&p, "extra-bin", "actionlint", &pinned(ACTIONLINT));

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
    tool["operations"]["lint"]["args"] = json!(["grep", "--no-index", "-n", "-e", "FIXME", "--", "{files}"]);
    tool
}

#[test]
fn s06_26_a_the_first_substitute_whose_condition_holds_replaces_the_tool() {
    let p = Project::new();
    let mut tool = gg();
    tool["substitutes"] = json!({"gg2": {"files": ["use-gg2"]}});
    p.pack(&Pack::new("t").tool("gg", tool).tool("gg2", gg2()).rule("no-todo", run_rule("gg", "lint")));
    p.file("app.txt", "TODO one\nFIXME two\n");
    p.file("use-gg2", "");

    let run = p.check_all();

    assert_eq!(finding_tuples(&run, RULE), vec![("app.txt".to_string(), 2, "FIXME two".to_string())], "{run:?}");
}

#[test]
fn s06_27_notes_name_the_substitute_that_runs() {
    let p = Project::new();
    let mut tool = gg();
    tool["substitutes"] = json!({"gg2": {"files": ["use-gg2"]}});
    let mut sub = gg2();
    forge_tests::gg::from(&mut sub, &["project"]);
    p.pack(&Pack::new("t").tool("gg", tool).tool("gg2", sub).rule("no-todo", run_rule("gg", "lint")));
    p.file("app.txt", "TODO\n");
    p.file("use-gg2", "");

    let run = p.check_all();

    run.success();
    assert_note_starts(&run, "missing-tool", "skipped: gg2 is not installed");
}

/// The rule's note is the same either way (06.36); what the tool resolves to is seen in status.
#[test]
fn s06_28_an_uncovered_version_counted_as_absent_is_not_covered() {
    let project = |not_covered: Option<&str>| {
        let mut tool = released("99.0.0", json!(LINT_TODO));
        if let Some(not_covered) = not_covered {
            tool["releases"]["not_covered"] = json!(not_covered);
        }
        with_tool(tool)
    };
    let says = format!("no Forge tool file covers gg {} (Forge drives gg 99.0.0 and later)", git_version());
    let absent = project(Some("absent"));

    let run = absent.check_all();

    run.success().no_finding(RULE);
    assert_one_note(&run, "not-enforced", RULE, &format!("not enforced: {says}"));
    let missing = |p: &Project| p.status_json()["tools"]["missing"].to_string();
    assert!(missing(&absent).contains(&says), "the tool resolved: {}", missing(&absent));
    let resolves = missing(&project(None));
    assert!(!resolves.contains("\"gg\""), "without `not_covered`, the tool resolves: {resolves}");
}

#[test]
fn s06_29_a_not_installed_gives_exactly_one_note() {
    let mut tool = gg();
    tool["programs"] = json!(["forge-test-no-such-program"]);
    let p = with_tool(tool);

    let run = p.check_all();

    run.success();
    let notes = note_texts(&run, "missing-tool");
    assert_eq!(notes.len(), 1, "{run:?}");
    assert!(notes[0].starts_with("skipped: gg is not installed (looked in "), "{run:?}");
}

/// A tool that has no version to say answers all the same: it is the newest release its file was proven on.
#[test]
fn s06_29_c_a_tool_that_prints_no_version_is_the_newest_its_file_was_proven_on() {
    let mut tool = gg();
    tool["version"] = json!({"args": ["rev-parse", "--is-inside-work-tree"]});
    let p = with_tool(tool);

    let run = p.check_all();

    run.exit(1);
    assert_eq!(run.finding_paths(RULE), ["app.txt"], "{run:?}");
    // nothing its file says depends on the release: nothing is assumed
    assert!(
        !run.notes().iter().any(|n| n["text"].as_str().is_some_and(|t| t.contains("prints no version"))),
        "{run:?}"
    );
}

#[test]
fn s06_29_d_a_release_that_is_assumed_is_said_where_the_file_changes_by_release() {
    let mut tool = released("1.0.0", json!({"1.0.0": ["grep", "-e", "nothing", "--", "{files}"], "2.0.0": LINT_TODO}));
    tool["version"] = json!({"args": ["rev-parse", "--is-inside-work-tree"]});
    let p = with_tool(tool);

    let run = p.check_all();

    run.exit(1).has_finding_at(RULE, "app.txt");
    let says = "gg prints no version; Forge drives it as 99.0.0, the newest it knows";
    assert!(run.notes().iter().any(|n| n["text"] == says), "{run:?}");
}

#[test]
fn s06_29_b_a_version_that_cannot_be_read_is_version_unreadable() {
    let mut tool = gg();
    tool["version"] = json!({"args": ["rev-parse", "--verify", "--quiet", "no-such-branch"]});
    let p = with_tool(tool);

    let run = p.check_all();

    run.success().no_finding(RULE);
    assert_note_starts(&run, "missing-tool", "skipped: the version of gg could not be read (`");
}

#[test]
fn s06_30_an_unavailable_tool_passes_its_rule_with_the_note_attached() {
    let tool = unavailable();
    let p = with_tool(tool);

    let run = p.check_all();

    run.success().no_finding(RULE);
    assert_eq!(run.json()["status"], "pass", "{run:?}");
    assert!(run.notes().iter().any(|n| n["kind"] == "missing-tool" && n["about"] == RULE), "{run:?}");
}

#[test]
fn s06_31_a_missing_tool_is_named_by_its_label() {
    let mut tool = unavailable();
    tool["label"] = json!("gg 9 or later");
    let p = with_tool(tool);

    let run = p.check_all();

    assert_note_starts(&run, "missing-tool", "skipped: gg 9 or later is not installed (looked in ");
}

/// An [`acmeeco_project`] whose environment is `acme-env`, holding gg, and whose manager runs the project's tools
/// with `launch`.
fn launched(launch: forge_tests::Value) -> Project {
    let p = acmeeco_project(json!([{"dir": "acme-env"}]), json!({"launch": launch}));
    env_with_gg(&p.path("acme-env"));
    p
}

#[test]
fn s06_18_a_managers_launch_runs_the_project_tool_it_has() {
    // the launch logs each run in .git (outside the tree Forge reads), then runs git as the tool
    let p = launched(json!(["sh", "-c", "echo \"$0\" >> .git/launched.log; exec git \"$@\"", "{program}"]));

    let run = p.check_all();

    run.exit(1).has_finding_at(RULE, "app.txt");
    assert_eq!(p.read(".git/launched.log").lines().next(), Some("gg"));
}

#[test]
fn s06_14_a_launchers_version_is_asked_in_each_units_directory() {
    // the launcher runs the release each package's `release` file names, and none where there is no such file
    let script = "read v < release || exit 3; [ \"$1\" = --version ] && exec echo \"gg version $v\"; exec git \"$@\"";
    let p = launched(json!(["sh", "-c", script, "{program}"]));
    p.remove("app.txt");
    // `gg`'s tool file covers one of the two
    for (unit, release) in [("one", "2.40.0"), ("two", "0.9.0")] {
        p.file(&format!("{unit}/pyproject.toml"), &pyproject(unit)).file(&format!("{unit}/acme.lock"), "");
        p.file(&format!("{unit}/release"), &format!("{release}\n")).file(&format!("{unit}/app.txt"), "TODO\n");
        env_with_gg(&p.path(&format!("{unit}/acme-env")));
    }

    let run = p.check_all();

    assert_eq!(run.exit(1).finding_paths(RULE), ["one/app.txt"]);
    assert!(run.output().contains("no Forge tool file covers gg 0.9.0"), "{run:?}");
}

/// `gg` matching the lines its value `patterns` names (`-e <pattern>` each), which `lister` (git) reads from
/// `patterns.cfg`'s `acme.pattern` keys, one per line.
fn with_patterns() -> Project {
    let mut lister = gg();
    lister["operations"] = json!({"list": {"args": ["config", "--file", "patterns.cfg", "--get-all", "acme.pattern"]}});
    let mut tool = gg();
    tool["operations"]["lint"]["args"] = json!(["grep", "--no-index", "-n", "{patterns:-e}", "--", "{files}"]);
    tool["values"] = json!({"patterns": {
        "run": "lister/list",
        "kept_by": ["patterns.cfg"]
    }});
    let p = Project::new();
    p.pack(&Pack::new("t").tool("gg", tool).tool("lister", lister).rule("no-todo", run_rule("gg", "lint")));
    p.file("app.txt", "x\nFIXME here\n");
    p
}

#[test]
fn s06_150_a_tool_of_another_ecosystem_is_told_the_units_environment() {
    // gg, an npm package, checks a Python project (as Pyright does): the Python environment's version is the pattern
    let mut tool = gg();
    tool["package"] = json!("npm:gg");
    tool["operations"]["lint"]["args"] =
        json!(["grep", "--no-index", "-n", "{environment.version:-e}", "--", "{files}"]);
    let p = with_tool(tool);
    venv_with_app(&p, ".venv");
    p.file("app.txt", "x\nruns on 3.12\n");

    let run = p.check_all();

    run.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s06_151_a_a_value_taken_from_a_tool_is_its_output_one_item_per_line() {
    let p = with_patterns();
    p.file("patterns.cfg", "[acme]\n\tpattern = FIXME\n");

    let run = p.check_all();

    run.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s06_151_b_a_provider_that_fails_gives_nothing_with_a_note() {
    let p = with_patterns();

    let run = p.check_all();

    run.no_finding(RULE);
    assert_note_starts(&run, "machine", "gg: lister gave nothing (exit 1");
}

#[test]
fn s06_151_c_ty_resolves_modules_an_editable_installs_import_hook_serves() {
    // setuptools maps `mylib` to the folder `code`: no .pth path can serve that, so its editable install writes an
    // import hook (a finder), which ty cannot run; pep660-static gives ty the folder it serves
    let p = editable_project();
    p.stage(&["app.py", "code/__init__.py"]);
    let site = p.path(".venv/lib/python3.12/site-packages");
    let finder = std::fs::read_dir(&site).into_iter().flatten().flatten().any(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        name.starts_with("__editable__") && name.ends_with("_finder.py")
    });
    assert!(finder, "setuptools wrote no editable finder in {}", site.display());

    let run = p.check_changed();

    run.success().no_finding("t/types");
}

/// A pip project (setup.py) with no `.venv` and no VIRTUAL_ENV, and a Python outside the repository first on PATH, as
/// in a container's system Python; the project installed in it when `installed`.
fn with_global_python(installed: bool) -> Project {
    let p = Project::new();
    p.file("setup.py", "from setuptools import setup\n\nsetup(name=\"app\", packages=[\"mylib\"])\n");
    p.file("mylib/__init__.py", "thing = 1\n").commit("init");
    let python = p.tmp().join("system-python");
    let dir = python.display().to_string();
    if installed {
        p.venv_with_project(&dir);
    } else {
        p.venv(&dir);
    }
    p.prepend_path(&python.join("bin"));
    p
}

#[test]
fn s06_151_d_a_global_python_the_project_is_installed_in_is_no_environment() {
    with_global_python(true).forge(["status"]).success().stdout_has(". (pypi): no environment found");
}

#[test]
fn s06_151_e_a_python_on_path_the_project_is_not_installed_in_is_no_environment() {
    with_global_python(false).forge(["status"]).success().stdout_has(". (pypi): no environment found");
}

#[test]
fn s06_17_c_a_virtual_environment_the_project_is_not_installed_in_is_passed_over() {
    // `.venv` comes first by name but holds nothing of the project; `venv` holds it, whatever its name
    let p = with_tool(unavailable());
    p.venv(".venv");
    venv_with_app(&p, "venv");
    copy_exe(&real_git(), &p.path("venv/bin/gg"));

    let run = p.forge(["status"]);

    run.success().stdout_has("found by venv");
}

#[test]
fn s06_21_playwright_runs_from_the_projects_bin_under_buns_runtime() {
    // Bun's runtime asked for: gg, whose source names no runtime, runs through it; Playwright, whose source names
    // Node's, does not
    let p = Project::new();
    let script = |tool: &str| {
        json!({
            "description": format!("{tool} passes."),
            "enforce": [{"run": if tool == "gg" { "gg/lint".to_owned() } else { format!("{tool}/test") }, "phase": "lint"}],
            "tests": {"match": [file_case("a.txt", "x\n")]}
        })
    };
    p.pack(&Pack::new("t").tool("gg", unavailable()).rule("gg", script("gg")).rule("e2e", script("playwright")));
    p.file("package.json", "{\"name\": \"app\", \"devDependencies\": {\"@playwright/test\": \"1.64.1\"}}\n");
    p.file("bun.lock", "{\"lockfileVersion\": 1, \"workspaces\": {}, \"packages\": {}}\n");
    p.file("bunfig.toml", "[run]\nbun = true\n");
    p.file("node_modules/@playwright/test/package.json", "{\"name\": \"@playwright/test\", \"version\": \"1.64.1\"}\n");
    copy_exe(&real_git(), &p.path("node_modules/.bin/gg"));
    write_exe(
        &p.path("node_modules/.bin/playwright"),
        "#!/bin/sh\n[ \"$1\" != --version ] || echo \"Version 1.64.1\"\n",
    );
    let log = p.debug_log();

    p.check_all();

    let runs = log.take();
    let ran = |words: &[&str]| {
        let command = |r: &forge_tests::Value| {
            let args: Vec<&str> = r["args"].as_array().into_iter().flatten().filter_map(|a| a.as_str()).collect();
            format!("{} {}", r["ran"].as_str().unwrap_or_default(), args.join(" "))
        };
        runs.iter().map(command).any(|c| words.iter().all(|w| c.contains(w)))
    };
    assert!(ran(&["run --bun gg"]), "gg runs on Bun: {runs:#?}");
    assert!(ran(&["node_modules/.bin/playwright test --reporter=line"]), "{runs:#?}");
    assert!(!ran(&["--bun playwright"]), "{runs:#?}");
}
