import json
P = "packs/python/"
OUT = "/private/tmp/claude-503/s/086674814698/scratchpad/inv/p1/k25.findings.jsonl"
F = []
def f(code, concept, at, others, what, evidence, severity, input_=""):
    F.append({"code": code, "family": "pack-data", "concept": concept, "at": at, "others": others, "what": what, "evidence": evidence, "severity": severity, "input": input_})

# ---- defects / drifts between files ----
f("PACKDRIFT", "sql placeholder style passed to execute", P+"sqlalchemy/rules/no-raw-execute.yaml:5",
  [P+"psycopg/rules/placeholder-style.yaml:23", P+"psycopg/pack.yaml:6"],
  "sqlalchemy/no-raw-execute forbids any string literal passed to X.execute() with no type `where`, while the psycopg pack prescribes exactly conn.execute(\"... %s\", params): both packs are active together in a SQLAlchemy+psycopg project and contradict each other.",
  "no-raw-execute rule: {any: [pattern: \"$X.execute($S)\", pattern: \"$X.execute($S, $$$R)\"]}, constraints S kind string, no where; placeholder-style no_match case is conn.execute(\"UPDATE users SET name = %s WHERE id = %s\", (name, user_id)) with conn: psycopg.Connection.",
  "defect", "deps sqlalchemy 2.0 + psycopg 3; app.py: `def f(conn: psycopg.Connection): conn.execute(\"UPDATE users SET name = %s WHERE id = %s\", (n, i))` -> python/sqlalchemy/no-raw-execute blocks it (also sqlite3 cursor.execute(\"SELECT 1\")).")

f("PACKDRIFT", "test files of a python project", P+"pytest/roles/python-test-files.yaml:2",
  [P+"pytest/roles/python-tests.yaml:2", P+"pytest/data/pytest.yaml:7", P+"pytest/asyncio/rules/async-fixture-decorator.yaml:2", P+"pytest/asyncio/rules/no-event-loop-fixture.yaml:5", P+"pytest/asyncio/rules/no-loop-policy-fixture.yaml:5", P+"pytest/rules/no-exit-zero.yaml:2", P+"pytest/rules/no-hook-tamper.yaml:2", P+"sqlalchemy/alembic/rules/no-create-all.yaml:2", P+"tortoise/rules/no-generate-schemas.yaml:2", P+"pydantic/settings/rules/no-scattered-getenv.yaml:2", P+"rules/ruff.yaml:19"],
  "The set of pytest test files is written as literal globs (test_*.py, *_test.py, conftest.py, **/tests/**) in 11 places, while role python-tests reads pytest's own testpaths/python_files: the literal copies disagree with it for any project that configures python_files.",
  "python-test-files.yaml files: ['**/test_*.py','**/*_test.py','**/conftest.py'] (part_of test-files); python-tests.yaml config.values.names key python_files; rules above use the literal list instead of @python-tests; rules/ruff.yaml per-file-ignores repeat the globs for ARG001/ARG002.",
  "defect", "pyproject [tool.pytest.ini_options] python_files = \"check_*.py\"; tests/check_api.py deleted -> forge/deleted-test not triggered (python-test-files); an async fixture under @pytest.fixture in tests/check_api.py -> no python/pytest/asyncio/async-fixture-decorator finding; an unused fixture arg -> ruff ARG001 error; Base.metadata.create_all in it -> no-create-all finding.")

f("PACKDRIFT", "pytest configuration files", P+"pytest/roles/python-tests.yaml:6",
  [P+"pytest/tools/pytest.yaml:43", P+"rules/config-ratchet.yaml:24"],
  "pytest's config file search is written twice: the tool's config.locations (pytest.ini, .pytest.ini, pyproject tool.pytest, tox.ini, setup.cfg) and the role's config.from (pytest.ini, pyproject, tox.ini, setup.cfg): the role misses .pytest.ini.",
  "pytest.yaml config.locations line 44 {file: .pytest.ini, section: pytest, always: true}; python-tests.yaml from: has no .pytest.ini.",
  "defect", ".pytest.ini `[pytest]\\npython_files = check_*.py` -> pytest runs tests/check_x.py, role @python-tests does not include it.")

f("PACKDRIFT", "packages of tests that connect to this machine", P+"pytest/setups/setup/setup.yaml:67",
  [P+"postgres/pack.yaml:5", P+"rabbitmq/pack.yaml:5", P+"redis/pack.yaml:3"],
  "The pytest setup's `local` list of client packages (which make pytest-socket allow loopback) is a hand copy of the service packs' dependency lists, and differs from them.",
  "setup local: [psycopg, psycopg2, psycopg2-binary, psycopg-binary, asyncpg, aiopg, ...pika, aio-pika...]; postgres pack when adds pg8000; rabbitmq pack adds aiormq; postgres lacks psycopg-binary.",
  "defect", "project with pytest + pg8000 talking to a local PostgreSQL in tests -> pytest setup writes --disable-socket without --allow-hosts=127.0.0.1,localhost,::1 and the suite fails to connect.")

