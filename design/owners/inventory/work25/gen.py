import json, re, sys

W = "/private/tmp/claude-503/s/086674814698/scratchpad/inv/work25/desc.tsv"
OUT = "/private/tmp/claude-503/s/086674814698/scratchpad/inv/p1/k25.jsonl"
P = "packs/python/"

rows = []
for line in open(W):
    f, d = line.rstrip("\n").split("\t", 1) if "\t" in line else (line.strip(), "")
    rows.append((f, d))

def kind_of(f):
    if "/tools/" in f: return "tool"
    if "/rules/" in f: return "rule"
    if "/policies/" in f: return "policy"
    if f.endswith("ecosystem.yaml"): return "ecosystem"
    if f.endswith("/pack.yaml"): return "pack"
    return "other"

def sub_of(f):
    for k in ("capabilities", "roles", "setups", "data", "commands", "catalogues"):
        if f"/{k}/" in f: return k[:-1] if k.endswith("s") else k
    return ""

# groups of files describing the same thing
G = {
 "banned": [P+"rules/banned-api.yaml", P+"pydantic/rules/banned-api.yaml", P+"pydantic/settings/rules/banned-api.yaml", P+"redis/rules/banned-api.yaml", P+"websockets/rules/banned-api.yaml", P+"prefect/rules/no-removed-v2-api.yaml", P+"pycrypto/rules/no-pycrypto-import.yaml", P+"pypdf2/rules/no-pypdf2-import.yaml", P+"sentry/rules/no-deprecated-scope-api.yaml", P+"sentry/rules/no-removed-v3-api.yaml"],
 "deprec": [P+"pytest/rules/django-deprecations-error.yaml", P+"pytest/rules/drf-deprecations-error.yaml", P+"pytest/rules/pydantic-deprecations-error.yaml", P+"pytest/setups/setup/setup.yaml"],
 "testfiles": [P+"pytest/roles/python-test-files.yaml", P+"pytest/roles/python-tests.yaml", P+"pytest/data/pytest.yaml", P+"pytest/tools/pytest.yaml"],
 "testglob_rules": [P+"pytest/asyncio/rules/async-fixture-decorator.yaml", P+"pytest/asyncio/rules/no-event-loop-fixture.yaml", P+"pytest/asyncio/rules/no-loop-policy-fixture.yaml", P+"pytest/rules/no-exit-zero.yaml", P+"pytest/rules/no-hook-tamper.yaml", P+"sqlalchemy/alembic/rules/no-create-all.yaml", P+"tortoise/rules/no-generate-schemas.yaml", P+"pydantic/settings/rules/no-scattered-getenv.yaml", P+"rules/ruff.yaml"],
 "envdirs": [P+"roles/python-environments.yaml", P+"roles/python-non-sources.yaml", P+"roles/python-vendored.yaml", P+"roles/python-venv.yaml", P+"roles/python-tool-caches.yaml"],
 "pkgfiles": [P+"roles/python-packaging-files.yaml", P+"roles/python-type-environment.yaml"],
 "usesruff": [P+"rules/lint.yaml", P+"rules/no-ruff-overlap.yaml", P+"tools/ruff.yaml", P+"rules/format.yaml"],
 "ruffcfg": [P+"tools/ruff.yaml", P+"policies/config-files.yaml", P+"rules/ruff-config-current.yaml", P+"roles/python-formatter-configs.yaml", P+"rules/config-ratchet.yaml", P+"setups/ruff-config/setup.yaml"],
 "usesty": [P+"rules/ty.yaml", P+"rules/typecheck.yaml", P+"setups/type-checker/setup.yaml", P+"tools/ty.yaml"],
 "float": [P+"rules/no-float-amount.yaml", P+"rules/no-float-money.yaml"],
 "secretname": [P+"pydantic/rules/settings-no-secret-default.yaml", P+"pydantic/rules/settings-secret-str.yaml", P+"rules/insecure-random.yaml", P+"rules/log-pii.yaml"],
 "route": [P+"rules/boolean-trap.yaml", P+"rules/path-traversal.yaml", P+"rules/ssrf-user-url.yaml", P+"redis/rules/client-per-request.yaml"],
 "eager": [P+"rules/lazy-log-args.yaml", P+"structlog/rules/constant-event.yaml"],
 "logger": [P+"rules/lazy-log-args.yaml", P+"rules/log-exception.yaml", P+"rules/log-pii.yaml"],
 "sqla2": [P+"sqlalchemy/rules/mapped-column.yaml", P+"sqlalchemy/rules/no-declarative-base.yaml", P+"sqlalchemy/rules/no-lazy-dynamic.yaml", P+"sqlalchemy/rules/no-query-api.yaml", P+"sqlalchemy/rules/async-expire-on-commit.yaml"],
 "alembicenv": [P+"sqlalchemy/alembic/ecosystem.yaml", P+"sqlalchemy/alembic/rules/model-registered.yaml", P+"sqlalchemy/alembic/rules/sqlite-batch.yaml", P+"sqlalchemy/alembic/roles/alembic-migrations.yaml"],
 "service": [P+"postgres/pack.yaml", P+"rabbitmq/pack.yaml", P+"redis/pack.yaml", P+"pytest/setups/setup/setup.yaml"],
 "shellrun": [P+"pytest/rules/run.yaml", P+"rules/ruff-config-current.yaml", P+"sqlalchemy/alembic/rules/single-head.yaml", P+"sqlalchemy/rules/asyncio-extra.yaml"],
 "importregex": [P+"typer/rules/annotated-params.yaml", P+"rules/no-swallowed-cancel.yaml", P+"pydantic/settings/rules/no-scattered-getenv.yaml", P+"pytest/rules/no-mock-increase.yaml", P+"pyjwt/rules/jwt-verify.yaml", P+"structlog/rules/typed-logger.yaml"],
 "migonly": [P+"pycrypto/pack.yaml", P+"pypdf2/pack.yaml", P+"pyppeteer/pack.yaml", P+"raven/pack.yaml", P+"sklearn-package/pack.yaml", P+"slackclient/pack.yaml", P+"tensorflow-addons/pack.yaml", P+"ujson/pack.yaml", P+"pyopenssl/pack.yaml"],
 "asyncextra": [P+"sqlalchemy/asyncio/pack.yaml", P+"sqlalchemy/rules/asyncio-extra.yaml"],
 "fkindex": [P+"sqlalchemy/rules/fk-index.yaml", P+"sqlalchemy/alembic/rules/fk-index.yaml"],
 "sentry": [P+"sentry/rules/no-deprecated-scope-api.yaml", P+"sentry/rules/no-removed-v3-api.yaml"],
 "torchload": [P+"torch/rules/load-weights-only.yaml", P+"torch/rules/no-unsafe-load.yaml", P+"torch/rules/no-unsafe-load-env.yaml"],
 "cooldown": [P+"uv/rules/exclude-newer.yaml", P+"uv/setups/setup/setup.yaml", P+"uv/pack.yaml"],
 "uvlock": [P+"uv/data/locks.yaml", P+"uv/rules/lock-sync.yaml", P+"uv/tools/uv.yaml", P+"uv/setups/setup/setup.yaml"],
 "settingsrules": [P+"pydantic/rules/settings-no-secret-default.yaml", P+"pydantic/rules/settings-secret-str.yaml", P+"pydantic/settings/pack.yaml", P+"rules/env-example.yaml"],
 "pmguard": [P+"policies/pip-install.yaml", P+"uv/commands/uv.yaml"],
}

