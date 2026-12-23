//! What a pack extension reports: every finding, each where it is.

use forge_tests::http::{HttpServer, Reply, write_mirror_config};

use super::*;

#[test]
fn s08_50_b_a_pack_extension_leaves_the_cap_to_the_run() {
    // the change renames an option seven doc lines name
    let p = Project::new();
    p.file("app/settings.py", "class Settings:\n    http_timeout: float = 30\n");
    let lines: String = (1..=7).map(|n| format!("Case {n}: raise `http_timeout`.\n")).collect();
    p.file("README.md", &lines).commit("init");
    let s = turn(&p);
    p.file("app/settings.py", "class Settings:\n    request_timeout: float = 30\n");

    let stop = s.stop();

    for n in 1..=7 {
        stop.blocks(&format!("README.md:{n} mentions http_timeout"));
    }
}

#[test]
fn s08_58_a_a_new_dependency_is_reported_where_it_is_declared() {
    // the registry knows no package; the name is a keyword too, above the dependencies
    let registry = HttpServer::serve(|_| Reply::status(404));
    let p = Project::new();
    write_mirror_config(&p.config_root(), &registry.url);
    let pyproject = "[project]\nname = \"shop\"\nversion = \"0.1.0\"\nkeywords = [\"shopkit\"]\ndependencies = []\n";
    p.file("pyproject.toml", pyproject).commit("init");
    p.file("pyproject.toml", &pyproject.replace("= []", "= [\n    \"shopkit>=1\",\n]"));
    p.stage_all();

    let run = p.check_changed();

    let found = finding_tuples(&run, "supply-chain/new-pypi-dep-exists");
    assert_eq!(found.iter().map(|(_, line, _)| *line).collect::<Vec<_>>(), [6], "{run:?}");
}

#[test]
fn s08_58_b_a_deleted_module_s_dunder_is_a_public_name() {
    let p = Project::new();
    p.file(
        "pyproject.toml",
        "[project]\nname = \"acme\"\nversion = \"1.0.0\"\nclassifiers = [\"Programming Language :: Python :: 3\"]\n\n[build-system]\nrequires = [\"hatchling\"]\nbuild-backend = \"hatchling.build\"\n",
    );
    p.file("src/acme/about.py", "__all__ = [\"__version__\"]\n\n__version__ = \"1.0\"\n").commit("init");
    p.remove("src/acme/about.py");
    p.stage_all();

    let run = p.check_changed();

    run.has_finding_at("python/library/deprecation-shim", "src/acme/about.py");
}

/// 08.60: a function whose declared tool is not here is a skip with the tool's own note, as the rule's own tool is.
#[test]
fn s08_60_a_function_whose_tool_is_not_here_is_skipped_with_what_to_do() {
    let p = Project::new();
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0\"\nrequires-python = \">=3.12\"\ndependencies = []\n",
    );
    p.file("uv.lock", "version = 1\n").commit("init");

    let run = p.cold(["check", "--all", "--json"]).env("FORGE_NO_DOWNLOAD", "1").run();

    let notes = run.notes();
    let note = notes.iter().find(|n| n["about"] == "python/uv/lock-sync").unwrap_or_else(|| panic!("a note: {run:?}"));
    assert_eq!(note["kind"], "missing-tool", "{note}");
    assert_eq!(note["next"]["say"], "claude-forge apply", "{note}");
}

#[test]
fn s08_71_code_a_change_moves_does_not_bring_its_findings_along() {
    let p = Project::new();
    let dead = |name: &str| format!("def {name}():\n    return 1\n");
    p.file("pyproject.toml", "[project]\nname = \"app\"\nversion = \"0\"\n");
    p.file("app/util.py", &dead("old_helper")).file("app/main.py", "print(1)\n").commit("init");
    fs::remove_file(p.path("app/util.py")).expect("util.py goes");
    p.file("app/helpers.py", &(dead("old_helper") + "\n\n" + &dead("new_helper")));
    p.stage(&["app/util.py", "app/helpers.py"]);

    let run = p.check_changed();

    let found: Vec<String> = run.findings_of("python/no-dead-code").iter().map(|f| f["message"].to_string()).collect();
    assert!(matches!(&found[..], [one] if one.contains("new_helper")), "{found:#?}\n{run:?}");
}

#[test]
fn s08_57_a_change_outside_the_unit_is_not_taken_for_its_file_of_the_same_name() {
    let p = Project::new();
    let manifest = |name: &str| format!("[project]\nname = \"{name}\"\nversion = \"0\"\n");
    p.file("pyproject.toml", &manifest("root")).file("README.md", "# Root\n");
    p.file("pkg/pyproject.toml", &manifest("pkg")).file("pkg/README.md", "# Pkg\n\nCall `load_everything()`.\n");
    p.file("pkg/app.py", "def load_everything():\n    return 1\n\n\nprint(load_everything())\n").commit("init");
    p.apply();
    p.commit("apply");
    let s = p.session();
    s.prompt("rename it");
    p.file("README.md", "# The root\n");
    p.file("pkg/app.py", "def load_all_of_it():\n    return 1\n\n\nprint(load_all_of_it())\n");

    // the unit's own README.md did not change: it is still searched for the name that went
    s.stop().blocks("README.md:3 mentions load_everything");
}