f("PACKDUP", "filterwarnings entry turning a package's deprecations into errors", P+"pytest/rules/django-deprecations-error.yaml:3",
  [P+"pytest/rules/drf-deprecations-error.yaml:3", P+"pytest/rules/pydantic-deprecations-error.yaml:3", P+"pytest/setups/setup/setup.yaml:61"],
  "Three rules are the same keys/contains-any template differing only in package and warning class, and the setup repeats each warning string keyed by rule id: a table (package -> warning class) read by one rule (table/records enforcement) and by the setup is missing.",
  "identical enforce blocks (config pytest, pick first, key ini_options.filterwarnings|filterwarnings, op contains-any, split lines, values [<entry>, error]); setup entries: python/pytest/django-deprecations-error: \"error::django.utils.deprecation.RemovedInNextVersionWarning\" etc.",
  "drift")

f("PACKDRIFT", "location of alembic's env.py", P+"sqlalchemy/alembic/ecosystem.yaml:13",
  [P+"sqlalchemy/alembic/rules/model-registered.yaml:15", P+"sqlalchemy/alembic/rules/sqlite-batch.yaml:1", P+"sqlalchemy/alembic/roles/alembic-migrations.yaml:21"],
  "The role alembic-migrations reads script_location from alembic.ini, but the alembic.sqlite signal and model-registered hard-code alembic/env.py.",
  "ecosystem.yaml: content {files: [alembic/env.py], pattern: render_as_batch...}; model-registered related templates [\"{dir}/__init__.py\", \"alembic/env.py\"]; role: script from key script_location, patterns [\"{script}/versions/**\"].",
  "defect", "alembic.ini script_location = migrations; migrations/env.py has render_as_batch=True -> fact alembic.sqlite stays \"no\", python/sqlalchemy/alembic/sqlite-batch never runs; models imported only by migrations/env.py -> model-registered looks at alembic/env.py.")

f("PACKDRIFT", "mypy configuration files", P+"rules/config-ratchet.yaml:53",
  ["packs/python/mypy/pack.yaml:8", P+"policies/config-files.yaml:6"],
  "config-ratchet's mypy block lists pyproject [tool.mypy], mypy.ini, .mypy.ini; the mypy pack also counts setup.cfg [mypy]; the mypy tool file has no config.locations, so each consumer keeps its own list.",
  "config-ratchet files: [{**/pyproject.toml tool.mypy}, {**/mypy.ini mypy}, {**/.mypy.ini mypy}]; mypy pack when: content {files: [setup.cfg], pattern: '^\\[mypy\\]'}.",
  "defect", "setup.cfg `[mypy]\\nstrict = True` changed to `strict = False` -> no python/config-ratchet finding.")

f("PACKDUP", "ruff's default rule selection", P+"rules/config-ratchet.yaml:13",
  [P+"tools/ruff.yaml:261"],
  "ruff's classic default selection E4,E7,E9,F is written 4 times in config-ratchet (by_default) and again as ruff's config.base; the ratchet should read it from the tool file.",
  "config-ratchet lines 13-16 by_default: [E4, E7, E9, F]; ruff.yaml base: \"[lint]\\nselect = [\\\"E4\\\", \\\"E7\\\", \\\"E9\\\", \\\"F\\\"]\\n\".",
  "drift")

f("PACKDUP", "whether the project uses ruff", P+"rules/lint.yaml:6",
  [P+"rules/no-ruff-overlap.yaml:9", P+"tools/ruff.yaml:303", P+"setups/ruff-config/setup.yaml:9"],
  "The 'project uses ruff' condition (ruff.toml/.ruff.toml, [tool.ruff], dep ruff, ruff-pre-commit hook) is copied verbatim into two rules and in a shorter form into ruff's provision.expose; no fact or pack owns it.",
  "lint.yaml 8-11 and no-ruff-overlap.yaml 11-14 identical any-blocks; ruff.yaml expose.when {any: [{files: [ruff.toml, .ruff.toml]}, {key: tool.ruff}]} lacks the dep and pre-commit branches.",
  "drift", "project declaring ruff only in .pre-commit-config.yaml -> lint/no-ruff-overlap active, but ruff is not exposed on the agent's PATH.")

