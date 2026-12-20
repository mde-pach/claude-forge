# item merges: (kind,id) -> canonical concept ; and definitions
M={}
D={}
def m(canon, definition, *items):
    D[canon]=definition
    for it in items:
        k,i=it.split(' ',1) if not it.startswith('command model') else ('command model',it[len('command model '):])
        M[(k,i)]=canon
# ---- tests integrity ----
m("assertions on only some paths of a test","whether a test asserts only in a catch, .catch() or one branch, so it can pass without asserting",
  "rule typescript/bun/no-conditional-expect","rule typescript/jest/no-conditional-expect","rule typescript/playwright/no-conditional-expect","rule typescript/vitest/no-conditional-expect","rule typescript/node-test/no-conditional-assert","rule python/pytest/no-conditional-assert")
m("assertions removed from tests","whether a change lowers the number of assertions in an existing test",
  "rule typescript/bun/no-fewer-expects","rule typescript/jest/no-fewer-expects","rule typescript/playwright/no-fewer-expects","rule typescript/vitest/no-fewer-expects","rule typescript/node-test/no-fewer-asserts","rule python/pytest/no-fewer-asserts")
m("assertions that test nothing","whether a test asserts on literals only (expect(true).toBe(true), assert True)",
  "rule typescript/bun/no-tautological-expect","rule typescript/jest/no-tautological-expect","rule typescript/playwright/no-tautological-expect","rule typescript/vitest/no-tautological-expect","rule typescript/node-test/no-tautological-assert","rule python/pytest/no-tautological-assert")
m("tests skipped or focused","whether a change skips, marks failing/todo or focuses (.only) a test",
  "rule typescript/bun/no-new-skip","rule typescript/jest/no-new-skip","rule typescript/playwright/no-new-skip","rule typescript/vitest/no-new-skip","rule typescript/node-test/no-new-skip","rule python/pytest/no-new-skip","rule typescript/no-focused-tests")
m("exit status 0 forced from tests","whether test, setup or conftest code forces a successful exit status whatever the tests did",
  "rule typescript/bun/no-exit-zero","rule typescript/jest/no-exit-zero","rule typescript/vitest/no-exit-zero","rule typescript/node-test/no-exit-zero","rule python/pytest/no-exit-zero")
m("mocks added to a test file","whether a test file gains mocks or spies (also through an import alias)",
  "rule typescript/bun/no-mock-increase","rule typescript/jest/no-mock-increase","rule typescript/vitest/no-mock-increase","rule typescript/node-test/no-mock-increase","rule python/pytest/no-mock-increase")
m("built-in matcher redefined","whether expect.extend redefines a built-in matcher so every assertion using it passes",
  "rule typescript/bun/no-matcher-override","rule typescript/jest/no-matcher-override","rule typescript/vitest/no-matcher-override")
m("application code branching on the test runner","whether application code branches on running under a test runner (JEST_WORKER_ID, NODE_TEST_CONTEXT, VITEST, pytest)",
  "rule typescript/jest/no-test-env-branch","rule typescript/vitest/no-test-env-branch","rule typescript/node-test/no-test-env-branch","rule python/pytest/no-test-env-branch")
m("test runner config keeping hidden test problems failing","whether a changed test runner config still loads the no-network setup and keeps random order",
  "rule typescript/jest/setup-ratchet","rule typescript/vitest/setup-ratchet","rule typescript/bun/test-setup-ratchet")
m("tests pass","whether the project's tests pass when run by its test runner (whole run or the files a change touches)",
  "rule typescript/jest/run","rule typescript/vitest/run","rule typescript/playwright/run","rule typescript/bun/test","rule python/pytest/run")
m("confirmation before editing a tool config file","whether editing a tool or test-runner config file needs the user's confirmation",
  "policy typescript/jest/config-file","policy typescript/vitest/config-file","policy typescript/playwright/config-file","policy typescript/config-files","policy python/config-files")
m("fixed sleeps in tests","whether a test waits a fixed time instead of a condition",
  "rule python/pytest/no-sleep","rule typescript/no-test-sleep","rule typescript/playwright/no-wait-for-timeout")
m("tests let back onto the network","whether a test re-enables network access the no-network setup blocks",
  "rule python/pytest/no-socket-opt-out","rule typescript/no-network-opt-out")
