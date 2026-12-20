# ---------- conditions ----------
c("whether the project uses ruff",
 "none (copied any-blocks)",
 "a fact python.linter (or a pack python/ruff) in packs/python",
 [Y+"rules/lint.yaml:6-11", Y+"rules/no-ruff-overlap.yaml:9-14", Y+"tools/ruff.yaml:303", Y+"setups/ruff-config/setup.yaml:9", Y+"rules/format.yaml:3"],
 ["ruff declared only in .pre-commit-config.yaml: lint/no-ruff-overlap active, ruff not exposed on the agent's PATH (expose.when lacks dep and pre-commit branches)"],
 "Fact; CI check for repeated `any:` blocks")

c("whether the project type-checks with ty / declares a type checker",
 "none",
 "a fact python.type-checker",
 [Y+"rules/ty.yaml:4", Y+"rules/typecheck.yaml:6-8", Y+"setups/type-checker/setup.yaml:7-14", Y+"django/setups/type-checker/setup.yaml:6-13", Y+"tools/ty.yaml:90"],
 ["ty declared only as a dependency: rules ty/typecheck active, ty not exposed (expose.when lacks the dep branch)"],
 "Fact")

c("project tool taking over from Forge's default Python tool (format, lint, typecheck)",
 "none (three mechanisms: replaces:, when: not packs, inline isort detection)",
 "the `replaces:` mechanism (forge-model Decisions) used by every project tool pack",
 [Y+"isort/pack.yaml:5-10", Y+"rules/lint.yaml:12-18", Y+"rules/format.yaml:3", Y+"black/rules/format.yaml:1", Y+"flake8/rules/lint.yaml:3", Y+"mypy/rules/typecheck.yaml:3", Y+"data/condor.yaml:18"],
 ["setup.cfg [isort] and no ruff config: python/isort active and python/lint (ruff check) also runs (lint.yaml's inline copy knows only tool.isort/.isort.cfg/dep isort)",
  "[tool.yapf] project: python/format active (steps aside only for black), every ruff-unformatted file is a finding",
  "project with .flake8 adding an unused import: flake8 F401 and condor's unused-import both report (condor left_to names only python/lint)"],
 "One mechanism (replaces:) checked by pack validate; condor left_to follows replaces")

c("whether the project declares sqlalchemy[asyncio]",
 "packs/python/sqlalchemy/asyncio/pack.yaml:8 (content regex)",
 "a dependency-extras fact from the ecosystem dependency sources",
 [Y+"sqlalchemy/asyncio/pack.yaml:8", Y+"sqlalchemy/rules/asyncio-extra.yaml:9"],
 ["setup.cfg install_requires = sqlalchemy[asyncio]>=2.1 and app/db.py imports sqlalchemy.ext.asyncio: the pack sees the extra, the rule's shell (pyproject/requirements only) reports it missing"],
 "Extras in ProjectFacts dependencies (engine, say first)")

c("whether pytest-testmon is used",
 "packs/python/pytest/rules/run.yaml:9 (shell grep)",
 "a dep condition on the enforcement (04.76 when)",
 [Y+"pytest/rules/run.yaml:9", Y+"pytest/tools/pytest.yaml:13"],
 ["pyproject.toml containing `# dropped pytest-testmon` and no plugin: every files-mode run is `pytest -q --testmon`, a usage error, test check skipped; declared only in poetry.lock: missed"],
 "Enforcement `when: dep pytest-testmon`")

c("items gated on one dependency version range",
 "none (repeated on each item)",
 "a version child pack or a group `when` (forge-model Activation)",
 [T+"prisma/pack.yaml:13,18,23,28", T+"prisma/rules/client-generator.yaml:9", Y+"sqlalchemy/rules/mapped-column.yaml:3", Y+"sqlalchemy/rules/no-declarative-base.yaml:3", Y+"sqlalchemy/rules/no-lazy-dynamic.yaml:3", Y+"sqlalchemy/rules/no-query-api.yaml:3", Y+"sqlalchemy/rules/async-expire-on-commit.yaml:3",
  T+"nextjs/rules/no-request-apis-in-use-cache.yaml:2", T+"nextjs/rules/parallel-route-default.yaml:2", T+"nextjs/rules/proxy-exports.yaml:2", T+"nextjs/rules/update-tag-actions-only.yaml:10,52"],
 ["prisma >=7 <8 x7, react >=19 x11, tailwind >=4 x7, zod >=4 x7, sqlalchemy >=2.0.0 x5, next >=16.0.0 per rule; update-tag-actions-only writes '>=16' and deps '16' while siblings write '>=16.0.0'/16.0.0"],
 "Version child packs (nextjs/cache-components shows the mechanism)")

c("migration-only pack activation (pack when = migration when)",
 "none",
 "the pack's when; a migration inherits it (or one dependency-replacement table)",
 [Y+"adal/pack.yaml:4", Y+"appdirs/pack.yaml:4", Y+"pycrypto/pack.yaml:8", Y+"pyopenssl/pack.yaml", Y+"pypdf2/pack.yaml:8", Y+"pyppeteer/pack.yaml:8", Y+"raven/pack.yaml:8", Y+"sklearn-package/pack.yaml:8", Y+"slackclient/pack.yaml:8", Y+"tensorflow-addons/pack.yaml", Y+"ujson/pack.yaml",
  T+"node-sass/pack.yaml:3,9", T+"next-auth/pack.yaml:3,9", T+"faker/pack.yaml", T+"emotion/pack.yaml", T+"mui/pack.yaml", T+"google-genai/pack.yaml"],
 ["21 python and 6 typescript packs restate their when on their only migration; identical today"],
 "Pack validate warns on migration when == pack when; or a replacement table")

c("dead package described as migration and TID251 rule",
 "none",
 "the migration (pack data); the rule references it by id",
 [Y+"pypdf2/rules/no-pypdf2-import.yaml:1", Y+"pycrypto/rules/no-pycrypto-import.yaml:1", Y+"orjson/rules/no-orjson-import.yaml:1", Y+"orjson/pack.yaml:5", T+"faker/rules/no-faker-import.yaml"],
 ["descriptions hand-write `claude-forge use migrate-<name>`; renaming the migration leaves dead advice (orjson's names migrate-meteorjson)"],
 "Placeholder `{migration:<name>}` checked at load")

