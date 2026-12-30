//! 05.107: a move to what Forge prefers is a norm where the project is on the old tool or release, and a guide the
//! agent prints with `claude-forge use`.

use forge_tests::fixtures::capability;
use forge_tests::gg::gg;
use forge_tests::{Pack, Project, Value, json};

const NORMS: &str = ".claude/rules/forge-t.md";

fn package_json(deps: &[(&str, &str)]) -> String {
    let deps: Vec<String> = deps.iter().map(|(n, v)| format!("\"{n}\": \"{v}\"")).collect();
    format!("{{\"name\": \"app\", \"devDependencies\": {{{}}}}}\n", deps.join(", "))
}

/// An npm project of the direct dependencies `deps`, locked: its versions are read, nothing is resolved or installed.
fn npm_project(deps: &[(&str, &str)]) -> Project {
    let p = Project::new();
    p.file("package.json", &package_json(deps));
    let packages: serde_json::Map<String, Value> =
        deps.iter().map(|(name, version)| (format!("node_modules/{name}"), json!({"version": version}))).collect();
    p.file("package-lock.json", &json!({"lockfileVersion": 3, "packages": packages}).to_string());
    p
}

fn tool(package: &str) -> Value {
    let mut t = gg();
    t["package"] = json!(format!("npm:{package}"));
    t
}

#[test]
fn s05_107_a_a_tool_s_preferred_tool_is_named_where_the_project_uses_the_old_one() {
    let project = |deps: &[(&str, &str)]| {
        let p = Project::new();
        let mut old = tool("old-lint");
        old["preferred"] = json!({"gg": {
            "guide": "Replace old's settings with gg's: old.width becomes gg.width.",
            "sources": ["https://example.org/gg/migrating-from-old"]
        }});
        p.pack(&Pack::new("t").tool("old", old).tool("gg", tool("gg-lint")).norm("t holds."));
        p.file("package.json", &package_json(deps));
        p
    };

    let on_old = project(&[("old-lint", "1.0.0")]);
    on_old.apply();
    on_old.assert_file_has(NORMS, "This project uses old; Forge prefers gg.");
    on_old.assert_file_has(NORMS, "read `claude-forge use t/migrate-old-to-gg`");
    on_old
        .agent_use(".", &["migrate-old-to-gg"])
        .success()
        .stdout_has("old → gg")
        .stdout_has("old.width becomes gg.width")
        .stdout_has("- https://example.org/gg/migrating-from-old");

    let moved = project(&[("old-lint", "1.0.0"), ("gg-lint", "1.2.0")]);
    moved.apply();
    moved.assert_file_lacks(NORMS, "Forge prefers gg");
}

#[test]
fn s05_107_b_a_release_before_the_newest_change_is_pointed_to_it() {
    let project = |version: &str| {
        let p = Project::new();
        let mut gg = tool("gg-lint");
        gg["releases"]["sources"]["2.0.0"] = json!("gg 2.0's release notes");
        gg["releases"]["migration"] = json!({"1.0.0": {
            "guide": "gg 2 reads gg.toml instead of .ggrc.",
            "sources": ["https://example.org/gg/2.0/upgrading"]
        }});
        p.pack(&Pack::new("t").tool("gg", gg).norm("t holds."));
        p.file("package.json", &package_json(&[("gg-lint", version)]));
        p
    };

    let old = project("1.5.0");
    old.apply();
    old.assert_file_has(NORMS, "This project uses gg 1.0.0 to before 2.0.0; Forge prefers gg 2.0.0.");
    old.agent_use(".", &["migrate-gg-1-0-0"]).success().stdout_has("gg 2 reads gg.toml instead of .ggrc.");

    let current = project("2.1.0");
    current.apply();
    current.assert_file_lacks(NORMS, "Forge prefers");
}

