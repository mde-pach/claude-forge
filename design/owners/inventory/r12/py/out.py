import json
C=[]
def add(concept,impls,what,sev): C.append({"concept":concept,"implementations":impls,"what":what,"severity":sev})

add("dialect of a tool's config file",
 ["crates/forge-packs/src/model/tool_config.rs:35 (DialectKind::EslintFlat, a tool name as an engine variant)",
  "crates/forge-packs/src/model/tool_config.rs:52-56 (of_config: any .js/.mjs/.cjs/.ts/.mts/.cts file is an ESLint flat config) [copy]",
  "crates/forge-packs/src/model/tool_config.rs:197-199 (Config::dialect_kind: declared dialect, else first location's extension) [owner]",
  "crates/forge-tools/src/config/mod.rs:57 (DialectKind::of_file by name for a table location) [copy]",
  "crates/forge-apply/src/diff/includes.rs:74,125 (of_config by file name, ignoring the tool's declared dialect) [copy]",
  "crates/forge-tools/src/config/dialect.rs:499-560 (EslintFlatDialect: module.exports/require/import parsing in the engine)",
  "packs/typescript/eslint/tools/eslint.yaml:117 (dialect: eslint-flat declared)"],
 "INV4/DR14 + DUP: the engine names a tool (ESLint) as a dialect kind and infers it from JS/TS extensions in of_config; apply's include drift/removal re-derives the dialect from the file name instead of the tool's declared `config.dialect`. Difference: any future tool whose include file is a JS/TS module (prettier.config.mjs, oxlint.config.ts, vite.config.ts) is edited/removed as an ESLint flat config (spread import), whatever its tool declares; a tool declaring `dialect: json` for a .js-named layer is read as eslint-flat by includes.rs but as json by Config::dialect_kind. The JS-module dialect should be a generic kind (e.g. `module-import`) named by data, decided once from the tool's Config.",
 "drift")

add("format of a file by its name",
 ["packs/code/data/config-formats.yaml:1-8 (data: *.json -> jsonc, *.json5 -> jsonc, ...) [owner per 03.59]",
  "packs/typescript/npm/data/config-formats.yaml:1",
  "crates/forge-check/src/exec/keys/tree.rs:101-106 (format_of: data by name, else *.<ext>) [delegate]",
  "crates/forge-packs/src/load/checks.rs:209-215 (keys_formats: same name/extension lookup re-implemented) [copy]",
  "crates/forge-packs/src/model/values.rs:314-325 (DataFormat::from_extension: .json -> strict Json, no json5) [copy]",
  "crates/forge-packs/src/load/cond.rs:322 (condition `key` atom uses from_extension, not the data) [copy]",
  "crates/forge-check/src/exec/files/sets.rs:253-258 (key_value: from_extension then patches Json -> Jsonc locally) [copy]",
  "crates/forge-packs/src/model/tool_config.rs:40-48 (DialectKind::of_file: yet another extension table) [copy]"],
 "DUP: the config-formats pack data owns 'format of a file by its name' (03.59) but three engine functions keep their own extension tables. Difference: a `when: key: {file: tsconfig.json, at: compilerOptions.strict}` condition parses tsconfig.json as strict JSON (from_extension) and fails on a `// comment`, while a `keys` enforcement on the same file reads it as jsonc (data) and sets.rs's {key:} reads it as jsonc by a local override; `*.json5` has a format in the data and none in from_extension/of_file (a condition on renovate.json5 is refused at load). The name/extension lookup is also written twice (tree.rs format_of, checks.rs known).",
 "defect")

add("release cooldown",
 ["crates/forge-check/src/exec/keys.rs:31 (COOLDOWN_SECONDS = 3 * 86_400) [owner]",
  "crates/forge-check/src/exec/keys/ops/requirements.rs:70-74 (magic string \"cooldown\"; an unparsable at_least silently becomes the cooldown)",
  "packs/supply-chain/rules/new-pypi-dep-exists.yaml:6 (cooldown_seconds: 259200) [copy]",
  "packs/supply-chain/rules/new-npm-dep-exists.yaml:6 (cooldown_seconds: 259200) [copy]",
  "packs/python/uv/setups/setup/setup.yaml (exclude-newer: '7 days')",
  "packs/typescript/npm/setups/setup/setup.yaml (min-release-age: '7')",
  "packs/typescript/pnpm/setups/setup/setup.yaml (minimumReleaseAge: 10080)",
  "packs/typescript/yarn/setups/setup/setup.yaml (npmMinimalAgeGate: 10080)",
  "packs/typescript/bun/setups/setup/setup.yaml (minimumReleaseAge: 604800)",
  "packs/typescript/{npm,pnpm,yarn,bun}/rules/release-age.yaml, packs/python/uv/rules/exclude-newer.yaml (descriptions restate 3 days / 4320 / 259200)"],
 "DUP + LIT + ERR: the release cooldown is an engine constant (3 days) that rules reach by the magic word `cooldown`, while the supply-chain rules pass their own 259200 seconds and five setups write a second, different policy number (7 days) in five units (days string, days, minutes, minutes, seconds). Nothing ties the setup's value to the checked cooldown: changing COOLDOWN_SECONDS to 8 days leaves every setup writing 7 days, which its own rule then reports. requirements.rs:73 turns an unparsable `at_least` into the cooldown instead of a load error. One policy value (RunPolicy-like) should own it; setups should write it through a unit conversion.",
 "drift")