c("service pack (code talks to service X)",
 "none (one pack per service per language, template text)",
 "one table module -> client packages per ecosystem (compose-services data), packs derived or referenced",
 [T+"cassandra/pack.yaml", T+"clickhouse/pack.yaml", T+"elasticsearch/pack.yaml", T+"kafka/pack.yaml", T+"localstack/pack.yaml", T+"mariadb/pack.yaml:5", T+"memcached/pack.yaml", T+"minio/pack.yaml", T+"mongodb/pack.yaml", T+"mssql/pack.yaml", T+"mysql/pack.yaml:5", T+"nats/pack.yaml", T+"neo4j/pack.yaml", T+"opensearch/pack.yaml", T+"postgres/pack.yaml", T+"rabbitmq/pack.yaml", T+"redis/pack.yaml",
  Y+"cassandra/pack.yaml:1", Y+"clickhouse/pack.yaml", Y+"elasticsearch/pack.yaml", Y+"kafka/pack.yaml", Y+"localstack/pack.yaml", Y+"mariadb/pack.yaml:5", Y+"mysql/pack.yaml:5", Y+"postgres/pack.yaml", Y+"rabbitmq/pack.yaml", Y+"redis/pack.yaml", P+"testcontainers/data/compose-services.yaml:26"],
 ["package.json with only mysql2: typescript/mariadb and typescript/mysql both active (mariadb lists mysql, mysql2); python: pymysql activates both mysql and mariadb, so both Testcontainers modules count",
  "compose-services binds packs by text template service_pack: \"python/{module}\""],
 "Table-driven service activation; pack ids never built from strings")

c("client packages of tests that connect to this machine",
 "none (pytest setup `local` list copies service packs)",
 "the service packs' dependency lists (or the service table above)",
 [Y+"pytest/setups/setup/setup.yaml:67", Y+"postgres/pack.yaml:5", Y+"rabbitmq/pack.yaml:5", Y+"redis/pack.yaml:3"],
 ["project with pytest + pg8000 talking to local PostgreSQL in tests: pytest setup writes --disable-socket without --allow-hosts (setup local list lacks pg8000, postgres pack has it); rabbitmq pack has aiormq, setup does not; setup has psycopg-binary, postgres pack does not"],
 "Setup condition `packs: {kind: local-service}`")

# ---------- rule logic copies ----------
c("what a TS/JS name refers to (import alias resolution)",
 "engine `where: {V: {declared: {package, name}}}` (forge-check ast-grep + type service)",
 "the engine's where: declared",
 [T+"aws-cdk/rules/nag-suppressions.yaml", T+"aws-lambda/rules/no-callback-handler.yaml", T+"aws-s3/rules/no-public-acl.yaml", T+"bcrypt/rules/no-sync-hash-in-async.yaml", T+"better-auth/rules/no-csrf-disable.yaml", T+"better-auth/rules/trusted-origins.yaml", T+"bun/rules/no-mock-increase.yaml", T+"drizzle/rules/no-sql-raw.yaml", T+"effect/rules/no-run-inside-gen.yaml", T+"effect/rules/no-throw-in-gen.yaml", T+"express/rules/session-cookie-flags.yaml", T+"fastify/rules/no-permissive-trust-proxy.yaml", T+"fastify/rules/plugin-style.yaml", T+"graphql-yoga/rules/masked-errors.yaml", T+"hono/rules/no-raw-interpolation.yaml", T+"jsonwebtoken/rules/no-decode-trust.yaml", T+"jsonwebtoken/rules/verify-algorithms.yaml", T+"mikro-orm/rules/no-global-context.yaml", T+"nestjs/rules/dto-is-class.yaml", T+"nestjs/rules/dto-not-type-import.yaml", T+"nestjs/rules/http-exception.yaml:30", T+"nestjs/rules/validate-nested-type.yaml:22,42", T+"nextjs/rules/update-tag-actions-only.yaml"],
 ["`import * as nest from '@nestjs/common'; @nest.Controller()`: missed by every hand-rolled alias block, caught by declared:"],
 "Pack validate warns on the import_specifier/alias idiom; rewrite to where: declared")

c("what a Python name refers to",
 "engine where: declared/type",
 "the engine's where:",
 [Y+"typer/rules/annotated-params.yaml:15", Y+"rules/no-swallowed-cancel.yaml:10", Y+"pydantic/settings/rules/no-scattered-getenv.yaml:12", Y+"pytest/rules/no-mock-increase.yaml:11", Y+"pyjwt/rules/jwt-verify.yaml", Y+"structlog/rules/typed-logger.yaml"],
 ["`import typer as t; def f(port: int = t.Option(8000))`: no annotated-params finding", "`import asyncio as aio ... except aio.CancelledError: pass`: no no-swallowed-cancel finding"],
 "Same")

c("'use client' directive of a file",
 "none (per-rule test)",
 "one shared ast-grep util (engine: pack-level utils) or a role/fact `client-component`",
 [T+"nextjs/react/rules/client-hooks.yaml:16", T+"nextjs/react/rules/client-env-public-only.yaml:12", T+"nextjs/react/rules/no-server-in-client.yaml:10", T+"nextjs/react/rules/no-ssr-false-in-server.yaml:16", T+"nextjs/rules/error-boundary-client.yaml:11", T+"nextjs/rules/dal-server-only.yaml"],
 ["app/page.tsx: `import { useState } from \"react\";\\n'use client';` (directive after an import: Next.js treats it as a Server Component): client-hooks (no nthChild: 1, no ;?$) treats it as a client file and stays silent; every sibling requires the first statement"],
 "Pack-level ast-grep utils (engine change, say first)")

