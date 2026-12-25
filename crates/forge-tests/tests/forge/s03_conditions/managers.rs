//! 03.66–03.69 with the package managers the bundled packs name. The Python ones are real (uv pinned, Poetry, PDM and
//! Pipenv installed by it): each finds the environment its manager made where the manager put it, and ty type-checks
//! with it. A dependency the project declares that ty cannot resolve is the note `dependencies are not installed in
//! the environment Forge type-checks with` (08.45): its absence says ty ran with the environment that holds it. The
//! JavaScript ones are judged from their files, as `forge status` says (a launch runs as 06.18's test shows).

use forge_tests::files::tree;
use forge_tests::report::note_texts;
use forge_tests::uv::{pypi_mirror, python, python312, tool_bin};
use forge_tests::{Pack, Project};

const RULE: &str = "t/types";
const RULE_PACK: &str = "t";
const NOT_INSTALLED: &str = "dependencies are not installed in the environment Forge type-checks with";

fn installed_note(run: &forge_tests::Run) -> bool {
    note_texts(run, "machine").iter().any(|t| t.starts_with(NOT_INSTALLED))
}

#[test]
fn s03_66_c_uv_s_environment_is_where_uv_project_environment_puts_it() {
    let p = forge_tests::uv::six_project(RULE_PACK, "");
    let outside = p.tmp().join("uv-env");
    let at = outside.display().to_string();
    p.uv(["sync", "--quiet", "--python", "3.12"]).env("UV_PROJECT_ENVIRONMENT", at.clone()).run().success();

    let unset = p.check_changed();
    p.env("UV_PROJECT_ENVIRONMENT", &at);
    let set = p.check_changed();

    assert!(installed_note(&unset), "without the variable, no environment holds six: {unset:?}");
    set.success().no_finding(RULE);
    assert!(!installed_note(&set), "ty ran without uv's environment: {set:?}");
}

/// A project declaring `six` whose `app.py` uses it (committed, then changed and staged), with ty's rule; `manifest`
/// is its manager's file (`pyproject.toml`, `Pipfile`).
fn six_app(manifest: &str, text: &str) -> Project {
    let p = Project::new();
    p.pack(&Pack::new("t").rule("types", forge_tests::fixtures::ty_rule()));
    p.file(manifest, text);
    p.file("app.py", "import six\n\nsix.ensure_text(b\"a\")\n").commit("init");
    p.file("app.py", "import six\n\nsix.ensure_text(b\"b\")\n").stage(&["app.py"]);
    p
}

#[test]
fn s03_68_b_poetry_is_asked_where_its_environment_is() {
    let bin = tool_bin("poetry==2.5.3");
    let p = six_app(
        "pyproject.toml",
        &format!(
            "[project]\nname = \"app\"\nversion = \"0\"\nrequires-python = \">=3.12\"\ndependencies = [\"six\"]\n\n\
             [tool.poetry]\npackage-mode = false\n\n[[tool.poetry.source]]\nname = \"mirror\"\nurl = \"{}\"\npriority = \"primary\"\n",
            pypi_mirror()
        ),
    );
    // Poetry keeps its environments in a folder of its own, outside the repository
    let envs = p.tmp().join("poetry-envs").display().to_string();
    let cache = forge_tests::paths::shared_cache().join("harness/poetry-cache").display().to_string();
    let poetry = |args: &[&str]| {
        p.program(bin.join("poetry"))
            .args(args)
            .env("POETRY_VIRTUALENVS_PATH", envs.clone())
            .env("POETRY_CACHE_DIR", cache.clone())
            .run()
            .success();
    };
    poetry(&["env", "use", &python312().display().to_string()]);
    poetry(&["lock"]);
    poetry(&["install", "--quiet"]);
    p.env("POETRY_VIRTUALENVS_PATH", &envs).env("POETRY_CACHE_DIR", &cache);

    let without = p.check_changed();
    p.prepend_path(&bin);
    let asked = p.check_changed();

    assert!(
        installed_note(&without),
        "without Poetry, the ecosystem's lookup finds no environment holding six: {without:?}"
    );
    asked.success();
    assert!(!installed_note(&asked), "ty ran without Poetry's environment: {asked:?}");
}

#[test]
fn s03_67_b_pdm_s_saved_interpreter_file_names_its_environment() {
    let bin = tool_bin("pdm==2.29.8");
    let p = six_app(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0\"\nrequires-python = \">=3.12\"\ndependencies = [\"six\"]\n\n\
         [tool.pdm]\ndistribution = false\n",
    );
    p.file(".gitignore", ".pdm-python\n");
    // PDM's environment outside the repository, named in .pdm-python by `pdm use`
    let at = p.tmp().join("pdm-envs").display().to_string();
    let pdm = |args: &[&str]| {
        p.program(bin.join("pdm"))
            .args(args)
            .env("PDM_VENV_IN_PROJECT", "false")
            .env("PDM_VENV_LOCATION", at.clone())
            .env("PDM_PYPI_URL", pypi_mirror())
            .env("PDM_CACHE_DIR", forge_tests::paths::shared_cache().join("harness/pdm-cache").display().to_string())
            .run()
            .success();
    };
    pdm(&["use", "-f", &python312().display().to_string()]);
    pdm(&["install", "--quiet"]);

    let run = p.check_changed();

    assert!(p.exists(".pdm-python"), "PDM saved no interpreter");
    run.success();
    assert!(!installed_note(&run), "ty ran without PDM's environment: {run:?}");
}