add("package manager's minimum version for its cooldown setting",
 ["packs/typescript/npm/setups/setup/setup.yaml (devEngines version '>=11.10.0')",
  "packs/typescript/npm/rules/release-age.yaml (version: \"11.10.0\") [copy]",
  "packs/typescript/yarn/setups/setup/setup.yaml (dep version '>=4.10.0')",
  "packs/typescript/yarn/rules/release-age.yaml (version: \"4.10.0\") [copy]",
  "packs/typescript/pnpm/rules/release-age.yaml (version: \"10.16.0\")",
  "packs/python/uv/setups/setup/setup.yaml (required-version '>=0.9.17') [owner, referenced by exclude-newer.yaml as {setup}]"],
 "DUP: the npm and yarn versions that first read the cooldown key are written in the setup and again in the rule; uv shows the owned pattern (the rule asserts `{setup}`), npm and yarn do not. Drift: bumping npm's setup to >=11.12 leaves the rule accepting 11.10.",
 "drift")

add("environment setup of a package manager",
 ["packs/python/uv/setups/environment/setup.yaml",
  "packs/python/poetry/setups/environment/setup.yaml",
  "packs/python/pdm/setups/environment/setup.yaml",
  "packs/python/pipenv/setups/environment/setup.yaml",
  "packs/typescript/npm/setups/environment/setup.yaml",
  "packs/typescript/pnpm/setups/environment/setup.yaml",
  "packs/typescript/yarn/setups/environment/setup.yaml",
  "packs/typescript/bun/setups/environment/setup.yaml"],
 "DUP (pack data): eight setups are one template (order 5, `when: files: <the manager's lock> in [unit, project]` + `not: {environment: <ecosystem>}`, action `{tool: <pm>, op: sync}`, identical what/why/failed texts). The lock file each restates is already the ecosystem's `locks:` entry (e.g. packs/python/poetry/ecosystem.yaml locks: poetry.lock) and the manager is the `*.pm` fact; an engine mechanism keyed on ecosystem locks + the manager's `sync` op would own it, and a new package manager would need no setup file.",
 "drift")

add("lock files of a package manager",
 ["packs/python/{uv,poetry,pdm,pipenv}/ecosystem.yaml `locks:` [owner]",
  "packs/python/uv/data/locks.yaml, packs/typescript/{npm,pnpm,yarn,bun}/data/locks.yaml (files, default) [copy]",
  "packs/code/roles/lockfiles.yaml (uv.lock, bun.lock, bun.lockb, package-lock.json, pnpm-lock.yaml, yarn.lock) [copy]",
  "packs/python/roles/python-packaging-files.yaml, packs/typescript/roles/js-packaging-files.yaml [copy]",
  "packs/python/roles/python-type-environment.yaml, packs/typescript/roles/js-type-environment.yaml [copy]",
  "packs/*/setups/environment/setup.yaml `when.files.globs` [copy]",
  "packs/python/{uv,poetry,pdm}/ecosystem.yaml signals python.pm `files: {globs: [<lock>]}` [copy]"],
 "DUP: which file is a manager's lock is restated in ecosystem locks, locks data, four roles, eight setups and signals. Difference: packs/code/roles/lockfiles.yaml lists uv.lock but not poetry.lock, pdm.lock or Pipfile.lock (in python-packaging-files and the ecosystems), and npm-shrinkwrap.json is in js-packaging-files and npm locks data but not in @lockfiles; js-type-environment omits npm-shrinkwrap.json too. A Poetry project's poetry.lock is therefore not @lockfiles. Roles could be derived from the ecosystems' locks.",
 "defect")

add("test files of a language or runner",
 ["packs/typescript/roles/ts-tests.yaml (**/*.{test,spec}.{ts,...}, **/__tests__/**)",
  "packs/typescript/roles/js-test-files.yaml (**/*.test.*, **/*.spec.*, **/__tests__/**, e2e/**; part_of test-files) [copy]",
  "packs/typescript/roles/e2e-tests.yaml (e2e/**, tests/e2e/**)",
  "packs/typescript/bun/rules/{no-conditional-expect,no-fewer-expects,no-matcher-override,no-mock-increase,no-new-skip,no-tautological-expect}.yaml scope (inline **/*.test.*, **/*_test.*, **/*.spec.*, **/*_spec.*) [copy]",
  "packs/typescript/node-test/rules/{no-conditional-assert,no-exit-zero,no-fewer-asserts,no-mock-increase,no-new-skip,no-tautological-assert}.yaml scope (inline 8 globs incl. **/*-test.*, **/test-*.*, **/test/**) [copy]",
  "packs/typescript/vitest/rules/no-exit-zero.yaml scope (inline, excludes e2e/** not @e2e-tests) [copy]",
  "packs/typescript/bun/rules/test.yaml (git grep with inline test globs) [copy]",
  "packs/python/pytest/roles/python-tests.yaml (reads pytest's testpaths/python_files) [owner]",
  "packs/python/pytest/roles/python-test-files.yaml (static test_*.py, *_test.py, conftest.py; part_of test-files) [copy]",
  "packs/python/pytest/asyncio/rules/*.yaml, packs/python/pytest/rules/{no-exit-zero,no-hook-tamper}.yaml scope (inline the same three globs) [copy]"],
 "DUP: 'is this file a test' is decided by two roles per language plus inline globs in ~20 rules. Differences: (1) a pytest project with `python_files = check_*.py` has tests/check_cart.py in @python-tests but not in @python-test-files, so deleting it is not reported by the deleted-test check (test-files); (2) src/cart-test.ts is a node-test test (inline scope) but not @ts-tests; (3) tests/e2e/a.spec.ts is @e2e-tests but js-test-files only names root e2e/**; (4) vitest/no-exit-zero excludes `e2e/**` while siblings exclude @e2e-tests (tests/e2e/ differs). One role per language (config-aware) with part_of test-files, and runner rules scoped by it, would own it.",
 "defect")