f("PACKDRIFT", "whether the project has its own python formatter", P+"rules/format.yaml:3",
  [P+"rules/lint.yaml:12"],
  "lint.yaml stays off where the project has its own linter/formatter (black, isort, pylint) and explains ruff is never run over the project's tools; format.yaml only steps aside for black, so ruff format is enforced over projects formatting with anything else.",
  "format.yaml when: not packs [python/black]; lint.yaml when: ... not any [packs python/black, tool.isort, tool.pylint, .isort.cfg/.pylintrc, dep isort/pylint].",
  "drift", "project with [tool.yapf] (or autopep8) and no ruff: python/format active, every unformatted-by-ruff file is a finding.")

f("PACKDUP", "whether the project type-checks with ty", P+"rules/ty.yaml:4",
  [P+"rules/typecheck.yaml:6", P+"setups/type-checker/setup.yaml:7", P+"tools/ty.yaml:90"],
  "The ty-usage condition (dep ty, ty.toml, [tool.ty]) is repeated in two rules, negated within the type-checker setup, and shortened in ty's provision.expose.",
  "ty.yaml/typecheck.yaml identical any-blocks; type-checker setup repeats dep ty/ty.toml/tool.ty with others; ty.yaml expose.when lacks the dep branch.",
  "drift")

f("PACKDRIFT", "route handler decorators", P+"rules/path-traversal.yaml:36",
  [P+"rules/ssrf-user-url.yaml:43", P+"rules/boolean-trap.yaml:37", P+"redis/rules/client-per-request.yaml:19"],
  "Four rules each write their own regex of web-framework route decorators with different method sets: path-traversal lacks websocket/head/options, ssrf has websocket but not head/options, client-per-request has head/options/websocket.",
  "path-traversal: '\\.(get|post|put|patch|delete|route|api_route)\\('; ssrf-user-url: '...|api_route|websocket)\\('; client-per-request: '\\.(get|post|put|patch|delete|head|options|route|api_route|websocket)$'.",
  "defect", "FastAPI `@app.websocket(\"/ws/{name}\")\\nasync def ws(name: str): open(os.path.join(BASE, name))` -> no python/path-traversal finding, while ssrf treats the same decorator as a route.")

f("PACKDRIFT", "request input of a web handler", P+"rules/path-traversal.yaml:62",
  [P+"rules/ssrf-user-url.yaml:20", P+"rules/ssrf-user-url.yaml:32"],
  "The 'value from the request' regex differs between the two taint-like rules.",
  "path-traversal: request\\.(args|form|values|GET|POST|query_params|path_params|files); ssrf: request\\.(args|form|values|GET|POST|query_params|path_params|json|data|get_json).",
  "defect", "`name = request.json[\"file\"]; open(os.path.join(BASE, name))` in a Flask route function -> no path-traversal finding.")

f("PACKDRIFT", "secret-looking names", P+"pydantic/rules/settings-secret-str.yaml:9",
  [P+"pydantic/rules/settings-no-secret-default.yaml:18", P+"rules/insecure-random.yaml:18", P+"rules/log-pii.yaml:18"],
  "Four rules carry their own list of names that denote a secret (pwd in one, passphrase/cvv/ssn in another, otp/nonce/salt in a third).",
  "settings-secret-str lacks pwd that settings-no-secret-default has; log-pii and insecure-random each have different members.",
  "drift", "BaseSettings field `db_pwd: str` -> no settings-secret-str finding although settings-no-secret-default treats db_pwd as a secret.")

f("PACKDUP", "float-typed money field of a model", P+"rules/no-float-money.yaml:10",
  [P+"rules/no-float-amount.yaml:13"],
  "The type regex, the Column/mapped_column/FloatField regexes and the class-field `inside` chain are copied between the two rules; only the name regex differs.",
  "lines 10-17 of no-float-money equal lines 13-19 of no-float-amount.", "drift")

f("PACKDUP", "eagerly formatted log message", P+"rules/lazy-log-args.yaml:17",
  [P+"structlog/rules/constant-event.yaml:10"],
  "The `eager` util (f-string, .format(), % on a string) is copied between the logging and structlog rules.",
  "identical utils.eager blocks.", "smell")

f("PACKDUP", "banned python api through ruff TID251", P+"rules/banned-api.yaml:13",
  [P+"pydantic/rules/banned-api.yaml:5", P+"pydantic/settings/rules/banned-api.yaml:5", P+"redis/rules/banned-api.yaml:5", P+"websockets/rules/banned-api.yaml:5", P+"prefect/rules/no-removed-v2-api.yaml:4", P+"pycrypto/rules/no-pycrypto-import.yaml:6", P+"pypdf2/rules/no-pypdf2-import.yaml:5", P+"sentry/rules/no-deprecated-scope-api.yaml:4", P+"sentry/rules/no-removed-v3-api.yaml:8", "packs/python/orjson/rules/no-orjson-import.yaml:6", "packs/python/attrs/rules/banned-api.yaml:6", "packs/python/llamaindex/rules/banned-api.yaml:7"],
  "The same 8-line block (tool ruff, codes [TID251], settings lint.flake8-tidy-imports.banned-api.<name>.msg) and the same description template are written in 13 files; only the name->message map differs. A banned-names data table (or a banned-api enforcement kind) would make each a data entry.",
  "every listed file: `tool: {tool: ruff, codes: [TID251], settings: {lint: {flake8-tidy-imports: {banned-api: ...}}}}`.",
  "smell")