#[test]
fn s05_107_c_a_pack_s_migration_holds_where_its_condition_does() {
    let p = Project::new();
    let pack = Pack::new("t").norm("t holds.").field(
        "migrations",
        json!({"widgets-2": {
            "from": "widgets 1",
            "to": "widgets 2",
            "when": {"dep": "npm:widgets <2.0.0"},
            "guide": "widgets 2 renames make() to build().",
            "sources": ["https://example.org/widgets/2"]
        }}),
    );
    p.pack(&pack);
    p.file("package.json", &package_json(&[("widgets", "1.4.0")]));

    p.apply();

    p.assert_file_has(NORMS, "This project uses widgets 1; Forge prefers widgets 2.");
    p.agent_use(".", &["migrate-widgets-2"]).success().stdout_has("widgets 2 renames make() to build().");
}

#[test]
fn s05_107_d_an_eslint_8_project_is_pointed_to_the_current_eslint_and_its_flat_config_rules_step_aside() {
    let p = Project::new();
    p.file("package.json", &package_json(&[("eslint", "8.57.0"), ("typescript", "5.6.3")]));
    p.file("tsconfig.json", "{}\n");
    p.file(".eslintrc.json", "{\"root\": true}\n");

    p.apply();

    let norms = ".claude/rules/forge-typescript-eslint.md";
    p.assert_file_has(norms, "This project uses eslint before 9.0.0; Forge prefers eslint 10.0.0.");
    p.assert_file_has(norms, "claude-forge use typescript/eslint/migrate-eslint-before-9");
    p.agent_use(".", &["migrate-eslint-before-9"])
        .success()
        .stdout_has("@eslint/migrate-config")
        .stdout_has("- https://eslint.org/docs/latest/use/configure/migration-guide");
    // ESLint 9's own rules are outside eslint's span here (06.158): not active, and status says why
    p.forge(["status"])
        .success()
        .stdout_has("typescript/eslint/ts-version (undecided)")
        .stdout_lacks("typescript/eslint/flat-config-only (undecided)")
        .stdout_has("typescript/eslint/flat-config-only: the project's eslint is 8.57.0; Forge covers 9.0.0 and later")
        .stdout_has("typescript/eslint/no-eslint-env: the project's eslint is 8.57.0; Forge covers 9.0.0 and later");
}

#[test]
fn s05_107_e_a_mypy_project_type_checks_with_its_mypy_and_is_pointed_to_ty() {
    let p = Project::new();
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependency-groups]\ndev = [\"mypy==1.11.2\"]\n\n[tool.mypy]\nstrict = true\n",
    );
    p.file("app.py", "x: int = 1\n");

    p.apply();

    p.forge(["status"]).success().stdout_has("python/mypy/typecheck (undecided), replaces python/typecheck");
    p.assert_file_has(".claude/rules/forge-python-mypy.md", "This project uses mypy; Forge prefers ty.");
    p.agent_use(".", &["migrate-mypy-to-ty"])
        .success()
        .stdout_has("# ty: ignore[<rule>]")
        .stdout_has("- https://docs.astral.sh/ty/coming-from-mypy-or-pyright/");
}

#[test]
fn s05_107_l_a_declared_range_is_on_an_old_release_only_where_it_allows_nothing_newer() {
    // mypy's tool file moves 1.0.0 to before 2.0.0 to 2.0.0; no lock: the declaration decides (03.25)
    let project = |mypy: &str| {
        let p = Project::new();
        p.file(
            "pyproject.toml",
            &format!(
                "[project]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependency-groups]\ndev = [\"{mypy}\"]\n\n[tool.mypy]\nstrict = true\n"
            ),
        );
        p.file("app.py", "x: int = 1\n");
        p.apply();
        p
    };
    let norms = ".claude/rules/forge-python-mypy.md";
    let on_1 = "This project uses mypy 1.0.0 to before 2.0.0";

    // it allows mypy 2: nothing says it is on mypy 1, and status names the range it declares
    let open = project("mypy>=1.10");
    open.assert_file_lacks(norms, on_1);
    open.forge(["status"]).success().stdout_has("not active (dep pypi:mypy >=1.0.0 <2.0.0: mypy >=1.10.0)");
    // it keeps to mypy 1, or pins a mypy 1 release
    project("mypy>=1.10,<2").assert_file_has(norms, on_1);
    project("mypy==1.16.1").assert_file_has(norms, on_1);
}

