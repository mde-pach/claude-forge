# Pack test triage (run 2, 2026-12-05)

`target/debug/claude-forge pack test --json` from the repository root: 4,843 cases, 1,325 failing rule/policy
cases (no policy case fails; the 609 capability cases are left out: they need `TYPESAFE_API_KEY`, and R165 replaces
them with recorded answers). Each failure is classified below:

| Class | Cases | Where |
|---|---|---|
| ENGINE WRONG | 1,233 | this file, by crate |
| PACK DATA WRONG | 47 | fixed in `design/rework/migration/migrate.py` (list at the end) |
| TOOL MISSING | 44 | list at the end |
| SPEC GAP | 1 | at the end |

A case's `detail` is `no finding; notes: ` for most engine groups: the run reported nothing and no note, so the
cause was found by reading the runner and replaying the case with `forge check` and `forge internal`.

## forge-app (`crates/forge-app/src/pack.rs`, the pack test runner)

- **A text case is written at a wrong path — 1,069 cases** (04.83). Example: `code/no-debug-tags-left` match[0];
  `python/boolean-trap` match[0]; `typescript/apollo/graphql-error` match[0]. Observed: no finding, no note.
  Expected: the text written "at a path in the rule's scope with the language's test extension", then judged.
  `case_path` (l.196) has three faults:
  1. a language's `example` is an **extension** (`example: py`, `ts`, `tsx`, 03 Formats: "The extension of a test
     case's file"), but `case_path` uses it as a path: a `scope: {language: python}` rule writes the text at a
     file named `py` (no extension, not a Python file, out of scope). This is most of the group (every
     rule scoped by language alone).
  2. a glob's brace set is kept: `**/*.{py,pyi,ts,…}` becomes the file `example.{py,pyi,ts,…}`.
  3. the first scope entry is taken even when it is negated (`!@python-tests` gives `tests/test_*.py`-like paths
     the scope excludes) or a role.
  Fix: `<dir>/example.<language example>` when the scope has a language; otherwise the first positive entry, its
  braces expanded to their first alternative and wildcards filled (`**/` dropped, `*` → `example`); for `@role`,
  the role's first positive pattern filled the same way; check the path is in scope (`ScopeFiles::contains`) and
  fail the case with that reason when no path is. Of these 1,069 cases, 413 are `where` rules (they will then hit
  the type-service group below) and 108 have a `when` (they then need `tests.deps`, below).
- **`tests.deps` is not written — 7 cases now, ~110 once the path is fixed** (04.83; README "Gaps"). Example:
  `python/huggingface/no-huggingface-cli` match[0], `typescript/astro/content-config-location` match[0],
  `sql/sqlfluff` match[0], `typescript/prisma/client-generator` match[0],
  `typescript/cloudflare-workers/env-types-generated` match[0]. Observed: no finding (the rule's `when: {dep: …}`
  never holds, the rule is not in the plan, so not even a skip is reported). Expected: the case's project declares
  `tests.deps` and the rule applies. The migration now gives every `when: dep` rule its `tests.deps` (35 rules).
  Fix: write each dep into the ecosystem's manifest through the ecosystem's form code (forge-sdk `FormFn`'s inverse
  is missing: an ecosystem `write` for a manifest, or a minimal manifest per ecosystem in the ecosystem file), and
  report a rule left out of the plan as a failing case ("the rule is not active here: <why>") instead of
  `no finding`.
- **A rule whose `when` names packs never applies — 29 cases** (04.84, 03 `packs` atom). Example:
  `code/no-test-edits` match[0..23] (`when: {packs: [python/pytest, typescript/vitest, …]}`),
  `code/untested-change` match[0..4]. Observed: no finding. The case's `forge.yaml` adds only the rule's own pack
  (`packs: add: [code]`), so `python/pytest` is never active. Expected (spec unclear): a case can make its rule
  apply. Fix: add the packs the rule's `when.packs` names to the case's `packs.add` (any one of them per case
  would do; adding all is simplest), or let `tests` name packs; say which in 04.83.