f("PACKDUP", "migration-only pack activation", P+"pycrypto/pack.yaml:8",
  [P+"pypdf2/pack.yaml:8", P+"pyppeteer/pack.yaml:8", P+"raven/pack.yaml:8", P+"sklearn-package/pack.yaml:8", P+"slackclient/pack.yaml:8", P+"tensorflow-addons/pack.yaml:8", P+"ujson/pack.yaml:8", P+"pyopenssl/pack.yaml:8"],
  "Nine packs exist only to hold one migration whose `when` repeats the pack's own `when` word for word; the migration already applies only where its pack is active.",
  "e.g. raven pack.yaml when: dep raven; migrations[0].when: dep raven.", "smell")

f("PACKDUP", "sqlalchemy 2.0 api gate", P+"sqlalchemy/rules/mapped-column.yaml:3",
  [P+"sqlalchemy/rules/no-declarative-base.yaml:3", P+"sqlalchemy/rules/no-lazy-dynamic.yaml:3", P+"sqlalchemy/rules/no-query-api.yaml:3", P+"sqlalchemy/rules/async-expire-on-commit.yaml:3"],
  "Five rules repeat `when: dep sqlalchemy >=2.0.0` with the same comment; a child pack (or a pack-level gate) would own it once.",
  "\"# SQLAlchemy 2.0's API (the pack holds for any SQLAlchemy)\" + same when in each.", "smell")

f("PACKDRIFT", "alembic migration files", P+"sqlalchemy/rules/fk-index.yaml:2",
  [P+"sqlalchemy/alembic/rules/fk-index.yaml:2", P+"sqlalchemy/alembic/roles/alembic-migrations.yaml:2"],
  "The model fk-index rule leaves revisions out with a literal !**/versions/** while the alembic rule targets @alembic-migrations (read from version_locations/script_location).",
  "sqlalchemy/rules/fk-index.yaml scope files ['**', '!**/versions/**'].",
  "defect", "alembic.ini version_locations = db/revisions: a revision's sa.Column(..., ForeignKey(...)) is reported by both python/sqlalchemy/fk-index and python/sqlalchemy/alembic/fk-index; and a non-alembic app/versions/ package is silently skipped.")

f("PACKDRIFT", "scripts directories", P+"rules/ruff.yaml:11",
  [P+"rules/no-localhost-in-src.yaml:2", P+"pydantic/settings/rules/no-scattered-getenv.yaml:2"],
  "Root-only `scripts/**` exempts T201 in rules/ruff.yaml while other rules treat every **/scripts/** as scripts.",
  "per-file-ignores scripts/**: [T201]; no-localhost-in-src '!scripts/**', '!**/scripts/**'; no-scattered-getenv '!**/scripts/**'.",
  "defect", "services/api/scripts/seed.py with print() -> python/ruff T201 error, although the other rules treat the file as a script.")

f("PACKDRIFT", "settings and script modules exempt from config rules", P+"rules/no-localhost-in-src.yaml:2",
  [P+"pydantic/settings/rules/no-scattered-getenv.yaml:2"],
  "Two rules about where configuration may be read keep different exemption lists (docs/examples/test/ vs conf.py/manage/migrations/alembic/noxfile/setup.py).",
  "no-localhost-in-src excludes docs/**, examples/**, **/test/**, @django-settings; no-scattered-getenv excludes **/conf.py, **/migrations/**, **/alembic/**, **/noxfile.py, **/setup.py.",
  "drift", "examples/app.py with os.getenv(\"X\") -> no-scattered-getenv finding; same file with a localhost URL -> no no-localhost-in-src finding.")

f("PACKDRIFT", "python environment and cache directories", P+"roles/python-non-sources.yaml:2",
  [P+"roles/python-environments.yaml:2", P+"roles/python-vendored.yaml:2", P+"roles/python-venv.yaml:2", P+"roles/python-tool-caches.yaml:2"],
  "Five roles list Python environment/cache directories with different members: only .venv is `excluded` (python-venv), venv/ and virtualenv/ are only vendored, env/ and .eggs only non-source, .mypy_cache in two, __pycache__ in two.",
  "python-venv ['**/.venv/**']; python-vendored ['**/venv/**','**/virtualenv/**',...]; python-environments ['**/.venv/**','**/venv/**','**/.tox/**','**/.nox/**','**/site-packages/**'].",
  "drift", "project whose environment is venv/ (not .venv): files written there by an install are not excluded from the change (installed-dependencies mark) though .venv/ would be.")