c("Server Action detection",
 "none (5 copies of utils)",
 "one shared util in packs/typescript/nextjs",
 [T+"nextjs/rules/server-action-auth.yaml:14-21", T+"nextjs/rules/mutation-revalidates.yaml:28-30", T+"nextjs/rules/rate-limit-sensitive-actions.yaml:26-32", T+"nextjs/rules/server-action-return-dto.yaml:38,49", T+"nextjs/rules/server-action-validate-input.yaml:24"],
 ["rate-limit-sensitive-actions lacks the exported async arrow branch; return-dto's inline-action branch drops the function-kind restriction (no wrong result today per reader; a fix to one copy does not reach the others)"],
 "Pack-level utils")

c("call that checks authentication",
 "none",
 "one util/data list in packs/typescript/nextjs",
 [T+"nextjs/rules/route-handler-auth.yaml:22-27", T+"nextjs/rules/server-action-auth.yaml:29-32"],
 ["route handler calling requireApiKey() passes route-handler-auth (accepts ...Key suffixes); a Server Action calling it is reported by server-action-auth; login/logout accepted only in server-action-auth"],
 "Pack-level utils")

c("call that validates input against a schema",
 "none",
 "one util",
 [T+"nextjs/rules/route-handler-validate.yaml:23-26", T+"nextjs/rules/server-action-validate-input.yaml:36-39"],
 ["yup `schema.isValid(await request.json())` in a route handler is reported (no isValid), in a Server Action it is not"],
 "Pack-level utils")

c("value read from the URL (Next.js)",
 "none",
 "one util",
 [T+"nextjs/rules/open-redirect.yaml:47-51", T+"nextjs/rules/no-search-params-authz.yaml:30-36"],
 ["`const { next } = request.nextUrl.searchParams` style: a request read for no-search-params-authz (5 branches), not for open-redirect (3 branches: no .searchParams member, no useSearchParams())"],
 "Pack-level utils")

c("request input of a Node handler",
 "none",
 "one util in packs/typescript/node",
 [T+"node/rules/path-traversal.yaml:7-11", T+"node/rules/ssrf-user-url.yaml:7-12"],
 ["`const { name } = await request.json(); readFile(path.join(base, name))`: not reported by path-traversal (no await req.json()/formData() branch), ssrf has it"],
 "Pack-level utils")

c("request input of a Python web handler",
 "none",
 "one data list/util in packs/python",
 [Y+"rules/path-traversal.yaml:62", Y+"rules/ssrf-user-url.yaml:20", Y+"rules/ssrf-user-url.yaml:32"],
 ["`name = request.json[\"file\"]; open(os.path.join(BASE, name))` in a Flask route: no path-traversal finding (args|form|values|GET|POST|query_params|path_params|files)",
  "within ssrf-user-url itself: line 20 lacks get_json, line 32 has it (verified)"],
 "Pack-level utils")

c("route handler decorators (Python web frameworks)",
 "none",
 "one data list",
 [Y+"rules/path-traversal.yaml:36,52", Y+"rules/ssrf-user-url.yaml:43", Y+"redis/rules/client-per-request.yaml:19", Y+"rules/boolean-trap.yaml:37"],
 ["FastAPI `@app.websocket(\"/ws/{name}\")` opening os.path.join(BASE, name): no path-traversal finding (get|post|put|patch|delete|route|api_route), ssrf counts websocket; client-per-request also has head/options (verified)"],
 "Pack-level utils/data")

c("names that denote a secret",
 "none (8+ lists)",
 "one data list (packs/code/data/secret-names.yaml) used by regex templates",
 [Y+"pydantic/rules/settings-secret-str.yaml:9", Y+"pydantic/rules/settings-no-secret-default.yaml:18", Y+"rules/insecure-random.yaml:18-19", Y+"rules/log-pii.yaml:18,23",
  T+"vite/rules/no-public-secret-env.yaml:8", T+"vite/rules/no-public-secret-env-file.yaml:5", T+"vite/pack.yaml:6", T+"vue/nuxt/rules/no-public-secret.yaml:8", T+"vue/nuxt/pack.yaml:8", T+"nextjs/rules/no-public-secret-env.yaml:8", T+"nextjs/pack.yaml:30", T+"astro/rules/no-secret-in-client-script.yaml:5", T+"astro/rules/use-astro-env.yaml:10", T+"nextjs/react/rules/client-env-public-only.yaml"],
 ["BaseSettings field `db_pwd: str`: no settings-secret-str finding (lacks pwd), settings-no-secret-default treats it as secret (verified)",
  "within log-pii: line 18 has pwd and auth_header, line 23 does not (verified)",
  "VITE_OPENAI_API_KEY=sk-... or import.meta.env.VITE_GITHUB_TOKEN: vite (SECRET|PRIVATE|PASSWORD|SERVICE_ROLE|DATABASE_URL) silent; nuxt reports openaiApiKey"],
 "Data-driven name list with a `{data:secret-names}` regex placeholder (engine change, say first)")

c("names of money amounts",
 "none",
 "one data list",
 [T+"prisma/rules/no-float-money.yaml:1", T+"rules/money-no-float.yaml:1", Y+"rules/no-float-money.yaml:10", Y+"rules/no-float-amount.yaml:13"],
 ["`const balance = parseFloat(input.balance)`: not reported by money-no-float (no balance), a balance Float field in schema.prisma is reported",
  "python no-float-money / no-float-amount: identical type/Column/inside chain, only the name regex differs"],
 "Data list")

c("tautological assertion in a test",
 "none (per runner)",
 "one rule per assertion style shared across runners (pack-level utils) or one rule scoped to all test roles",
 [T+"vitest/rules/no-tautological-expect.yaml:14", T+"playwright/rules/no-tautological-expect.yaml:14", T+"jest/rules/no-tautological-expect.yaml", T+"bun/rules/no-tautological-expect.yaml", T+"node-test/rules/no-tautological-assert.yaml"],
 ["Vitest `expect.soft(true).toBe(true)`: not reported (vitest regex ^expect$), the same line in a Playwright test is (^expect(\\.soft)?$) (verified)"],
 "Shared utils")

