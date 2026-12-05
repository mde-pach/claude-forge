# Pack migration report

`design/rework/migration/migrate.py` rebuilds `packs/` from `old/packs/` (`python3 -I
design/rework/migration/migrate.py`); `check.py` checks the result (`python3 -I
design/rework/migration/check.py`: `ok`). This report summarises `log.json` of the last run: 1443 files, 231 packs,
720 rules, 92 policies, 146 capabilities, 65 tools, 68 command models, 18 setups.

The run applies resolutions 1–80 of `design/rework/R0-resolutions.md`; the spec (`spec/*.md`) has 58–80 folded in.

## Remaining gaps

None: `log.json` has no `spec-gap` and no `unmapped` entry, and `shell_pending` is empty. Every gap the R4 groundwork
logged (48 `spec-gap`, plus the shell rewrites that lost skip notes, a state file, a presence check and the cooldown) is
closed by resolutions 63–73 as below.

Choices made while closing them, for the owner to confirm:

- **R64, the `files` atom's `in`.** The gap was `files` atoms needing `in: [unit, project]` (a lock at the workspace
  root). The spec gives `files` the map form `files: {globs: [glob], in: [unit | project]}`, the `in` every other
  file atom takes (03 Formats). R64's wording (`in: <dir>`, a path prefix) and the forge-packs crate's
  `FilesIn.within: String` read it as a directory prefix instead, which does not express a root lock; one of the two
  must change.
- **R73, the marker's spelling.** The field is `formatter_config`, like the other markers (`non_source`,
  `tool_cache`); the crate already reads `formatter_config`.
- **Beyond 58–73, two small spec clarifications** the migrated packs need (05 Formats): `ini` `section: ''` is the
  keys before the first section header (`.npmrc`); `ignore` `unless` is a list of regexes (v1 had one per group of
  patterns, so the dockerignore step is two actions). Two extension `what`s that named `{settings}`/`{added}` were
  reworded to the existing `{files}`-only rule.
- `new-deps` gets v1's constant cooldown (259200 s) in `with`, not a setting: v1 never read it from `forge.yaml`.
- `data/related.yaml`'s `turn: true` is dropped: 04.129 maps by `named` and `related` only.

## Changes from resolutions 63–73

| Change | Count |
|---|---|
| code options moved to `options` (R65) | 7 |
| command models sharing a tool's id (R63) | 17 |
| data table as map (R67) | 1 |
| files atom with in (R64) | 14 |
| files_via: tool (R68) | 2 |
| ignore.per with file (R71) | 1 |
| operations declared selects_files (R68) | 3 |
| serve.types.code (R66) | 2 |
| table rules: rows `-` -> {present} and {id} -> {key} (R67) | 2 |
| tool enforcement with options (R65) | 5 |
| yaml top-level key (R71) | 2 |
| {lock[…]} -> {locks[…]} (R72) | 5 |

- R63: the 17 command models sharing a tool's id are kept as they are; the 17 `spec-gap` entries are gone.
- R65: ESLint/oxlint `rules.<code>: [level, opts]` and Biome `{level, options}` leave `settings` for
  `options: {<code>: <value>}`, keyed by the code as `codes` spells it (oxlint `typescript(rule)`).
- R67: `data/models.yaml` is keyed by model id; the table rules use `{key}` and `rows: {f: {present: true|false}}` in
  place of v1's `-` / `!-`.