#[test]
fn s03_68_c_pipenv_is_asked_where_its_environment_is() {
    let bin = tool_bin("pipenv==2026.12.6");
    let p = six_app(
        "Pipfile",
        &format!(
            "[[source]]\nurl = \"{}\"\nverify_ssl = true\nname = \"mirror\"\n\n[packages]\nsix = \"*\"\n",
            pypi_mirror()
        ),
    );
    // Pipenv keeps its environments in a hashed folder of WORKON_HOME, outside the repository
    let home = p.tmp().join("pipenv-envs").display().to_string();
    p.program(bin.join("pipenv"))
        .args(["install", "--python", &python312().display().to_string()])
        .env("WORKON_HOME", home.clone())
        .env("PIPENV_CACHE_DIR", forge_tests::paths::shared_cache().join("harness/pipenv-cache").display().to_string())
        .env("PATH", format!("{}:{}", bin.display(), forge_tests::paths::base_path()))
        .run()
        .success();
    p.env("WORKON_HOME", &home);

    let without = p.check_changed();
    p.prepend_path(&bin);
    let asked = p.check_changed();

    assert!(installed_note(&without), "without Pipenv, the ecosystem's lookup finds no environment holding six");
    asked.success();
    assert!(!installed_note(&asked), "ty ran without Pipenv's environment: {asked:?}");
}

/// The folder of an interpreter.
fn folder(python: &std::path::Path) -> &std::path::Path {
    python.parent().expect("an interpreter is in a folder")
}

/// The ids of the setups `forge status` lists as open.
fn open_setups(p: &Project) -> Vec<String> {
    let status = p.status_json();
    let open = status["setups"]["open"].as_array().into_iter().flatten();
    open.filter_map(|s| s["id"].as_str().map(str::to_owned)).collect()
}

#[test]
fn s03_68_e_looking_for_pdm_s_environment_makes_none_and_its_setup_does() {
    let bin = tool_bin("pdm==2.29.8");
    let p = six_app(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0\"\nrequires-python = \">=3.12\"\ndependencies = [\"six\"]\n\n\
         [tool.pdm]\ndistribution = false\n",
    );
    p.file(".gitignore", ".pdm-python\n.venv/\n");
    let cache = forge_tests::paths::shared_cache().join("harness/pdm-cache");
    p.env("PDM_CACHE_DIR", &cache.display().to_string()).env("PDM_PYPI_URL", &pypi_mirror());
    p.env("PDM_CHECK_UPDATE", "false").prepend_path(folder(&python312())).prepend_path(&bin);
    p.program(bin.join("pdm")).args(["lock"]).run().success();
    // a checkout: the lock is there, what PDM keeps out of git is not
    for made in [".venv", ".pdm-python"] {
        p.remove(made);
    }
    p.commit("lock");
    let before = (tree(p.root(), &[".git"]), tree(&p.home(), &[]));

    let open = open_setups(&p);

    assert!(open.iter().any(|id| id == "python/pdm/environment"), "{open:?}");
    p.assert_absent(".venv").assert_absent(".pdm-python");
    assert!(before == (tree(p.root(), &[".git"]), tree(&p.home(), &[])), "`forge status` wrote beside its own state");

    p.apply();

    let open = open_setups(&p);
    assert!(!open.iter().any(|id| id == "python/pdm/environment"), "{open:?}");
    p.forge(["status"]).success().stdout_has("(found by .pdm-python)");
}

#[test]
fn s03_68_f_poetry_s_environment_is_found_when_the_active_python_is_not_the_project_s() {
    let bin = tool_bin("poetry==2.5.3");
    let p = six_app(
        "pyproject.toml",
        &format!(
            "[project]\nname = \"app\"\nversion = \"0\"\nrequires-python = \">=3.12\"\ndependencies = [\"six\"]\n\n\
             [tool.poetry]\npackage-mode = false\n\n[[tool.poetry.source]]\nname = \"mirror\"\nurl = \"{}\"\npriority = \"primary\"\n",
            pypi_mirror()
        ),
    );
    let envs = p.home().join(".cache/pypoetry/virtualenvs");
    let cache = forge_tests::paths::shared_cache().join("harness/poetry-cache");
    p.env("POETRY_VIRTUALENVS_PATH", &envs.display().to_string()).env("POETRY_CACHE_DIR", &cache.display().to_string());
    // the Python Poetry looks at first is too old for the project: it uses the next one that is not
    p.prepend_path(folder(&python312())).prepend_path(folder(&python("3.11"))).prepend_path(&bin);
    for args in [&["lock"][..], &["sync", "--quiet"]] {
        p.program(bin.join("poetry")).args(args).run().success();
    }
    p.commit("lock");

    p.forge(["status"]).success().stdout_has("(pypi): ").stdout_has("/.cache/pypoetry/virtualenvs/app-");
    let open = open_setups(&p);
    assert!(!open.iter().any(|id| id == "python/poetry/environment"), "{open:?}");

    // of two, Poetry does not say which one it uses: neither is the project's
    let made = std::fs::read_dir(&envs)
        .expect("Poetry's environments")
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok());
    let name = made.into_iter().find(|n| n.starts_with("app-")).expect("an environment");
    let other = format!("{}-py3.99", name.rsplit_once("-py").expect("its Python's version").0);
    std::fs::create_dir(envs.join(other)).expect("test setup");
    p.file("poetry.lock", &format!("{}\n", p.read("poetry.lock")));
    p.forge(["status"]).success().stdout_has("(pypi): no environment found");
}