#[test]
fn s05_107_m_the_language_range_is_read_as_a_whole_like_any_dependency() {
    // python-eol holds for a Python before 3.11; requires-python is a range like any other (03.25)
    let project = |requires: &str| {
        let p = Project::new();
        p.file(
            "pyproject.toml",
            &format!("[project]\nname = \"app\"\nversion = \"0.1.0\"\nrequires-python = \"{requires}\"\n"),
        );
        p.file("app.py", "x: int = 1\n");
        p
    };

    project(">=3.8,<3.11").forge(["status"]).success().stdout_has("(claude-forge use migrate-python-eol)");
    project(">=3.8").forge(["status"]).success().stdout_lacks("(claude-forge use migrate-python-eol)");
}

#[test]
fn s05_107_f_a_prisma_release_candidate_of_the_next_major_gets_no_prisma_7_norm_and_prisma_6_gets_the_move() {
    // npm's `latest` for prisma is a Prisma 8 release candidate: a version range admits it unless capped (`<8.0.0-0`)
    let rc = npm_project(&[("prisma", "8.0.0-rc.43"), ("typescript", "5.9.2")]);
    rc.file("tsconfig.json", "{}\n");
    rc.file("prisma/schema.prisma", "datasource db {\n  provider = \"postgresql\"\n}\n");

    rc.apply();

    rc.assert_file_lacks(".claude/rules/forge-typescript-prisma.md", "Prisma 7. Generator");
    rc.assert_file_lacks(".claude/rules/forge-typescript-prisma.md", "migrate-prisma");

    let six = npm_project(&[("prisma", "6.19.3"), ("typescript", "5.9.2")]);
    six.file("tsconfig.json", "{}\n");
    six.file("prisma/schema.prisma", "datasource db {\n  provider = \"postgresql\"\n}\n");

    six.apply();

    six.assert_file_has(
        ".claude/rules/forge-typescript-prisma.md",
        "This project uses Prisma 6; Forge prefers Prisma 7.",
    );
    six.agent_use(".", &["migrate-prisma-7"])
        .success()
        .stdout_has("driver adapter")
        .stdout_has("upgrading-to-prisma-7");
}

#[test]
fn s05_107_g_a_react_18_project_gets_the_version_neutral_react_items_and_the_upgrade_to_19() {
    let p = npm_project(&[("react", "18.3.1"), ("react-dom", "18.3.1"), ("typescript", "5.9.2")]);
    p.file("tsconfig.json", "{}\n");

    p.apply();

    let norms = ".claude/rules/forge-typescript-react.md";
    p.assert_file_has(norms, "React Compiler's rules").assert_file_lacks(norms, "`forwardRef` is not needed");
    p.forge(["status"]).success().stdout_has("typescript/react/react-19-upgrade (on-demand)");
}

#[test]
fn s05_107_h_a_pip_tools_project_adds_dependencies_to_its_in_file_and_compiles() {
    let p = Project::new();
    p.file("requirements.in", "requests\n");
    p.file("requirements.txt", "# autogenerated by pip-compile\ncertifi==2025.1.31\nrequests==2.32.5\n");
    p.file("app.py", "import requests\n");

    p.apply();

    let norms = ".claude/rules/forge-python-pip.md";
    p.assert_file_has(norms, "a new dependency goes in the `.in` file, then `pip-compile")
        .assert_file_lacks(norms, "with the version to use");
}