add("Python environment and installed-package directories",
 ["packs/python/roles/python-environments.yaml (.venv, venv, .tox, .nox, site-packages)",
  "packs/python/roles/python-non-sources.yaml (.venv, .env, env, .tox, .nox, .eggs, .mypy_cache)",
  "packs/python/roles/python-vendored.yaml (venv, virtualenv, site-packages, dist-packages, __pycache__, *.egg-info)",
  "packs/python/roles/python-venv.yaml (.venv; part_of installed-dependencies)",
  "packs/python/roles/python-tool-caches.yaml (__pycache__, .mypy_cache, ...)",
  "packs/code/roles/build-artifacts.yaml (node_modules, __pycache__, *.pyc, .next, .nuxt, .svelte-kit, .turbo)",
  "packs/typescript/roles/node-modules.yaml (part_of installed-dependencies, vendored) [the composed pattern]"],
 "DUP: five Python roles answer 'is this a virtual environment / installed packages' with overlapping, disagreeing globs instead of one role with part_of (as typescript/node-modules does). Differences: .venv/** is non-source and installed-dependencies but not vendored, while venv/** is vendored but neither installed-dependencies nor non-source (except via python-environments, which has no part_of and serves only condor); env/** is non-source only. The generic code pack's build-artifacts hard-codes Python and JS framework directories (__pycache__, .next, .nuxt, .svelte-kit, .turbo) that language/framework packs own (python-tool-caches, js-tool-caches), and git/rules/no-build-artifacts.yaml's description re-lists them (DOC drift).",
 "drift")

add("test integrity rules of a test runner",
 ["packs/typescript/{jest,vitest,bun,playwright}/rules/no-conditional-expect.yaml, packs/typescript/node-test/rules/no-conditional-assert.yaml, packs/python/pytest/rules/no-conditional-assert.yaml",
  "packs/typescript/{jest,vitest,bun,playwright,node-test}/rules/no-new-skip.yaml, packs/python/pytest/rules/no-new-skip.yaml",
  "packs/typescript/{jest,vitest,bun,node-test}/rules/no-mock-increase.yaml, packs/python/pytest/rules/no-mock-increase.yaml",
  "packs/typescript/{jest,vitest,bun,node-test}/rules/no-exit-zero.yaml, packs/python/pytest/rules/no-exit-zero.yaml",
  "packs/typescript/{jest,vitest,bun,playwright}/rules/no-fewer-expects.yaml, packs/typescript/node-test/rules/no-fewer-asserts.yaml, packs/python/pytest/rules/no-fewer-asserts.yaml",
  "packs/typescript/{jest,vitest,bun,playwright}/rules/no-tautological-expect.yaml, packs/typescript/node-test/rules/no-tautological-assert.yaml, packs/python/pytest/rules/no-tautological-assert.yaml",
  "packs/typescript/{jest,vitest,node-test}/rules/no-test-env-branch.yaml, packs/python/pytest/rules/no-test-env-branch.yaml",
  "packs/typescript/{jest,vitest,bun}/rules/no-matcher-override.yaml",
  "packs/typescript/{jest,vitest}/rules/setup-ratchet.yaml, packs/typescript/bun/rules/test-setup-ratchet.yaml"],
 "DUP (pack data): ~45 rule files re-decide the same eight test-integrity concepts per runner, with copied ast-grep bodies (identical 3 KB matcher list in 3 files, identical conditional-expect `any` in 4) and drifting coverage. Differences: playwright has no no-mock-increase/no-exit-zero/no-test-env-branch, bun no no-test-env-branch, node-test no no-matcher-override; jest/no-new-skip catches test.failing, test.concurrent.skip, xit and fit while vitest/no-new-skip catches neither test.concurrent.skip nor test.fails; bun names its runner rules `test`/`test-setup-ratchet` where others say `run`/`setup-ratchet` (NAME). The concept owner should be one rule per concept parameterised by runner data (test calls, skip/only/mock/assert APIs), like test-blocks data already does for blocks.",
 "drift")

add("test runner owning a test file",
 ["packs/typescript/jest/rules/{no-new-skip,no-mock-increase,no-conditional-expect,no-fewer-expects,no-matcher-override,no-tautological-expect}.yaml (`not inside import vitest|bun:test|node:test`)",
  "packs/typescript/bun/rules/*.yaml (`inside import bun:test`)",
  "packs/typescript/node-test/rules/*.yaml (`inside import node:test` or require)",
  "packs/typescript/vitest/rules/{no-new-skip,no-exit-zero,no-test-env-branch,no-tautological-expect}.yaml (no ownership test)",
  "packs/typescript/playwright/rules/*.yaml (no ownership test)"],
 "DUP with DIFFERENCE: which runner owns a file is decided by each rule's own import test, and the tests do not agree. Input: a repository whose packs typescript/jest and typescript/vitest are both active (a monorepo root, or a migration), file src/cart.test.ts importing `{ it } from '@jest/globals'` with `it.skip(...)` and `process.exit(0)`: jest/no-new-skip and vitest/no-new-skip both report the skip, and jest/no-exit-zero and vitest/no-exit-zero both report the exit (vitest's rules have no ownership test, while jest's exclude vitest files), so the agent gets duplicate findings for one line.",
 "defect")

add("test support blocks of a language",
 ["packs/typescript/data/test-blocks.yaml:1-9 (header comment written twice)",
  "packs/python/pytest/data/test-blocks.yaml:1-7 (header comment written twice)",
  "packs/typescript/data/test-blocks.yaml (mock util covers vi.mock/jest.mock only; bun's mock.module and node:test's mock.module are not support code)"],
 "DOC + DUP: both test-blocks data files carry their header comment twice (before and after the language key). The typescript data hard-codes Vitest/Jest mock APIs in the language pack while the runner packs own those APIs (bun/no-mock-increase lists mock.module, node-test lists mock.module); a bun test's `mock.module(...)` is therefore not a support block for test-edits.",
 "smell")