c("test-integrity rule set per JS test runner",
 "none (7 rules x bun/jest/node-test, 4 x vitest/playwright)",
 "one rule set parameterised by runner (pack-level utils + runner fact/role)",
 [T+"bun/rules/no-conditional-expect.yaml", T+"jest/rules/no-conditional-expect.yaml", T+"node-test/rules/no-conditional-assert.yaml", T+"vitest/rules/no-conditional-expect.yaml", T+"playwright/rules/no-conditional-expect.yaml",
  T+"bun/rules/no-exit-zero.yaml", T+"jest/rules/no-exit-zero.yaml", T+"node-test/rules/no-exit-zero.yaml", T+"vitest/rules/no-exit-zero.yaml",
  T+"bun/rules/no-fewer-expects.yaml", T+"jest/rules/no-fewer-expects.yaml:8", T+"node-test/rules/no-fewer-asserts.yaml:9", T+"vitest/rules/no-fewer-expects.yaml", T+"playwright/rules/no-fewer-expects.yaml",
  T+"bun/rules/no-mock-increase.yaml", T+"jest/rules/no-mock-increase.yaml", T+"node-test/rules/no-mock-increase.yaml",
  T+"bun/rules/no-new-skip.yaml", T+"jest/rules/no-new-skip.yaml", T+"node-test/rules/no-new-skip.yaml:7", T+"vitest/rules/no-new-skip.yaml:16", T+"playwright/rules/no-new-skip.yaml",
  T+"bun/rules/no-matcher-override.yaml:17", T+"jest/rules/no-matcher-override.yaml:17", T+"jest/rules/no-test-env-branch.yaml", T+"node-test/rules/no-test-env-branch.yaml", T+"vitest/rules/no-test-env-branch.yaml",
  T+"bun/rules/test-setup-ratchet.yaml", T+"jest/rules/setup-ratchet.yaml", T+"vitest/policies/config-file.yaml", T+"playwright/policies/config-file.yaml"],
 ["runner ownership decided per rule: jest by a negative import list (not vitest|bun:test|node:test), bun/node-test by a positive import; `const { test } = require('bun:test')` in a jest project is judged by jest rules and no bun rule",
  "60-name matcher regex written 3 times in each of bun/jest no-matcher-override (6 copies)",
  "node-test repeats its 'imports node:test' inside-block 6 times"],
 "A role per runner's files (by import) and shared utils; CI check for identical rule bodies across packs")

c("focused tests (.only)",
 "two rules",
 "typescript/no-focused-tests",
 [T+"rules/no-focused-tests.yaml:1", T+"vitest/rules/no-new-skip.yaml:16"],
 ["describe.only in a Vitest test: reported twice, by two rules with two hints"],
 "Remove $X.only from vitest/no-new-skip")

c("SQL built by interpolation (tainted SQL argument)",
 "none",
 "one shared util",
 [T+"drizzle/rules/no-sql-raw.yaml:19-37", T+"hono/rules/no-raw-interpolation.yaml:22-39", T+"kysely/rules/no-sql-raw.yaml:10-27", T+"typeorm/rules/no-raw-query-interpolation.yaml:1", T+"typeorm/rules/no-qb-where-interpolation.yaml:1", T+"prisma/rules/no-raw-interpolation.yaml:1"],
 ["drizzle's match case 1 has no drizzle import (flags any sql.raw), kysely's checks the declared type: a project's own `sql.raw(x + y)` helper with no drizzle is reported by drizzle"],
 "Shared utils")

c("ORM query inside a loop",
 "none",
 "one shared util",
 [T+"drizzle/rules/no-query-in-loop.yaml:7-13", T+"kysely/rules/no-query-in-loop.yaml:7", T+"mongoose/rules/no-query-in-loop.yaml:7", T+"prisma/rules/no-query-in-loop.yaml:1", T+"typeorm/rules/no-query-in-loop.yaml:1"],
 ["identical loop-ancestor blocks today; `for await` or Promise.all(map) fixed in one rule only"],
 "Shared utils")

c("write without where",
 "none", "one util",
 [T+"drizzle/rules/write-with-where.yaml", T+"kysely/rules/write-with-where.yaml"],
 ["chain-without-where block copied; identical today"], "Shared utils")

c("migration present after a schema change",
 "none (per ORM, shell)",
 "one rule/function over the ORM's schema and migrations roles",
 [T+"drizzle/rules/migration-present.yaml", T+"mikro-orm/rules/migration-present.yaml", T+"prisma/rules/migration-present.yaml", T+"typeorm/rules/migration-present.yaml"],
 ["prisma hard-codes prisma/migrations and schema.prisma (see Prisma location); typeorm picks one of 3 binaries in shell; drizzle uses enforce: files, others run"],
 "Engine function migration-present with roles (say first)")

c("lint the newest migration",
 "none (shell one-liner per pack)",
 "an engine selection 'the change's migration files' (files mode) or role order",
 [P+"sql/rules/migration-lint.yaml:11", T+"prisma/rules/migration-lint.yaml:7", T+"drizzle/rules/migration-lint.yaml:11"],
 ["change adding V2__rename.sql and V3__add.sql (Flyway): whole run lints V3 only; V10 sorts before V2 under LC_ALL=C so 'newest' is wrong; prisma uses git ls-files, sql/drizzle {role:}"],
 "files mode over changed files")

c("schema push/update without migration (guard)",
 "none", "one policy template",
 [T+"drizzle/policies/no-push.yaml", T+"drizzle/policies/no-push-force.yaml", T+"mikro-orm/policies/schema-update.yaml", T+"mikro-orm/policies/schema-guard.yaml"],
 ["same shape, per tool; no behaviour difference found"], "None needed beyond a shared description; keep per tool")

c("TypeORM DataSource/TypeOrmModule options matcher",
 "none", "one shared util",
 [T+"typeorm/rules/no-synchronize.yaml:10", T+"typeorm/rules/synchronize-expression.yaml:11"],
 ["38-line structure identical except the value predicate; forRootAsync with useClass fixed in one only"], "Shared utils")

