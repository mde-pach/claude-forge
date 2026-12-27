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
fn s08_70_b_pack_code_is_given_no_symbolic_link() {
    // what the link leads to is read at its own path, once
    let p = Project::new();
    p.file("app/settings.py", "class Settings:\n    http_timeout: float = 30\n");
    p.file("README.md", "Raise `http_timeout` on slow networks.\n");
    std::os::unix::fs::symlink("README.md", p.path("GUIDE.md")).expect("a link");
    p.commit("init");
    let s = turn(&p);
    p.file("app/settings.py", "class Settings:\n    request_timeout: float = 30\n");

    s.stop().blocks("README.md:1 mentions http_timeout").context_lacks("GUIDE.md");
}

#[test]
fn s08_65_b_an_extension_reads_the_settings_of_its_own_pack_whatever_rule_calls_it() {
    // a rule of the project running the docker/compose pack's extension, which the pack's setting tells to leave `db`
    let p = Project::new();
    p.rule(
        "containers",
        json!({
            "description": "The tests start their services.",
            "scope": {"files": ["tests/**/*.py"]},
            "enforce": [{"run": "forge/testcontainers-advice", "phase": "lint"}],
            "tests": {"match": [file_case("tests/test_a.py", "x = 1\n")]},
        }),
    );
    p.file("compose.yaml", "services:\n  db:\n    image: postgres:17\n");
    p.file(
        "pyproject.toml",
        "[project]\nname = \"shop\"\nversion = \"0\"\ndependencies = [\"psycopg>=3.2\"]\n\n[dependency-groups]\ndev = [\"pytest>=8\"]\n",
    );
    p.file("tests/test_orders.py", "import psycopg\n");

    p.check_all().has_finding("containers");

    p.forge_yaml(json!({"settings": {"docker/compose": {"not-dependencies": ["db"]}}}));
    p.check_all().no_finding("containers");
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

/// 04.72: every Python file that declares packages is judged, wherever it is in the unit.
#[rstest::rstest]
#[case::requirements("requirements.txt", "left==1.0\n", "left==1.0\nshopkit==1.0\n", 2)]
#[case::in_a_directory("docs/requirements.txt", "left==1.0\n", "left==1.0\nshopkit==1.0\n", 2)]
#[case::of_a_directory("docs/requirements/dev.txt", "-r base.txt\n", "-r base.txt\n\nshopkit>=1 # why\n", 3)]
#[case::the_public_index(
    "requirements.txt",
    "-i https://pypi.org/simple\n",
    "-i https://pypi.org/simple\nshopkit\n",
    2
)]
#[case::pipfile(
    "Pipfile",
    "[[source]]\nurl = \"https://pypi.org/simple\"\nname = \"pypi\"\n\n[packages]\n",
    "[[source]]\nurl = \"https://pypi.org/simple\"\nname = \"pypi\"\n\n[packages]\nshopkit = \"*\"\n",
    6
)]
fn s08_58_d_a_new_dependency_is_reported_in_every_python_manifest(
    #[case] file: &str,
    #[case] base: &str,
    #[case] now: &str,
    #[case] line: u64,
) {
    let registry = HttpServer::serve(|_| Reply::status(404));
    let p = Project::new();
    write_mirror_config(&p.config_root(), &registry.url);
    p.file("app.py", "x = 1\n").file(file, base).commit("init");
    p.file(file, now);
    p.stage_all();

    let run = p.check_changed();

    let found = finding_tuples(&run, "supply-chain/new-pypi-dep-exists");
    assert_eq!(found.iter().map(|(f, l, _)| (f.as_str(), *l)).collect::<Vec<_>>(), [(file, line)], "{run:?}");
}