/// Each bundled pack whose items are dated holds for the older releases too, and its migration is the move: a project one
/// major behind gets the guide named after the next major, with its official source.
#[test]
fn s05_107_i_bundled_npm_packs_hold_for_older_releases_and_give_their_move() {
    let npm = npm_project(&[
        ("@angular/core", "19.2.0"),
        ("@apollo/client", "3.13.0"),
        ("@apollo/server", "4.11.0"),
        ("ai", "4.3.0"),
        ("astro", "5.0.0"),
        ("aws-sdk", "2.1692.0"),
        ("bull", "4.16.5"),
        ("effect", "3.17.0"),
        ("express", "4.21.2"),
        ("faker", "5.5.3"),
        ("fastify", "4.28.1"),
        ("graphql", "16.11.0"),
        ("hono", "4.7.0"),
        ("jest", "29.7.0"),
        ("langchain", "0.3.37"),
        ("mongoose", "8.9.0"),
        ("nats", "2.29.3"),
        ("msw", "2.7.0"),
        ("next", "14.2.0"),
        ("prisma", "6.19.3"),
        ("prom-client", "15.1.3"),
        ("react", "18.3.1"),
        ("request", "2.88.2"),
        ("react-dom", "18.3.1"),
        ("react-router-dom", "6.30.0"),
        ("storybook", "8.6.0"),
        ("subscriptions-transport-ws", "0.11.0"),
        ("tailwindcss", "3.4.17"),
        ("@trpc/server", "10.45.2"),
        ("turbo", "1.13.4"),
        ("typeorm", "0.3.25"),
        ("typescript", "5.9.2"),
        ("vite", "7.1.0"),
        ("vitest", "3.0.0"),
        ("wrangler", "3.114.0"),
        ("zustand", "4.5.5"),
    ]);
    npm.file("tsconfig.json", "{}\n");
    npm.file("turbo.json", "{\"pipeline\": {}}\n");
    npm.file("prisma/schema.prisma", "datasource db {\n  provider = \"postgresql\"\n}\n");

    npm.apply();

    for (name, source) in [
        ("angular-22", "https://angular.dev/update-guide"),
        ("apollo-client-4", "apollo-client-4-migration"),
        ("apollo-server-5", "migration-from-v4"),
        ("ai-sdk-5", "migration-guide-5-0"),
        ("astro-6", "upgrade-to/v6"),
        ("aws-sdk-v3", "aws-sdk-js-codemod"),
        ("bullmq-from-bull", "bull-to-bullmq"),
        ("effect-4", "v3-to-v4"),
        ("express-5", "migrating-5"),
        ("faker-js", "GHSA-5w9c-rv96-fr7g"),
        ("fetch-from-request", "GHSA-p8p7-x288-28g6"),
        ("graphql-ws-from-subscriptions-transport-ws", "graphql-ws"),
        ("graphql-js-17", "v16-v17"),
        ("fastify-5", "Migration-Guide-V5"),
        ("hono-5", "docs/MIGRATION.md"),
        ("jest-30", "upgrading-to-jest30"),
        ("langchain-1", "langchain-v1"),
        ("mongoose-9", "migrating_to_9"),
        ("nats-io-transport-node", "nats.js/blob/main/migration.md"),
        ("msw-3", "2.x-to-3.x"),
        ("next-15", "version-15"),
        ("prisma-7", "upgrading-to-prisma-7"),
        ("prometheus-io-client", "client_js"),
        ("react-router-7", "upgrading/future"),
        ("storybook-9", "9/migration-guide"),
        ("tailwind-4", "upgrade-guide"),
        ("trpc-11", "migrate-from-v10-to-v11"),
        ("turbo-2", "turbo-2-0"),
        ("typeorm-1", "upgrading-from-0.3"),
        ("typescript-6", "announcing-typescript-6-0"),
        ("vite-8", "vite.dev/guide/migration"),
        ("vitest-4", "v4.vitest.dev"),
        ("wrangler-4", "update-v3-to-v4"),
        ("zustand-5", "migrating-to-v5"),
    ] {
        npm.agent_use(".", &[&format!("migrate-{name}")]).success().stdout_has(source);
    }
}

