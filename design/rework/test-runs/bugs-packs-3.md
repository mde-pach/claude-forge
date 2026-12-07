# Pack test triage, round 5: tools unavailable, case deps not installing (2026-12-06)

Input: the 75 failing case lines of the round-3 run whose cause was a missing tool or a failed `tests.deps` install
(28 rules, 82 cases when re-run). Targeted runs only (`pack test --json <ids>` from a fresh `git init` directory).
Before: 31 of 82 failing after the first fix; after this round: 11 of 82 failing, none for a missing tool except yarn.

## Fixed

| Cause | Fix | Where |
|---|---|---|
| Project-sourced npm tools (biome, eslint, oxlint, prettier, tsc, vitest, jest, astro, wrangler, better-auth, playwright, mikro-orm, typeorm) named no `packages`, so the case never installed them (R196) | `packages: {npm: …}` per tool (`better-auth` is the `auth` package's bin, playwright `@playwright/test`) | migrate.py `apply_round5_tool_fixes` |
| `apply_case_deps` skipped every tool whose `source` held a string (all of them): no tool package was ever declared | project-only is `project` / `{project: …}` alone; extensions' code-entry tools and shell `{op:<tool>/…}` count as run | migrate.py `apply_case_deps` |
| Pack test installed nothing for an extension or a shell command's tools | `read_ecosystems` reads an extension's code-entry `tools` and a script's `{op:<tool>/…}` | crates/forge-app/src/pack.rs |
| oxlint's type-aware runs need `tsgolint` | `oxlint-tsgolint` 7.0.2009 declared beside oxlint (`TOOL_COMPANION_PACKAGES`) | migrate.py |
| `typescript@5.0.0` does not exist (bun: "No version matching") | 5.0.0 -> 5.0.2 (`DEP_VERSION_FIXES`) | migrate.py |
| tflint provider rulesets were `source: [project]` though Forge provisions them | `source: [pinned]` (R191) | migrate.py |
| helm had no pin (R191) | `source: [path, pinned]`, 4.3.1 from get.helm.sh with its sha256s | migrate.py |
| Biome 2.6 moved `noComponentHookFactories`, `noVueRefAsOperand`, `useVueValidVFor` from nursery to correctness ("unknown key" in the layer) | codes renamed in rules, `codes.renames` since 2.6.0 | migrate.py |
| oxlint's Next.js codes `next(x)` were written as `next/x` ("Plugin 'next' not found") | `effective.at` entry placing them at `/rules/nextjs~1{name}` | migrate.py |
| A skipped case's detail was Rust Debug text (`Unavailable(Note { … })`) | the skip's note text | crates/forge-app/src/pack.rs |

## Follow-up (R204)

| Cause | Fix | Where |
|---|---|---|
| yarn 1.22.22 on PATH stopped `typescript/yarn/lock-sync` | yarn and pnpm get `source: [path, pinned]` and an npm pin (`@yarnpkg/cli-dist` 4.18.1, `pnpm` 12.16.1); a copy found before the pin whose version no range covers gives way to the pin | migrate.py; crates/forge-tools/src/resolve.rs `resolve_one` |
| `typescript/tsc` (settings only, no codes) could never match: the audit looked only for the enforcement's codes; the `config` example wrote `tsconfig.{stem}.json` literally and passed the test file beside `-p` (TS5042) | no codes: any report matches; `{stem}`/`{file}` filled and the config file passed as the operation's argument (06.109) | crates/forge-app/src/pack.rs `audited`, crates/forge-app/src/audit.rs `Written` |

## Remaining (9 cases, not tool availability)

- `typescript/prettier/format` #0, #1 match, `kubernetes/helm/lint` #0 match: no finding (`python/format` #0 match fails the
  same way: "ok: only warnings"; the format phase's turn-end handling, not the packs).
- `typescript/eslint/lint` #0, #1 no_match: #0 fails with an empty output under Forge (eslint by hand on the same files
  exits 0); #1 is a warning on a line the change did not add, which `--max-warnings=0` still fails on.