m("protective test options switched off in commands","whether a test command switches off the plugins or options that make hidden test problems fail",
  "rule python/pytest/no-plugin-opt-out","rule typescript/no-test-setup-opt-out")
# ---- linters / checks ----
m("linter codes switched on for a pack","whether the code a pack scopes passes the linter or type-checker codes that pack switches on, reported as errors",
  "rule typescript/nextjs/biome","rule typescript/nextjs/react/biome","rule typescript/react/biome","rule typescript/solid/biome","rule typescript/svelte/biome","rule typescript/t3-env/biome","rule typescript/turbo/biome","rule typescript/vue/biome",
  "rule typescript/nextjs/oxlint","rule typescript/nextjs/react/oxlint","rule typescript/react/oxlint","rule typescript/t3-env/oxlint",
  "rule typescript/nextjs/eslint","rule typescript/testing-library/eslint","rule typescript/eslint/type-checked",
  "rule typescript/biome-checks","rule typescript/eslint-checks","rule typescript/oxlint-checks","rule typescript/tsc",
  "rule python/airflow/ruff","rule python/django/ruff","rule python/fastapi/ruff","rule python/flask/ruff","rule python/numpy/ruff","rule python/pytest/ruff","rule python/ruff","rule python/ty")
m("changed code passes the project's linter","whether the lines a change adds pass the project's linter (ruff, flake8, ESLint or oxlint)",
  "rule python/lint","rule python/flake8/lint","rule typescript/eslint/lint","rule typescript/oxlint/lint")
m("files formatted with the project's formatter","whether changed files are formatted as the project's formatter writes them",
  "rule python/format","rule python/black/format","rule python/isort/format","rule typescript/prettier/format","rule terraform/fmt")
m("project type-checks","whether the project passes its type checker (tsc, vue-tsc, ngc, astro check, ty, mypy)",
  "rule python/typecheck","rule python/mypy/typecheck","rule typescript/typecheck","rule typescript/vue/typecheck","rule typescript/angular/typecheck","rule typescript/astro/check")
m("tool config loosened","whether a change loosens a linter, type-checker or test config (rules lowered or removed, strict flags off)",
  "rule python/config-ratchet","rule typescript/config-ratchet","rule openapi/config-ratchet")
m("new suppression comments","whether a change adds comments or calls that silence a linter, type checker or scanner finding",
  "rule python/no-new-suppressions","rule typescript/no-new-suppressions","rule terraform/no-new-suppressions","rule kubernetes/no-lint-ignores","rule typescript/aws-cdk/nag-suppressions")
m("silently wrong code","whether code runs but computes something other than it says or hides an error, as linter and type-checker codes report it",
  "rule python/silent-errors","rule typescript/silent-errors")
m("file reads as its format","whether a JSON, TOML or YAML file parses with no syntax error or duplicate key",
  "rule json/valid","rule toml/valid","rule yaml/valid")
m("CI step forced to pass","whether a CI change switches a check off (continue-on-error, allow_failure, || true, manual)",
  "rule github-actions/ci-ratchet","rule gitlab-ci/ci-ratchet")
m("unpinned container image reference","whether a container image reference names no version tag or digest (latest or nothing)",
  "rule docker/compose/pinned-images","rule gitlab-ci/pinned-images","rule docker/pin-base-image","rule toolchain/devcontainer-pinned")
m("deletion protection removed","whether a change lowers the number of deletion protections (prevent_destroy, deletion_protection, protect: true)",
  "rule terraform/protection-ratchet","rule typescript/pulumi/protect-ratchet")
# ---- migrations / db ----
m("edits to applied migrations","whether a migration already on the default branch is modified or deleted",
  "rule python/django/applied-migrations","rule python/sqlalchemy/alembic/applied-migrations","rule sql/applied-migrations","rule typescript/drizzle/applied-migrations","rule typescript/prisma/applied-migrations")
m("migration present after a schema change","whether a model or schema change comes with its migration",
  "rule typescript/drizzle/migration-present","rule typescript/mikro-orm/migration-present","rule typescript/prisma/migration-present","rule typescript/typeorm/migration-present","rule python/sqlalchemy/alembic/check","rule python/django/makemigrations")
m("lint the newest migration","whether new migrations would break the running app during a deploy, as a migration linter reports it",
  "rule python/sqlalchemy/alembic/migration-lint","rule sql/migration-lint","rule typescript/drizzle/migration-lint","rule typescript/prisma/migration-lint","rule typescript/prisma/destructive-migration")