concept = {}
note = {}
same = {}
def grp(name, n=None):
    for f in G[name]:
        same.setdefault(f, set()).update(x for x in G[name] if x != f)
        if n: note.setdefault(f, []).append(n)

grp("banned", "same ruff TID251 flake8-tidy-imports banned-api block as 9 other files (PACKDUP)")
grp("deprec", "pytest filterwarnings deprecation-as-error template; entries repeated in pytest setup")
grp("testfiles", "pytest test-file naming (test_*.py, *_test.py, conftest.py) stated in several places")
grp("testglob_rules", "literal test-file globs instead of @python-tests (misses pytest python_files config)")
grp("envdirs", "overlapping lists of Python environment/cache directories")
grp("pkgfiles", "overlapping Python manifest/lock file lists (root-only vs **/)")
grp("usesruff", "condition 'the project uses ruff' restated")
grp("ruffcfg", "ruff config file names restated outside ruff's config.locations")
grp("usesty", "condition 'the project type-checks with ty' restated")
grp("float", "identical float-typed model field matcher")
grp("secretname", "own list of secret-looking names")
grp("route", "own route-decorator regex (different HTTP method sets)")
grp("eager", "identical 'eager' format-string util")
grp("logger", "same logging Logger/LoggerAdapter where clause")
grp("sqla2", "same when: sqlalchemy >=2.0.0 with the same comment")
grp("alembicenv", "Alembic layout: env.py location hard-coded vs role reading script_location")
grp("service", "client package lists of local services")
grp("shellrun", "logic in a shell string (grep/wc) instead of data or a reader")
grp("importregex", "decides what a name refers to by import-statement regex instead of where: declared")
grp("migonly", "migration-only pack: migration when repeats the pack when")
grp("asyncextra", "detects sqlalchemy[asyncio] extra by text over manifests")
grp("fkindex", "FK index rule split by migration-file globs")
grp("sentry", "overlapping banned sentry_sdk names for v2/v3")
grp("torchload", "torch weights_only protection")
grp("cooldown", "uv release cooldown (3 days in engine/description, 7 days in setup/norm)")
grp("uvlock", "uv lock files and commands")
grp("settingsrules", "pydantic-settings rules spread over pydantic, pydantic/settings and python root")
grp("pmguard", "package-manager guard model")