add("formatting equivalence of a test block",
 ["crates/forge-check/src/functions/tests.rs:88-92 (fingerprint: strips all whitespace, `;`, trailing commas, `'`->`\"`)",
  "crates/forge-check/src/functions/tests.rs:183,199 (used for every language's test blocks)"],
 "INV4/DR8: the engine hard-codes JavaScript formatting quirks as 'no change' for all languages' test blocks instead of reading them from the language's data. Input: a test changed from `expect(fmt(x)).toBe(\"a b\")` to `toBe(\"ab\")`, or `toBe(\"a;b\")` to `toBe(\"ab\")`, or a Python `assert greet() == 'hi there'` to `'hithere'`: the fingerprint is equal, so test-edits does not see the changed assertion and the edit is not asked about (09.50). Whitespace inside string literals and Python's significant tokens are erased.",
 "defect")

add("decider named package-add",
 ["crates/forge-guard/src/decider/mod.rs:51 (DECIDERS table entry \"package-add\") [owner]",
  "crates/forge-guard/src/guard.rs:218-221 (branches on `d.decider.as_str() == \"package-add\"`) [copy]"],
 "DR3/DUP: the guard special-cases one decider by its name string to judge manifest edits (04.111), outside the DECIDERS table that owns the deciders. A renamed or second manifest-judging decider silently loses the edit path; the capability should be a field of the table entry (e.g. `judges_edits: true`).",
 "drift")

add("Forge's own install channels",
 ["crates/forge-app/src/self_update.rs:14,23-25,57,60 (cargo, npm, PyPI/uv/pipx install commands and package names)"],
 "INV4 (smell): tool names (cargo, npm, uv, pipx) and registry package names as literals in an engine crate. They describe Forge's own distribution, not a pack, so this may be a deliberate exception; if so ARCHITECTURE.md's INV4 should name it, else the channels belong in release data (packs/release or npm/python packaging metadata).",
 "smell")

add("shared ast-grep utilities",
 ["crates/forge-check/src/exec/astgrep.rs:37 (RuleConfig::try_from(ser, &GlobalRules::default()): no global utils)",
  "packs/typescript/nextjs/rules/{mutation-revalidates,rate-limit-sensitive-actions,server-action-auth,server-action-return-dto,server-action-validate-input}.yaml (utils exported-async-function/use-server-file/action/inline-action copied 4-7 times)",
  "packs/typescript/{drizzle,kysely,mongoose,prisma,typeorm}/rules/no-query-in-loop.yaml (identical loop/map/forEach `any` block, 5 copies)",
  "packs/typescript/{drizzle,hono,kysely,prisma,typeorm,node,bun}/rules/*raw*/*interpolation*.yaml (template/concat interpolation block, 6-8 copies)",
  "packs/typescript/{drizzle,prisma}/rules/ownership-scope.yaml (utils owner-word/route-input identical)",
  "packs/typescript/{jsonwebtoken}/rules/{no-decode-trust,verify-algorithms}.yaml, packs/typescript/{cookie-flags,cookies-set-in-render}.yaml, packs/typescript/react/{no-fetch-in-effect,use-sync-external-store}.yaml (pairs)",
  "packs/typescript/catalogues/helpers.yaml + packs/typescript/react/catalogues/hooks.yaml (entry rule identical)",
  "packs/python/celery/rules/{no-model-args,no-sqlalchemy-model-args}.yaml (rule identical, 1.3 KB)",
  "packs/python/rules/{lazy-log-args.yaml}, packs/python/structlog/rules/constant-event.yaml (utils eager identical)",
  "packs/docker/compose/rules/*.yaml, packs/gitlab-ci/rules/*.yaml, packs/kubernetes/rules/*.yaml (top-level YAML mapping `inside` block, 6 copies; scalar-kind any, 4 copies)"],
 "DUP (pack data) with no owner mechanism: ast-grep supports global utility rules, but the engine compiles each rule with empty GlobalRules and the pack format has no shared-utils data, so 200+ maximal subtrees (>= 6 nodes) are repeated across rule files (script: dups2.py over packs/**). Fixing one copy (e.g. adding `for_of_statement` coverage or `.reduce` to the loop block) leaves the others; already the python no-query-in-loop uses a different loop definition than the five TS copies. A data kind (`data/ast-grep-utils.yaml` per language) loaded as GlobalRules would own them.",
 "drift")

add("type bindings of a library's receiver (ast-grep where)",
 ["packs/python/{fastapi/rules/no-session-in-background-task,sqlalchemy/rules/no-commit-in-repository,sqlalchemy/rules/no-query-in-loop}.yaml (Session, AsyncSession, scoped_session, async_scoped_session)",
  "packs/python/pandas/rules/{no-chained-assignment,no-chained-inplace,no-deprecated-inplace}.yaml (DataFrame, Series)",
  "packs/python/rules/{lazy-log-args,log-exception,log-pii}.yaml (logging Logger, LoggerAdapter)",
  "packs/typescript/drizzle/rules/write-with-where.yaml, packs/typescript/nextjs/rules/{mutation-revalidates,server-action-return-dto}.yaml (PgDatabase, MySqlDatabase, BaseSQLiteDatabase, SingleStoreDatabase, GelDatabase)",
  "packs/typescript/mongoose/rules/{no-request-filter,no-where-operator,update-pipeline}.yaml (Model, Query)",
  "packs/typescript/{prisma/rules/no-raw-input-data,zod/rules/no-loose-request-schema,drizzle/rules/ownership-scope,prisma/rules/ownership-scope}.yaml (FormData/URLSearchParams from typescript|undici-types)",
  "packs/typescript/anthropic/rules/*.yaml, packs/python/anthropic/rules/*.yaml, packs/typescript/cloudflare-workers/rules/*.yaml, packs/python/fastapi/rules/*.yaml"],
 "DUP (pack data): 'what type is a SQLAlchemy session / Drizzle database / pandas frame' is restated in every rule that binds a metavariable to it. Drift already visible: the Drizzle database list lives in 3 files across two packs (drizzle, nextjs), so a new Drizzle dialect class must be added three times. A per-package type-alias table (pack data) would own it.",
 "drift")