/// Svelte 4's Vite plugin needs a Vite older than the project above has.
#[test]
fn s05_107_i_the_svelte_packs_hold_for_older_releases_and_give_their_move() {
    let svelte = npm_project(&[("@sveltejs/kit", "2.20.0"), ("svelte", "4.2.19"), ("vite", "5.4.21")]);
    svelte.file("tsconfig.json", "{}\n");
    svelte.apply();
    for (name, source) in [("sveltekit-3", "migrating-to-sveltekit-3"), ("svelte-5", "v5-migration-guide")] {
        svelte.agent_use(".", &[&format!("migrate-{name}")]).success().stdout_has(source);
    }
}

#[test]
fn s05_107_i_bundled_python_packs_hold_for_older_releases_and_give_their_move() {
    let pypi = Project::new();
    let deps = [
        "anthropic==0.40.0",
        "apache-airflow==2.10.0",
        "django==5.2",
        "celery==4.4.7",
        "elasticsearch-dsl==8.17.1",
        "fastapi==0.99.1",
        "flask==2.3.3",
        "httpx==0.28.1",
        "huggingface-hub==0.30.0",
        "mcp==1.20.0",
        "motor==3.7.1",
        "numpy==1.26.4",
        "openai==0.28.1",
        "orjson==3.13.0",
        "pandas==2.2.3",
        "pandera==0.23.0",
        "polars==1.30.0",
        "prefect==2.20.0",
        "psycopg2-binary==2.9.10",
        "pyjwt==1.7.1",
        "pyopenssl==24.2.1",
        "PyPDF2==3.0.1",
        "pytest==8.3.5",
        "pytest-asyncio==0.23.8",
        "redis==7.0.0",
        "sentry-sdk==2.20.0",
        "sqlalchemy==1.4.54",
        "transformers==4.50.0",
        "ujson==5.10.0",
        "websockets==12.0",
    ];
    let deps: Vec<String> = deps.iter().map(|d| format!("\"{d}\"")).collect();
    pypi.file(
        "pyproject.toml",
        &format!("[project]\nname = \"app\"\nversion = \"0.1.0\"\ndependencies = [{}]\n", deps.join(", ")),
    );
    pypi.file("app.py", "x = 1\n");

    pypi.apply();

    for (name, source) in [
        ("anthropic-1", "anthropic-sdk-python/blob/main/MIGRATION.md"),
        ("airflow-3", "upgrading_to_airflow3"),
        ("django-6-1", "releases/6.1"),
        ("celery-5", "whatsnew-5.0"),
        ("elasticsearch-dsl-module", "dsl_migrating"),
        ("fastapi-pydantic-2", "migrate-from-pydantic-v1-to-pydantic-v2"),
        ("flask-3", "flask.palletsprojects.com"),
        ("httpx2", "httpx2/get-started/migration"),
        ("huggingface-hub-1", "concepts/migration"),
        ("mcp-2", "v2/migration"),
        ("pymongo-async", "reference/migration"),
        ("numpy-2", "numpy_2_0_migration_guide"),
        ("openai-python-1", "openai-python/discussions/742"),
        ("meteorjson", "unpatched-critical-vulnerabilities-in-orjson"),
        ("pandas-3", "user_guide/migration"),
        ("pandera-pandas", "pandera.readthedocs.io"),
        ("polars-2", "upgrade/2/"),
        ("prefect-3", "upgrade-to-prefect-3"),
        ("psycopg-3", "from_pg2"),
        ("pyjwt-2", "pyjwt.readthedocs.io"),
        ("cryptography-from-pyopenssl", "pypi.org/project/pyOpenSSL"),
        ("pypdf", "GHSA-4vvm-4w3v-6mr8"),
        ("pytest-asyncio-1", "migrate_from_0_23"),
        ("redis-8", "v8.0.0"),
        ("sentry-3", "2.x-to-3.x"),
        ("sqlalchemy-2", "migration_20"),
        ("transformers-5", "MIGRATION_GUIDE_V5"),
        ("websockets-14", "howto/upgrade"),
        ("json-from-ujson", "ultrajson"),
    ] {
        pypi.agent_use(".", &[&format!("migrate-{name}")]).success().stdout_has(source);
    }
}