f("PACKDRIFT", "python manifests and locks", P+"roles/python-packaging-files.yaml:2",
  [P+"roles/python-type-environment.yaml:2"],
  "packaging-files lists root-only names (and requirements*, setup.py, setup.cfg, Pipfile, uv.toml) while type-environment lists **/ locks and pyproject only.",
  "python-packaging-files ['uv.lock',...,'pyproject.toml','setup.py','setup.cfg','requirements*']; python-type-environment ['**/uv.lock',...,'**/pyproject.toml','**/ty.toml'].",
  "drift", "uv workspace member packages/a/pyproject.toml adds a dependency -> the type service restarts (type_environment) but the session plan is not rebuilt (packaging is root-only); requirements.txt edited -> plan rebuilt but type service not restarted.")

f("PACKDRIFT", "release cooldown duration", P+"uv/rules/exclude-newer.yaml:1",
  [P+"uv/setups/setup/setup.yaml:18", P+"uv/pack.yaml:8", "crates/forge-check/src/exec/keys.rs:31"],
  "The cooldown is 3 days in the engine constant and the rule description, 7 days in the setup value, the norm and the setup's why; the description copies the engine number by hand.",
  "keys.rs COOLDOWN_SECONDS = 3 * 86_400; exclude-newer description 'at least 3 days ago'; setup keys exclude-newer: '7 days'; norm 'exclude-newer = \"7 days\"'.",
  "drift")

f("PACKDRIFT", "sqlalchemy[asyncio] extra declared", P+"sqlalchemy/rules/asyncio-extra.yaml:9",
  [P+"sqlalchemy/asyncio/pack.yaml:8"],
  "The asyncio pack detects the extra in pyproject/requirements/setup.cfg/setup.py/Pipfile; the rule's shell only reads pyproject.toml and requirements*.txt, so the rule reports a declaration the pack itself saw.",
  "pack content files [\"**/pyproject.toml\", \"**/requirements*.txt\", \"**/setup.cfg\", \"**/setup.py\", \"**/Pipfile\"]; rule: git ls-files ... pyproject.toml '*/pyproject.toml' 'requirements*.txt' '*/requirements*.txt'.",
  "defect", "setup.cfg install_requires = sqlalchemy[asyncio]>=2.1 and app/db.py imports sqlalchemy.ext.asyncio -> python/sqlalchemy/asyncio-extra finding 'no pyproject.toml or requirements*.txt declares sqlalchemy[asyncio]'.")

f("PACKDRIFT", "what a python name refers to", P+"typer/rules/annotated-params.yaml:15",
  [P+"rules/no-swallowed-cancel.yaml:10", P+"pydantic/settings/rules/no-scattered-getenv.yaml:12", P+"pytest/rules/no-mock-increase.yaml:11", P+"pyjwt/rules/jwt-verify.yaml:9", P+"structlog/rules/typed-logger.yaml:7", P+"pytest/rules/no-exit-zero.yaml:7"],
  "Most rules decide a name's origin with `where: declared/type` (the type service), these decide it by literal dotted text or regexes over import statements, so aliased imports escape them.",
  "annotated-params regex '^typer\\.(Option|Argument)$' or from-typer-import regex; no-swallowed-cancel '^asyncio\\.CancelledError'; jwt-verify pattern 'jwt.decode($$$)'; typed-logger 'structlog.get_logger($$$)'.",
  "defect", "`import typer as t\\ndef f(port: int = t.Option(8000))` -> no python/typer/annotated-params finding; `import asyncio as aio ... except aio.CancelledError: pass` -> no python/no-swallowed-cancel finding; `from structlog import get_logger; log = get_logger()` -> no typed-logger finding.")

f("PACKDRIFT", "rules about pydantic-settings classes", P+"pydantic/rules/settings-secret-str.yaml:19",
  [P+"pydantic/rules/settings-no-secret-default.yaml:32", P+"pydantic/settings/pack.yaml:1", P+"rules/env-example.yaml:1"],
  "Rules about BaseSettings live in the pydantic pack and the python root pack, though a python/pydantic/settings child pack (active on pydantic-settings) exists for them; the BaseSettings class-field `inside` chain is also copied between the two pydantic rules.",
  "both rules: where B: {type: {package: pydantic_settings, name: BaseSettings}} inside the python/pydantic pack.", "smell")