- `typescript/oxlint/lint` #0 no_match: the lint fails, printing nothing.
- `typescript/vue/typecheck` #0 match: the error was already at the turn start (the head holds it).
- `typescript/better-auth/schema-check` #0 match ("Could not load the Better Auth configuration": the config imports
  `@prisma/client`, never generated), #0 no_match (skips: no Better Auth config in the case).

## Round 5, "no finding" / skipped cases (findings agent)

Of the 128 cases in `fails-findings.json`, 16 need a tool not installed (knip, depcruise, graphql-codegen, ngc: the
tools agent's). The other 112 re-ran: 49 now pass, 63 fail.

Fixed:

| Cause | Fix | Cases |
|---|---|---|
| A language's globs never matched a hidden name (`.gitlab-ci.yml` is no `*.yml`, 03.15) | R205, forge-model `UnitScope::contains` | gitlab-ci 13 |
| v1 test-file roles kept `*`-crosses-`/` globs: `test-edits` saw no `src/cart.test.ts` | migrate.py `TEST_FILE_ROLES` | no-test-edits 12 |
| no-test-edits no_match 7, 10: v1 bun/node-test "not my runner" cases contradict the merged rule | `DROP_CASES` | 2 |
| v1 reader `requires` were alternatives; migrated as `all` (sqlfluff, jscpd, depcruise, editorconfig) | `conv_reader`: `any` | sqlfluff, jscpd now run |
| sqlfluff 2.0.0 crashes with today's click | `DEP_VERSION_FIXES` sqlfluff 3.5.0 | sqlfluff 3 |
| No-config no_match cases skipped by the reader's `when` (editorconfig 1, sqlfluff 1) | `DROP_CASES`, as round 2's precedent | 2 |
| alembic sqlite-batch cases had no `alembic.ini` with a sqlite URL (`alembic.sqlite` fact, pack condition) | migrate.py head added | 6 |
| `.gitignore` / `.pytest_cache/` not reached by `/**` (03.16) | scopes name them | env 2, artifacts 1 |
| A `depends_on`-asked finding was attributed to the unchanged template (`not-the-change`) | R206, forge-check `forms::forbidden` | env 2 |

Remaining, with owners:

- **forge-app pack.rs — `clear()` deletes and rewrites the type project's tsconfig.json/package.json between cases.**
  tsserver sees its project config removed and recreated and has no project for the next query: every case after
  the first in a shared TypeScript repository gets no type definition (`r=[]`) or `No Project`. Proven: the same
  stripe case passes first and fails second (order swapped through a project pack). Fix: keep files the next case
  writes unchanged (compare with `shared.previous`). Covers the stripe rules (≈8 left), `anthropic/no-budget-tokens`,
  `no-forced-tool-choice` (4), likely `express/*`, `node/no-sync-fs-in-async`, `mcp/no-new-v1-sdk`,
  `no-hardcoded-session-secret`, `cors-credentials-wildcard`.
- **forge-app pack.rs — a rule with a `tool` enforcement and an `ast-grep` stand-in** (`no-ts-ignore`,
  `no-non-null-assertion`, `no-eval`, `no-explicit-any`, `no-focused-tests`, react `no-dangerous-html`,
  `no-forward-ref`, testing-library `no-manual-cleanup`: 16). `tool_layers` writes biome's/oxlint's layer, so the
  tool is configured, the stand-in is not in effect (04.42), and with `only = {rule}` nothing runs the tool: no
  finding. Owner decides: judge such a case through the audit of its tools (as tool-only rules), or run it without the
  tools' layers so the stand-in is what is tested.
- **secrets/gitleaks match 2**: gitleaks reads the scanned directory's `.gitleaksignore` whatever `-i` says (verified
  with 8.30.1); the rule says it does not apply. forge-tools/gitleaks tool (scan copies, or each file) — tools agent.