#[test]
fn s05_107_j_a_move_keyed_on_a_detected_fact_or_a_file_line_reaches_only_the_projects_that_have_it() {
    // Yarn 1 (a yarn.lock, no .yarnrc.yml) is pointed to Berry; a Berry project is not. An end-of-life line in .nvmrc
    // and a Manifest V2 extension get their moves from file content alone.
    let classic = Project::new();
    classic.file("package.json", &package_json(&[("typescript", "5.9.2")]));
    classic.file("yarn.lock", "# yarn lockfile v1\n");
    classic.file("tsconfig.json", "{}\n");
    classic.file(".nvmrc", "18\n");
    classic.file("manifest.json", "{\n  \"manifest_version\": 2,\n  \"name\": \"x\"\n}\n");

    classic.apply();

    classic.agent_use(".", &["migrate-yarn-berry"]).success().stdout_has("yarn set version berry");
    classic.agent_use(".", &["migrate-node-lts"]).success().stdout_has("https://nodejs.org/en/about/previous-releases");
    classic.agent_use(".", &["migrate-mv2-to-mv3"]).success().stdout_has("background.service_worker");

    let berry = Project::new();
    berry.file("package.json", &package_json(&[("typescript", "5.9.2")]));
    berry.file("yarn.lock", "__metadata:\n  version: 8\n");
    berry.file(".yarnrc.yml", "nodeLinker: node-modules\n");
    berry.file("tsconfig.json", "{}\n");
    berry.file(".nvmrc", "24\n");

    berry.agent_use(".", &["migrate-yarn-berry"]).exit(1).stderr_has("No capability named");
    berry.agent_use(".", &["migrate-node-lts"]).exit(1).stderr_has("No capability named");

    // Ecosystems whose versions Forge does not read get their moves from file lines: a Compose file with a top-level
    // version, a golangci-lint config without version "2", a Laravel 10 constraint, a tfsec:ignore comment
    let files = Project::new();
    files.file("compose.yaml", "version: \"3.8\"\nservices:\n  web:\n    image: nginx\n");
    files.file("go.mod", "module example.com/app\n\ngo 1.25\n");
    files.file(".golangci.yml", "linters:\n  disable-all: true\n");
    files.file("composer.json", "{\n  \"require\": {\n    \"laravel/framework\": \"^10.48\"\n  }\n}\n");
    files.file("main.tf", "resource \"aws_s3_bucket\" \"b\" { # tfsec:ignore:aws-s3-enable-versioning\n}\n");

    files.apply();

    files.agent_use(".", &["migrate-compose-specification"]).success().stdout_has("compose-file/version-and-name");
    files.agent_use(".", &["migrate-golangci-lint-v2"]).success().stdout_has("golangci-lint migrate");
    files.agent_use(".", &["migrate-laravel-11"]).success().stdout_has("laravel.com/docs/11.x/upgrade");
    files.agent_use(".", &["migrate-tfsec-to-trivy"]).success().stdout_has("tfsec-to-trivy-migration-guide");
    files.agent_use(".", &["migrate-laravel-12"]).exit(1).stderr_has("No capability named");

    // a version written as a number is read as its text (03.38)
    files.file(".golangci.yml", "version: 2\n");
    files.apply();
    files.agent_use(".", &["migrate-golangci-lint-v2"]).exit(1).stderr_has("No capability named");
}