- **`where` rules are skipped: the type service is not started — 21 cases now, ~430 once the path is fixed**
  (04.84, 06 `types.tests`). Example: `python/pytest/no-sleep` match[0], `typescript/node/esm-globals` match[0].
  Observed: `skipped: NeedsTypeService` (a skipped case fails). Expected: type-checked rule tests run in the
  project `types.tests` describes. Fix: start the language's type service for the case repository (`types.tests:
  files, requirement, defaults`) before the turn-end run, as `forge serve` does.
- **The case's own `forge.yaml` is overwritten — 4 cases** (04.83, 07.32). Example:
  `github-actions/no-removed-jobs` no_match[2], `openapi/config-ratchet` no_match[1], `python/config-ratchet`
  no_match[6], `typescript/prisma/destructive-migration` no_match[2]. Observed: the accepted finding is reported
  (`.github/workflows/ci.yml job lint was removed …`). The case's head holds `forge.yaml` with an `accept` entry;
  `judge` (l.286–289) replaces it with `packs`/`decisions` only. Expected: the case's `forge.yaml` kept, with the
  runner's `packs.add` and `decisions` merged in. Fix: parse the case's `forge.yaml` (head, then files) and add
  the two keys to it.

## forge-check

- **A `whole` run gives a check extension no files — 56 cases** (08 Formats "Action request": `files` is "the
  run's files for this action"; 08.23). Example: `docker/non-root-user` match[0..2], `docs/changed-identifiers`,
  `kubernetes/helm/lint`, `kubernetes/kube-linter`, `kubernetes/rbac-advice`, `openapi/lint`,
  `python/django/drf/permission-classes`, `python/env-example`, `python/library/deprecation-shim`,
  `python/no-dead-code`, `python/pip/pinned-requirements`, `supply-chain/new-npm-dep-exists`,
  `supply-chain/new-pypi-dep-exists`, `terraform/tflint`, `typescript/env-example`,
  `typescript/library/deprecation-shim`, `typescript/snapshot-stale`. Observed: no finding in a change and in the
  full report (`forge check --all --rules docker/non-root-user` on a root-running Dockerfile: 0 findings).
  The extension itself works: `forge internal docker-nonroot` with `files: ["Dockerfile"]` answers the finding;
  with `files: []` it answers nothing. `crates/forge-check/src/exec/action.rs` `run_check` (l.657) passes `&[]`
  for `ActionMode::Whole`, so `request.files` is empty and every extension that iterates `call.files()` judges
  nothing. Fix: for an `Extension` (and `Function`) action in whole mode, pass the run's files in scope
  (`job.files`, which `run_mode` already computes) — only tool operations and shells take no files in whole mode.
- **`forbidden` with `sibling` + `depends_on` finds nothing — 2 cases** (04.62). Example:
  `secrets/env-not-committed` match[3] (head `.env.example` + `.gitignore: ".env"`, change `.gitignore:
  "dist/"`), match[4] (same under `api/`). Observed: no finding. Expected: the template's `.env` sibling is no
  longer ignored → finding at `.env`. `crates/forge-check/src/exec/files/forms.rs` `forbidden` (l.346–440):
  `depends_on` adds the templates under the changed `.gitignore`'s directory to `domain`, then `candidates`
  requires `has(f) && tree.exists(f)` — check that the sibling test reads the *current* ignore state
  (`tree.ignored(&sib)`, l.429) against the worktree `.gitignore`, and that a file not in the change but in
  `domain` is kept. (Also seen while replaying: with `directories: true`, `app/__pycache__/x.pyc` is reported at
  `app/` even when `app/main.py` exists: the "shallowest directory every file of which is in the set" test uses
  `project`, which excludes vendored/hidden files.)
- **An unscoped rule misses a hidden file — 1 case** (04.5). Example: `secrets/gitleaks` match[2]
  (`deploy/.envrc`). Observed: no finding. Expected: a rule without `scope` judges every file of the unit; the
  file list `files_in_scope` gives the tool omits `.envrc` (03.15 limits *globs*, not "every file"). Fix: build
  the no-scope file list from the change/listing directly, not through a `**` glob.
- **`keys` requirement and set ops find nothing — 6 cases** (04.53). Example: `typescript/nestjs/same-major`
  match[0] (a created package.json with `@nestjs/common ^11`, `@nestjs/platform-express ^10`),
  `typescript/pnpm/catalog` match[0..1] (`in-set` against `pnpm-workspace.yaml`),
  `typescript/pnpm/workspace-protocol` match[0], `typescript/npm/no-exotic-deps` match[1]. Observed: no finding.
  Expected: one finding each. Likely `crates/forge-check/src/exec/keys*` (the `/regex/` key segment with
  `same-major`, and `in-set`'s `set.file` read from the repository root). Fix: test each op on these fixtures.
- **`keys` `no-new-entries` on a scalar match — 1 case** (04.51, 04.57 Formats). Example:
  `typescript/mcp/no-new-v1-sdk` no_match[1] (`"@modelcontextprotocol/sdk": "^1.20.0"` → `"^1.32.2"`). Observed:
  `package.json:1 dependencies adds @modelcontextprotocol/sdk (v1)`. Expected: none — the base already had that
  key path's match (pairing is by what the wildcards matched). Fix: for a scalar match, an entry is the matched key
  path itself; compare presence, not the value.
- **`base: branch` in the case repository — 2 cases** (04.77, 08.15). Example: `release/changeset-present`
  match[0..1]. Observed: no finding. The case repo has one commit and the change in the worktree; the branch
  change is empty (already logged in `bugs-06-08.md`: nothing reads `policy.branch_base`). Fix: as there; in a
  one-commit repository the branch's change is the worktree against that commit.
- **A reader with no file to read is a skip — 1 case** (06.71: "a note, or nothing when no file applies").
  Example: `typescript/npm/lockfile-lint` no_match[1] (only `pnpm-lock.yaml`). Observed: `skipped: ByAction("no
  file for it to read")`, so the case fails. Expected: nothing. Fix: map "no file applies" to `Ran(Clean)` in
  `crates/forge-check/src/exec/action.rs` (where reader skips become `Skip`).
- **osv-scanner's attribution is not applied — 2 cases** (06.83, 08 attribution). Example:
  `supply-chain/vuln-audit` no_match[0] (an added `requirements-dev.txt`: its advisories are advice) and
  no_match[1] (`lodash 4.17.20` in head and change: advisories the base had are not the change's). Observed: every
  advisory blocks. Expected: advice for an added lock file; base-rerun findings removed by `key`. Fix: check the
  reader's `attribute: {rerun, key, no_base}` path for `whole` tool runs in `forge-check` (the rerun on the base
  copy is either not run or its keys never match).

## forge-tools

- **A reader's `args: codes` are appended to the command line as files — 30 cases** (06 Formats, reader inputs
  `args (files | codes)`; 06.39). Example: `docker/copy-not-add` match[0]: `hadolint could not run (hadolint:
  DL3020: withBinaryFile: does not exist)`; `github-actions/zizmor` match[0]: `zizmor could not run`. Observed:
  the rule's codes (`args: [DL3020]`) go into `{args}`/the rest, so hadolint and zizmor open them as files.
  Expected: with `args: codes` the call's arguments are codes the reader keeps (findings of other codes dropped;
  hadolint/zizmor run on the role's/change's files). Fix: in `ops::bind` (or the reader preparation) consume the
  arguments as the code filter when the reader declares `args: codes`, and pass none to the template.
  Affected: `docker/{copy-not-add, exec-form, hadolint-correctness, image-size, pin-base-image, pipefail,
  workdir}`, `github-actions/{zizmor, zizmor-advice}`.