c("Effect.gen body", "none", "one shared util",
 [T+"effect/rules/no-run-inside-gen.yaml:8-37", T+"effect/rules/no-throw-in-gen.yaml:7-36"], ["identical 30-line block"], "Shared utils")

c("ValidationPipe option rule", "none", "one rule with a table of keys",
 [T+"nestjs/rules/validation-pipe-whitelist.yaml:4", T+"nestjs/rules/validation-pipe-forbid-non-whitelisted.yaml:4"],
 ["identical except key and severity; both test deps mix @nestjs/common 11.2.7 with @nestjs/core 12.6.3"], "Shared utils")

c("Express 5 route path syntax", "none", "one util",
 [T+"express/rules/path-syntax-v5.yaml", T+"nestjs/rules/express-path-syntax.yaml:35"], ["nestjs copy's test deps mix @nestjs/common 11.2.8, platform-express 11.0.0, core 12.6.3, which same-major.yaml calls a runtime failure"], "Shared utils")

c("permissive trust proxy", "none", "per framework (different APIs)",
 [T+"express/rules/no-permissive-trust-proxy.yaml", T+"fastify/rules/no-permissive-trust-proxy.yaml"], ["different call shapes; fastify resolves imports by hand, express not"], "where: declared")

c("JWT algorithm pinning", "none", "per library",
 [T+"hono/rules/jwt-alg.yaml", T+"jsonwebtoken/rules/verify-algorithms.yaml"], ["hono uses where: declared, jsonwebtoken a hand-rolled alias block"], "where: declared")

c("cookie store detection", "none", "one util",
 [T+"nextjs/rules/cookie-flags.yaml", T+"nextjs/rules/cookies-set-in-render.yaml", T+"express/rules/session-cookie-flags.yaml"], ["same cookies().set detection written per rule"], "Shared utils")

c("import of a banned module (TS)", "none", "a `banned-imports` enforcement or table",
 [T+"apollo/rules/no-legacy-server-imports.yaml", T+"express/rules/no-async-errors.yaml", T+"express/rules/no-async-handler.yaml", T+"faker/rules/no-faker-import.yaml", T+"nextjs/rules/no-next-router.yaml", T+"nextjs/rules/no-next-head-in-app.yaml", T+"mcp/rules/no-new-v1-sdk.yaml", T+"langchain/rules/no-legacy-chains.yaml"],
 ["mcp/no-new-v1-sdk enforces with keys (package.json), the rest with ast-grep import matching"], "Table enforcement")

c("banned Python API through ruff TID251", "none (13 files)", "a banned-names data table or a banned-api enforcement kind",
 [Y+"rules/banned-api.yaml:13", Y+"airflow/rules/airflow3.yaml", Y+"attrs/rules/banned-api.yaml:1", Y+"langchain/rules/banned-api.yaml", Y+"llamaindex/rules/banned-api.yaml", Y+"orjson/rules/no-orjson-import.yaml:5", Y+"pandera/rules/banned-api.yaml:15-36", Y+"prefect/rules/no-removed-v2-api.yaml", Y+"pycrypto/rules/no-pycrypto-import.yaml", Y+"pydantic/rules/banned-api.yaml:5", Y+"pydantic/settings/rules/banned-api.yaml:5", Y+"pypdf2/rules/no-pypdf2-import.yaml", Y+"redis/rules/banned-api.yaml:5", Y+"sentry/rules/no-deprecated-scope-api.yaml", Y+"sentry/rules/no-removed-v3-api.yaml", Y+"websockets/rules/banned-api.yaml:5"],
 ["identical 8-line block; sentry v2/v3 banned names overlap (a name banned by both reports twice)"], "Table")

c("linter codes switched on for a pack (rule template)", "none", "a pack-level `codes:` declaration per linter",
 [T+"eslint/rules/type-checked.yaml:6", T+"nextjs/rules/biome.yaml:1", T+"nextjs/rules/eslint.yaml:1", T+"nextjs/rules/oxlint.yaml:1", T+"nextjs/react/rules/biome.yaml", T+"nextjs/react/rules/oxlint.yaml", T+"react/rules/biome.yaml", T+"react/rules/oxlint.yaml:9", T+"t3-env/rules/biome.yaml:8", T+"t3-env/rules/oxlint.yaml:4", T+"solid/rules/biome.yaml", T+"svelte/rules/biome.yaml", T+"turbo/rules/biome.yaml", T+"vue/rules/biome.yaml", T+"rules/biome-checks.yaml", T+"rules/eslint-checks.yaml", T+"rules/oxlint-checks.yaml:9", T+"rules/silent-errors.yaml:5",
  Y+"airflow/rules/ruff.yaml:1", Y+"django/rules/ruff.yaml:1", Y+"fastapi/rules/ruff.yaml:1", Y+"flask/rules/ruff.yaml:1", Y+"numpy/rules/ruff.yaml:1"],
 ["oxlint settings.plugins list restated per rule: one rule adding 'import' changes the merged oxlint config depending on which rules are on",
  "silent-errors puts biome+eslint+oxlint in one rule (one accept covers three), react/t3-env split per linter (one accept covers one)",
  "eslint/type-checked passes options but has no tests (04.82 exempts only setting-free tool enforcements)"],
 "Engine merges plugin lists; one layout")

c("HTML sink rule", "none", "per framework",
 [T+"rules/no-html-sinks.yaml", T+"react/rules/no-dangerous-html.yaml:9", T+"svelte/rules/no-at-html.yaml", T+"vue/rules/no-v-html.yaml"], ["oxlint plugins block repeated in react's"], "Keep per framework")

c("project type-checks", "two rules", "typescript/typecheck and vue/typecheck (different tools)",
 [T+"rules/typecheck.yaml", T+"vue/rules/typecheck.yaml"], ["tsc vs vue-tsc: legit; a Vue project runs both"], "Vue pack replaces typescript/typecheck")

c("module state shared across SSR requests", "none", "one severity decision",
 [T+"vue/nuxt/rules/no-shared-module-state.yaml:1", T+"svelte/kit/rules/no-shared-module-state.yaml:1"], ["same leak blocks in Nuxt (no severity) and is advice in SvelteKit"], "Same severity")

