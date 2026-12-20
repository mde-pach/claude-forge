c("which JS/TS files are tests",
 "none (roles js-test-files, ts-tests, e2e-tests plus literal globs per rule)",
 "one role per runner's test files in packs/typescript/roles (ts-tests umbrella, e2e-tests), every rule scoping by @role",
 [T+"roles/js-test-files.yaml:2", T+"roles/ts-tests.yaml:2", T+"roles/e2e-tests.yaml:2", T+"bun/rules/no-new-skip.yaml", T+"bun/rules/no-conditional-expect.yaml:2", T+"node-test/rules/no-conditional-assert.yaml:2", T+"node-test/pack.yaml:4", T+"vitest/rules/no-exit-zero.yaml:2", T+"playwright/rules/axe.yaml:6", T+"jest/rules/no-conditional-expect.yaml:2"],
 ["test/cart-test.ts importing bun:test: bun's no-new-skip misses it (no *-test glob), node-test's globs would match",
  "foo_spec.ts importing node:test: outside node-test scope (no _spec glob), inside bun's",
  "tests/e2e/a11y.test.ts with AxeBuilder: in role e2e-tests, but axe's shell pathspec 'e2e/*' '*.spec.*' misses it",
  "js-test-files has e2e/** any extension; ts-tests only {test,spec}.{ts,...} and __tests__; node-test pack uses test/**/*.* not test/**"],
 "Rules scope by @ts-tests/@e2e-tests only; pack validate warns on a rule scope literal equal to a role's glob members; CI grep for '\\*\\*/\\*\\.test\\.' outside packs/typescript/roles")

c("which Python files are tests",
 "packs/python/pytest/roles/python-tests.yaml (reads pytest testpaths/python_files) but 11 places restate literal globs",
 "role python-tests (pytest's own config), python-test-files as its umbrella member",
 [Y+"pytest/roles/python-tests.yaml:2", Y+"pytest/roles/python-test-files.yaml:2", Y+"pytest/data/pytest.yaml:7", Y+"pytest/tools/pytest.yaml", Y+"pytest/asyncio/rules/async-fixture-decorator.yaml:2", Y+"pytest/asyncio/rules/no-event-loop-fixture.yaml", Y+"pytest/asyncio/rules/no-loop-policy-fixture.yaml", Y+"pytest/rules/no-exit-zero.yaml", Y+"pytest/rules/no-hook-tamper.yaml", Y+"pydantic/settings/rules/no-scattered-getenv.yaml", Y+"sqlalchemy/alembic/rules/no-create-all.yaml", Y+"tortoise/rules/no-generate-schemas.yaml", Y+"rules/ruff.yaml:11", Y+"library/rules/deprecation-shim.yaml:2", Y+"library/rules/all-exports.yaml:2", Y+"library/rules/no-logging-config.yaml:2", Y+"django/drf/rules/no-allowany-write.yaml:2", Y+"django/drf/rules/serializer-fields.yaml:5", Y+"fastapi/rules/no-debug-true.yaml", Y+"litestar/rules/no-debug-true.yaml"],
 ["pyproject python_files = \"check_*.py\", tests/check_api.py deleted: forge/deleted-test not triggered (python-test-files literal globs); role python-tests holds it",
  "qa/check_api.py with testpaths=[\"qa\"]: library/all-exports (!@python-tests) skips it, library/deprecation-shim and no-logging-config (tests/**, test_*.py) check it",
  "shop/views_test.py: excluded by no-logging-config (*_test.py), checked by deprecation-shim"],
 "Rules use !@python-tests only; CI grep refusing 'test_\\*\\.py' in packs/python outside pytest/roles")

c("which files are tests (cross-language)",
 "packs/code/roles/test-files.yaml (umbrella) plus per-rule literal lists and an engine literal",
 "role test-files (part_of umbrella of python-tests/ts-tests), referenced by name only through data; extensions get the role name from the code entry's `roles:`",
 [P+"code/roles/test-files.yaml:1", P+"code/rules/no-test-edits.yaml:5-6", P+"code/rules/untested-change.yaml:4", P+"docs/rules/changed-identifiers.yaml:2", "crates/forge-extensions/src/typescript/public_api.rs:15 (TEST_FILES)", "crates/forge-extensions/src/docs/mentions.rs:20 (TESTS)"],
 ["src/__tests__/a.test.ts: a test for untested-change, outside role test-files (tests/**), so @test-files rules treat it as source",
  "untested-change leaves out migrations, *.d.ts, *.config.*; changed-identifiers keeps them and adds .pyi",
  "renaming the role in packs silently empties public_api's exclusion (INV4)"],
 "INV4: the code entry declares `roles: [test-files]`; the extension reads the role from its declared roles, never a literal; CI grep for '\"test-files\"' in crates/")