C = {
 "poetry/tools/poetry.yaml": "poetry as a tool: its sync operation per release",
 "polars/pack.yaml": "polars pack activation and its 1.x/2.x migrations",
 "polars/rules/no-python-row-functions.yaml": "python per-row polars calls",
 "policies/config-files.yaml": "confirmation before editing a python tool config file",
 "policies/no-setup-py.yaml": "creation of setup.py or setup.cfg",
 "policies/pip-install.yaml": "installs bypassing the project's package manager",
 "postgres/pack.yaml": "python code using postgresql (service pack) and the psycopg2 to psycopg3 migration",
 "prefect/capabilities/runs.yaml": "procedure to run and inspect prefect flow runs",
 "prefect/pack.yaml": "prefect pack activation and prefect 3 migration",
 "prefect/rules/no-removed-v2-api.yaml": "prefect 2 apis removed in prefect 3",
 "psycopg/pack.yaml": "psycopg 3 usage norms",
 "psycopg/rules/placeholder-style.yaml": "sql placeholder style passed to psycopg execute",
 "psycopg/rules/pool-open-explicit.yaml": "psycopg pool opened in its constructor",
 "pycrypto/pack.yaml": "pycrypto pack activation and its replacement migration",
 "pycrypto/rules/no-pycrypto-import.yaml": "import of pycrypto's Crypto package",
 "pydantic/pack.yaml": "pydantic v2 pack activation and norm",
 "pydantic/rules/banned-api.yaml": "import of pydantic.v1",
 "pydantic/rules/settings-no-secret-default.yaml": "literal default of a secret settings field",
 "pydantic/rules/settings-secret-str.yaml": "secret settings field typed str instead of SecretStr",
 "pydantic/rules/typeadapter-module-level.yaml": "TypeAdapter built inside a function body",
 "pydantic/rules/v2-api.yaml": "pydantic v1 configuration and Field arguments",
 "pydantic/settings/pack.yaml": "pydantic-settings pack activation",
 "pydantic/settings/rules/banned-api.yaml": "dotenv.load_dotenv where pydantic-settings is used",
 "pydantic/settings/rules/no-scattered-getenv.yaml": "configuration read in place from os.environ",
 "pyjwt/pack.yaml": "pyjwt pack activation, norm and pyjwt 2 migration",
 "pyjwt/rules/jwt-verify.yaml": "jwt.decode without algorithms or with verification off",
 "pyopenssl/pack.yaml": "pyopenssl pack activation and the move to cryptography",
 "pypdf2/pack.yaml": "pypdf2 pack activation and the move to pypdf",
 "pypdf2/rules/no-pypdf2-import.yaml": "import of PyPDF2",
 "pyppeteer/pack.yaml": "pyppeteer pack activation and the move to playwright",
 "pyspark/capabilities/spark-explain.yaml": "procedure to read a spark plan and stages",
 "pyspark/pack.yaml": "pyspark pack activation and pyspark 4 migration",
 "pytest/asyncio/pack.yaml": "pytest-asyncio pack activation, norms and 1.0 migration",
 "pytest/asyncio/rules/async-fixture-decorator.yaml": "async fixture under @pytest.fixture",
 "pytest/asyncio/rules/no-event-loop-fixture.yaml": "event_loop fixture defined or requested",
 "pytest/asyncio/rules/no-loop-policy-fixture.yaml": "event_loop_policy fixture override",
 "pytest/capabilities/coverage-gaps.yaml": "procedure to find uncovered lines with pytest-cov",
 "pytest/catalogues/fixtures.yaml": "fixtures a test can request (conftest reach)",
 "pytest/data/pytest.yaml": "test files pytest runs for a changed file",
 "pytest/data/test-blocks.yaml": "ast-grep rules finding python test blocks",
 "pytest/pack.yaml": "pytest pack activation and its settings setup-action code entry",
 "pytest/roles/python-test-files.yaml": "pytest test files (test-files umbrella)",
 "pytest/roles/python-tests.yaml": "pytest test files from pytest's config",
 "pytest/rules/django-deprecations-error.yaml": "django deprecation warnings as pytest errors",
 "pytest/rules/drf-deprecations-error.yaml": "drf deprecation warnings as pytest errors",
 "pytest/rules/no-conditional-assert.yaml": "assert under an if in a test",
 "pytest/rules/no-exit-zero.yaml": "exit status 0 forced from test or conftest",
 "pytest/rules/no-exitstatus.yaml": "assignment to a pytest Session's exitstatus",
 "pytest/rules/no-fewer-asserts.yaml": "assertions removed from tests",
 "pytest/rules/no-hook-tamper.yaml": "result-rewriting pytest hooks",
 "pytest/rules/no-mock-increase.yaml": "mocks added to a test file",
 "pytest/rules/no-new-skip.yaml": "skip/xfail/importorskip added",
 "pytest/rules/no-plugin-opt-out.yaml": "protective pytest plugins switched off in commands",
 "pytest/rules/no-sleep.yaml": "fixed sleeps in tests",
 "pytest/rules/no-socket-opt-out.yaml": "tests let back onto the network",
 "pytest/rules/no-tautological-assert.yaml": "assertions that test nothing",
 "pytest/rules/no-test-env-branch.yaml": "application code branching on pytest",
 "pytest/rules/pydantic-deprecations-error.yaml": "pydantic deprecation warnings as pytest errors",
 "pytest/rules/ruff.yaml": "ruff codes enforced in pytest code",
 "pytest/rules/run.yaml": "tests pass (pytest run, testmon or file mapping)",
 "pytest/setups/setup/setup.yaml": "pytest plugins, strictness and filterwarnings setup",
 "pytest/tools/pytest.yaml": "pytest as a tool: ops, config locations, failure lines",
 "python-multipart/pack.yaml": "python-multipart pack activation and import rename migration",
 "rabbitmq/pack.yaml": "python code using rabbitmq (service pack)",
 "raven/pack.yaml": "raven pack activation and the move to sentry-sdk",
 "redis/capabilities/diagnose.yaml": "procedure to diagnose a redis server",
 "redis/pack.yaml": "redis pack activation, norms, aioredis and redis-py 8 migrations",
 "redis/rules/aclose.yaml": "asyncio redis client closed with close()",
 "redis/rules/banned-api.yaml": "import of aioredis",
 "redis/rules/blocking-timeout.yaml": "blocking redis pop without timeout",
 "redis/rules/client-per-request.yaml": "redis client created in a request handler",
 "redis/rules/no-keys.yaml": "redis KEYS call",
 "roles/gunicorn-config.yaml": "gunicorn config files",
 "roles/python-environments.yaml": "python environments skipped by the dead-code scan",
 "roles/python-formatter-configs.yaml": "python formatter config files",
 "roles/python-generated.yaml": "generated protobuf python modules",
 "roles/python-helpers.yaml": "python helper modules",
 "roles/python-non-sources.yaml": "python directories holding no project source",
 "roles/python-packaging-files.yaml": "python packaging files at the root",
 "roles/python-tool-caches.yaml": "python tool caches",
 "roles/python-type-environment.yaml": "files a change of which restarts the python type service",
 "roles/python-vendored.yaml": "python environments, installed packages and bytecode (vendored)",
 "roles/python-venv.yaml": "the project's .venv (excluded from changes)",
 "rules/archive-extract.yaml": "tar extraction without filter=",
 "rules/banned-api.yaml": "banned python apis and removed stdlib modules",
 "rules/boolean-trap.yaml": "positional bool parameter",
 "rules/config-ratchet.yaml": "loosening of ruff/pytest/coverage/mypy/ty/pyright config",
 "rules/contextmanager-finally.yaml": "contextmanager cleanup outside try/finally",
 "rules/env-example.yaml": "pydantic-settings field missing from the .env template",
 "rules/exhaustive-match.yaml": "match over enum/literals without assert_never",
 "rules/format.yaml": "python files formatted with ruff",
 "rules/hmac-compare.yaml": "hmac digest compared with ==",
 "rules/insecure-random.yaml": "secret made with the random module",
 "rules/lazy-log-args.yaml": "eagerly formatted logging message",
 "rules/lint.yaml": "python files pass ruff check",
 "rules/llm-client-timeout.yaml": "timeout=None on anthropic/openai sdk",
 "rules/log-exception.yaml": "logger.error inside except without traceback",
 "rules/log-pii.yaml": "secret or personal value logged",
 "rules/no-dead-code.yaml": "unused python code (condor extension)",
 "rules/no-dev-server-in-image.yaml": "development server in Dockerfile/Procfile",
 "rules/no-float-amount.yaml": "float-typed amount-like model field (advice)",
 "rules/no-float-money.yaml": "float-typed price/fee model field",
 "rules/no-localhost-in-src.yaml": "hard-coded localhost url in application code",
 "rules/no-new-suppressions.yaml": "new suppression comments",
 "rules/no-parent-relative-imports.yaml": "parent-relative imports",
 "rules/no-ruff-overlap.yaml": "tools overlapping ruff declared",
 "rules/no-silent-fallback.yaml": "I/O exception turned into an empty fallback",
 "rules/no-ssl-verify-off.yaml": "ssl verification turned off on an SSLContext",
 "rules/no-stub.yaml": "stub function bodies left behind",
 "rules/no-swallowed-cancel.yaml": "CancelledError caught and not re-raised",
 "rules/path-traversal.yaml": "file path built from request input",
 "rules/project-table.yaml": "pyproject [project] table with requires-python",
 "rules/ruff-config-current.yaml": "deprecated ruff setting names",
 "rules/ruff.yaml": "ruff codes enforced in python code",
 "rules/silent-errors.yaml": "ruff and ty codes for silently wrong code",
 "rules/ssrf-user-url.yaml": "server-side request to a user-supplied url",
 "rules/stub-sync.yaml": "public names missing from mirroring .pyi stubs",
 "rules/taskgroup-except-star.yaml": "task group error caught without except*",
 "rules/ty.yaml": "ty codes enforced",
 "rules/typecheck.yaml": "project passes ty",
 "rules/typeis-over-typeguard.yaml": "TypeGuard used where TypeIs fits",
 "sentry/pack.yaml": "sentry pack activation, norm, sdk 2 and 3 migrations",
 "sentry/rules/no-deprecated-scope-api.yaml": "sentry sdk 2 deprecated scope apis",
 "sentry/rules/no-removed-v3-api.yaml": "sentry sdk 3 removed apis",
 "sentry/rules/span-attributes.yaml": "update_current_span data= keyword",
 "setups/generated-marks/setup.yaml": "gitattributes linguist-generated marks for protobuf modules",
 "setups/install-ruff/setup.yaml": "ruff added as dev dependency",
 "setups/ruff-config/ruff.toml": "template of forge's starting ruff.toml",
 "setups/ruff-config/setup.yaml": "creation of a starting ruff.toml",
 "setups/type-checker/setup.yaml": "ty proposed where no type checker is declared",
 "sklearn-package/pack.yaml": "sklearn placeholder package and the move to scikit-learn",
 "slackclient/pack.yaml": "slackclient pack activation and the move to slack_sdk",
 "sqlalchemy/alembic/commands/alembic.yaml": "alembic command model for the guard",
 "sqlalchemy/alembic/ecosystem.yaml": "alembic facts: sqlite batch mode, db.url, db.host",
 "sqlalchemy/alembic/pack.yaml": "alembic pack activation, norms, squawk and fk-index code entries",
 "sqlalchemy/alembic/policies/downgrade.yaml": "confirmation of alembic downgrade/stamp",
 "sqlalchemy/alembic/policies/no-downgrade-base.yaml": "alembic downgrade base",
 "sqlalchemy/alembic/roles/alembic-migrations.yaml": "alembic revision files from version_locations/script_location",
 "sqlalchemy/alembic/rules/applied-migrations.yaml": "edits to applied alembic revisions",
 "sqlalchemy/alembic/rules/check.yaml": "model changes come with a migration (alembic check)",
 "sqlalchemy/alembic/rules/concurrent-index-autocommit.yaml": "concurrent index outside autocommit_block",
 "sqlalchemy/alembic/rules/data-migration-downgrade.yaml": "data migration without inverse downgrade",
 "sqlalchemy/alembic/rules/fk-index.yaml": "foreign key without index in a revision",
 "sqlalchemy/alembic/rules/migration-lint.yaml": "squawk lint of rendered revision SQL",
 "sqlalchemy/alembic/rules/model-registered.yaml": "new mapped class not imported with the other models",
 "sqlalchemy/alembic/rules/naming-convention.yaml": "declarative base without a naming convention",
 "sqlalchemy/alembic/rules/no-app-model-imports.yaml": "alembic revision importing app models",
 "sqlalchemy/alembic/rules/no-create-all.yaml": "MetaData.create_all outside tests",
 "sqlalchemy/alembic/rules/single-head.yaml": "alembic has a single head",
 "sqlalchemy/alembic/rules/sqlite-batch.yaml": "alter operations outside batch mode on sqlite",
 "sqlalchemy/alembic/tools/alembic.yaml": "alembic as a tool: heads, check, upgrade --sql",
 "sqlalchemy/asyncio/pack.yaml": "sqlalchemy asyncio pack activation and norms",
 "sqlalchemy/asyncio/rules/relationship-lazy.yaml": "relationship without explicit loading strategy",
 "sqlalchemy/pack.yaml": "sqlalchemy pack activation, norms and 2.0/2.1 migrations",
 "sqlalchemy/rules/async-expire-on-commit.yaml": "async_sessionmaker without expire_on_commit=False",
 "sqlalchemy/rules/asyncio-extra.yaml": "sqlalchemy[asyncio] extra declared where the asyncio ext is imported",
 "sqlalchemy/rules/fk-index.yaml": "foreign key column without index in a model",
 "sqlalchemy/rules/mapped-column.yaml": "Column() instead of mapped_column()",
 "sqlalchemy/rules/no-backref.yaml": "relationship(backref=)",
 "sqlalchemy/rules/no-commit-in-repository.yaml": "repository committing its session",
 "sqlalchemy/rules/no-concurrent-session.yaml": "gather over one AsyncSession",
 "sqlalchemy/rules/no-declarative-base.yaml": "declarative_base()",
 "sqlalchemy/rules/no-lazy-dynamic.yaml": "lazy=\"dynamic\" relationships",
 "sqlalchemy/rules/no-query-api.yaml": "legacy session.query()",
 "sqlalchemy/rules/no-query-in-loop.yaml": "session query per loop item (N+1)",
 "sqlalchemy/rules/no-raw-execute.yaml": "raw sql string passed to execute()",
 "sqlalchemy/rules/no-text-fstring.yaml": "text() sql built by string formatting",
 "sqlalchemy/rules/session-context.yaml": "session not opened in a with block",
 "strawberry/pack.yaml": "strawberry pack activation",
 "strawberry/rules/query-limits.yaml": "strawberry Schema without depth limiter",
 "structlog/pack.yaml": "structlog pack activation and norms",
 "structlog/rules/constant-event.yaml": "structlog event built by formatting",
 "structlog/rules/typed-logger.yaml": "unannotated structlog.get_logger()",
 "temporal/pack.yaml": "temporal pack activation and norms",
 "temporal/rules/activity-timeout.yaml": "activity call without close timeout",
 "temporal/rules/no-sandbox-escape.yaml": "workflow sandbox switched off",
 "temporal/rules/workflow-determinism.yaml": "non-deterministic call inside a workflow",
 "tensorflow-addons/pack.yaml": "tensorflow-addons pack activation and move to keras",
 "tools/condor.yaml": "condor dead-code finder as a pinned tool",
 "tools/pep660-static.yaml": "pep660-static editable-install folder reader as a pinned tool",
 "tools/python.yaml": "the project's python interpreter as a tool",
 "tools/ruff.yaml": "ruff as a tool: ops, served ops, codes, config, audit, provision, server",
 "tools/ty.yaml": "ty as a tool: ops, served op, reader, config, audit, provision, type service",
 "torch/pack.yaml": "torch pack activation",
 "torch/rules/load-weights-only.yaml": "torch.load without weights_only before 2.6",
 "torch/rules/no-unsafe-load-env.yaml": "TORCH_FORCE_NO_WEIGHTS_ONLY_LOAD set",
 "torch/rules/no-unsafe-load.yaml": "weights_only=False",
 "torch/rules/save-state-dict.yaml": "torch.save of a whole module",
 "tortoise/pack.yaml": "tortoise pack activation and 1.0 migration",
 "tortoise/rules/no-generate-schemas.yaml": "tortoise generate_schemas outside tests",
 "tortoise/rules/primary-key-kw.yaml": "tortoise pk=True keyword",
 "typer/pack.yaml": "typer pack activation and norm",
 "typer/rules/annotated-params.yaml": "typer Option/Argument as default value",
 "ujson/pack.yaml": "ujson pack activation and move to json/jiter",
 "uv/commands/uv.yaml": "uv command model for the guard",
 "uv/data/locks.yaml": "uv lock files, manifest and lock command (engine locks data)",
 "uv/ecosystem.yaml": "uv detection signal, dev deps, lock reader, environment, workspace members",
 "uv/pack.yaml": "uv pack activation and norms",
 "uv/policies/no-requirements-txt.yaml": "requirements*.txt written in a uv project",
 "uv/policies/no-venv-activate.yaml": "sourcing bin/activate",
 "uv/rules/dependency-groups.yaml": "deprecated tool.uv dev-dependencies",
 "uv/rules/exclude-newer.yaml": "uv release cooldown and required-version",
 "uv/rules/lock-sync.yaml": "uv.lock matches pyproject.toml",
 "uv/setups/environment/setup.yaml": "environment created from uv.lock by uv sync",
 "uv/setups/setup/setup.yaml": "uv cooldown settings and uv.lock creation",
 "uv/tools/uv.yaml": "uv as a tool: ops, provision release and installer",
 "uvicorn/pack.yaml": "uvicorn pack activation",
 "uvicorn/rules/forwarded-allow-all.yaml": "forwarded-allow-ips *",
 "uvicorn/rules/no-legacy-ws-impl.yaml": "legacy uvicorn websockets implementation",
 "uvicorn/rules/uvicorn-worker.yaml": "deprecated uvicorn.workers.UvicornWorker",
 "vertexai/pack.yaml": "vertexai pack activation and move to google-genai",
 "websockets/pack.yaml": "websockets pack activation and 14 migration",
 "websockets/rules/banned-api.yaml": "import of websockets.legacy",
}