add("scope file sets restated inline",
 ["packs/gitlab-ci/rules/{global-keywords-in-default,kubernetes-dashboard-keywords,pages-publish-keyword,pinned-images,pinned-includes,rules-not-only-except}.yaml (.gitlab-ci.yml + .gitlab/ci/** globs, 6 copies)",
  "packs/github-actions/rules/{ai-action-dangerous-sandbox,ai-action-wildcard-users,no-retired-artifact-actions,node24-actions}.yaml (workflow + action globs, 4 copies)",
  "packs/python/{fastapi,litestar}/rules/no-debug-true.yaml, packs/python/sqlalchemy/alembic/rules/no-create-all.yaml, packs/python/tortoise/rules/no-generate-schemas.yaml (non-test python globs, 4 copies)",
  "packs/ai-models/rules/{deprecated-model-ids,model-ids}.yaml, packs/supply-chain/rules/no-tls-disable.yaml (docs exclusions, 3 copies)",
  "packs/kubernetes/rules/{no-plain-secret,removed-apis}.yaml; packs/python/django/rules/{allowed-hosts-wildcard,cors-allow-all}.yaml; packs/python/django/drf/rules/*.yaml; packs/typescript/svelte/kit/rules/*.yaml; packs/typescript/mikro-orm/rules/no-global-context.yaml + packs/typescript/rules/no-hardcoded-session-secret.yaml",
  "packs/docker/pack.yaml + packs/docker/compose/pack.yaml + packs/docker/compose/data/compose-services.yaml + packs/docker/compose/rules/config-valid.yaml (compose file names, 4 copies)"],
 "DUP (pack data): file sets that are roles in all but name are pasted into each rule's scope (roles exist for this: @ts-tests, @django-settings). Differences already: the 'non-test Python' set is `**/tests/**, test_*.py, *_test.py, conftest.py` in four rules but `**/tests/**, test_*.py` in the DRF rules and `!**/settings/dev*.py ...` variants elsewhere, so tests/foo_test.py is out of scope for fastapi/no-debug-true and in scope for drf/no-allowany-write. compose files: data lists compose.yaml/compose.yml/docker-compose.yaml/docker-compose.yml, the pack conditions use **/compose*.yml globs (compose.override.yml, compose.dev.yaml match the pack but not the data), config-valid.yaml `ls`es the four root names.",
 "drift")

add("activation condition of a cross-language service pack",
 ["packs/mongodb/pack.yaml (npm mongodb/mongoose/@typegoose + pypi pymongo/motor/mongoengine/beanie/odmantic)",
  "packs/python/mongodb/pack.yaml, packs/typescript/mongodb/pack.yaml (each half again) [copy]",
  "packs/mcp/pack.yaml, packs/typescript/mcp/pack.yaml, packs/python/mcp/pack.yaml [copy]",
  "packs/docker/pack.yaml, packs/docker/compose/pack.yaml (compose globs) [copy]"],
 "DUP: a top-level pack's `when` is the OR of language packs' `when` lists, copied verbatim (dependency names). Adding a driver (e.g. `@mongodb-js/zstd`, `pymongo-arrow`) to the language pack leaves the top-level pack inactive for it. Nesting (02.12: a child only where its parent is) or a condition reference would own it.",
 "drift")

add("where a tool is configured / used (condition)",
 ["packs/typescript/eslint/tools/eslint.yaml:106-112 (config.locations eslint.config.*) [owner]",
  "packs/typescript/eslint/pack.yaml:4 (when.any[0].files: the same six names) [copy]",
  "packs/typescript/eslint/tools/eslint.yaml audit.applies.files (the same six names) [copy]",
  "packs/python/import-linter/pack.yaml when vs packs/python/import-linter/tools/lint-imports.yaml config.locations [copy]",
  "packs/code/jscpd/pack.yaml when vs packs/code/jscpd/tools/jscpd.yaml:42-45 read.duplicates-json.when [copy]",
  "packs/sql/pack.yaml when.any[2] vs packs/sql/tools/sqlfluff.yaml read.lint.when.any[2] [copy]",
  "packs/python/rules/ty.yaml:4-8 vs packs/python/rules/typecheck.yaml:7-11 (ty declared or configured) [copy]",
  "packs/python/setups/type-checker/setup.yaml:10 vs packs/python/django/setups/type-checker/setup.yaml:9 (list of Python type checkers) [copy]",
  "packs/typescript/pnpm/pack.yaml norms[1].when vs packs/typescript/pnpm/rules/settings-location.yaml when; packs/typescript/turbo/pack.yaml norms[0].when vs rules/tasks-key.yaml when [copy]"],
 "DUP: the condition 'this project uses tool X' is restated beside the tool's own config locations or in several items. Drift: ESLint added eslint.config.mts/cts in 9.x; the three copies must move together, and the python type-checker list (ty, mypy, pyright, basedpyright, pyre-check, pytype) lives in two setups with no owner (pyrefly added to one leaves the other proposing ty).",
 "drift")