c("test-framework packs",
 "none (listed 3 ways)",
 "one data list (or a pack tag/kind `test-runner`) in packs/code",
 [P+"code/pack.yaml:10", P+"code/pack.yaml:14", P+"code/rules/no-test-edits.yaml:4", P+"code/rules/untested-change.yaml:3"],
 ["bun-test project changes src/x.ts with no test: untested-change inactive (bun not listed), while the norm (lists bun) says tests are expected",
  "no-test-edits adds typescript/node-test; untested-change leaves out bun and playwright"],
 "A pack-level marker (e.g. `kinds: [test-runner]`) and a condition `packs: {kind: test-runner}`; CI check for literal pack lists")

c("which JS files are production code (not tests)",
 "none (spelled per rule)",
 "a role `app-code` (files **/* minus @ts-tests minus @e2e-tests) in packs/typescript/roles",
 [T+"stripe/rules/no-created-ordering.yaml:2", T+"stripe/rules/webhook-idempotent.yaml:2", T+"stripe/rules/webhook-verify-signature.yaml:2", T+"stripe/rules/api-idempotency-key.yaml:2", T+"rules/no-localhost-in-src.yaml", T+"rules/no-hardcoded-session-secret.yaml", T+"vitest/rules/no-test-env-branch.yaml:2", T+"vitest/rules/no-exit-zero.yaml:2", T+"vitest/rules/no-jest-api.yaml:2"],
 ["e2e/checkout.spec.ts listing charges ordered by created: reported by stripe/no-created-ordering (only !@ts-tests), exempt in every sibling stripe rule (!@e2e-tests)",
  "test/vitest.setup.ts reading process.env.VITEST: reported by no-test-env-branch (root-only '!vitest.setup.*') while siblings use '**/vitest.setup.*'"],
 "Role app-code; CI grep for '\"!@ts-tests\"' outside it")

c("lock files (cross-ecosystem)",
 "none (role lockfiles has 6; policies 19 and 7-fold regex; vuln-audit 11)",
 "packs/code/roles/lockfiles.yaml as the one list (each ecosystem's locks contributing via part_of), policies matching @lockfiles",
 [P+"code/roles/lockfiles.yaml:1", P+"safety/policies/lockfile-hand-edit.yaml:4", P+"safety/policies/lockfile-bash-write.yaml:1", P+"supply-chain/rules/vuln-audit.yaml:2", P+"supply-chain/pack.yaml:3"],
 ["a rule using @lockfiles treats Pipfile.lock or pdm.lock as source (role has 6 names, hand-edit policy 19)"],
 "Role built from ecosystem `locks` entries (engine: role from ecosystem locks) or part_of per pack; Bash policy matches files: [@lockfiles]")

c("npm lock file names",
 "none",
 "packs/typescript/npm/ecosystem.yaml locks (package-lock.json, npm-shrinkwrap.json)",
 [T+"roles/js-type-environment.yaml:2", T+"roles/js-packaging-files.yaml:2", T+"npm/tools/lockfile-lint.yaml:26", T+"npm/setups/environment/setup.yaml:8", T+"npm/ecosystem.yaml:3"],
 ["project locked with npm-shrinkwrap.json: a change to it is not a type-environment change (js-type-environment lacks it) and lockfile-lint reads no lock (read.names package-lock.json only), while js-packaging-files and the env setup count it"],
 "Roles reference @lockfiles / ecosystem locks")

c("Python manifests and lock files",
 "none",
 "one role (python-manifests) with **/ globs; packaging-files and type-environment as views of it",
 [Y+"roles/python-packaging-files.yaml:2", Y+"roles/python-type-environment.yaml:2"],
 ["uv workspace member packages/a/pyproject.toml adds a dependency: type service restarts (type-environment **/) but the plan is not rebuilt (packaging-files root-only)",
  "requirements.txt edited: packaging-files yes, type-environment no"],
 "part_of roles; pack test")