m("ORM query inside a loop","whether an ORM query is awaited or run once per item of a loop (N+1)",
  "rule python/sqlalchemy/no-query-in-loop","rule typescript/drizzle/no-query-in-loop","rule typescript/kysely/no-query-in-loop","rule typescript/mongoose/no-query-in-loop","rule typescript/prisma/no-query-in-loop","rule typescript/typeorm/no-query-in-loop")
m("write without where","whether a delete or update reaches the whole table for lack of a where",
  "rule typescript/drizzle/write-with-where","rule typescript/kysely/write-with-where","rule typescript/prisma/no-unscoped-bulk-write")
m("SQL built by interpolation","whether SQL text is built from a template, concatenation or formatted string holding values",
  "rule typescript/drizzle/no-sql-raw","rule typescript/kysely/no-sql-raw","rule typescript/prisma/no-raw-interpolation","rule typescript/typeorm/no-raw-query-interpolation","rule typescript/typeorm/no-qb-where-interpolation","rule python/sqlalchemy/no-text-fstring")
m("SQL text passed to execute()","which SQL text form a driver's execute() may receive (raw string, placeholder style)",
  "rule python/sqlalchemy/no-raw-execute","rule python/psycopg/placeholder-style")
m("record selected by a request id without its owner","whether a query selects a record by an id from the request without the owner in its condition",
  "rule typescript/drizzle/ownership-scope","rule typescript/prisma/ownership-scope")
m("money amounts as floats","whether a money value is stored or parsed as a binary float",
  "rule python/no-float-money","rule python/no-float-amount","rule typescript/drizzle/no-float-money","rule typescript/prisma/no-float-money","rule typescript/money-no-float")
m("foreign key without index","whether a foreign key column has no index (in a model or a revision)",
  "rule python/sqlalchemy/fk-index","rule python/sqlalchemy/alembic/fk-index")
m("schema push/update without migration (guard)","whether a command changes the database schema outside migrations and needs confirmation or is refused",
  "policy typescript/drizzle/no-push","policy typescript/drizzle/no-push-force","policy typescript/mikro-orm/schema-update","policy typescript/prisma/db-push","policy typescript/typeorm/schema-sync-guard","policy sql/atlas/versioned/no-schema-apply")
m("database wipe command","whether a command wipes a database or its schema and needs confirmation",
  "policy typescript/mikro-orm/schema-guard","policy typescript/prisma/no-reset","policy safety/datastore-reset")
m("migration revert command","whether a command reverts applied migrations against the database and needs confirmation",
  "policy typescript/typeorm/migration-revert","policy python/sqlalchemy/alembic/downgrade")
# ---- security ----
m("unescaped HTML sink","whether HTML built from a value is written unescaped into a page (innerHTML, dangerouslySetInnerHTML, v-html, {@html}, set:html, raw(), bypassSecurityTrust)",
  "rule typescript/no-html-sinks","rule typescript/react/no-dangerous-html","rule typescript/svelte/no-at-html","rule typescript/vue/no-v-html","rule typescript/astro/no-set-html","rule typescript/hono/no-raw-interpolation","rule python/django/no-template-unescape")
m("secret or personal value logged","whether a log call writes passwords, tokens, keys or personal data",
  "rule python/log-pii","rule typescript/log-pii")
m("hard-coded localhost url in application code","whether application code hard-codes a localhost URL",
  "rule python/no-localhost-in-src","rule typescript/no-localhost-in-src")
m("file path built from request input","whether a file path built from request input is used without confinement to its base folder",
  "rule python/path-traversal","rule typescript/node/path-traversal")
m("server-side request to a user-supplied url","whether a server-side request goes to a URL from the request without a host check",
  "rule python/ssrf-user-url","rule typescript/node/ssrf-user-url")
m("secret made with an insecure random","whether a token or secret comes from a predictable random generator",
  "rule python/insecure-random","rule typescript/no-insecure-random")
m("secret compared in non-constant time","whether a signature, digest, token or secret is compared with ==/=== instead of a constant-time compare",
  "rule python/hmac-compare","rule typescript/timing-safe-compare","rule python/fastapi/basic-auth-compare-digest")
m("permissive trust proxy","whether an HTTP framework trusts every X-Forwarded-For hop",
  "rule typescript/express/no-permissive-trust-proxy","rule typescript/fastify/no-permissive-trust-proxy","rule python/uvicorn/forwarded-allow-all")