- **code/jscpd/duplicates** (4): now runs; "jscpd's report holds no JSON" — tools agent.
- Not examined (time): kube-linter, rbac-advice, release/changeset-present, python/no-dead-code (round-1 engine
  items), terraform/* (tools), python/format, pytest/run, alembic migration-lint/single-head, sql/migration-lint,
  typescript/bun/test, typecheck, npm/no-exotic-deps, and no_match errors in github-actions/no-removed-jobs 2,
  openapi/config-ratchet 1, python/config-ratchet 6, python+typescript library/deprecation-shim, prisma
  destructive-migration 2, nestjs/same-major 0, drizzle/migration-lint 0.

## Round 6, pack-data agent (kubernetes, release, terraform, alembic, accept cases, TS typecheck/migrations)

Fixed in migrate.py `apply_round6_fixes` / `DEP_VERSION_FIXES` / `DROP_CASES` (re-run, passing): accept texts in
no_match cases as the finding's message (07.30: python/openapi config-ratchet, no-removed-jobs, prisma
destructive-migration; deprecation-shim x2 by `file`); nestjs/same-major deps at @nestjs/core 11.1.6 (write-deps
had made the case mixed-major); sqlalchemy 2.0.0 -> 2.0.59 (2.0.0 does not import on Python 3.13+: alembic
migration-lint, single-head); terraform/misconfig match 2 dropped (head's misconfiguration; reader reruns the base,
06.83); kube-linter run without `--with-color=false` (that flag *forces* colour in 0.8.3); ngc `version: {from:
manifest}` (`ngc --version` prints `unknown`); drizzle/migration-lint change run through `{tool: squawk, op: lint}`.

Remaining, engine (evidence):

- **terraform/validate match 0, 1 — `read.validate.each: dir` runs at the repository root.** A wrapper on PATH logs
  `validate -no-color (cwd <repo>)` for `infra/main.tf`, once per directory, both at the root ("Success!"); with the
  same file at the root it reports `main.tf:3 Error: Unsupported argument`. forge-tools reader `each: dir` cwd.
- **kubernetes/helm/lint match 0 — kubeconform is never run.** `check --all --rules kubernetes/helm/lint`: helm
  `lint` and `template` run (wrapper log), then no kubeconform call (wrapped through FORGE_TOOL_CACHE) and no note;
  by hand `kubeconform -strict ...` on the same render gives `statusInvalid ... 'canary' not allowed`. Cases 1, 2
  pass only through helm lint's own warnings. forge-extensions kubernetes/helm/lint.rs (Downloads, or `read_tool`).
- **typescript/angular/typecheck — ngc still "0.0.0" with `version: {from: manifest}`.** The manifest walk from
  `node_modules/.bin/ngc` (-> `@angular/compiler-cli/bundles/src/bin/ngc.js`) reaches
  `@angular/compiler-cli/package.json` 20.3.0 by hand; resolve.rs `version_of` / `manifest_version` for a project tool.
- **kubernetes/kube-linter, rbac-advice match — still no finding** after the colour fix (by hand, plain output now
  matches the reader's line form). Suspect the `args: codes` rendering of `include: - {code}` (one entry holding all
  codes gives `check "a b" not found`, exit 1, no line) or `own_files` path matching. Not confirmed.
- **release/changeset-present match 0, 1 — no finding, no note.** Not `base: branch` or `severity: advice` (removing
  either changes nothing). The `pair` with `needs: [{files: [@changesets], added: true}]` returns early when the
  need's role "holds no files" (forms.rs `holds_any`: an empty role pattern list); the roles
  (`from: [exists: .changeset/config.json]`; towncrier `[tool.towncrier] directory`) are present in the cases, so
  either the role resolves empty in pack test or the pair stops earlier. Case 1 also needs the pack active: its
  `when` (towncrier.toml, changelog.d/*, dep towncrier) has none of them (pyproject's [tool.towncrier] only) — a
  data question once the engine side is settled.
- **typescript/drizzle/migration-lint no_match 0** (and sql/migration-lint's `whole`): `{op:squawk/lint}` in a shell
  expands `-c {config}` with no file written (06.51: no reader there) -> "Configuration error: No such file or
  directory"; the `whole` shell runs in change runs (`when_changed`). Needs an owner call: a squawk operation without
  `-c` (then no `keep: squawk.blocking`: warnings fail the no_match), or the whole run through the operation itself.
- **typescript/vue/typecheck match 0** — still "already there at the start of the turn" with the head holding a valid
  component and the change bringing the error (vue 3.5.47): the head run reports something equal; not examined.
- **typescript/better-auth/schema-check, code/use-serena** — not reached (time).

## Round 6, engine agent: data causes found (for the pack-data agent)

- **typescript/testing-library/no-manual-cleanup** (now judged through ESLint's audit, R207): ESLint fails with
  `Invalid module ".forge/tools/eslint.config.mjs" is not a valid package name`: an ES module import needs `./`.
  Fix: eslint.yaml `layering: {include: {file: eslint.config.mjs, dot: true}}`. The case's `tests.deps` also lack
  `eslint-plugin-testing-library` (its codes come from that plugin).
- **typescript/eslint/lint no_match 1**: the `header` grouping now reads ESLint's stylish lines (R212), but the line
  `pattern` has no named groups, so the finding has no line and the base comparison cannot drop the old warning.
  Fix: `pattern: '^\s+(?P<line>[0-9]+):(?P<column>[0-9]+)\s+(error|warning)\s+(?P<message>.*)$'`.
- **code/jscpd/duplicates** (4): `report: jscpd-report.json` is read from the reader's scratch directory, but the op
  passes `--output '{report}'` (a `report` path, which jscpd takes as a directory: it writes
  `<scratch>/report/jscpd-report.json`). Fix: `--output '{scratch}'`.
- **typescript/mcp/no-new-v1-sdk no_match 1**: with R210 the head keeps `^1.20.0`; `no-new-entries` on a literal key
  whose value is a string compares the string, so the range change is a "new entry". Compare matches instead (a
  wildcard last segment filtered to the key), or assert key presence another way.
- **typescript/mcp/no-new-v1-sdk match 0** passed only by that accident before R210: its `tests.deps` puts
  `@modelcontextprotocol/sdk` in the head's package.json too (write-deps declares into the head), so the sdk is not
  new; the pack's `dep` condition is met by the change's own declaration: drop the sdk from `tests.deps` or give the
  case a head that the deps don't touch.

## Round 7 (the last 33 failing cases, 19 items)

Re-run of the 19 items plus terraform/misconfig, drizzle/migration-lint, sql/sqlfluff (touched readers): 95 cases,
6 failing (was 33 of the 19 items' cases).

Fixed, engine (R213–R221):

| Cause | Fix | Where |
|---|---|---|
| SDK tool call to a reader with `args: codes` bound no code (`call.codes` never reached the bind): every finding dropped (kube-linter, rbac-advice) | the call's codes are the reader's codes | forge-tools sdk.rs |
| The base re-run of an extension got only files the base holds: a manifest the change adds named no directory, the base linted nothing, old findings counted (kube-linter no_match 2) | functions/extensions keep absent files (R213); kube-manifests names a gone file's directory | forge-check run.rs `keeps_absent`, forge-extensions kubernetes/manifests.rs |
| `attribute.rerun`: a finding in an unchanged file the base did not give stayed `not-the-change` (knip's newly unused file) | `caused-elsewhere` (R214) | forge-check exec/action.rs `attribute_by_key` |
| `each: dir` ran at the unit root (terraform validate "Success!") | runs from each directory, paths read from there (R215) | forge-check exec/action.rs `run_once` |
| reader `copies` (and `neutralise`) not carried out in check runs: squawk read `-- squawk-ignore`, gitleaks the project's `.gitleaksignore` | runs from a directory of Forge's copies (R216) | forge-check exec/action.rs, forge-tools read `copied` |
| pair need: a configured role with no files yet "held nothing" (no `.changeset/*.md`: changeset-present never asserted) | only a role whose patterns name nothing holds nothing (R217) | forge-check exec/files/sets.rs, run.rs `roles_for`, UnitData `unnamed` |
| `files_via` `named` matched the path only (`test_*.py` never named `tests/test_total.py`: pytest/run NotDue) | name or path (R218) | forge-check exec/files/related.rs |
| `version: {from: manifest}` (06.15) unimplemented for project tools (ngc "0.0.0") | manifest walk with the ecosystem's `installed` (R219) | forge-app wiring.rs `FactsUnit::manifest_version` |
| kubeconform's JSON `status` overwritten by the reader's exit `status` (helm/lint never saw `statusInvalid`) | read as `result` (R221) | kubeconform.yaml, helm extension |
| pack test: a file the case adds, left by the previous case with the same text (kept for type services), was committed into the head: empty change (jscpd 1, sql 1 NotDue) | unstaged before the head commit | forge-app pack.rs `judge` |

Fixed, data (migrate.py `ROUND7_TEXT_FIXES` / `apply_round7_fixes`): jscpd `--output {scratch}`; ESLint include
`dot: true`, line pattern with named groups, audit op `lint-json` takes `{files}` (with none ESLint lints `.`,
Forge's layer included, which ESLint 10 reads as that directory's config: "could not find plugin"); squawk and
sqlfluff `{files}` twice (v1's own `{files}` plus the appended one: duplicate findings); ngc `--noEmit -p {args}` (a
shell's op has no argument, 06.51) and the angular cases' tsconfig `target` (ES5 lib: rxjs TS2585); bun shell
`git grep --untracked`; dependency-cruiser cases install typescript (no `.ts` import resolved); mcp/no-new-v1-sdk
compares the dependency tables' names (`matching`), no case deps (write-deps put the sdk in every head);
testing-library cases carry the project's ESLint config registering the plugin, plugin 7.16.3 installed;
use-serena's added case: 3 Greps (04.119: the call reaching `limit` is the decided one).

Remaining (6 cases):

- **typescript/eslint/lint no_match 1** — spec gap, owner call: a `run` finding in a changed file counts whatever its
  line; nothing in 08 limits a lint run to the change's added lines (08.43 compares only unchanged files). The
  finding now has its line (R212 + named groups), so "only added lines count" would be an 08 rule.
- **python/no-dead-code match 0** — `left_to: {rule: python/lint, tool: ruff}` drops unused imports whenever ruff
  *resolves* (always: pinned), not when python/lint runs; the extension cannot see the active rules (no field of the
  action request says so). Owner call: a request field (active rules) or a fact.
- **typescript/testing-library/no-manual-cleanup match 1** — eslint-plugin-testing-library 7.16.3's rule covers
  `@testing-library/{preact,react,svelte,vue}` and `@marko/testing-library`, not `react-native`; judged through the
  tool's audit (R207) the case cannot match (the ast-grep stand-in did). Drop the case, or judge stand-ins.
- **typescript/vue/typecheck match 0** — still "already there at the start of the turn"; not examined further.
- **typescript/better-auth/schema-check match 0, no_match 0** — the match config imports `@prisma/client`, never
  generated (no `prisma generate` in a case); the no_match case has no Better Auth config and skips (as the round-2
  precedent, a skip is no no_match). A case project needs a generated client or an adapter needing none.
- Seen, not fixed: ESLint 10 lints `.forge/tools/eslint.config.mjs` as a config of its own directory when run on `.`
  (eslint/lint `whole` with `args: [.]`): with plugin rules in the layer it crashes. Forge's layer could ignore
  `.forge/**`, or the include could live elsewhere.

Round 7, last six (5 fixed):

- **eslint/lint no_match 1** — fixed by 06.83's rerun, no new rule: `lint-files` is read from ESLint's JSON with
  `attribute: {key: "{code}\t{message}", rerun: true}` and `base: {tree: true}`, so a warning the base's run also
  gave is not the change's. JSON fields gain `^<path>` (the value holding the item: `^filePath`, 06.76).
- **testing-library match 1** — the react-native case is the same call from `@testing-library/vue` (the plugin
  judges it).
- **vue/typecheck** — vue-tsc's peer installed TypeScript 7 (no `lib/tsc`: crash, in the base too): cases pin
  typescript 5.9.3; the shell maps tsc's exit 2 (errors, outputs generated) to 1.
- **better-auth ×2** — Drizzle-adapter cases (no generated client needed): a schema without the auth tables
  (match), with them (no_match); better-auth 1.7.14 (1.7.6's adapter has no schema check); the shell shows the CLI's
  report, not its timestamped logger lines (read as a path `2026-…T01`).
- **Remaining: python/no-dead-code match 0** — as above: `left_to` needs to know whether python/lint runs; the
  action request has no field for the run's rules. Owner call (a request field, 08).