c("Python environment and cache directories",
 "none (5 roles)",
 "one role python-environments with part_of members (venv, vendored, caches)",
 [Y+"roles/python-environments.yaml:2", Y+"roles/python-non-sources.yaml:2", Y+"roles/python-tool-caches.yaml:2", Y+"roles/python-vendored.yaml:2", Y+"roles/python-venv.yaml:2", Y+"data/condor.yaml:9", Y+"pack.yaml:97"],
 ["environment at venv/ (not .venv): files written there by an install are not excluded from the change (only python-venv **/.venv/** is `excluded`)",
  "env/ and .eggs only non-source; venv/ and virtualenv/ only vendored; .mypy_cache in two",
  "condor data excluded_roles repeats the code entry's roles list"],
 "part_of composition; condor reads its code entry's roles (delete data excluded_roles)")

c("secret dotenv files",
 "none (3 definitions)",
 "packs/code/roles/env-files.yaml (minus @env-template), used by both safety policies",
 [P+"safety/policies/secret-read-bash.yaml:5", P+"safety/policies/secret-files.yaml:3", P+"code/roles/env-files.yaml:1"],
 ["agent reads .env.staging with the Read tool: secret-files does not deny it, `cat .env.staging` is denied by secret-read-bash"],
 "Policies match files: [@env-files] (Read permission and Bash guard both from the role)")

c("dotenv templates",
 "packs/code/roles/env-template.yaml",
 "role env-template; others use !@env-template",
 [P+"code/roles/env-template.yaml:1", P+"code/roles/env-files.yaml:2", P+"docker/setups/dockerignore/setup.yaml:4", P+"neon/pack.yaml:5"],
 ["adding .env.defaults to env-template leaves it in env-files (hand negations), so env-not-committed forbids the template it allows; dockerignore setup keeps 4 negations vs the role's 8; neon 3"],
 "CI grep for '!\\*\\*/\\.env\\.example' outside env-template")

c("credential files",
 "packs/secrets/roles/credential-files.yaml",
 "role credential-files; norm and rule description by reference",
 [P+"secrets/roles/credential-files.yaml:1", P+"secrets/pack.yaml:10", P+"secrets/rules/no-credential-files.yaml:1"],
 ["norm leaves out *.keystore, id_ecdsa, id_ed25519 that the role has: the agent's norm under-states what is forbidden"],
 "Norm text with a `{role:credential-files}` listing placeholder")

c("files that must never be committed",
 "engine files.forbidden mechanism (secrets/*) vs shell git ls-files (terraform, git)",
 "the engine's files.forbidden enforcement",
 [P+"secrets/rules/env-not-committed.yaml:5", P+"secrets/rules/no-credential-files.yaml:5", P+"terraform/rules/state-not-committed.yaml:6", P+"git/rules/no-build-artifacts.yaml", T+"bun/rules/text-lockfile.yaml:6", T+"astro/rules/content-config-location.yaml:6", T+"eslint/rules/flat-config-only.yaml:8", P+"code/rules/stryker-output-ignored.yaml:7"],
 ["a terraform state file under a path with spaces or in a submodule: the shell (git ls-files | grep | sed) breaks where files.forbidden would not",
  "stryker.config.mts: in scope, not one of the script's 8 names, never checked"],
 "Pack validate refuses `shell:` bodies starting with `git ls-files` (CI pattern check) and moves them to files.forbidden")

c("Docker Compose files",
 "packs/docker/compose/roles/compose.yaml",
 "role compose; every rule, pack when and data by @compose",
 [P+"docker/compose/roles/compose.yaml:1", P+"docker/compose/pack.yaml:6", P+"docker/pack.yaml:5", P+"docker/compose/rules/no-links.yaml:2", P+"docker/compose/rules/config-valid.yaml:7", P+"grafana/pack.yaml:7", P+"graphql/apollo-router/pack.yaml", P+"graphql/apollo-mcp-server/pack.yaml", P+"docker/compose/data/compose-services.yaml", P+"testcontainers/data/compose-services.yaml"],
 ["docker-compose.prod.yml only: role compose may cover it, no-links (literal scope) and config-valid (`ls compose.yaml ...` at root) do not",
  "two compose files at different depths: config-valid validates only the root one"],
 "Conditions `files: [@compose]`; CI grep for 'docker-compose.yml' outside the role")