m("JWT verification and algorithm pinning","whether a JWT is verified with a pinned algorithm list (no decode-only trust, no 'none', verification on)",
  "rule typescript/hono/jwt-alg","rule typescript/jsonwebtoken/verify-algorithms","rule typescript/jsonwebtoken/no-decode-trust","rule python/pyjwt/jwt-verify")
m("cookie security flags","whether a session or auth cookie is set with httpOnly, secure and sameSite",
  "rule typescript/nextjs/cookie-flags","rule typescript/express/session-cookie-flags","rule python/fastapi/set-cookie-flags")
m("CSRF protection switched off","whether a framework's CSRF or origin check is turned off",
  "rule typescript/apollo/csrf-prevention","rule typescript/better-auth/no-csrf-disable","rule typescript/svelte/kit/no-csrf-off","rule python/django/csrf-exempt","rule python/django/drf/no-csrf-exempt-session-auth")
m("internal errors exposed to clients","whether a GraphQL server sends stack traces or unmasked resolver errors to clients",
  "rule typescript/apollo/no-stacktrace","rule typescript/graphql-yoga/masked-errors")
m("client error raised with the framework's error type","whether a handler reports a client error with the framework's error type instead of a plain Error (becoming a 500)",
  "rule typescript/nestjs/http-exception","rule typescript/apollo/graphql-error","rule typescript/trpc/trpc-error")
m("CORS with credentials and every origin","whether CORS allows credentials together with the wildcard origin",
  "rule python/fastapi/cors-credentials-wildcard","rule typescript/cors-credentials-wildcard")
m("CORS allowing every origin","whether CORS allows every origin",
  "rule python/fastapi/cors-explicit-origins","rule python/django/cors-allow-all")
m("secret exposed as a public client variable","whether a secret-named variable is exposed through the framework's public (client-bundled) env prefix or config",
  "rule typescript/nextjs/no-public-secret-env","rule typescript/vite/no-public-secret-env","rule typescript/vite/no-public-secret-env-file","rule typescript/vue/nuxt/no-public-secret")
m("public endpoint authorization check","whether a public endpoint (route handler, Server Action, Astro action) checks the caller's session and right to act",
  "rule typescript/nextjs/route-handler-auth","rule typescript/nextjs/server-action-auth","rule typescript/astro/action-auth")
m("request input validated by a schema","whether a handler validates the client input it reads with a schema before use",
  "rule typescript/nextjs/route-handler-validate","rule typescript/nextjs/server-action-validate-input","rule typescript/astro/action-input-schema","rule typescript/elysia/body-schema","rule typescript/hono/validate-input","rule typescript/vue/nuxt/server-validate","rule typescript/trpc/input-validate","rule typescript/fastify/full-json-schema")
m("undeclared request fields accepted","whether a request schema or validation pipe lets fields it does not declare through",
  "rule typescript/zod/no-loose-request-schema","rule python/fastapi/input-extra-forbid","rule typescript/nestjs/validation-pipe-whitelist","rule typescript/nestjs/validation-pipe-forbid-non-whitelisted")
m("shell command built from values","whether a shell command line is built from values (exec of a template, Bun Shell raw, sh -c)",
  "rule typescript/node/no-shell-interpolation","rule typescript/bun/no-shell-raw")
m("blocking sync call in an async function","whether an async function calls a blocking sync API (fs *Sync, bcrypt *Sync)",
  "rule typescript/node/no-sync-fs-in-async","rule typescript/bcrypt/no-sync-hash-in-async")
m("module state shared across SSR requests","whether server code keeps per-request or mutable state at module level, shared between requests",
  "rule typescript/svelte/kit/no-shared-module-state","rule typescript/vue/nuxt/no-shared-module-state","rule typescript/svelte/kit/no-module-state-from-request")
m("unbounded retry","whether a retry loop or task retry gives up after a bounded number of attempts",
  "rule typescript/bounded-retry","rule python/celery/bounded-retries")
m("debug=True on an ASGI app","whether an ASGI app is built with debug=True outside tests",
  "rule python/fastapi/no-debug-true","rule python/litestar/no-debug-true")
m("Express 5 route path syntax","whether a route path uses syntax path-to-regexp 8 rejects (unnamed *, ?, +, parentheses)",
  "rule typescript/express/path-syntax-v5","rule typescript/nestjs/express-path-syntax")