add("command model of a package manager's subcommand",
 ["packs/python/pip/commands/pip.yaml subcommands[install].options [owner]",
  "packs/python/uv/commands/uv.yaml subcommands[pip install].options (1 KB identical to pip's) [copy]",
  "packs/python/{pipx,pdm,pipenv,poetry,uv}/commands/*.yaml `add` options.value (one 25-flag union list copied into 5 managers) [copy]",
  "packs/python/commands/{conda,hatch,pixi,rye}.yaml + pdm/pipenv/poetry `run` options (7 copies)",
  "packs/typescript/{npm,pnpm,yarn,bun}/commands/*.yaml options value lists (4-7 copies), packs/typescript/{npm/npx,bun/bunx}.yaml exec block identical, pnpm/yarn create/exec/run subcommands identical",
  "packs/typescript/bun/commands/bun.yaml, packs/typescript/commands/deno.yaml, packs/typescript/node/commands/node.yaml stdin.program/value (3 copies)",
  "packs/azure/commands/az.yaml, packs/safety/commands/{doctl,gcloud}.yaml options (identical cloud CLI flags)",
  "packs/docker/commands/{docker,podman}.yaml, packs/docker/compose/commands/docker-compose.yaml options",
  "packs/typescript/typeorm/commands/{typeorm,typeorm-ts-node-commonjs,typeorm-ts-node-esm}.yaml (identical)"],
 "DUP (pack data): command models are copied between managers instead of one manager's model being reused, and the copied `add` list is a union of all managers' flags. Difference: Poetry 1.x's `--optional` is a boolean flag, but the shared list makes it value-taking, so `poetry add --optional requests` reads `requests` as the flag's value: no package is seen and the package-add ask does not fire; pipx's `--suffix`/`--pip-args` and pipenv's `--categories` are accepted by `uv add` the same way. `uv pip install` must follow pip's flags by hand.",
 "drift")

add("tool operations of each version range",
 ["packs/python/tools/ruff.yaml (18 of 22 op entries in later ranges identical to the previous range)",
  "packs/typescript/biome/tools/biome.yaml (11 of 15)",
  "packs/python/uv/tools/uv.yaml (8 of 10)",
  "packs/typescript/bun/tools/bun.yaml (6 of 10)",
  "packs/typescript/eslint/tools/eslint.yaml:59-80 (ranges 9.0.0 and 10.0.0 ops identical)",
  "packs/python/mypy/tools/mypy.yaml, packs/typescript/prettier/tools/prettier.yaml, packs/typescript/tools/tsc.yaml (whole ops identical across a boundary kept for migration/config)",
  "packs/python/isort/tools/isort.yaml, packs/typescript/yarn/tools/yarn.yaml"],
 "DUP (pack data shape): each `versions.ranges[]` must restate every op (spec 06 `versions`), so a range split for a migration guide or a config change copies the whole op table: 72 of 111 op entries in later ranges are verbatim copies of the previous range. A fix to one op's words (e.g. eslint's `--no-warn-ignored`) must be repeated in each range; ranges could inherit the previous range's ops and state only what changed, or migrations/config could hang off a version boundary instead of a range.",
 "drift")

add("operation table of a tool family",
 ["packs/python/black/tools/black.yaml, packs/python/isort/tools/isort.yaml, packs/typescript/prettier/tools/prettier.yaml (operations identical: format/format-check/format-files)",
  "packs/typescript/{npm,pnpm,yarn}/tools/*.yaml (operations lock/lock-check/sync identical)",
  "packs/python/pytest/tools/pytest.yaml, packs/typescript/vitest/tools/vitest.yaml (operations test/test-changed/test-files identical)",
  "packs/terraform/tools/terraform.yaml, packs/terraform/tools/tofu.yaml (read block identical, 448 chars)",
  "packs/typescript/typeorm/tools/typeorm-ts-node-commonjs.yaml, typeorm-ts-node-esm.yaml (bodies identical after comments)"],
 "DUP (pack data): an operation's declaration (rest/files/stdin/formats) is a kind-level contract (a formatter, a package manager, a test runner) restated per tool; tofu's reader and the two typeorm binaries' whole files are copies. A kind template or `like: <tool>` would own them; today a reader fix to terraform's validate lines must be copied to tofu.",
 "drift")

add("which TypeORM binary runs a data source",
 ["packs/typescript/typeorm/rules/migration-present.yaml (shell: picks typeorm-ts-node-esm or -commonjs by @esm-modules role and extension)",
  "packs/typescript/typeorm/tools/typeorm-ts-node-{commonjs,esm}.yaml, typeorm.yaml"],
 "INV2: 'which binary runs a tool' is the ToolResolver's (terraform/tofu use the tool file's `pick`), but the TypeORM rule decides it in a shell script from the role list and file extension. Any other rule calling TypeORM would re-derive it; three tool files exist only to name three binaries.",
 "drift")

add("project declares a package (in pack shell)",
 ["packs/python/pytest/rules/run.yaml:9 (grep -qi pytest-testmon pyproject.toml uv.lock)",
  "packs/typescript/playwright/rules/axe.yaml:6 (grep '\"@axe-core/playwright\"' package.json)",
  "packs/typescript/vue/rules/typecheck.yaml:8-9 (grep tsconfig.json for .nuxt/ and references)",
  "packs/typescript/better-auth/rules/schema-check.yaml (grep the config for adapter imports)"],
 "INV2 (dependency facts / conditions own it): shell scripts grep manifest text instead of a `dep:` condition. Input: a Poetry project declaring pytest-testmon under [tool.poetry.group.dev.dependencies] works (pyproject.toml), but one declaring it in requirements-dev.txt with a pdm.lock/poetry.lock and no uv.lock is not seen, so the run falls back to test-files; a `\"@axe-core/playwright\"` mention in package.json `scripts` text is mistaken for the dependency.",
 "drift")