- **squawk reads the project's config and gets a missing config file — 2 cases**. Example:
  `typescript/drizzle/migration-lint` no_match[0]: `Configuration error: No such file or directory (os error 2)`;
  `sql/migration-lint` match[1]: `.squawk.toml` `excluded_rules` and a `squawk-ignore` comment hide the finding
  the rule expects (the rule's tests say project ignores do not apply). Fix: check squawk's `lint` operation's
  `{config}` placeholder (the written config must exist at the path given) and that Forge's config replaces the
  project's (06.56–06.66).

## PACK DATA WRONG — fixed through `migrate.py` (47 cases)

`python3 -I design/rework/migration/migrate.py` then `check.py`: `ok`. New in the script:
`apply_pack_test_resolutions`, `apply_role_composition`, the `scope.paths` folding, and the ops split.

| Cases | Fix |
|---|---|
| 16 | `no-decrease` rules' text `match` cases (an added file never lowers a count): each becomes `{head: {<path>: text}, files: {<path>: ""}}` (`{}` for JSON), with a path in scope per rule (`RATCHET_CASE_PATHS`) |
| 9 | shell checks' `git ls-files` saw only tracked files (the agent's new files are untracked): `git ls-files -co --exclude-standard` in 15 rules |
| 6 | `git/no-build-artifacts`, `secrets/env-not-committed`: scope `/**` never reaches hidden or vendored paths (03.15); v1's `paths` scoped the path targets, so their file sets (`@build-artifacts`, `@env-files`, `@env-template`) join `scope.files` |
| 6 | `github-actions/actionlint`: the `-format` Go template lost its quotes and backslashes (`{{"\x20"}}`, `\n`) to `shlex`; templates holding `{{` are split on spaces as v1 did |
| 4 | dropped: three `no_match` cases that fail the rule's `when` facts (a skipped case fails, 04.84: `fk-index` [2], `sql/migration-lint` [1], `drizzle/migration-lint` [1]) and `docker/dockerignore` match[2] (only the companion changes; `pair` judges changed Dockerfiles, 04.59; `dockerignore-ratchet` holds that case) |
| 3 | `python/no-ruff-overlap`: `.pre-commit-config.yaml` texts were written at `pyproject.toml` (TOML parse error); now fixtures at `.pre-commit-config.yaml` |
| 3 | `secrets/no-credential-files`: v1 `files: [**/.npmrc]` + `paths: [/**]` kept only `files`, so forbidden findings were out of scope; `@credential-files` joins the scope |
| (2 no_match of `env-not-committed`) | counted above: role `env-files` held `!@env-template` (03.44): now the template patterns negated; `non-sources`' `@vendored` became `vendored`'s `part_of: [non-sources]` |