m("task argument is an ORM instance","whether a Celery task is sent an ORM model instance instead of its id",
  "rule python/celery/no-model-args","rule python/celery/no-sqlalchemy-model-args")
m("serializer/schema Meta exposing every field","whether a serializer or schema Meta exposes every model field (__all__)",
  "rule python/django/drf/serializer-fields","rule python/django/ninja/schema-fields")
m("a package's deprecation warnings as pytest errors","whether pytest's filterwarnings turns a package's deprecation warnings into errors",
  "rule python/pytest/django-deprecations-error","rule python/pytest/drf-deprecations-error","rule python/pytest/pydantic-deprecations-error")
m("torch weights_only protection","whether torch.load runs with its weights_only protection off (missing before 2.6, False, or the env override)",
  "rule python/torch/load-weights-only","rule python/torch/no-unsafe-load","rule python/torch/no-unsafe-load-env")
m("thinking budget_tokens on a model that rejects it","whether a messages call sets thinking budget_tokens for a model that rejects it",
  "rule python/anthropic/no-budget-tokens","rule typescript/anthropic/no-budget-tokens")
m("redis KEYS call","whether code calls the Redis KEYS command",
  "rule python/redis/no-keys","rule typescript/redis/no-keys")
m("stub function bodies left behind","whether a change leaves a stub (not-implemented throw, empty body)",
  "rule python/no-stub","rule typescript/no-stub")
m("settings field missing from the .env template","whether an env/settings schema key is missing from the .env template",
  "rule python/env-example","rule typescript/env-example")
m("deprecation shim of a library","whether a library removes or renames a public name without a deprecation shim",
  "rule python/library/deprecation-shim","rule typescript/library/deprecation-shim")
m("non-deterministic call inside a workflow","whether a durable workflow calls something non-deterministic",
  "rule python/temporal/workflow-determinism","rule typescript/temporal/workflow-determinism")
# ---- managers / locks ----
m("lock in sync with the manifests","whether the package manager's lock matches the manifests, and the command that relocks it",
  "rule typescript/npm/lock-sync","rule typescript/bun/lock-sync","rule typescript/pnpm/lock-sync","rule typescript/yarn/lock-sync","rule python/uv/lock-sync")
m("release cooldown enforced by the package manager","whether the package manager's config holds the release-age cooldown",
  "rule typescript/npm/release-age","rule typescript/bun/release-age","rule typescript/pnpm/release-age","rule typescript/yarn/release-age","rule python/uv/exclude-newer")
m("release cooldown and lock setup of a package manager","the setup that writes a package manager's cooldown settings and creates its lock",
  "setup typescript/npm/setup","setup typescript/bun/setup","setup typescript/pnpm/setup","setup typescript/yarn/setup","setup python/uv/setup")
m("project environment made from the lock by the manager's sync","the setup that makes the project environment from the lock with the manager's sync",
  "setup typescript/npm/environment","setup typescript/pnpm/environment","setup typescript/yarn/environment","setup typescript/bun/environment","setup python/uv/environment","setup python/poetry/environment","setup python/pdm/environment","setup python/pipenv/environment")
m("lock files and lock command of a package manager","a package manager's lock files, manifest, lock command, rank and install/exec text (data locks.<manager>)",
  "data typescript/npm/locks","data typescript/bun/locks","data typescript/pnpm/locks","data typescript/yarn/locks","data python/uv/locks")
m("type checker proposed where none is declared","the setup that proposes a type checker (ty, mypy + django-stubs) to a project that declares none",
  "setup python/type-checker","setup python/django/type-checker")
m("testcontainers setup","the setup that adds Testcontainers to a language's tests",
  "setup docker/compose/python-testcontainers","setup docker/compose/typescript-testcontainers")
m("TypeORM CLI tool","the TypeORM CLI as a tool, one file per binary (typeorm, typeorm-ts-node-esm, typeorm-ts-node-commonjs)",
  "tool typescript/typeorm/typeorm","tool typescript/typeorm/typeorm-ts-node-esm","tool typescript/typeorm/typeorm-ts-node-commonjs")
m("command model of the TypeORM CLI","how Forge parses a TypeORM CLI command line, one file per binary",
  "command model typescript/typeorm/typeorm","command model typescript/typeorm/typeorm-ts-node-esm","command model typescript/typeorm/typeorm-ts-node-commonjs")