f("PACKDUP", "pip and uv pip install option model", P+"uv/commands/uv.yaml:14",
  ["packs/python/pip/commands/pip.yaml:10", "packs/python/commands/uvx.yaml:3"],
  "uv's `pip install` options equal pip's install options, and uv's `tool run` block equals uvx.yaml; uv's run/tool install/tool run repeat one ~30-option list.",
  "uv.yaml line 14 value list identical to pip.yaml line 10; uv.yaml 47-50 identical to uvx.yaml 2-5.", "smell")

f("PACKDUP", "conditions in migration and rule for a dead package", P+"pypdf2/rules/no-pypdf2-import.yaml:1",
  [P+"pypdf2/pack.yaml:4", P+"pycrypto/rules/no-pycrypto-import.yaml:1", P+"pycrypto/pack.yaml:4", "packs/python/orjson/rules/no-orjson-import.yaml:1"],
  "A dead package is described twice: a migration (guide) and a TID251 rule whose description hand-writes the generated capability name (`claude-forge use migrate-<name>`).",
  "no-pypdf2-import description: '`claude-forge use migrate-pypdf` has the steps'.", "smell")

# ---- ENGINE: logic in data ----
f("ENGINE", "pytest run mode (testmon or files)", P+"pytest/rules/run.yaml:9",
  [P+"pytest/tools/pytest.yaml:13"],
  "The choice between `pytest --testmon` and `pytest <files>` is a shell `grep -qi pytest-testmon pyproject.toml uv.lock`, not a dep condition on the enforcement (04.76 `when`); a mention in a comment selects testmon, a declaration in poetry.lock/requirements is missed.",
  "files.shell: 'if grep -qi pytest-testmon pyproject.toml uv.lock 2>/dev/null; then {op:pytest/test-changed}; else {op:pytest/test-files} {files}; fi'.",
  "defect", "pyproject.toml containing `# dropped pytest-testmon` and no plugin -> every files-mode run is `pytest -q --testmon`, a usage error, so the test check is skipped on every edit.")

f("ENGINE", "deprecated ruff settings in the project's config", P+"rules/ruff-config-current.yaml:7",
  [P+"tools/ruff.yaml:44"],
  "ruff's warning output is parsed in a shell pipeline (grep -iE '^warning: .*deprecat') instead of a reader on the settings-warnings operation (DR8: text parsing only in tool data readers).",
  "whole.shell: \"! {op:ruff/settings-warnings} . 2>&1 >/dev/null | grep -iE -A5 '^warning: .*deprecat'\".", "smell")

f("ENGINE", "number of alembic heads", P+"sqlalchemy/alembic/rules/single-head.yaml:7",
  [P+"sqlalchemy/alembic/tools/alembic.yaml:29"],
  "The head count is `test \"$(alembic heads | wc -l)\" -le 1` in shell: any extra line alembic prints (a warning on stdout) counts as a head; the failure carries no location.",
  "whole.shell: test \"$({op:alembic/heads} | wc -l)\" -le 1.", "smell")

f("ENGINE", "dependency extras declared by the project", P+"sqlalchemy/rules/asyncio-extra.yaml:9",
  [P+"sqlalchemy/asyncio/pack.yaml:8"],
  "Dependency extras are not facts: the pack detects sqlalchemy[asyncio] with a content regex and the rule with a 4-line shell script (git grep imports, xargs grep manifests); both re-read manifests the ecosystem dependency sources already parse.",
  "rule shell begins `git grep -q --untracked -E ...`; pack content pattern '(?i)sqlalchemy\\[[^\\]]*asyncio'.", "smell")

f("ENGINE", "operations the lock-sync function asks", "crates/forge-check/src/functions/locks.rs:22",
  [P+"uv/tools/uv.yaml:72", P+"uv/data/locks.yaml:4"],
  "lock-sync calls the tool operations named by engine constants `lock-check` and `lock`; the contract that a manager's tool file must declare ops with those names lives only in engine code, while the locks data (which already names the command) does not name them.",
  "const CHECK_OP: &str = \"lock-check\"; const WRITE_OP: &str = \"lock\"; locks.yaml uv: {files, default, manifest, command: uv lock}.", "smell")

f("ENGINE", "pytest settings setup action", P+"pytest/pack.yaml:5",
  [P+"pytest/setups/setup/setup.yaml:13"],
  "A setup-action code entry named generically `settings` ('a tool's settings') is pytest-only code (python::pytest_settings) whose `layout` (legacy: ini_options, plugin_off, covering) encodes pytest's config shape.",
  "pytest/pack.yaml code kind setup-action name settings tools [pytest]; forge-extensions/src/lib.rs:95 registers it to python::pytest_settings::code.", "smell")