/// What another index than PyPI may serve, or a source that is no index, is not looked up on PyPI.
#[rstest::rstest]
#[case::index("requirements.txt", "--index-url https://pypi.acme.internal/simple\nacme-lib==1.0\n")]
#[case::index_beside_pypi("requirements.txt", "--extra-index-url=https://pypi.acme.internal/simple\nacme-lib==1.0\n")]
#[case::index_of_an_included_file("docs/requirements.txt", "-r ../base.in\nacme-lib==1.0\n")]
#[case::generated("requirements.txt", "# This file is autogenerated by pip-compile with Python 3.13\nacme-lib==1.0\n")]
#[case::url("requirements.txt", "acme-lib @ https://example.com/acme_lib-1.0-py3-none-any.whl\n")]
#[case::pipfile(
    "Pipfile",
    "[[source]]\nurl = \"https://pypi.acme.internal/simple\"\nname = \"acme\"\n\n[packages]\nacme-lib = \"*\"\n"
)]
fn s08_65_c_a_new_dependency_another_index_serves_is_not_looked_up(#[case] file: &str, #[case] text: &str) {
    let registry = HttpServer::serve(|_| Reply::status(404));
    let p = Project::new();
    write_mirror_config(&p.config_root(), &registry.url);
    p.file("app.py", "x = 1\n").file("base.in", "-i https://pypi.acme.internal/simple\n").commit("init");
    p.file(file, text);
    p.stage_all();

    let run = p.check_changed();

    run.no_finding("supply-chain/new-pypi-dep-exists");
    assert!(!registry.paths().iter().any(|path| path.contains("acme")), "{:?}", registry.paths());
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

/// 08.60: a function given a lock no manager writes, and an extension given a file that is no UTF-8 text: each says so for its
/// rule, and neither fails the run nor keeps another rule from running.
#[test]
fn s08_60_b_a_function_or_an_extension_that_fails_is_a_note_and_never_fails_the_run() {
    let p = Project::new();
    let function = json!({"run": "forge/lock-sync", "with": {"tool": "nopm"}, "phase": "lint"});
    p.pack(
        &Pack::new("t")
            .rule("no-todo", grep_rule("TODO"))
            .rule("function", rule_with("The lock is in sync.", function, "x\n"))
            .rule("extension", nonroot_rule()),
    );
    fs::write(p.path("Dockerfile"), b"# caf\xe9\nFROM alpine:3.20\n").expect("a Latin-1 Dockerfile");

    p.file("app.txt", "x\n");

    let run = p.check_all();

    run.success().ran(RULE);
    let failed = of_kind(&run.notes(), "forge-failure");
    let about: Vec<_> = failed.iter().map(|n| n["about"].as_str().unwrap_or_default()).collect();
    assert!(["t/extension", "t/function"].iter().all(|rule| about.contains(rule)), "{failed:#?}");
}

#[test]
fn s08_71_a_code_a_change_moves_does_not_bring_its_findings_along() {
    let p = Project::new();
    let dead = |name: &str| format!("def {name}():\n    return 1\n");
    p.file("pyproject.toml", PYPROJECT);
    p.file("app/util.py", &dead("old_helper")).file("app/main.py", "print(1)\n").commit("init");
    fs::remove_file(p.path("app/util.py")).expect("util.py goes");
    p.file("app/helpers.py", &(dead("old_helper") + "\n\n" + &dead("new_helper")));
    p.stage(&["app/util.py", "app/helpers.py"]);

    let run = p.check_changed();

    let found = run.finding_messages("python/no-dead-code");
    assert!(matches!(&found[..], [one] if one.contains("new_helper")), "{found:#?}\n{run:?}");
}

#[test]
fn s08_57_a_change_outside_the_unit_is_not_taken_for_its_file_of_the_same_name() {
    let p = Project::new();
    p.file("pyproject.toml", &pyproject("root")).file("README.md", "# Root\n");
    p.file("pkg/pyproject.toml", &pyproject("pkg")).file("pkg/README.md", "# Pkg\n\nCall `load_everything()`.\n");
    p.file("pkg/app.py", "def load_everything():\n    return 1\n\n\nprint(load_everything())\n").commit_applied();
    let s = p.session().prompted("rename it");
    p.file("README.md", "# The root\n");
    p.file("pkg/app.py", "def load_all_of_it():\n    return 1\n\n\nprint(load_all_of_it())\n");

    // the unit's own README.md did not change: it is still searched for the name that went
    s.stop().blocks("README.md:3 mentions load_everything");
}

/// 08.71: a tool that can read other texts for files is run at the base in the working tree, whatever git ignores there;
/// the units that share a run (08.67) share that one too.
#[test]
fn s08_71_b_dead_code_a_change_leaves_elsewhere_is_found_beside_a_large_ignored_directory() {
    let p = Project::new();
    p.file(".gitignore", "/data/\n");
    for unit in ["", "svc/"] {
        p.file(&format!("{unit}pyproject.toml"), PYPROJECT);
        p.file(&format!("{unit}app/util.py"), "def helper():\n    return 1\n\n\ndef already():\n    return 2\n");
        p.file(&format!("{unit}app/main.py"), "from app.util import helper\n\nprint(helper())\n");
    }
    p.commit("init");
    // past what a copy of the base tree takes; sparse, so it takes no room
    fs::create_dir(p.path("data")).expect("data/");
    fs::File::create(p.path("data/set.bin")).and_then(|f| f.set_len(300 << 20)).expect("data/set.bin");
    p.file("app/main.py", "print(1)\n").file("svc/app/main.py", "print(1)\n").stage_all();

    let run = p.check_changed();

    let mut found: Vec<(String, String)> = Vec::new();
    for (path, _, message) in finding_tuples(&run, "python/no-dead-code") {
        found.push((path, message.split('`').nth(1).unwrap_or_default().to_owned()));
    }
    found.sort();
    let helper = |path: &str| (path.to_owned(), "helper".to_owned());
    assert_eq!(found, [helper("app/util.py"), helper("svc/app/util.py")], "{run:?}");
}

/// 08.44: a tool an extension runs on the base tree has the variables that make the environment import from the copy.
#[test]
fn s08_44_d_an_import_cycle_is_found_in_a_project_installed_editable() {
    let p = Project::new();
    p.file(".gitignore", ".venv/\n");
    p.file(
        "pyproject.toml",
        "[project]\nname = \"shop\"\nversion = \"0.1.0\"\nrequires-python = \">=3.11\"\n\n\
         [dependency-groups]\ndev = [\"import-linter==2.16\"]\n\n\
         [build-system]\nrequires = [\"hatchling\"]\nbuild-backend = \"hatchling.build\"\n\n\
         [tool.importlinter]\nroot_package = \"shop\"\n\n\
         [[tool.importlinter.contracts]]\nname = \"Siblings\"\ntype = \"acyclic_siblings\"\nancestors = [\"shop\"]\n",
    );
    p.file("src/shop/__init__.py", "").file("src/shop/orders/__init__.py", "").file("src/shop/billing/__init__.py", "");
    p.file("src/shop/billing/invoice.py", "def total() -> int:\n    return 1\n");
    p.file(
        "src/shop/orders/cart.py",
        "from shop.billing.invoice import total\n\n\ndef checkout() -> int:\n    return total()\n",
    );
    p.uv(["sync", "--quiet", "--python", "3.12"]).run().success();
    p.commit("init");
    p.file(
        "src/shop/billing/refund.py",
        "from shop.orders.cart import checkout\n\n\ndef refund() -> int:\n    return -checkout()\n",
    );
    p.stage_all();

    let run = p.check_changed();

    run.has_finding("python/import-linter/contracts");
}

/// 08 Formats, `new_dependencies`: what one declaration of a new package leaves out, another says.
#[test]
fn s08_65_a_new_dependency_poetry_takes_from_a_private_source_is_not_looked_up() {
    let registry = HttpServer::serve(|_| Reply::status(404));
    let p = Project::new();
    write_mirror_config(&p.config_root(), &registry.url);
    let pyproject = "[project]\nname = \"shop\"\nversion = \"0.1.0\"\ndependencies = []\n\n\
                     [[tool.poetry.source]]\nname = \"acme\"\nurl = \"https://pypi.acme.internal/simple\"\npriority = \"explicit\"\n";
    p.file("pyproject.toml", pyproject).commit("init");
    let added = pyproject.replace("= []", "= [\"acme-internal>=1.0\"]");
    p.file("pyproject.toml", &format!("{added}\n[tool.poetry.dependencies]\nacme-internal = {{source = \"acme\"}}\n"));
    p.stage_all();

    let run = p.check_changed();

    run.no_finding("supply-chain/new-pypi-dep-exists");
    assert!(!registry.paths().iter().any(|path| path.contains("acme")), "{:?}", registry.paths());
}

#[test]
fn s08_58_c_a_registry_s_time_is_read_in_every_form_and_said_as_its_utc_day() {
    // each package, when the registry says it was uploaded, and the day reported
    const UPLOADS: [(&str, &str, Option<&str>); 10] = [
        ("fraction", "2024-05-01T12:00:00.123456Z", Some("2024-05-01")),
        ("seconds", "2024-05-01T12:00:00Z", Some("2024-05-01")),
        ("no-offset", "2024-05-01T23:59:59", Some("2024-05-01")),
        ("a-space", "2024-12-31 23:59", Some("2024-12-31")),
        ("day-alone", "2024-02-29", Some("2024-02-29")),
        ("day-utc", "2000-03-01Z", Some("2000-03-01")),
        ("west", "2024-02-28T23:30:00-02:00", Some("2024-02-29")),
        ("east", "2025-01-01T01:00:00.5+0530", Some("2024-12-31")),
        ("first-day", "1970-01-01T00:00:00+00:00", Some("1970-01-01")),
        ("no-time", "yesterday", None),
    ];
    let registry = HttpServer::serve(|r| {
        let named = |(name, _, _): &&(&str, &str, Option<&str>)| r.path.ends_with(&format!("/pypi/{name}/json"));
        let Some((_, uploaded, _)) = UPLOADS.iter().find(named) else { return Reply::status(404) };
        let releases = json!({"1.0": [{"upload_time_iso_8601": uploaded, "yanked": false}]});
        Reply::ok(Some("application/json"), json!({"releases": releases}).to_string())
    });
    let p = Project::new();
    write_mirror_config(&p.config_root(), &registry.url);
    p.rule(
        "young",
        json!({
            "description": "A new dependency is a century old.",
            "scope": {"files": ["**/pyproject.toml"]},
            "enforce": [{"run": "forge/new-deps", "with": {"ecosystem": "pypi", "cooldown": "36500d"}, "phase": "lint"}],
            "tests": {"match": [file_case("pyproject.toml", "")]},
        }),
    );
    let manifest = |deps: &str| format!("[project]\nname = \"shop\"\nversion = \"0\"\ndependencies = [{deps}]\n");
    p.file("pyproject.toml", &manifest("")).commit("init");
    let names: Vec<String> = UPLOADS.iter().map(|(name, ..)| format!("\"{name}\"")).collect();
    p.file("pyproject.toml", &manifest(&names.join(", ")));
    p.stage_all();

    let run = p.check_changed();

    let mut said = run.finding_messages("young");
    said.sort();
    let day = |(name, _, day): &(&str, &str, Option<&str>)| {
        day.map(|d| format!("{name} was first uploaded {d}, less than 36500 days ago; a new package needs the user's review before it is used"))
    };
    let mut want: Vec<String> = UPLOADS.iter().filter_map(day).collect();
    want.sort();
    assert_eq!(said, want);
}