c("Helm chart files",
 "packs/kubernetes/helm/roles/helm-charts.yaml",
 "role helm-charts",
 [P+"kubernetes/helm/roles/helm-charts.yaml:2", P+"kubernetes/helm/pack.yaml:3", P+"kubernetes/helm/tools/helm.yaml:27", P+"kubernetes/helm/rules/chart-api-v2.yaml:1", P+"kubernetes/pack.yaml:8"],
 ["identical **/Chart.yaml today; the helm migration's CI/script file list lacks **/*.mk that compose-plugin-command's scope has"],
 "@helm-charts everywhere; CI grep")

c("Helm templates (not YAML)",
 "packs/kubernetes/helm/roles/helm-templates.yaml",
 "role helm-templates",
 [P+"kubernetes/helm/roles/helm-templates.yaml:1", P+"yaml/rules/valid.yaml:3", P+"kubernetes/rules/no-plain-secret.yaml:2", P+"kubernetes/rules/removed-apis.yaml:2"],
 ["non-Helm repo with infra/templates/config.yaml holding a duplicate key: yaml/valid (!**/templates/**) never checks it; a chart whose templates dir is configured elsewhere is not excluded"],
 "Replace with !@helm-templates; CI grep for '!\\*\\*/templates/\\*\\*'")

c("GitHub workflow and action files",
 "none (no role)",
 "a role github-workflows (+ actions) in packs/github-actions",
 [P+"github-actions/pack.yaml", P+"github-actions/rules/actionlint.yaml:2", P+"github-actions/rules/ai-action-dangerous-sandbox.yaml", P+"github-actions/rules/ai-action-wildcard-users.yaml", P+"github-actions/rules/ci-ratchet.yaml:2", P+"github-actions/rules/no-removed-jobs.yaml:2", P+"github-actions/rules/no-retired-artifact-actions.yaml", P+"github-actions/rules/node24-actions.yaml:2", P+"github-actions/rules/zizmor-advice.yaml", P+"github-actions/rules/zizmor.yaml:2"],
 ["root action.yml with `uses: actions/checkout@v4`: zizmor scans it, node24-actions does not; ci-ratchet/actionlint/no-removed-jobs keep workflows only"],
 "Role; CI grep for '.github/workflows' outside it")

c("GitLab CI files and reserved top-level keys",
 "none",
 "a role gitlab-ci and one data list of reserved keys in packs/gitlab-ci",
 [P+"gitlab-ci/rules/ci-ratchet.yaml", P+"gitlab-ci/rules/global-keywords-in-default.yaml:2", P+"gitlab-ci/rules/kubernetes-dashboard-keywords.yaml", P+"gitlab-ci/rules/no-debug-trace.yaml:2", P+"gitlab-ci/rules/pages-publish-keyword.yaml:2", P+"gitlab-ci/rules/pinned-images.yaml", P+"gitlab-ci/rules/pinned-includes.yaml:2", P+"gitlab-ci/rules/rules-not-only-except.yaml:2"],
 ["a .gitlab-ci.yml with a `spec:` header block: pages-publish-keyword treats spec as reserved, rules-not-only-except reads it as a job"],
 "Role + shared ast-grep util (engine: pack-level utils)")

c("Terraform files",
 "none (11 rules)",
 "a role terraform in packs/terraform",
 [P+"terraform/rules/ephemeral-secret.yaml:2", P+"terraform/rules/fmt.yaml", P+"terraform/rules/iam-no-wildcard-resource.yaml", P+"terraform/rules/misconfig.yaml:2", P+"terraform/rules/no-dynamodb-lock.yaml", P+"terraform/rules/no-literal-state-passphrase.yaml", P+"terraform/rules/no-new-suppressions.yaml", P+"terraform/rules/no-unprotect.yaml:2", P+"terraform/rules/protection-ratchet.yaml", P+"terraform/rules/tflint.yaml:2", P+"terraform/rules/validate.yaml:2"],
 ["some add tfvars, tf.json or tfbackend, others not; adding *.tftest.hcl means 11 edits"],
 "Role; CI grep")