add("repository files of a rule's whole run",
 ["packs/typescript/library/rules/{exports-map,types-condition-first}.yaml (whole: git ls-files package.json '*/package.json'; files: {files}; script body duplicated)",
  "packs/typescript/pnpm/rules/settings-location.yaml, packs/typescript/tailwind/rules/{apply-reference,no-double-wrapped-color}.yaml (same whole/files pair)",
  "packs/terraform/rules/state-not-committed.yaml, packs/typescript/vitest/rules/no-workspace-file.yaml, packs/typescript/prisma/rules/{client-generator,generator-output,migration-lint}.yaml, packs/typescript/rules/no-ignore-deprecations.yaml, packs/typescript/eslint/rules/flat-config-only.yaml, packs/typescript/astro/rules/*.yaml, packs/typescript/react/rules/view-transition-reduced-motion.yaml, packs/python/sqlalchemy/rules/asyncio-extra.yaml, packs/typescript/bun/rules/test.yaml (20 files with git ls-files/git grep)"],
 "DUP + INV2: the files a whole run covers are re-listed with `git ls-files <globs>` instead of the rule's scope (ProjectFacts' repository files and roles), and the script body is written twice (whole loop vs {files} loop). Difference: a committed vendor/acme/package.json is outside scope `**/package.json` (vendored is reached only by naming it), so the after-edit `files` run never reports it, but the whole run's git ls-files does; turning a scope glob into a role leaves the git ls-files copy stale.",
 "drift")

add("migrations directory of an ORM",
 ["packs/typescript/prisma/roles/prisma-migrations.yaml, prisma-migration-sql.yaml (from package.json prisma.schema: {dir}/migrations/**) [owner]",
  "packs/typescript/prisma/rules/migration-lint.yaml:2,7,9 (scope, git ls-files 'prisma/migrations/*/migration.sql', when_changed prisma/migrations/**) [copy]",
  "packs/typescript/prisma/rules/migration-present.yaml (when: files prisma/migrations/**) [copy]",
  "packs/typescript/prisma/tools/prisma.yaml:43 (migrations-check: --from-migrations prisma/migrations --to-schema prisma/schema.prisma) [copy]"],
 "DUP with DIFFERENCE: the role is config-aware, the rules and tool op hard-code the default path. Input: package.json `\"prisma\": {\"schema\": \"db/schema.prisma\"}` with migrations in db/migrations/: applied-migrations and destructive-migration (via @prisma-migrations) watch db/migrations, while migration-lint lints nothing (prisma/migrations does not exist), and migrations-check compares a missing prisma/migrations with a missing prisma/schema.prisma.",
 "defect")

add("rules repeated per migration tool",
 ["packs/sql/rules/applied-migrations.yaml, packs/python/django/rules/applied-migrations.yaml, packs/typescript/prisma/rules/applied-migrations.yaml, packs/typescript/drizzle/rules/applied-migrations.yaml, packs/python/sqlalchemy/alembic/rules/applied-migrations.yaml",
  "packs/sql/rules/migration-lint.yaml, packs/typescript/drizzle/rules/migration-lint.yaml, packs/typescript/prisma/rules/migration-lint.yaml (latest migration = sort | tail -n 1 in shell, 3 copies)",
  "packs/typescript/{drizzle,prisma,mikro-orm,typeorm}/rules/migration-present.yaml"],
 "DUP (pack data): applied-migrations is the same `files.immutable` rule five times with only the role and wording changed (drizzle adds `matching`); 'latest migration of a role' is computed by three shell pipelines. Roles support part_of (test-files, vendored), so a `migrations` parent role with one code-pack rule would own it. Wording drift: drizzle's says text differs from the other four.",
 "drift")

add("near-duplicate rules within one pack",
 ["packs/python/rules/no-float-amount.yaml vs packs/python/rules/no-float-money.yaml (same `any` matcher, same inside, same no_match tests)",
  "packs/python/celery/rules/no-model-args.yaml vs no-sqlalchemy-model-args.yaml (rule body identical)",
  "packs/typescript/typeorm/rules/no-synchronize.yaml vs synchronize-expression.yaml (1.6 KB block identical)",
  "packs/typescript/effect/rules/no-run-inside-gen.yaml vs no-throw-in-gen.yaml (inside block identical)",
  "packs/typescript/openapi/rules/no-generated-edits.yaml vs regenerate.yaml (pair.changed/needs and tests identical)",
  "packs/python/{fastapi,litestar}/rules/no-debug-true.yaml (rule identical)",
  "packs/typescript/drizzle/rules/applied-migrations.yaml vs migration-present.yaml (no_match tests identical)"],
 "DUP: rule pairs whose matcher is the same subtree; either they are one concept reported twice on the same line (a pydantic field `grand_total: float` matches no-float-money's `grand_total` and no-float-amount's `*_total`, so one field yields a blocking finding and an advice; the type/inside matcher is the same subtree) or the shared part should be one util. Each pair must be fixed twice.",
 "drift")

add("LSP language id of a file extension",
 ["packs/typescript/tools/tsc.yaml:121 {ts: typescript, ..., '*': javascript}",
  "packs/typescript/tools/typescript-language-server.yaml:39 [copy]",
  "packs/typescript/tools/typescript-native.yaml:32 [copy]",
  "packs/typescript/eslint/tools/eslint.yaml:168 [copy]",
  "packs/typescript/tools/tsc.yaml:135 (tsserver's ScriptKind map TS/TSX/JS)",
  "packs/python/tools/ty.yaml:108, packs/python/tools/ruff.yaml:325 ({'*': python})",
  "packs/typescript/ecosystem.yaml languages.typescript.files / parses, packs/typescript/data/comments.yaml typescript.files (extension list, 2 copies)",
  "packs/typescript/{eslint/tools/eslint,tools/typescript-language-server,tools/typescript-native}.yaml serve.types.watch [ts, tsx, mts, cts, js, jsx, mjs, cjs] (3 copies)",
  "packs/code/tools/serena.yaml:28-30 exts, packs/code/roles/serena-code.yaml patterns (stated twice, 'the role serena-code lists the same')"],
 "DUP (pack data): a language's file extensions and their LSP language ids are a language fact (ecosystem `languages`) restated in every server block, the watch lists, the comments data and Serena's table + role. Difference: the ecosystem's typescript language includes .mjs/.cjs, but Serena's exts and serena-code patterns omit them, so `cat src/x.mjs` does not count toward code/use-serena; a new extension (.mtsx) must be added in ~8 places.",
 "drift")