extra_notes = {
 "tools/ruff.yaml": "lint-json op declared in every range, referenced nowhere (DEAD); comment line 309 sits under provision.path; provision 0.17.1 vs verified 0.17.3",
 "tools/ty.yaml": "comment names stale engine fn forge_do; comment at 124-126 describes diagnostics.unresolved but sits above serve.lsp",
 "pytest/tools/pytest.yaml": "comment names stale engine fn forge_tool_version_ask; config.locations has .pytest.ini, role python-tests does not",
 "tools/condor.yaml": "comment names stale forge_condor",
 "sqlalchemy/alembic/tools/alembic.yaml": "comment names stale forge_squawk_alembic",
 "uv/data/locks.yaml": "comment names forge_lock and .forge/builtins/lock.yaml (project layer is .forge/data/, 02.31)",
 "pytest/data/test-blocks.yaml": "header comment written twice (lines 1-3 and 5-7)",
 "pytest/rules/run.yaml": "shell greps pyproject.toml/uv.lock for pytest-testmon to choose the op; timeout 300 equals the default",
 "rules/ruff-config-current.yaml": "shell parses ruff stderr with grep for deprecations",
 "sqlalchemy/alembic/rules/single-head.yaml": "shell counts heads with wc -l",
 "sqlalchemy/rules/asyncio-extra.yaml": "shell script with git grep/xargs grep; reads only pyproject/requirements",
 "sqlalchemy/rules/no-raw-execute.yaml": "untyped $X.execute(string): also fires on psycopg/sqlite3 cursors",
 "rules/no-silent-fallback.yaml": "comments name python/no-blind-except and python/no-silent-except, which do not exist",
 "rules/log-exception.yaml": "comment names python/no-root-logger, which does not exist",
 "rules/log-pii.yaml": "comment names python/no-root-logger, which does not exist",
 "pydantic/rules/v2-api.yaml": "comment names python/no-deprecated, which does not exist",
 "sqlalchemy/alembic/pack.yaml": "description says 'with an async engine' but when holds for any alembic",
 "uv/setups/environment/setup.yaml": "comment cites typescript/typecheck (copied from other env setups)",
 "uv/tools/uv.yaml": "comment about uvx/direct is stale; lock-check/lock op names are an engine literal contract (locks.rs)",
 "rules/format.yaml": "only black counts as the project's own formatter (lint.yaml also counts isort/pylint)",
 "rules/no-new-suppressions.yaml": "tools: [ty] although it counts ruff/mypy/pyright comments too",
 "rules/llm-client-timeout.yaml": "anthropic/openai rule in python root pack without a when",
 "torch/rules/no-unsafe-load-env.yaml": "Dockerfile-shaped case written as example.py; non-.py scope globs untested",
 "uvicorn/rules/forwarded-allow-all.yaml": "every case file named Dockerfile; procfile/compose/env/py scope untested",
 "uvicorn/rules/no-legacy-ws-impl.yaml": "every case file named Dockerfile; procfile/compose/py scope untested",
 "uvicorn/rules/uvicorn-worker.yaml": "every case file named Dockerfile; procfile/compose/gunicorn/py scope untested",
 "rules/no-dev-server-in-image.yaml": "Procfile case written as Dockerfile; @procfile untested",
 "pytest/rules/no-plugin-opt-out.yaml": "every case is .github/workflows/example.yml with Makefile/tox/gitlab text",
 "pytest/pack.yaml": "setup-action named 'settings' is pytest-specific (layout fields legacy/plugin_off/covering)",
 "rules/ruff.yaml": "one comment describes RUF063 for ~90 codes; per-file-ignores scripts/** root-only",
 "rules/silent-errors.yaml": "comment describes RUF032 only",
 "pytest/rules/ruff.yaml": "comment describes PT017 only",
 "uv/commands/uv.yaml": "pip install and tool run option blocks duplicate pip.yaml and uvx.yaml; exec installed .venv hard-coded",
 "pytest/capabilities/coverage-gaps.yaml": "hard-codes uv run in a pytest capability",
 "sqlalchemy/alembic/rules/check.yaml": "no tests (exempt: when reads db.host)",
 "pytest/setups/setup/setup.yaml": "local client list drifts from service packs (no pg8000/aiormq)",
}

out = open(OUT, "w")
for f, d in rows:
    rel = f[len(P):]
    k = kind_of(f)
    s = sub_of(f)
    c = C.get(rel)
    if c is None:
        print("NO CONCEPT", f, file=sys.stderr); c = d
    n = []
    if s: n.append(f"file kind: {s}")
    n += note.get(f, [])
    if rel in extra_notes: n.append(extra_notes[rel])
    out.write(json.dumps({"file": f, "kind": k, "concept": c, "family": "pack-data", "same_as": sorted(same.get(f, [])), "note": "; ".join(n)}) + "\n")
out.close()
print(len(rows))