c("documentation files",
 "none",
 "role docs (packs/docs/roles/docs.yaml); pack when `files: [@docs]`",
 [P+"docs/pack.yaml:3", P+"docs/roles/docs.yaml:2", P+"docs/roles/prose.yaml:2"],
 ["repo whose only docs are packages/api/README.md: role docs (**/README*) holds it, pack when (root README*) is false, docs-mentions never runs"],
 "Pack when by role")

c("prose files are not code",
 "packs/docs/roles/prose.yaml (mark prose)",
 "role prose and its mark",
 [P+"docs/roles/prose.yaml:1", P+"ai-models/rules/model-ids.yaml:2", P+"ai-models/rules/deprecated-model-ids.yaml:2", P+"supply-chain/rules/no-tls-disable.yaml:2"],
 ["a guides/ folder the prose role covers through config is still scanned by the three rules (hand list md/mdx/rst/adoc, README*, CHANGELOG*, docs/**, doc/**)"],
 "Rules rely on the prose mark; CI grep for the literal list")

c("UI source files",
 "none",
 "a role ui-sources in packs/code",
 [P+"code/rules/no-ease-in-ui.yaml:2", P+"code/rules/no-scale-zero-entrance.yaml:2", P+"code/rules/no-transition-all.yaml:2"],
 ["identical today; adding .svelte to one leaves the other two blind"],
 "Role")

c("Next.js app router files",
 "none (11 rules)",
 "a role app-router in packs/typescript/nextjs (reading the app dir)",
 [T+"nextjs/rules/no-pages-data.yaml:2", T+"nextjs/rules/no-next-head-in-app.yaml:2", T+"nextjs/cache-components/rules/no-segment-config.yaml:2", T+"nextjs/react/rules/client-hooks.yaml:2"],
 ["a project with app/ under apps/web/ is out of scope of all 11 rules (literal app/**, src/app/**)"],
 "Role")

c("OpenAPI linter config files",
 "none (5 places, 2 in Rust)",
 "pack data: the redocly/spectral tool files' config.locations; extension reads them through forge-sdk",
 [P+"openapi/pack.yaml:4", P+"openapi/rules/config-ratchet.yaml:2,6", P+"openapi/tools/redocly.yaml:33", P+"openapi/tools/spectral.yaml:32", "crates/forge-extensions/src/openapi/specs.rs:28 (REDOCLY_CONFIG)", "crates/forge-extensions/src/openapi/specs.rs:29 (SPECTRAL_RULESETS)"],
 ["loosening a rule in .spectral.json is not ratcheted (config-ratchet lacks .spectral.json, the pack when and specs.rs have it)",
  ".redocly.yaml counts for config-ratchet but not for the pack when nor REDOCLY_CONFIG",
  "a .spectral.js ruleset exposes spectral but specs.rs lints with Redocly"],
 "INV4: delete specs.rs constants, read tool config.locations; rules scope by the tool's config files")

c("prettier config file names",
 "packs/typescript/prettier/pack.yaml:4 (18 names)",
 "prettier tool config.locations; role js-formatter-configs from it",
 [T+"prettier/pack.yaml:4", T+"roles/js-formatter-configs.yaml:2"],
 ["prettier.config.cjs: activates the prettier pack but is not a formatter-config (role lists 9 of 18), so config protection skips it"],
 "Role derived from the tool's config files")

c("Biome and ESLint config files",
 "each tool's config.locations",
 "tool config.locations; audit.applies and pack when reference them",
 [T+"biome/tools/biome.yaml:181,202", T+"eslint/tools/eslint.yaml:106,148", T+"eslint/pack.yaml:4", T+"biome/pack.yaml"],
 ["identical lists today, written 2-3 times each"],
 "audit.applies defaulting to config.locations")

c("Drizzle config file names",
 "none",
 "one list (drizzle ecosystem fact source), roles read it",
 [T+"drizzle/ecosystem.yaml:8,12,16", T+"drizzle/roles/drizzle-schema.yaml:5", T+"drizzle/roles/drizzle-migrations.yaml:5"],
 ["the 7 drizzle.config.* names written 6 times; identical today"],
 "Data list or role")

c("ruff config file names",
 "packs/python/tools/ruff.yaml config.locations",
 "ruff.yaml config.locations",
 [Y+"tools/ruff.yaml", Y+"policies/config-files.yaml:6", Y+"roles/python-formatter-configs.yaml", Y+"rules/config-ratchet.yaml", Y+"rules/ruff-config-current.yaml", Y+"setups/ruff-config/setup.yaml"],
 ["names restated outside ruff's config.locations in 5 files"],
 "Reference the tool's config files")