Also: 35 rules with `when: {dep: …}` (or `all` of deps) get `tests.deps` at the range's lower bound, so the cases
pass once the runner writes deps. Not checked on a fresh binary: other crates changed concurrently and the current
loader refuses packs for reasons outside this triage (04.82 tests required on tool-only rules, 04.46 biome
settings, 04.37, 04.69, 04.125 `code/use-serena`); replayed with `pack test <id>` on an earlier binary and passing: the
scopes (`no-credential-files`, `no-build-artifacts` 0/1/4, `env-not-committed` 0–2), the shell listings, the
ratchets (but `jest/setup-ratchet`'s JSON case, changed to `{}` after), `no-ruff-overlap`. Not replayed: actionlint,
the drops, the role composition.

## TOOL MISSING (44 cases)

Every one is a `source: [project]` tool — resolved only from the case project's own install (no pin, nothing in
the cache by design) — except terraform (`source: [path]`, not installed on this machine). The case project
declares no package (`tests.deps` is not written, above) and nothing installs it, so these cannot pass until the
runner writes and installs the case's deps (or the tools get pins).

| Tool | Cases | Rules | Reason |
|---|---|---|---|
| lint-imports | 7 | `python/import-linter/contracts` | project tool; "the version could not be read" |
| knip | 6 | `typescript/knip/unused` | project tool; "the version could not be read" |
| terraform | 5 | `terraform/fmt`, `terraform/validate` | `source: path`; not installed here |
| jscpd | 4 | `code/jscpd/duplicates` | project tool; "the version could not be read" |
| depcruise | 4 | `typescript/dependency-cruiser/rules` | project tool; "the version could not be read" |
| eslint | 4 | `typescript/eslint/lint` | project tool; not installed (looked in repo, launcher) |
| prettier | 4 | `typescript/prettier/format` | project tool; not installed |
| graphql-codegen | 3 | `typescript/graphql-codegen/up-to-date` | project tool; not installed |
| oxlint | 3 | `typescript/oxlint/lint` | project tool; not installed |
| tsc | 2 | `typescript/typecheck` | project tool; not installed |
| vue-tsc | 2 | `typescript/vue/typecheck` | project tool; not installed |

## SPEC GAP (1 case)

- `git/no-build-artifacts` match[3]: `.pytest_cache/CACHEDIR.TAG` — a cache directory that is hidden is reached by
  no glob (03.15/03.16 need the segment named literally, and `marker` judges the rule's scope files), so a pack
  cannot express "a hidden directory holding CACHEDIR.TAG". Either `marker` searches the change's paths whatever
  the scope, or the case goes.