#[test]
fn s05_107_k_status_lists_each_move_open_or_declined() {
    let p = Project::new();
    let mut old = tool("old-lint");
    old["preferred"] = json!({"gg": {"guide": "Replace old with gg.", "sources": ["https://example.org/gg"]}});
    p.pack(&Pack::new("t").tool("old", old).tool("gg", tool("gg-lint")).norm("t holds."));
    p.file("package.json", &package_json(&[("old-lint", "1.0.0")]));
    p.apply();

    let status = p.status_json();
    assert_eq!(
        status["moves"],
        json!([{"id": "t/migrate-old-to-gg", "from": "old", "to": "gg", "state": "open"}]),
        "{status}"
    );
    p.forge(["status"]).success().stdout_has("Moves:\n  old → gg (claude-forge use migrate-old-to-gg)");

    // another active capability with that last segment: the name `claude-forge use` takes is the whole id
    p.pack(&Pack::new("z").capability("migrate-old-to-gg", capability("Ours.", "Our way.")));
    p.forge(["status"]).success().stdout_has("Moves:\n  old → gg (claude-forge use t/migrate-old-to-gg)");

    p.forge_yaml("decisions:\n  t/migrate-old-to-gg: {off: \"we stay on old\"}\n");
    let status = p.status_json();
    assert_eq!(status["moves"][0]["state"], "declined", "{status}");
    assert_eq!(status["moves"][0]["why"], "we stay on old", "{status}");
}

#[test]
fn s05_107_n_a_move_s_norm_names_its_guide_by_the_id_that_works_beside_any_other_item() {
    let p = Project::new();
    let mut old = tool("old-lint");
    old["preferred"] = json!({"gg": {"guide": "Replace old with gg.", "sources": ["https://example.org/gg"]}});
    p.pack(&Pack::new("t").tool("old", old).tool("gg", tool("gg-lint")).norm("t holds."));
    // another active capability with the move's last segment
    p.pack(&Pack::new("z").capability("migrate-old-to-gg", capability("Ours.", "Our way.")));
    p.file("package.json", &package_json(&[("old-lint", "1.0.0")]));
    p.apply();

    let norms = p.read(NORMS);
    let named = norms.split("claude-forge use ").nth(1).and_then(|t| t.split('`').next()).unwrap_or_default();

    p.agent_use(".", &[named]).success().stdout_has("Replace old with gg.");
}

/// A text beside setup.yaml is a pack's text too: apply writes it in the project.
#[test]
fn s05_109_b_a_text_beside_a_setup_names_a_capability_by_its_whole_id() {
    let validated = |name: &str| {
        let p = Project::new();
        let setup = json!({
            "label": "notes",
            "actions": [{"create": "notes.md", "what": "create notes.md"}],
        });
        let template = format!("# Notes\n\n`claude-forge use {name}` has the steps.\n");
        let pack = Pack::new("t").setup("notes", setup).file("setups/notes/notes.md", template.as_str());
        p.pack(&pack.capability("steps", capability("Steps.", "Do it.")));
        p.forge(["pack", "validate"])
    };

    validated("t/steps").success();
    validated("steps").exit(1).stdout_has("setups/notes/notes.md").stdout_has("t/steps");
}

#[test]
fn s05_109_a_pack_text_names_a_capability_by_its_whole_id() {
    let validated = |name: &str| {
        let p = Project::new();
        let rule = json!({
            "description": format!("No TODO; `claude-forge use {name}` has the steps."),
            "enforce": [{"grep": "TODO"}],
            "tests": {"match": [{"files": {"a.txt": "TODO\n"}}]},
        });
        p.pack(&Pack::new("t").rule("no-todo", rule).capability("steps", capability("Steps.", "Do it.")));
        p.forge(["pack", "validate"])
    };

    validated("t/steps").success();
    validated("steps").exit(1).stdout_has("/description").stdout_has("t/steps");
}