c("AI model ids and their capabilities", "packs/ai-models/data/models.yaml", "models.yaml through a table enforcement (04.33)",
 [P+"ai-models/data/models.yaml:13", P+"ai-models/rules/model-ids.yaml:2,8", P+"ai-models/rules/deprecated-model-ids.yaml:2,10", T+"anthropic/rules/no-budget-tokens.yaml:19", T+"anthropic/rules/no-forced-tool-choice.yaml:19", Y+"anthropic/rules/no-budget-tokens.yaml:13-14"],
 ["a model added to models.yaml with rejects: [budget_tokens] is caught by neither no-budget-tokens rule until both regexes are edited; quoted model-id pattern written 6 times"], "Table enforcement")

c("database driver modules (Next.js DAL)", "the ORM packs' dependency names", "the ORM/service packs (a role/fact db-client)",
 [T+"nextjs/rules/dal-server-only.yaml:30", T+"drizzle/ecosystem.yaml", T+"kysely/pack.yaml", T+"mongoose/pack.yaml"], ["drizzle-orm/bun-sql or a new driver: a module importing it is not required to import server-only"], "Role/fact")

c("hadolint rule template", "none (7 rules)", "one hadolint rule with codes",
 [P+"docker/rules/copy-not-add.yaml:1", P+"docker/rules/exec-form.yaml", P+"docker/rules/hadolint-correctness.yaml", P+"docker/rules/image-size.yaml", P+"docker/rules/pin-base-image.yaml", P+"docker/rules/pipefail.yaml", P+"docker/rules/workdir.yaml"], ["identical run blocks; when_changed = scope"], "Tool enforcement with codes")

c("unpinned container image reference", "none", "one data regex",
 [P+"docker/compose/rules/pinned-images.yaml:9", P+"gitlab-ci/rules/pinned-images.yaml:8"], ["identical regex"], "Shared data")

c("CI step forced to pass", "none", "one data regex",
 [P+"github-actions/rules/ci-ratchet.yaml:1", P+"gitlab-ci/rules/ci-ratchet.yaml:1"], ["identical regex"], "Shared data")

c("YAML ast-grep idioms (quoted key, scalar kinds, top-level chain)", "none", "pack-level utils",
 [P+"docker/compose/rules/no-links.yaml:6", P+"gitlab-ci/rules/global-keywords-in-default.yaml:6", P+"kubernetes/kustomize/rules/no-deprecated-fields.yaml:6", P+"kubernetes/rules/no-plain-secret.yaml:6"], ["identical idioms"], "Pack-level utils")

c("removed Kubernetes APIs", "packs/kubernetes/rules/removed-apis.yaml (20 kind blocks)", "a data table read by one matcher (or pluto/kubent)",
 [P+"kubernetes/rules/removed-apis.yaml:1"], ["~20 copies of one block; adding 1.32 removals is copy-editing"], "Table")

c("pinned validator tool rule (one whole run over the scope)", "none", "one template",
 [P+"json/rules/valid.yaml", P+"toml/rules/valid.yaml", P+"yaml/rules/valid.yaml", P+"toml/tools/taplo.yaml", P+"yaml/tools/yamllint.yaml", P+"sql/tools/squawk.yaml"], ["same shape; squawk comment cites forge_do"], "None (per tool)")

c("Terraform and OpenTofu tool contract", "two tool files", "terraform.yaml with tofu as a substitute sharing reader/ops",
 [P+"terraform/tools/terraform.yaml:46,55", P+"terraform/tools/tofu.yaml:25,34"],
 ["terraform format-files is [fmt, '{files}'] with files: many; tofu's is [fmt] with {rest: true} and no files: in an OpenTofu repo terraform/fmt's files run formats the whole directory or is refused"], "Substitute validated against the primary's op signatures at load")

c("tflint ruleset tools", "data rulesets + 3 tool files + pack code.tools", "data rulesets; tools generated per entry",
 [P+"terraform/data/tflint.yaml:12", P+"terraform/pack.yaml:55", P+"terraform/tools/tflint-ruleset-aws.yaml:1", P+"terraform/tools/tflint-ruleset-google.yaml:1", P+"terraform/tools/tflint-ruleset-azurerm.yaml:1"],
 ["adding tflint-ruleset-opa to data rulesets without code.tools: the extension is not given the tool"], "Load check: every rulesets entry has a tool in code.tools")

c("procedure capabilities written per source (pulumi import, coverage gaps, dev server, codemod)", "none", "keep per source; shared closing text as a capability fragment",
 [P+"azure/bicep/capabilities/pulumi-import.yaml", P+"cloudformation/capabilities/pulumi-import.yaml", P+"terraform/capabilities/pulumi-migration.yaml", P+"dart/capabilities/coverage-gaps.yaml", P+"go/capabilities/coverage-gaps.yaml", T+"nextjs/capabilities/dev-check.yaml", T+"inngest/capabilities/inngest-dev-server.yaml", T+"mastra/capabilities/mastra-dev-studio.yaml", T+"astro/capabilities/verify.yaml", T+"electron/capabilities/electron-cdp-drive.yaml", T+"expo/capabilities/expo-sdk-bump.yaml:18", T+"mcp/capabilities/sdk-v2-codemod.yaml:15", T+"nextjs/capabilities/cache-components-adoption.yaml:17", T+"react/capabilities/react-19-upgrade.yaml:16", T+"react-native/capabilities/rn-upgrade-helper-diff.yaml:17"],
 ["'After the codemod or tool finishes, search the repository again' paragraph copied 5 times; mcp capability duplicates its migration guide"], "Text fragments")

c("destructive IaC commands ask", "none", "per tool", [P+"safety/policies/terraform-destroy.yaml", P+"safety/policies/pulumi-destructive.yaml", P+"safety/policies/cdk-destructive.yaml"], ["same shape per tool"], "Keep")

c("host mounts of containers", "none", "one data regex",
 [P+"docker/compose/rules/no-host-root-mounts.yaml", P+"safety/policies/docker-privileged.yaml:10"], ["host-mount regexes repeated; docker-privileged repeats its block for run and container run, so --cap-add=ALL added to one misses `docker container run --cap-add=ALL`"], "Data")

