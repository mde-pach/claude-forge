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