c("pytest configuration files",
 "packs/python/pytest/tools/pytest.yaml:43 config.locations",
 "the tool's config.locations; roles read options through it",
 [Y+"pytest/tools/pytest.yaml:43-44", Y+"pytest/roles/python-tests.yaml:5-9", Y+"django/roles/django-settings.yaml:5-9", Y+"rules/config-ratchet.yaml:24"],
 [".pytest.ini `[pytest] python_files = check_*.py`: pytest runs tests/check_x.py, role @python-tests (no .pytest.ini in config.from) does not include it",
  "django-settings and python-tests carry the same 4 sources block verbatim"],
 "Role `config.from: {tool: pytest}` (engine feature) or pack test")

c("mypy configuration files",
 "none (mypy tool has no config.locations)",
 "packs/python/mypy/tools/mypy.yaml config.locations",
 [Y+"rules/config-ratchet.yaml:53", Y+"mypy/pack.yaml:8", Y+"policies/config-files.yaml:6"],
 ["setup.cfg `[mypy] strict = True` changed to False: no python/config-ratchet finding (ratchet lists pyproject/mypy.ini/.mypy.ini only; the mypy pack counts setup.cfg)"],
 "Add config.locations to mypy.yaml; ratchet reads it")

c("Django settings files",
 "packs/python/django/roles/django-settings.yaml",
 "role django-settings (+ a production view)",
 [Y+"django/roles/django-settings.yaml:2", Y+"django/rules/production-settings.yaml:2", Y+"django/rules/allowed-hosts-wildcard.yaml:2", Y+"django/rules/cors-allow-all.yaml:2", Y+"django/drf/rules/permission-classes.yaml"],
 ["shop/settings_prod.py with ALLOWED_HOSTS=[\"*\"] (no DJANGO_SETTINGS_MODULE naming it): allowed-hosts-wildcard and cors-allow-all are silent (role **/settings.py, **/settings/*.py), production-settings' own globs include it"],
 "Rules scope by @django-settings; role gains settings_*.py")

c("where the Django project's manage.py is",
 "none (4 definitions)",
 "a fact/role django-manage in packs/python/django, read by condor through forge-sdk",
 [Y+"django/pack.yaml:4", Y+"django/rules/makemigrations.yaml:9", Y+"ecosystem.yaml:115", "crates/forge-extensions/src/python/condor.rs:336"],
 ["manage.py at src/site/manage.py: ecosystem (**/manage.py) says not a library, condor (unit top only) sees none, django pack ([manage.py, */manage.py]) inactive, makemigrations' git pathspec '*/manage.py' (crosses /) finds it"],
 "One role; condor via sdk")

c("Alembic migrations and env.py location",
 "role alembic-migrations (reads script_location)",
 "role alembic-migrations and a role/fact for env.py from script_location",
 [Y+"sqlalchemy/alembic/roles/alembic-migrations.yaml:21", Y+"sqlalchemy/alembic/ecosystem.yaml:13", Y+"sqlalchemy/alembic/rules/model-registered.yaml:15", Y+"sqlalchemy/alembic/rules/sqlite-batch.yaml:1", Y+"sqlalchemy/rules/fk-index.yaml:2", Y+"sqlalchemy/alembic/rules/fk-index.yaml:2"],
 ["alembic.ini script_location = migrations with render_as_batch in migrations/env.py: fact alembic.sqlite stays no (hard-coded alembic/env.py), sqlite-batch never runs",
  "version_locations = db/revisions: a revision's FK column is reported by both sqlalchemy/fk-index (!**/versions/** misses it) and alembic/fk-index"],
 "Use the role everywhere")

c("Prisma schema and migrations location",
 "roles prisma-migrations / prisma-migration-sql (follow package.json prisma.schema)",
 "the two roles (sharing one config block)",
 [T+"prisma/roles/prisma-migrations.yaml:3", T+"prisma/roles/prisma-migration-sql.yaml:3", T+"prisma/rules/migration-lint.yaml:2,7", T+"prisma/rules/migration-present.yaml:17,23", T+"prisma/rules/validate.yaml", T+"prisma/tools/prisma.yaml"],
 ["package.json prisma.schema = db/schema.prisma with migrations in db/migrations: a new db/migrations/x/migration.sql with RENAME COLUMN is flagged by destructive-migration (role) but never linted (migration-lint hard-codes prisma/migrations)"],
 "Rules use the roles; CI grep for 'prisma/migrations' outside roles")