# ---- INV4 ----
f("INV4", "update hint for a PyPI install of forge", "crates/forge-app/src/self_update.rs:60",
  [P+"uv/tools/uv.yaml:39"],
  "Engine code names the uv tool in a literal command line ('uv tool upgrade claude-forge'); it is Forge's own install method, not pack knowledge, but it is the only engine literal of this batch's tool names.",
  "Some(Method::Pypi) => Some(\"installed from PyPI; update it with: uv tool upgrade claude-forge (or pipx upgrade claude-forge)\").", "smell")

# ---- DEAD ----
f("DEAD", "ruff json lint operation", P+"tools/ruff.yaml:102",
  [P+"tools/ruff.yaml:39", P+"tools/ruff.yaml:54", P+"tools/ruff.yaml:68"],
  "Operation lint-json is declared in every range and in operations, but no rule, audit, reader, served op or extension names it (the audit uses lint-json-stdin).",
  "grep 'lint-json' outside lint-json-stdin: only ruff.yaml's own declarations.", "smell")

f("DEAD", "rule test cases for non-Python scopes", P+"uvicorn/rules/forwarded-allow-all.yaml:8",
  [P+"uvicorn/rules/no-legacy-ws-impl.yaml:7", P+"uvicorn/rules/uvicorn-worker.yaml:7", P+"rules/no-dev-server-in-image.yaml:13", P+"torch/rules/no-unsafe-load-env.yaml:7", P+"pytest/rules/no-plugin-opt-out.yaml:8"],
  "Cases put Procfile, Compose, gunicorn, .py, Makefile, tox and Dockerfile texts in a file named Dockerfile, example.py or .github/workflows/example.yml, so most scope entries (@procfile, @compose, @env-files, @gunicorn-config, **/Makefile, **/tox.ini, Dockerfile for torch) are never exercised.",
  "uvicorn cases all `Dockerfile:` incl. 'web: uvicorn ...' and 'forwarded_allow_ips = \"*\"'; torch case example.py: 'ENV TORCH_FORCE_NO_WEIGHTS_ONLY_LOAD=1'.", "smell")

# ---- DOC ----
f("DOC", "spec references in pack comments", P+"rules/archive-extract.yaml:12",
  [P+"tools/ruff.yaml:1", P+"tools/ty.yaml:1", P+"tools/condor.yaml:1", P+"tools/python.yaml:1", P+"poetry/tools/poetry.yaml:1", P+"pytest/tools/pytest.yaml:1", P+"sqlalchemy/alembic/tools/alembic.yaml:1", P+"uv/tools/uv.yaml:1", P+"uv/data/locks.yaml:1", P+"pytest/data/test-blocks.yaml:1", P+"sqlalchemy/alembic/ecosystem.yaml:1", P+"setups/install-ruff/setup.yaml:1", P+"rules/path-traversal.yaml:74", P+"rules/ssrf-user-url.yaml:56", P+"temporal/rules/workflow-determinism.yaml:20"],
  "32 files of the batch cite spec sections §3.5, §5.3, §6.4, §10.4, §10.5, §11.1, §15.1, §15.2, §15.6, §16, §16.2, §16.5; the spec has 12 chapters and numbers behaviours NN.NN, so none of these resolves.",
  "grep '§' over the batch: 32 files; spec/ has no '§'.", "smell")

f("DOC", "stale engine function names in tool comments", P+"tools/ty.yaml:3",
  [P+"pytest/tools/pytest.yaml:6", P+"tools/condor.yaml:7", P+"sqlalchemy/alembic/tools/alembic.yaml:2", P+"uv/data/locks.yaml:1"],
  "Comments name forge_do, forge_tool_version_ask, forge_condor, forge_squawk_alembic, forge_lock: shell builtins of an earlier Forge; none exists in crates. locks.yaml also says a project overrides it in .forge/builtins/lock.yaml, while the project layer is .forge/data/locks.yaml (02.31).",
  "grep crates for forge_do/forge_tool_version_ask/forge_condor/forge_squawk: 0; 'forge_lock' is only Home::forge_lock (launcher lock file).", "smell")

f("DOC", "rule ids named in comments", P+"rules/no-silent-fallback.yaml:5",
  [P+"rules/log-exception.yaml:12", P+"rules/log-pii.yaml:34", P+"pydantic/rules/v2-api.yaml:24"],
  "Comments send the reader to python/no-blind-except, python/no-silent-except, python/no-root-logger and python/no-deprecated; no such rules exist (their codes now sit in python/ruff and python/ty).",
  "ls packs/python/rules: none of these files.", "smell")