# ---- data / roles ----
m("line-comment syntax of a language","a language's line-comment syntax and files, for compare: {comments: true}",
  "data python/comments","data typescript/comments")
m("compose services data","the services a Compose file runs, keyed by image, and the service pack each stands for",
  "data docker/compose/compose-services","data testcontainers/compose-services")
m("config file formats","which config files are in which format (data config-formats)",
  "data code/config-formats","data typescript/npm/config-formats")
m("hook managers data","the git hook managers: their files, the block each gets, how each is seen installed",
  "data git/hook-managers","data pre-commit/hook-managers","data typescript/hook-managers")
m("test support blocks of a language","the ast-grep blocks that find a language's test functions and fixtures (data test-blocks)",
  "data python/pytest/test-blocks","data typescript/test-blocks")
m("helpers the agent reuses","the catalogue of exported helper functions, each in its directory's helper module",
  "catalogue python/helpers","catalogue typescript/helpers")
m("test files","which files are tests (whose deletion fails the check, which rules skip or target)",
  "role code/test-files","role typescript/js-test-files","role typescript/ts-tests","role python/pytest/python-test-files","role python/pytest/python-tests")
m("installed dependencies and environments","installed dependencies, virtual environments and other people's code: never part of a change",
  "role code/installed-dependencies","role code/vendored","role typescript/node-modules","role python/python-environments","role python/python-vendored","role python/python-venv")
m("directories holding no project source","directories that hold no project source (sources_any and vendored-path checks skip them)",
  "role code/non-sources","role python/python-non-sources")
m("tool caches","caches that test and lint runs rewrite, left out of the base tree",
  "role code/tool-caches","role typescript/js-tool-caches","role python/python-tool-caches")
m("packaging files at the root","packaging files at the root (manifest, locks, workspace configs): a change plans the hooks' rules again",
  "role code/packaging-files","role typescript/js-packaging-files","role python/python-packaging-files")
m("type environment files","the files a type checker resolves types from: a change restarts the type service",
  "role code/type-environment","role typescript/js-type-environment","role python/python-type-environment")
m("formatter configs at the root","formatter config files at the root",
  "role code/formatter-configs","role typescript/js-formatter-configs","role python/python-formatter-configs")
m("helper modules","helper modules of a directory and the directories below it",
  "role python/python-helpers","role typescript/ts-helpers")
m("generated sources","generated modules and clients: not the project's own sources",
  "role code/generated-sources","role python/python-generated","role typescript/prisma/generated-clients")
# ---- capabilities ----
m("uncovered code from a coverage report","the capability that finds the code no test executes from a coverage report",
  "capability dart/coverage-gaps","capability go/coverage-gaps","capability python/pytest/coverage-gaps")
m("migration of infrastructure code to Pulumi","the capability that moves deployed infrastructure (ARM/Bicep, CloudFormation, Terraform, CDK) to Pulumi until preview shows no change",
  "capability azure/bicep/pulumi-import","capability cloudformation/pulumi-import","capability terraform/pulumi-migration","capability typescript/aws-cdk/pulumi-migration")
m("query execution plan","the capability that reads how a database runs a query (EXPLAIN, explain())",
  "capability sql/query-plan","capability typescript/mongoose/query-plan")
m("checking a web page in a headless browser","the capability that checks what a web page shows and does by driving it in a headless browser",
  "capability typescript/playwright/browser-check","capability typescript/puppeteer/puppeteer-drive")
# ---- policies ----
m("force push","whether a push rewrites remote history (--force, --force-with-lease) and needs confirmation",
  "policy safety/git-force-push","policy safety/git-force-with-lease")
m("lock file written by hand","whether a lock file is edited by hand or rewritten through Bash instead of by its package manager",
  "policy safety/lockfile-hand-edit","policy safety/lockfile-bash-write")
m("secret files read by Claude","whether Claude reads, edits or copies a secret file (Read/Edit or Bash)",
  "policy safety/secret-files","policy safety/secret-read-bash")
m("destructive IaC commands ask","whether an infrastructure-as-code command deploys unreviewed or destroys resources and needs confirmation",
  "policy safety/terraform-destroy","policy safety/pulumi-destructive","policy safety/cdk-destructive")
m("secret written in a file","whether a file the change touches holds a secret (API key, token, private key) a scanner recognises",
  "rule typescript/biome-secrets","rule secrets/gitleaks")