#[test]
fn s03_67_d_a_global_python_a_manager_names_is_no_environment() {
    // PDM without virtual environments installs in __pypackages__ and saves the Python it found on PATH
    let bin = tool_bin("pdm==2.29.8");
    let p = six_app(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0\"\nrequires-python = \">=3.12\"\ndependencies = [\"six\"]\n\n\
         [tool.pdm]\ndistribution = false\n",
    );
    let cache = forge_tests::paths::shared_cache().join("harness/pdm-cache");
    p.env("PDM_CACHE_DIR", &cache.display().to_string()).env("PDM_PYPI_URL", &pypi_mirror());
    p.env("PDM_CHECK_UPDATE", "false").env("PDM_USE_VENV", "false");
    p.prepend_path(folder(&python312())).prepend_path(&bin);
    p.program(bin.join("pdm")).args(["install", "--quiet"]).run().success();
    p.assert_exists(".pdm-python").assert_exists("__pypackages__");

    p.forge(["status"]).success().stdout_has("(pypi): no environment found");
}

/// `forge status`'s environment line of the root, for a JavaScript project of `files`.
fn js_environment(files: &[(&str, &str)]) -> forge_tests::Run {
    let p = Project::new();
    for (path, text) in files {
        p.file(path, text);
    }
    let status = p.forge(["status"]);
    status.success();
    status
}

const PACKAGE: (&str, &str) =
    ("package.json", "{\"name\": \"a\", \"version\": \"0.0.0\", \"devDependencies\": {\"x\": \"1\"}}\n");

/// PACKAGE's dependency, installed: a node_modules holding a package (a hidden entry alone is a tool's cache).
const INSTALLED: (&str, &str) = ("node_modules/x/package.json", "{\"name\": \"x\", \"version\": \"1.0.0\"}\n");

#[test]
fn s03_66_d_yarn_berry_runs_the_projects_tools_unless_it_links_node_modules() {
    let pinned = (
        "package.json",
        "{\"name\": \"a\", \"packageManager\": \"yarn@4.5.0\", \"devDependencies\": {\"x\": \"1\"}}\n",
    );
    let lock = ("yarn.lock", "__metadata:\n  version: 8\n");

    let pnp = js_environment(&[pinned, lock]);
    let linked = js_environment(&[pinned, lock, (".yarnrc.yml", "nodeLinker: node-modules\n"), INSTALLED]);

    pnp.stdout_has(". (npm): yarn run {program} (found by its manager's launch)");
    linked.stdout_has(". (npm): node_modules (found by node_modules)");
}

#[test]
fn s03_66_e_pnpm_s_plug_n_play_linker_runs_the_projects_tools_through_pnpm() {
    let lock = ("pnpm-lock.yaml", "lockfileVersion: '9.0'\n");

    let pnp = js_environment(&[PACKAGE, lock, ("pnpm-workspace.yaml", "nodeLinker: pnp\n")]);
    let npmrc = js_environment(&[PACKAGE, lock, (".npmrc", "node-linker=pnp\n")]);

    pnp.stdout_has(". (npm): pnpm exec {program} (found by its manager's launch)");
    npmrc.stdout_has(". (npm): pnpm exec {program} (found by its manager's launch)");
}

#[test]
fn s03_66_f_npm_without_bin_links_runs_the_projects_tools_through_npm() {
    let lock = ("package-lock.json", "{\"lockfileVersion\": 3, \"packages\": {}}\n");

    let unlinked = js_environment(&[PACKAGE, lock, (".npmrc", "bin-links=false\n"), INSTALLED]);

    unlinked.stdout_has(". (npm): node_modules, run by npm exec --no -- {program} (found by node_modules)");
}

#[test]
fn s03_66_g_bun_asked_for_its_runtime_runs_the_projects_tools_on_bun() {
    let lock = ("bun.lock", "{\"lockfileVersion\": 1, \"workspaces\": {\"\": {}}, \"packages\": {}}\n");

    let on_bun = js_environment(&[PACKAGE, lock, ("bunfig.toml", "[run]\nbun = true\n"), INSTALLED]);
    let on_node = js_environment(&[PACKAGE, lock, INSTALLED]);

    on_bun.stdout_has(". (npm): node_modules, run by bun run --bun {program} (found by node_modules)");
    on_node.stdout_has(". (npm): node_modules (found by node_modules)");
}
