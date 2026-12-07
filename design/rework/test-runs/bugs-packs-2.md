# Pack test triage, round 2 (2026-12-05)

`target/debug/claude-forge pack test --json`, run from the repository root. Before this round:
`test-runs/bugs-packs.md` and the run of 19:59 (4,901 cases, 1,945 failing: 757 `NeedsTypeService`, 203 rules not
active because `tests.deps` was never written, 195 "no finding", 96 text cases with no path in scope, 60 missing
tools). On the owner's instruction (stalled agents) no full run was made after the fixes. Targeted runs:

| Group (rules failing at 19:59) | Cases | Failing before | Failing after |
|---|---|---|---|
| "no finding" (75 rules) | 448 | 196 | 113 (scope fix and turn start; the type project and deps fixes came later and were not re-run) |
| not active / no path / missing tool (96 rules) | 371 | all of these failing cases | 142 with the first build of the deps install (before `apply_case_deps`, the version fixes and the type project) |
| `python/boolean-trap`, `insecure-random`, `typescript/no-removed-ts-options` | 24 | 24 | 0 |

`typescript/zod/record-key-value` (5 cases, a TypeScript `where` rule that failed with `NeedsTypeService`) now passes 5/5. Its cases take minutes here: bun installs the type project,
then tsserver starts per case. The machine was shared with about ten other `pack test` processes.

## Fixed in this round

| Cause | Fix | Where |
|---|---|---|
| `tests.deps` never written or installed (R156, R190) | `write-deps` code kind (forge-packs, SDK registry); `pyproject-deps` and `package-json-deps` registered (forge-ecosystems) and bound by `write_deps` on `pypi` and `npm`; the runner declares the deps through it and installs them with the ecosystem's `install` (its first word run as Forge's pin), once per set of manifests, under `<cache>/test-projects/<hash>/`. The installed environment is linked into the case and kept out of git's listing | forge-packs, forge-sdk, forge-ecosystems, `forge-app/src/pack.rs`, migrate.py `apply_write_deps` |
| Plain-text cases outside a one-literal-path scope (R157 amended) | refused at load; 2,687 bundled text cases converted to fixtures at the path the runner chose before | forge-packs `rule_tests`, migrate.py `apply_text_case_paths`, spec 04.83 |
| A rule's or its packs' `when` needs a package the case's hand-written deps left out; a project-sourced tool (eslint, knip, jscpd, depcruise, lint-imports, prettier, oxlint, graphql-codegen, tsc, vue-tsc, better-auth) has no install | `apply_case_deps`: 270 deps added (lower bound of the range, else the registry's latest, `DEP_VERSIONS`) | migrate.py |
| Lower bounds no release has (`typescript 6.0.0`, `drizzle-orm 1.0.0-beta.0`) | `DEP_VERSION_FIXES` | migrate.py |
| A scope of `!` entries alone matches nothing (04.7) — 30 language rules (`python/boolean-trap`, `insecure-random`, `path-traversal`, `no-stub`, the drf, nextjs server-action, sqlalchemy fk-index, … rules) | `**` added first | migrate.py `apply_round2_pack_fixes` |
| A rule asking TypeScript's type service ran in a project without `typescript` | the runner builds the type-service tool's `serve.types.tests` project: its `defaults` join the case's packages, its files (tsconfig.json) are written with `{dependencies}`, `{types}`, `{requirements}` filled | `forge-app/src/pack.rs` `type_project` |
| A case's turn had no start, so `test-edits` (a change to a test that existed at the turn's start) saw no turn | the runner passes the turn as opened at the case's head | `forge-app/src/pack.rs` |
| ty's `diagnostics.unresolved.relative` was `.`, which matched every module: no unresolved import was ever the machine's (s08_45) | `^\.` | migrate.py |
| ruff, run by `python/ruff`, was not on the session's PATH (s09_26) | `provision.path: [ruff]` | migrate.py |
| `python/ruff`'s no_match case broke its own ANN codes (s06_111_a) | annotated | migrate.py `ADDED_TESTS` |

## Engine causes left, with owners

- **forge-check — after unresolved imports are dropped, the run still fails** (s08_45). The finding is dropped and
  the `machine` note given, but ty's non-zero exit becomes a whole-run finding (`The type check failed: …`). When every
  finding of a read run was dropped as the machine's (08.45), the exit status is not a failure.
- **forge-check / forge-model — an `ast-grep` stand-in never runs when its tools are missing** (the stand-in-configured
  patch). `typescript/no-eval`, `no-explicit-any`, `no-focused-tests`, `no-ts-ignore`, `no-non-null-assertion`,
  `react/no-dangerous-html`, `react/no-forward-ref`, `testing-library/no-manual-cleanup` (16 cases). In a case
  project, `forge status` says biome and oxlint are not installed and the `ast-grep` enforcement is enforced, but the
  rule is not in `ran` and nothing is found.
- **forge-app pack runner (or forge-apply) — a `tool` enforcement with `settings` is not enforced in a case project**
  (`ruff codes not selected`): the case has no Forge config layer, because nothing applies it. The `banned-api` rules
  of python, attrs, langchain, llamaindex, pandera, pydantic, pydantic-settings, redis, websockets (34 cases), probably also
  `typescript/biome-checks`, `oxlint-checks`, `*/biome`, `*/oxlint` (10). Expected (04.84): the rule's tool runs
  with Forge's settings. Fix: the runner writes the tool's Forge layer for the case (forge-tools `render_forge_layer`
  plus the include edit) before the run. The turn-end run also gives no note that the enforcement is not
  enforced (status does), so the case reads "no finding; notes: none" (forge-check).
- **forge-check — `code/no-test-edits` finds nothing** even with the turn opened at the case's head (14 cases). It
  needs a replay through `forge internal` on the `test-edits` function (ApprovedTests empty, roles `python-tests`,
  `ts-tests`).
- **forge-check — still open from round 1**: `base: branch` in a one-commit repository (`release/changeset-present`,
  2), `forbidden` + `depends_on` (`secrets/env-not-committed`, 2), an unscoped rule missing a hidden file
  (`secrets/gitleaks`, 1), `keys` ops (`npm/no-exotic-deps`, `pnpm/workspace-protocol`), whole runs giving
  extensions no files (`kubernetes/kube-linter`, `rbac-advice`, `python/no-dead-code`).
- **forge-tools / forge-app wiring — a launcher's first word is not resolved as a tool** (s05_90). `ruff` is found
  through the uv tool run `uv run -q --isolated ruff`; in the behaviour suite PATH holds no `uv`, so the launcher
  fails and the version is unreadable. Forge pins uv (`provision`), but `launches()` (forge-app `wiring.rs`) passes
  the run words as written. Fix: resolve the run's first word through the ToolResolver (the pin, as `install` does
  in pack test), or expose uv's path dir to tool runs.
- **forge-packs or spec 12 — the pack cache** (s12_41). `packs/` under the cache root is in 12's layout but nothing
  writes it. A parsed-catalog cache needs the Catalog serialised, which is a larger engine change. Loading every
  bundled pack takes about 1 s in a debug build. The owner decides: build it, or drop `packs/` from 12 and change
  the test's witness.
- **Tools not installed on this machine**: terraform (`terraform/fmt`, `validate`, `misconfig`: R191's pin is in,
  `source: [path, pinned]`, still no finding → forge-tools), helm (4), tflint-ruleset-aws (1). Left out of
  `tests.deps` on purpose: torch, apache-airflow and prefect are too large to install per case (their rules' cases
  stay inactive).