m("new dependency exists on its registry","whether each dependency a manifest gains exists on its registry and is past the release cooldown",
  "rule supply-chain/new-npm-dep-exists","rule supply-chain/new-pypi-dep-exists")
m("install-script approvals added","whether a change approves dependency install or build scripts (trustedDependencies, allowScripts, allowBuilds, enableScripts)",
  "rule typescript/bun/trusted-deps","rule typescript/npm/allow-scripts","rule typescript/pnpm/allow-builds","rule typescript/yarn/scripts-ratchet")
m("migration without a reverse","whether a (data) migration has no working reverse/downgrade",
  "rule python/django/migration-reversible","rule python/sqlalchemy/alembic/data-migration-downgrade")
m("migration importing app models","whether a migration imports the application's current models",
  "rule python/django/migration-imports-models","rule python/sqlalchemy/alembic/no-app-model-imports")
m("schema created by the ORM outside migrations","whether application code creates the schema from the models (create_all, generate_schemas) outside tests",
  "rule python/sqlalchemy/alembic/no-create-all","rule python/tortoise/no-generate-schemas")
m("client created per request","whether a network client is created inside a request handler instead of shared",
  "rule python/redis/client-per-request","rule python/fastapi/shared-http-client")
m("blocking sync call in an async function",D["blocking sync call in an async function"],
  "rule typescript/node/no-sync-fs-in-async","rule typescript/bcrypt/no-sync-hash-in-async","rule python/django/async-orm","rule python/piccolo/no-run-sync-in-async")
m("installs bypassing the project's package manager","whether an install command bypasses the project's package manager",
  "policy typescript/no-other-pm","policy python/pip-install")
m("generated files edited by hand","whether a change edits a file a generator writes (route tree, generated client, migration journal)",
  "policy typescript/tanstack-router/no-generated-edits","rule typescript/openapi/no-generated-edits","policy typescript/drizzle/meta-files")
m("generated output up to date with its source","whether generated code (client, types, wrangler types) matches the source it is generated from",
  "rule typescript/openapi/regenerate","rule typescript/graphql-codegen/up-to-date","rule typescript/cloudflare-workers/env-types-generated")
m("lock files","the lock files of every ecosystem, listed by role, policies, rules and data","role code/lockfiles")
m("secret dotenv files","which dotenv files hold secrets (.env, .env.*), as the env-files role and the secret policies list them","role code/env-files")
m("dotenv templates","dotenv templates (.env.example, …)","role code/env-template")
m("credential files","credential containers (keystores, private keys, auth files)","role secrets/credential-files")
m("Docker Compose files","the Compose file names (compose.yaml, docker-compose.yml, …)","role docker/compose/compose")
m("Helm chart files","the files of a Helm chart","role kubernetes/helm/helm-charts")
m("Helm templates","a Helm chart's templates, Kubernetes manifests only once rendered","role kubernetes/helm/helm-templates")
m("documentation files","documentation and prose files","role docs/docs")
m("prose files are not code","prose files that grep targets never look at","role docs/prose")
m("languages and files Serena serves","the languages Serena serves and their files","role code/serena-code")
m("Django settings files","the Django settings modules","role python/django/django-settings")
m("Alembic migrations and env.py location","where alembic's revisions and env.py are (script_location, version_locations)","role python/sqlalchemy/alembic/alembic-migrations")
m("Prisma schema and migrations location","where the Prisma schema and migrations are (package.json prisma.schema, config)","role typescript/prisma/prisma-migrations","role typescript/prisma/prisma-migration-sql")
m("logical records of a Dockerfile","a Dockerfile's logical records (continuations joined, comments dropped, stages)","data docker/dockerfile")
m("AI model ids and their capabilities","the AI model ids, their retirement and what each rejects","data ai-models/models")
m("tflint ruleset tools","the tflint ruleset plugins as tools and the data that enables them","data terraform/tflint","tool terraform/tflint-ruleset-aws","tool terraform/tflint-ruleset-azurerm","tool terraform/tflint-ruleset-google")
m("Terraform and OpenTofu tool contract","what terraform and its tofu substitute declare (ops, readers, files)","tool terraform/terraform","tool terraform/tofu")
m("TypeScript compiler tool per TypeScript generation","the TypeScript compiler as tools per generation (tsc, typescript, typescript-native)","tool typescript/tsc","tool typescript/typescript","tool typescript/typescript-native")
