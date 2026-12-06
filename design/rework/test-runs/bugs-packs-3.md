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