f("DOC", "comment placement in tool files", P+"tools/ruff.yaml:309",
  [P+"tools/ty.yaml:124", P+"pytest/data/test-blocks.yaml:5"],
  "ruff.yaml's '# How its output names files (§16.5)' sits inside provision just before `path:`; ty.yaml's comment on unresolved imports sits before serve.lsp; test-blocks.yaml repeats its 3-line header inside the python key.",
  "ruff.yaml 309-310; ty.yaml 124-127; test-blocks.yaml 1-3 and 5-7.", "smell")

f("DOC", "merged rule comments", P+"rules/ruff.yaml:4",
  [P+"rules/silent-errors.yaml:4", P+"pytest/rules/ruff.yaml:4", P+"rules/ty.yaml:10", P+"rules/banned-api.yaml:4"],
  "Tool rules that group many codes keep one comment describing a single code (RUF063 of ~90 codes, RUF032 of 9, PT017 of 3, missing-type-argument of 10).",
  "rules/ruff.yaml: '# Read annotations with annotationlib.get_annotations() ...' above the code list.", "smell")

f("DOC", "alembic pack description", P+"sqlalchemy/alembic/pack.yaml:1",
  [],
  "Description says 'Alembic migrations with an async engine.' while the pack is active for any alembic project; only one norm is async-gated.",
  "when: any [files alembic.ini, dep alembic].", "smell")

f("DOC", "environment setup comment", P+"uv/setups/environment/setup.yaml:2",
  ["packs/python/poetry/setups/environment/setup.yaml:2", "packs/python/pdm/setups/environment/setup.yaml:2", "packs/python/pipenv/setups/environment/setup.yaml:2"],
  "The uv environment setup (copied into poetry/pdm/pipenv) says the type checks run in it for typescript/typecheck too; the four setups are the same file but for the tool name (PACKDUP).",
  "'the type checks run only in it (python/typecheck, typescript/typecheck)'.", "smell")

f("DOC", "uv tool comment", P+"uv/tools/uv.yaml:1",
  [P+"uv/tools/uv.yaml:91"],
  "Comment says Forge launches its pinned tools through uvx and talks of a `direct` matcher; provision.installs uses `uv tool install`, and no `direct` field exists in the tool schema.",
  "installs.args: [tool, install, --quiet, --managed-python, ...].", "smell")

f("DOC", "tools a rule is about", P+"rules/no-new-suppressions.yaml:37",
  [P+"rules/config-ratchet.yaml:139"],
  "no-new-suppressions declares tools: [ty] but counts ruff noqa, mypy/pyright ignores and coverage pragmas; config-ratchet declares [ruff, ty] but also asserts pytest, mypy, pyright and coverage settings: the span bound (06.158) follows only the named tools.",
  "tools: [ty]; tools: [ruff, ty].", "smell")

f("PACKDRIFT", "uv's project environment path", P+"uv/commands/uv.yaml:50",
  [P+"uv/ecosystem.yaml:31", "packs/python/commands/uvx.yaml:5"],
  "The command model hard-codes .venv/bin/{name} as where an installed tool lives, while the ecosystem finds uv's environment from UV_PROJECT_ENVIRONMENT first.",
  "exec: {installed: [{path: \".venv/bin/{name}\", executable: true}]}; environments find: [var UV_PROJECT_ENVIRONMENT, dir .venv].",
  "drift", "UV_PROJECT_ENVIRONMENT=.env-py: `uv tool run ruff` is judged against .venv/bin/ruff, which does not exist.")

f("LIT", "timeout of the pytest run", P+"pytest/rules/run.yaml:11",
  [P+"pytest/setups/setup/setup.yaml:41"],
  "timeout: 300 restates the engine default (04.76, absent: 300) and the setup comment repeats 'Forge's 300-second cap'.",
  "run.yaml timeout: 300; spec 04.76 'timeout is 1-600 seconds (absent: 300)'.", "smell")

f("PACKDRIFT", "package manager hard-coded in a capability", P+"pytest/capabilities/coverage-gaps.yaml:9",
  [P+"uv/pack.yaml:3"],
  "The pytest capability tells the agent `uv run --with pytest-cov`, though the pytest pack is active under poetry/pdm/pipenv too.",
  "text: '(pytest-cov installed; with uv: `uv run --with pytest-cov pytest …`)'.", "smell")

f("PACKDRIFT", "anthropic/openai sdk rule placement", P+"rules/llm-client-timeout.yaml:2",
  ["packs/python/anthropic/pack.yaml:1"],
  "A rule about the anthropic and openai SDKs lives in the python root pack with no when, beside an anthropic pack.",
  "scope {language: python}; where CALL: {type: {package: [anthropic, openai]}}.", "smell")

out = open(OUT, "w")
for x in F:
    out.write(json.dumps(x) + "\n")
print(len(F))