c("norm restates the rule's list", "none", "the rule; norm by reference",
 [P+"docker/compose/pack.yaml:14", P+"docker/compose/rules/datastore-loopback.yaml:1", P+"docker/compose/rules/no-inline-secrets.yaml", P+"docker/pack.yaml:6", P+"terraform/pack.yaml:4", T+"nextjs/pack.yaml:30"], ["adding 9042 to datastore-loopback leaves the norm and description with the old port list"], "Norm placeholders")

c("policy (command) and rule (files) twins", "two items per concept", "one item with both surfaces, or each with its own description",
 [T+"node/pack.yaml", T+"node/policies/no-ts-node-command.yaml:1", T+"node/rules/no-ts-node.yaml:1", T+"npm/policies/no-exotic-sources-command.yaml:1", T+"npm/rules/no-exotic-sources.yaml:1", T+"npm/rules/no-exotic-deps.yaml", T+"npm/policies/no-legacy-peer-deps.yaml", T+"npm/rules/no-legacy-peer-deps-config.yaml", T+"npm/policies/allow-scripts-command.yaml:9", T+"npm/rules/allow-scripts.yaml", T+"bun/rules/trusted-deps.yaml", T+"jest/policies/no-test-path-pattern-command.yaml", T+"jest/rules/no-test-path-pattern.yaml", Y+"huggingface/policies/no-huggingface-cli-command.yaml:1", Y+"huggingface/rules/no-huggingface-cli.yaml:1", P+"supply-chain/policies/no-dependency-confusion-command.yaml:6", P+"supply-chain/rules/no-dependency-confusion.yaml:1", P+"supply-chain/policies/no-tls-disable-command.yaml", P+"supply-chain/rules/no-tls-disable.yaml"],
 ["`PIP_EXTRA_INDEX_URL=https://pypi.internal/simple pip install acme-utils`: not asked (policy has no env_any), the rule catches the variable in files",
  "pnpm project: `pnpm install --dangerously-allow-all-scripts` never asked: allow-scripts-command guards pnpm/yarn/bun but its npm pack is active only when js.pm is npm",
  "a finding of the .npmrc rule tells the agent about flags it does not check (identical description)"],
 "Item kind holding both guard and file enforcement (engine, say first) or distinct descriptions; pack validate refuses identical descriptions")

c("pydantic-settings rules and the BaseSettings field chain", "pydantic and python root packs", "packs/python/pydantic/settings",
 [Y+"pydantic/rules/settings-secret-str.yaml:19", Y+"pydantic/rules/settings-no-secret-default.yaml:32", Y+"pydantic/settings/pack.yaml:1", Y+"rules/env-example.yaml:1"], ["rules sit outside the child pack made for them; the class-field inside chain is copied"], "Move to the child pack")

c("logging call and eagerly formatted message", "none", "shared utils",
 [Y+"rules/lazy-log-args.yaml:17", Y+"rules/log-exception.yaml:12", Y+"rules/log-pii.yaml:34", Y+"structlog/rules/constant-event.yaml:10"], ["identical eager util and Logger/LoggerAdapter where clause"], "Shared utils")

c("task argument is an ORM instance (Celery)", "none", "one rule with a type list",
 [Y+"celery/rules/no-model-args.yaml:4", Y+"celery/rules/no-sqlalchemy-model-args.yaml:4"], ["30-line rule identical except where.A type (django Model vs sqlalchemy DeclarativeBase)"], "where: type any-of")

c("serializer/schema Meta exposing every field", "none", "one util",
 [Y+"django/drf/rules/serializer-fields.yaml:5-11", Y+"django/ninja/rules/schema-fields.yaml:5-23"], ["drf excludes tests, ninja does not"], "Shared utils")

c("debug=True on an ASGI app", "none", "one rule with a type list",
 [Y+"fastapi/rules/no-debug-true.yaml:1", Y+"litestar/rules/no-debug-true.yaml:1"], ["identical except receiver type"], "where: type any-of")

c("CORS allowing every origin (FastAPI/Starlette)", "two rules splitting one question", "one rule",
 [Y+"fastapi/rules/cors-credentials-wildcard.yaml:6-8", Y+"fastapi/rules/cors-explicit-origins.yaml:9-12"],
 ["`middleware = [Middleware(CORSMiddleware, allow_origins=[\"*\"], allow_credentials=True)]` or `app.add_middleware(CORSMiddleware, allow_origins=(\"*\",), allow_credentials=True)`: neither rule reports"], "One rule")

c("page-size parameter names", "none", "one data list",
 [Y+"fastapi/rules/bounded-pagination.yaml:14", Y+"fastapi/rules/pagination-default-bound.yaml:8"], ["regex identical; bounded-pagination's description lists fewer names"], "Shared data")

c("inplace=True on a pandas selection", "two rules", "one rule",
 [Y+"pandas/rules/no-chained-inplace.yaml:7", Y+"pandas/rules/no-deprecated-inplace.yaml:9", Y+"pandas/rules/no-chained-assignment.yaml"], ["pandas 3.1 `df[\"a\"].rename(\"b\", inplace=True)`: reported by both rules with two reasons"], "Exclusion between the rules")

c("torch weights_only protection", "three rules", "keep (different surfaces)",
 [Y+"torch/rules/load-weights-only.yaml", Y+"torch/rules/no-unsafe-load.yaml", Y+"torch/rules/no-unsafe-load-env.yaml"], ["no-unsafe-load-env's Dockerfile-shaped case is written as example.py; non-.py scope globs untested"], "Cases at real paths")

c("filterwarnings entry turning a package's deprecations into errors", "none", "a table package -> warning class read by one rule and the setup",
 [Y+"pytest/rules/django-deprecations-error.yaml:3", Y+"pytest/rules/drf-deprecations-error.yaml:3", Y+"pytest/rules/pydantic-deprecations-error.yaml:3", Y+"pytest/setups/setup/setup.yaml:61"], ["identical enforce blocks; setup repeats each warning string keyed by rule id"], "Table enforcement")