c("Supabase project location",
 "packs/supabase/pack.yaml:4 (*/supabase/config.toml)",
 "a role supabase-dirs",
 [P+"supabase/pack.yaml:4", P+"sql/pack.yaml:4", P+"sql/roles/sql-migrations.yaml:2", P+"sql/ecosystem.yaml:59"],
 ["apps/api/supabase/migrations/...: supabase active, sql inactive (root-only supabase/), applied-migrations and migration-lint never run"],
 "Role")

c("mise config files",
 "none",
 "a role toolchain-files",
 [P+"toolchain/pack.yaml:1", P+"toolchain/rules/pinned-versions.yaml:1"],
 ["repo with only mise.local.toml pinning node='latest': pack inactive (when lacks mise.*.toml), not reported"],
 "Pack when by role")

c("requirements file globs",
 "none",
 "a role python-requirements in packs/python/pip",
 [Y+"pip/ecosystem.yaml:8,15,16,20", Y+"pip/pack.yaml:11", Y+"pip/rules/pinned-requirements.yaml:2", Y+"pack.yaml:5"],
 ["python pack when lacks requirements/*.txt that the pip pack has: a repo with only requirements/base.txt activates python/pip but not python"],
 "Role")

c("scripts directories",
 "none",
 "a role python-scripts",
 [Y+"rules/ruff.yaml:11", Y+"rules/no-localhost-in-src.yaml:2", Y+"pydantic/settings/rules/no-scattered-getenv.yaml:2"],
 ["services/api/scripts/seed.py with print(): python/ruff T201 error (per-file-ignores root-only scripts/**) though other rules treat **/scripts/** as scripts"],
 "Role; ruff per-file-ignores generated from it")

c("modules exempt from configuration rules",
 "none",
 "one role (python-config-exempt)",
 [Y+"rules/no-localhost-in-src.yaml:2", Y+"pydantic/settings/rules/no-scattered-getenv.yaml:2"],
 ["examples/app.py with os.getenv(\"X\"): no-scattered-getenv finding; same file with a localhost URL: no no-localhost-in-src finding (docs/examples/test/ vs conf.py/migrations/alembic/noxfile/setup.py)"],
 "Role")

c(".dockerignore companion and .env exclusion",
 "none (rule, ratchet, setup disagree)",
 "one role/data in packs/docker (companion path template and the .env exclusion pattern)",
 [P+"docker/rules/dockerignore.yaml:8", P+"docker/rules/dockerignore-ratchet.yaml:1", P+"docker/setups/dockerignore/setup.yaml:18"],
 ["companion path: rule [{file}.dockerignore, {dir}/.dockerignore] vs setup [{path}.dockerignore, {dir}.dockerignore]",
  ".dockerignore holding only `!.env.example`: setup's unless matches so it adds nothing, docker/dockerignore keeps reporting; `/.env`: ratchet counts it, rule (no leading /) still reports"],
 "Data entry for the pattern; pack test sharing cases")

c("test-runner setup template names",
 "packs/typescript/setups/test-runner/setup.yaml",
 "the setup's template names, referenced by role",
 [T+"setups/test-runner/setup.yaml:1", T+"setups/test-runner/no-network.ts:1", T+"setups/test-runner/no-network.cjs:1", T+"rules/no-network-setup.yaml:2", T+"vitest/rules/setup-ratchet.yaml"],
 ["the two templates repeat the blocked-host regex; renaming a template silently empties both rules' scope"],
 "Role written by the setup (setup `provides_role`)")

c("Shopify theme / Azure ARM detection in parent and child pack",
 "the child pack's when",
 "the child pack; parent when `any: [packs: [child]]` or child via nesting",
 [P+"shopify/pack.yaml:4", P+"shopify/theme/pack.yaml:3", P+"azure/pack.yaml", P+"azure/bicep/pack.yaml", P+"supabase/pack.yaml:27"],
 ["identical today; supabase repeats its auth-helpers list in pack when and migration when"],
 "Condition `packs:` or child-pack nesting")