- R68: `python/pytest/run` maps through `files_via: {data: pytest}`; jest's and vitest's `run` use `files_via: tool`
  with `test-changed` declared `selects_files: true` (pytest's too, called through `{op:}`).
- R69: 10 v1 skip notes are back as exit 77 with the reason on stdout (`python/django/makemigrations` ×2,
  `python/library/py-typed`, `typescript/angular/typecheck`, `typescript/better-auth/schema-check` ×3,
  `typescript/prisma/migration-present`, `typescript/typeorm/migration-present`, `typescript/vue/typecheck`);
  `typescript/typecheck` keeps its build info in `{state_dir}`. No rule needs `{setting.<key>}` yet.
- R70: `python/project-table` is a `keys` assert `present: required` on `project.requires-python`.
- R71: pnpm's and yarn's `yaml` actions set a top-level key; dockerignore's `per` is `{role: dockerfile, file:
  ["{path}.dockerignore", "{dir}.dockerignore", .dockerignore]}`, and v1's `skip` is an `unless` of each action.
- R72: `data/lock.yaml` is `data/locks.yaml` (5 packs); `{lock[js.pm].exec}` is `{locks[js.pm].exec}`.
- R73: `code/formatter-configs` carries `formatter_config: true`.

## Changes from resolutions 75–80 (forge-packs, R2)

`cargo run -p forge-packs --example load_packs` loads the bundled packs with every grammar present and prints the
issues by kind. Left: 41 × 02.40 (no extension registry yet), 4 × 02.38 (below), 49 warnings (02.60, rules without
tests).

| Change | Count |
|---|---|
| POSIX classes -> Rust regex syntax (R77) | 149 files |
| `false` markers dropped (R78) | 3 files |
| rules renamed off a pack id (R76) | 3 |
| grep unless `column: id` -> the record's key (R67) | 1 |
| fails_on: environment -> machine | 1 |
| dialect: eslint-flat -> js-module | 1 |

- R76: `typescript/biome`, `typescript/eslint`, `typescript/oxlint` were both packs and rules of `typescript`; the
  rules are `typescript/<tool>-checks`.
- R77: `[[:space:]]` is `\s`, `[^[:space:]]` `\S`, `[:alnum:]` in a class `A-Za-z0-9`; a literal `[` or leading `]`
  in a class is escaped. Shell enforcements keep their POSIX text (their `grep`/`sed` is the shell's).
- `typescript/bun` `tool_runs`: `node_run: [bun, run, {tool}]` is dropped (03's Tool run has no runtime launch, so
  06.21 has no format): under Bun, Playwright runs with `bun run --bun`. Dropping `node_run` also makes `bun` a value of
  `js.pm` again (the file was refused, so its signals were not read).
- 02.38, left for the loader (an engine change): `squawk` is named by squawk's reader `keep: squawk.blocking` (06
  Formats), which the loader does not count; `related` by `files_via: {data: pytest}` (R79, not checked at load
  yet); `test-blocks` (python, typescript) is read by the engine function `test-edits`, which no format names.

## All counts

| Change | Count |
|---|---|
| adapters -> commands only | 31 |
| add-dev operations added | 5 |
| builtins -> data | 24 |
| capabilities | 146 |
| capability when -> Condition | 8 |
| code entries (check) | 20 |
| code entries (form) | 5 |
| code entries (lock-reader) | 6 |
| code entries (modules) | 1 |
| code entries (names) | 2 |
| code entries (prepare) | 1 |
| code entries (sandbox-value) | 1 |
| code entries (setup-action) | 2 |
| code entries (type-service) | 2 |
| codes.history -> codes.renames | 13 |
| command models | 68 |
| command models: aliases | 35 |
| data names kebab-cased | 13 |
| detect -> when | 229 |
| direct regex dropped or -> subcommands | 5 |
| dropped default/child level | 229 |
| dropped id/name/tool | 1261 |
| ecosystem.yaml | 16 |
| engine -> settled_by: types | 1 |
| examples -> tests | 828 |
| files moved (D3 placement) | 12 |
| files with moved ids rewritten | 2 |
| findings -> read | 23 |
| fix (from fix_run) | 1 |
| forge_config -> config | 6 |
| ignore actions split per v1 group | 1 |
| import-names.yaml -> ecosystem import_names | 1 |
| ini with section '' (key=value lines, 05 Formats) | 1 |
| init/ -> setups (template) | 3 |
| languages/ -> ecosystem languages | 4 |
| launchers -> tool_runs | 2 |
| libraries -> when | 2 |
| manual files (overlay) | 2 |
| models.tsv -> data/models.yaml | 1 |
| norm when -> Condition | 30 |
| norms | 260 |
| offers -> setups | 15 |
| pack.yaml | 230 |
| packs created (D3) | 1 |
| pick -> substitutes | 2 |
| plugin -> version.cached: false | 1 |
| policies | 90 |
| policies from merges | 2 |
| policies merged (per-runner duplicates) | 9 |
| ranges -> versions + operations | 57 |
| role markers | 10 |
| roles | 64 |
| rule when -> Condition | 65 |
| rules | 729 |
| rules deleted (deprecated) | 2 |
| rules from merges | 3 |
| rules merged (per-runner duplicates) | 12 |
| run: ${FORGE_FILES:-…} split into whole + files | 3 |
| run: extension action | 18 |
| run: function action | 10 |
| run: shell kept (mechanical fixes) | 35 |
| run: tool action | 46 |
| scope.paths -> scope.files | 7 |
| session_path -> provision.expose.when | 1 |
| setup templates | 2 |
| severity: advice | 151 |
| shell rules rewritten | 31 |
| signals -> when | 61 |
| stand_in (ast-grep beside tool) | 8 |
| switch_off -> config.off | 2 |
| test fixtures: forge.yaml updated | 8 |
| test-blocks.yaml -> data/test-blocks.yaml | 2 |
| tool enforcement with settings | 25 |
| tool enforcements | 57 |
| tool targets merged | 285 |
| tools | 65 |

## Files not migrated cleanly

### Hand-written (manual overlay)

- `packs/code/rules/use-serena.yaml`: history/after_edit: hand-written (manual/)
- `packs/python/uv/rules/lock-sync.yaml`: history/after_edit: hand-written (manual/)

### Shell enforcements rewritten by hand: review

- `packs/git/rules/large-files.yaml`: `unless_attribute` value form (name or name=value) is not specified in 04.62
- `packs/kubernetes/rules/kube-linter.yaml`: kube-manifests was a file lister for forge_do; a v2 extension is a check, so it now runs kube-linter's lint on the manifests it finds (extension change for the code porters)
- `packs/openapi/rules/lint.yaml`: openapi-specs was a file lister for forge_do; it now runs redocly lint (redocly.yaml or no Spectral ruleset) and/or spectral lint (a .spectral.* ruleset) on the OpenAPI documents it finds
- `packs/python/pytest/rules/run.yaml`: data/related.yaml's `turn: true` (at Stop, the turn's reverted test edits count too) is dropped: 04.129 maps files by `named` and `related` only
- `packs/python/sqlalchemy/alembic/rules/migration-lint.yaml`: squawk-alembic's whole run (the heads' revision files, found with forge_do alembic heads) moves into the extension
- `packs/typescript/mcp/rules/no-new-v1-sdk.yaml`: review: forge_pkg_deps diff became keys no-new-entries on one dependency key (absent: empty for created package.json)
- `packs/typescript/react/rules/no-create-react-app.yaml`: review: as typescript/mcp/no-new-v1-sdk
- `packs/typescript/nestjs/rules/same-major.yaml`: review: same-major without `with` (the matched entries compared with one another) is not spelled out in 04.53
- `packs/typescript/npm/rules/no-exotic-deps.yaml`: review: a changed value (registry -> git URL) must count as a new entry of no-new-entries with values_matching
- `packs/typescript/better-auth/rules/schema-check.yaml`: review: {fact:db.host} is a machine fact read in a shell (run time, 04.73)
- `packs/typescript/prisma/rules/destructive-migration.yaml`: the v1 shell filtered drops the user accepted by grepping forge.yaml; v2's accept handles approval (07), so prisma-drops reports every drop

### Model changes

- `packs/code/rules/use-serena.yaml`: once -> behaviour policy (hand-written)
- `packs/code/rules/use-serena.yaml`: once -> behaviour policy (hand-written)
- `packs/code/rules/use-serena.yaml`: once -> behaviour policy (hand-written)
- `packs/python/huggingface/rules/no-huggingface-cli.yaml`: split: the guard part is policy python/huggingface/no-huggingface-cli-command
- `packs/typescript/jest/rules/no-test-path-pattern.yaml`: split: the guard part is policy typescript/jest/no-test-path-pattern-command
- `packs/typescript/node/rules/no-ts-node.yaml`: split: the guard part is policy typescript/node/no-ts-node-command
- `packs/typescript/npm/rules/no-exotic-sources.yaml`: split: the guard part is policy typescript/npm/no-exotic-sources-command
- `packs/docker/compose/pack.yaml`: offer_code.services.compose-services -> setup-action (setup-service dropped by R49)
- `packs/docker/builtins/records.yaml`: records key dockerfile -> data/dockerfile.yaml (04.38)
- `packs/python/setups/install-ruff/setup.yaml`: add.with: the unit's package manager's `add-dev` operation adds (05.82)
- `packs/docker/compose/setups/python-testcontainers/setup.yaml`: when.services: the compose-services setup action decides (setup-service dropped, R49)
- `packs/docker/compose/setups/python-testcontainers/setup.yaml`: add.with: the unit's package manager's `add-dev` operation adds (05.82)
- `packs/python/setups/ruff-config/setup.yaml`: init/ruff.toml (forge init) -> a setup with a template action
- `packs/python/pytest/setups/setup/setup.yaml`: `what` 'set {settings} in {file}' -> 'set pytest's plugins, strictness and warning filters in {files}' (05: only {files}; the extension's own texts keep theirs)
- `packs/typescript/biome/setups/install/setup.yaml`: add.with: the unit's package manager's `add-dev` operation adds (05.82)
- `packs/typescript/setups/install-typescript/setup.yaml`: add.with: the unit's package manager's `add-dev` operation adds (05.82)
- `packs/typescript/setups/test-runner/setup.yaml`: `what` 'add {added} to {file}' -> 'make the test runners shuffle the tests and load the setup that refuses other hosts, in {files}' (05: only {files}; the extension's own texts keep theirs)
- `packs/docker/compose/setups/typescript-testcontainers/setup.yaml`: when.services: the compose-services setup action decides (setup-service dropped, R49)
- `packs/docker/compose/setups/typescript-testcontainers/setup.yaml`: add.with: the unit's package manager's `add-dev` operation adds (05.82)
- `packs/typescript/biome/setups/biome-config/setup.yaml`: init/biome.json (forge init) -> a setup with a template action
- `packs/typescript/setups/tsconfig/setup.yaml`: init/tsconfig.json (forge init) -> a setup with a template action
- `packs/python/uv/tools/uv.yaml`: add-dev operation ['add', '--dev'] added to every range (05.82; versions unverified)
- `packs/typescript/npm/tools/npm.yaml`: add-dev operation ['install', '--save-dev'] added to every range (05.82; versions unverified)
- `packs/typescript/pnpm/tools/pnpm.yaml`: add-dev operation ['add', '--save-dev'] added to every range (05.82; versions unverified)
- `packs/typescript/yarn/tools/yarn.yaml`: add-dev operation ['add', '--dev'] added to every range (05.82; versions unverified)
- `packs/typescript/bun/tools/bun.yaml`: add-dev operation ['add', '--dev'] added to every range (05.82; versions unverified)

### Not merged

- `no-new-skip` (the per-runner rules stay apart): runner-specific ast-grep patterns and scopes (04.29: one ast-grep enforcement per rule)
- `no-mock-increase` (the per-runner rules stay apart): runner-specific ast-grep patterns and scopes (04.29: one ast-grep enforcement per rule)
- `no-fewer-expects` (the per-runner rules stay apart): runner-specific ast-grep patterns and scopes (04.29: one ast-grep enforcement per rule)
- `no-conditional-expect` (the per-runner rules stay apart): runner-specific ast-grep patterns and scopes (04.29: one ast-grep enforcement per rule)
- `no-tautological-expect` (the per-runner rules stay apart): runner-specific ast-grep patterns and scopes (04.29: one ast-grep enforcement per rule)

### Deleted

- `packs/docker/compose/rules/env-not-committed.yaml`: deprecated rule (replaced by secrets/env-not-committed): R14 drops `deprecated`
- `packs/typescript/hono/rules/cors-credentials-wildcard.yaml`: deprecated rule (replaced by typescript/cors-credentials-wildcard): R14 drops `deprecated`

### Dropped

v1 fields with no v2 place (texts a v2 field now derives, helper names the guard reads from parsed commands):

- `packs/docker/setups/dockerignore/setup.yaml`: step added: the secret files it did not exclude; step what_created: create {files} excluding .env files (not the templates), private keys, keystores and credential files
- `packs/github-actions/setups/dependabot-cooldown/setup.yaml`: step added: cooldown default-days 7
- `packs/kubernetes/helm/tools/helm.yaml`: run_by: ['forge_helm'] (the guard and 04.75 read parsed command positions)
- `packs/python/import-linter/tools/lint-imports.yaml`: run_by: ['forge_import_linter'] (the guard and 04.75 read parsed command positions)
- `packs/python/tools/ty.yaml`: types_engine.server (ty): no field in 06 serve.types
- `packs/python/uv/tools/uv.yaml`: run_by: ['forge_lock uv'] (the guard and 04.75 read parsed command positions)
- `packs/python/ecosystem.yaml`: language types.says (ty): no field in 03 Language.types
- `packs/python/uv/setups/setup/setup.yaml`: step added: [tool.uv] exclude-newer and required-version; step done: uv.lock created; step done: uv.lock updated
- `packs/typescript/bun/tools/bun.yaml`: run_by: ['forge_lock bun'] (the guard and 04.75 read parsed command positions)
- `packs/typescript/bun/setups/setup/setup.yaml`: step added: [install] minimumReleaseAge = 604800; tool step shown: bun install --lockfile-only; step done: bun.lock created
- `packs/typescript/bun/setups/text-lock/setup.yaml`: tool step shown: bun install --save-text-lockfile --frozen-lockfile --lockfile-only; tool step error_lines: True; step done: bun.lock created from bun.lockb
- `packs/typescript/npm/tools/npm.yaml`: run_by: ['forge_lock npm'] (the guard and 04.75 read parsed command positions); named: command (the guard and 04.75 read parsed command positions)
- `packs/typescript/npm/setups/setup/setup.yaml`: step added: min-release-age=7; step added: devEngines.packageManager npm >=11.10.0 (onFail: warn); tool step shown: npm install --package-lock-only; step done: package-lock.json created; tool step shown: npm install --package-lock-only; tool step check: lock-check; step done: {file} updated
- `packs/typescript/tools/tsc.yaml`: types_engine.server (TypeScript): no field in 06 serve.types
- `packs/typescript/ecosystem.yaml`: language types.says (the project's TypeScript): no field in 03 Language.types; language types.deprecated (True): no field in 03 Language.types; language types.says (the project's TypeScript): no field in 03 Language.types; language types.deprecated (True): no field in 03 Language.types
- `packs/typescript/pnpm/tools/pnpm.yaml`: run_by: ['forge_lock pnpm'] (the guard and 04.75 read parsed command positions); named: command (the guard and 04.75 read parsed command positions)
- `packs/typescript/pnpm/setups/setup/setup.yaml`: step added: minimumReleaseAge: 10080; tool step shown: pnpm install --lockfile-only; step done: pnpm-lock.yaml created
- `packs/typescript/yarn/tools/yarn.yaml`: run_by: ['forge_lock yarn'] (the guard and 04.75 read parsed command positions); named: command (the guard and 04.75 read parsed command positions)
- `packs/typescript/yarn/setups/setup/setup.yaml`: step added: npmMinimalAgeGate: 10080; tool step shown: yarn install --mode=update-lockfile; step done: yarn.lock created
- `packs/python/pytest/data/related.yaml`: `turn: true` (at Stop, the turn's reverted edits of the entry's files count too): 04.129 has no such mapping

### Generated

65 tool descriptions written where v1 adapters had none, and these action `what`s:

- `packs/python/setups/install-ruff/setup.yaml`: action without `what`: 'add ruff as a development dependency'
- `packs/docker/compose/setups/python-testcontainers/setup.yaml`: action without `what`: 'add testcontainers, with the modules of the Compose services, as a development dependency'
- `packs/typescript/bun/setups/text-lock/setup.yaml`: action without `what`: 'delete bun.lockb'
- `packs/typescript/npm/setups/setup/setup.yaml`: action without `what`: 'run npm's lock'
- `packs/typescript/biome/setups/install/setup.yaml`: action without `what`: 'add biome as a development dependency'
- `packs/typescript/setups/install-typescript/setup.yaml`: action without `what`: 'add tsc as a development dependency'
- `packs/docker/compose/setups/typescript-testcontainers/setup.yaml`: action without `what`: 'add testcontainers, with the modules of the Compose services, as a development dependency'

### To check

- `packs/secrets/rules/no-credential-files.yaml`: scope.paths ['/**'] folded into scope.files
- `packs/python/tools/ruff.yaml`: rename AIR002 <- ['AIR301']: `since` 0.13.0 is v1's availability release, not the rename's
- `packs/python/tools/ruff.yaml`: rename AIR301 <- ['AIR302']: `since` 0.13.0 is v1's availability release, not the rename's
- `packs/python/tools/ruff.yaml`: rename AIR302 <- ['AIR303']: `since` 0.13.0 is v1's availability release, not the rename's
- `packs/python/tools/ruff.yaml`: rename S704 <- ['RUF035']: `since` 0.10.0 is v1's availability release, not the rename's
- `packs/python/tools/ruff.yaml`: rename TRY203 <- ['TRY302']: `since` 0.1.4 is v1's availability release, not the rename's

## Code references for the code porters

Every code entry of the bundled packs, with the items that name it.

| Kind | Name | Pack | Referenced by | Note |
|---|---|---|---|---|
| `check` | `alembic-fk-index` | `python/sqlalchemy/alembic` | `python/sqlalchemy/alembic/fk-index` |  |
| `check` | `condor` | `python` | `python/no-dead-code` |  |
| `check` | `docker-nonroot` | `docker` | `docker/non-root-user` |  |
| `check` | `docs-mentions` | `docs` | `docs/changed-identifiers` |  |
| `check` | `drf-permissions` | `python/django/drf` | `python/django/drf/permission-classes` |  |
| `check` | `env-example-py` | `python` | `python/env-example` |  |
| `check` | `env-example-ts` | `typescript` | `typescript/env-example` |  |
| `check` | `helm` | `kubernetes/helm` | `kubernetes/helm/lint` |  |
| `check` | `import-linter` | `python/import-linter` | `python/import-linter/contracts` |  |
| `check` | `kube-manifests` | `kubernetes` | `kubernetes/kube-linter`, `kubernetes/rbac-advice` | was a v1 file lister; now a check running kube-linter `lint` (with `checks`) on the manifests it finds |
| `check` | `new-deps` | `supply-chain` | `supply-chain/new-npm-dep-exists`, `supply-chain/new-pypi-dep-exists` | `with: {ecosystem, cooldown_seconds: 259200}` (v1's constant `$FORGE_COOLDOWN_SECONDS`) |
| `check` | `openapi-specs` | `openapi` | `openapi/lint`, `openapi/no-breaking` | was a v1 file lister; now a check: `check: lint` (redocly and/or spectral) or `check: breaking` (oasdiff) |
| `check` | `pinned-requirements` | `python/pip` | `python/pip/pinned-requirements` |  |
| `check` | `prisma-drops` | `typescript/prisma` | `typescript/prisma/destructive-migration` | reports every drop; accepting one is `forge.yaml` `accept` (07), no longer the extension's |
| `check` | `public-api-py` | `python/library` | `python/library/deprecation-shim` |  |
| `check` | `public-api-ts` | `typescript/library` | `typescript/library/deprecation-shim` |  |
| `check` | `snapshot-stale` | `typescript` | `typescript/snapshot-stale` |  |
| `check` | `squawk-alembic` | `python/sqlalchemy/alembic` | `python/sqlalchemy/alembic/migration-lint` | its whole run (the heads' revision files, v1 `forge_do alembic heads`) moves into the extension |
| `check` | `testcontainers-advice` | `docker/compose` | `docker/compose/tests-use-testcontainers` |  |
| `check` | `tflint` | `terraform` | `terraform/tflint` |  |
| `form` | `constraints` | `python` | `python/pipenv dependencies`, `python/poetry dependencies` |  |
| `form` | `pin` | `typescript` | `typescript dependencies` |  |
| `form` | `ranges` | `typescript` | `typescript dependencies` |  |
| `form` | `requirements` | `python` | `python dependencies`, `python/uv dependencies` |  |
| `form` | `requirements-file` | `python` | `python/pip dependencies` |  |
| `lock-reader` | `bun-lock` | `typescript` | `typescript/bun locks` |  |
| `lock-reader` | `npm-lock` | `typescript` | `typescript/npm locks` |  |
| `lock-reader` | `pipfile-lock` | `python` | `python/pipenv locks` |  |
| `lock-reader` | `pnpm-lock` | `typescript` | `typescript/pnpm locks` |  |
| `lock-reader` | `toml-packages` | `python` | `python/pdm locks`, `python/poetry locks`, `python/uv locks` |  |
| `lock-reader` | `yarn-lock` | `typescript` | `typescript/yarn locks` |  |
| `modules` | `python-modules` | `python` | `python ecosystem pypi` |  |
| `names` | `pep503` | `python` | `python ecosystem pypi` |  |
| `names` | `scoped` | `typescript` | `typescript ecosystem npm` |  |
| `prepare` | `python-paths` | `python` | `python ecosystem pypi` |  |
| `sandbox-value` | `docker-socket` | `docker` | `testcontainers/sandbox-docker` (`"{docker-socket}"`) |  |
| `setup-action` | `compose-services` | `docker/compose` | `docker/compose/python-testcontainers`, `docker/compose/typescript-testcontainers` |  |
| `setup-action` | `settings` | `python/pytest` | `python/pytest/setup` |  |
| `setup-action` | `test-runners` | `typescript` | `typescript/test-runner` |  |
| `type-service` | `ty` | `python` | `python/ty` | named by `serve.types.code` (R66) |
| `type-service` | `typescript` | `typescript` | `typescript/tsc` | named by `serve.types.code` (R66) |