c("ruff's default rule selection", "packs/python/tools/ruff.yaml:261 config.base", "ruff.yaml",
 [Y+"rules/config-ratchet.yaml:13-16", Y+"tools/ruff.yaml:261"], ["E4,E7,E9,F written 4 times in the ratchet and again in ruff base"], "Ratchet reads the tool's base")

c("one output format read by two readers (flake8, check-jsonschema)", "none", "one reader per format (DR9)",
 [Y+"flake8/tools/flake8.yaml:44", Y+"flake8/tools/flake8.yaml:52", P+"json/tools/check-jsonschema.yaml:32", P+"json/tools/check-jsonschema.yaml:41"], ["identical patterns"], "Reader reuse by name")

c("Python tool pin and package stated twice", "none", "provision.version and packages.pypi once",
 [Y+"black/tools/black.yaml:16,36,62", Y+"flake8/tools/flake8.yaml:10,31,54", Y+"isort/tools/isort.yaml:16,31,65", Y+"mypy/tools/mypy.yaml:20,39,92"], ["bumping provision.version without versions.verified leaves the pin outside the verified range unnoticed"], "Load check pin within verified")

c("tool version ranges restating the whole ops table", "none", "op deltas per range",
 [T+"biome/tools/biome.yaml:38-72", T+"eslint/tools/eslint.yaml:56-85", Y+"mypy/tools/mypy.yaml:46-72", Y+"isort/tools/isort.yaml:36"], ["eslint's 2 ranges have identical ops; mypy 2 migration guide written twice verbatim"], "Range inheritance (engine, say first)")

c("generated OpenAPI client regexes", "none", "one data entry",
 [T+"openapi/rules/no-generated-edits.yaml:6,9,11,14,15", T+"openapi/rules/regenerate.yaml", T+"tanstack-router/policies/no-generated-edits.yaml"], ["a generator added to one copy is missed by the other rule"], "Role generated-files")

c("script written twice for whole and files mode", "none", "one script referenced by both",
 [T+"pnpm/rules/settings-location.yaml:12,14", T+"tailwind/rules/apply-reference.yaml:10,12", T+"library/rules/exports-map.yaml:7,9", T+"library/rules/types-condition-first.yaml:8,10", T+"angular/rules/typecheck.yaml:9", T+"better-auth/rules/schema-check.yaml:9", T+"astro/rules/on-demand-prerender.yaml", T+"cloudflare-workers/rules/env-types-generated.yaml"],
 ["a new .npmrc key added to one settings-location copy makes whole and files runs judge differently; exit-77 'role names no file' message copied"], "run: {shell} shared across modes (engine, say first)")

c("same pattern written twice in one rule", "none", "once",
 [T+"nextjs/rules/no-request-apis-in-use-cache.yaml:20,24", T+"opentelemetry/rules/semconv-stable-keys.yaml:14,15", T+"bun/rules/no-matcher-override.yaml:17-19", T+"jest/rules/no-matcher-override.yaml:17-19"], ["identical"], "None")

c("DATABASE_URL in .env", "packs/sql/ecosystem.yaml", "one prefix",
 [P+"sql/ecosystem.yaml:25", P+"sql/ecosystem.yaml:52"], ["prefix repeated in 6 local_file patterns"], "None")

c("guard matcher blocks repeated within a policy", "none", "once",
 [P+"safety/policies/docker-privileged.yaml:10", P+"safety/policies/git-discard.yaml:4", P+"safety/policies/git-no-verify.yaml:9"], ["deny/ask repeat the same 4 matchers in git-discard"], "None")

c("data merged by key from two packs", "by design (data layering)", "keep",
 [P+"docker/compose/data/compose-services.yaml", P+"testcontainers/data/compose-services.yaml", P+"git/data/hook-managers.yaml", P+"pre-commit/data/hook-managers.yaml"], ["by design; comments stale (§6.4, §10.3, .forge/builtins)"], "None")

c("kubectl/kustomize build operation", "two tool files", "delete (dead)",
 [P+"kubernetes/kustomize/tools/kustomize.yaml:1", P+"kubernetes/tools/kubectl.yaml:28"], ["no rule, extension or capability runs it"], "CI: every tool op is referenced")

c("setups with the same title", "none", "distinct titles",
 [T+"setups/tsconfig/setup.yaml:1", T+"setups/install-typescript/setup.yaml:1", T+"biome/setups/install/setup.yaml", T+"biome/setups/biome-config/setup.yaml", T+"bun/setups/setup/setup.yaml", T+"bun/setups/environment/setup.yaml", T+"bun/setups/text-lock/setup.yaml"], ["forge apply lists two indistinguishable 'TypeScript' (or 'Biome') steps"], "Load check: titles unique per pack")

c("Prisma migrations roles config block", "two roles", "one role + part_of",
 [T+"prisma/roles/prisma-migrations.yaml:3", T+"prisma/roles/prisma-migration-sql.yaml:3"], ["identical config block"], "part_of")

c("no-network guard template (.ts/.cjs)", "two templates", "one template rendered twice",
 [T+"setups/test-runner/no-network.ts", T+"setups/test-runner/no-network.cjs"], ["blocked-host regex repeated"], "Template")

c("pytest options sources (pytest.ini, pyproject, tox.ini, setup.cfg)", "none", "one block",
 [Y+"django/roles/django-settings.yaml:5-9", Y+"pytest/roles/python-tests.yaml:5-9"], ["identical blocks; both miss .pytest.ini"], "Role config.from by tool")

c("registry URL of the new-deps check", "packs/supply-chain/data/new-deps.yaml:4-5 (url + env FORGE_REGISTRY_*)", "data url only; tests serve the registry via the World HTTP port mock",
 [P+"supply-chain/data/new-deps.yaml:4-5", "crates/forge-extensions/src/supply_chain/new_deps/mod.rs:15"], ["a user with FORGE_REGISTRY_NPM set gets answers from another registry"], "KNOB: remove env; harness mocks HTTP")