add("native TypeScript language server",
 ["packs/typescript/tools/tsc.yaml:111-124 (server `tsc --lsp`, run from @typescript/typescript-{platform}-{arch}/lib/tsc or bin/tsc, version min 7)",
  "packs/typescript/tools/typescript-native.yaml:23-40 (server also named `tsc --lsp`, run from node_modules/@typescript/*/lib/tsc)",
  "packs/typescript/tools/typescript-language-server.yaml (serve.types block shape and capabilities identical to typescript-native's)"],
 "DUP: how to start TypeScript 7's own language server is declared twice under the same server name with different executable lookups and capability sets (one for the types engine, one for Serena), against the approved 'a running server is THE shared resource' design. Likely difference (not run): the two executable lookups differ (tsc.yaml: the typescript package's `@typescript/typescript-{platform}-{arch}/lib/tsc` or bin/tsc; typescript-native: `node_modules/@typescript/*/lib/tsc` or the pinned copy), so on a TypeScript 7 project Serena and the types engine may each start their own native server on the same root.",
 "drift")

add("test dependency versions of a pack's rule tests",
 ["packs/**/rules/*.yaml tests.deps (671 entries, 172 packages, 42 packages at more than one version)",
  "e.g. pypi fastapi 0.162.0 (13 rules) vs 0.165.2 (5); sqlalchemy 2.0.59 (17) vs 2.0.44 (11); pytest 9.2.0 (18) vs 8.4.0/8.4.2; npm @types/node 24.10.1 (13) vs 26.6.11 (4); astro 5.0.0/5.13.0/6.0.0/7.4.14; typescript 5.0.2/5.9.2/5.9.3/6.0.2/7.0.2; next 16.0.0 (44) vs '16' (1)",
  "packs/typescript/tools/tsc.yaml:144 (tests.defaults typescript 5.9.3: the only pack-level default)"],
 "DUP + LIT (pack data): each rule test pins its own versions of the pack's framework; there is no pack-level owner (only tsc's serve.types.tests.defaults). Some differences are intentional (a rule about Django 4.2 storages), most are drift (fastapi 0.162.0 vs 0.165.2 in the same pack; next given as '16' once). A framework bump must touch dozens of files, and rules of one pack test against different releases than the pack's `versions` claims.",
 "drift")

add("ruff's default rule selection",
 ["packs/python/tools/ruff.yaml:261 (base: select = [E4, E7, E9, F], 'the rules ruff selected by default before 0.17.0') [owner]",
  "packs/python/rules/config-ratchet.yaml:13-16 (by_default: [E4, E7, E9, F] four times) [copy]",
  "packs/python/rules/config-ratchet.yaml:87 (comment restates it)"],
 "DUP + LIT: ruff's default selection is written five times in the python pack. ruff.yaml says the default changed at 0.17.0; config-ratchet keeps the pre-0.17 set as 'the default without a selection', so on ruff >= 0.17 a project with no `select` that adds an ignore for a code in the new default set is not reported as loosening (if 0.17's default indeed grew). Either way the four copies cannot move with ruff's ranges.",
 "drift")

add("config files of a type checker",
 ["packs/python/rules/config-ratchet.yaml:55-57,63,79-81 (mypy.ini, .mypy.ini, [tool.mypy], pyrightconfig.json, [tool.pyright], [tool.basedpyright], [tool.coverage])",
  "packs/python/mypy/tools/mypy.yaml (no config.locations)",
  "packs/python/rules/config-ratchet.yaml:9,22 (config: ruff / config: pytest: delegate to the tool's locations) [the owned pattern]"],
 "DUP: the ratchet reaches ruff and pytest through their tool's `config` (owner), but mypy's, pyright's and coverage's config files are listed inline because their tool files declare no config locations; the mypy pack and the ratchet can disagree on where mypy is configured (setup.cfg [mypy] is read by mypy and absent from both).",
 "drift")

add("code files of a Serena language",
 ["packs/code/roles/serena-code.yaml:4-25 (eleven config entries identical but for the language id and extension)",
  "packs/code/tools/serena.yaml:27-38 (languages: id, exts)"],
 "DUP (pack data): serena-code repeats one 3-line block per language (same capture regex prefix) and restates serena.yaml's id->exts table; adding a language to Serena requires editing both, and the role's regex text (`# Written by the project's tooling`) duplicates the header written in serena.yaml files.project.yml.",
 "drift")

add("credential file names",
 ["packs/secrets/roles/credential-files.yaml files",
  "packs/docker/setups/dockerignore/setup.yaml actions[1].ignore.patterns (same 160-char list) [copy]"],
 "DUP (pack data): the dockerignore setup pastes the credential-files role's globs instead of referencing @credential-files; a new key format added to the role is not kept out of Docker build contexts.",
 "drift")

add("activation of ecosystem signals vs setups",
 ["packs/python/poetry/ecosystem.yaml signals python.pm rank 20 (files poetry.lock in unit, project) vs packs/python/poetry/setups/environment/setup.yaml when",
  "packs/python/pdm/ecosystem.yaml vs packs/python/pdm/setups/environment/setup.yaml",
  "packs/python/uv/ecosystem.yaml vs packs/python/uv/setups/environment/setup.yaml"],
 "DUP: the setup re-tests the lock file the python.pm fact already decided from it; the setup could be conditioned on `facts: {python.pm: poetry}`. Difference: a project with both uv.lock and poetry.lock gets one python.pm by rank (uv at rank 10 before poetry at 20), yet both the uv and poetry environment setups' conditions hold.",
 "defect")

json.dump({"modality":"pack data: blocks and shapes repeated across packs/**/*.yaml that an engine mechanism or shared data should own, and engine code special-casing a pack, tool, language or package","candidates":C},open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/conv/r1-2.json','w'),indent=1)
print(len(C))
