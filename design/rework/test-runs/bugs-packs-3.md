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

## Remaining (11 cases)

Tool availability:

- `typescript/yarn/lock-sync` (1): the yarn tool is `source: [path]`; this machine's PATH has yarn 1.22.22, which no
  range covers (`uncovered: absent`), so the rule is not enforced. Not impossible (Yarn 4 ships as
  `@yarnpkg/cli-dist`), but a pin needs a decision: resolution stops at an uncovered PATH copy (06.x) instead of
  trying the next source, so `[path, pinned]` would still stop at yarn 1. Engine change or yarn pinned-only: owner's call.

Not availability (the tools now run; rule or case data):

- `typescript/prettier/format` #0, #1 match, `kubernetes/helm/lint` #0 match: no finding.
- `typescript/eslint/lint` #0, #1 no_match: eslint's `--max-warnings 0` fails on a `no-console` warning / prints nothing.
- `typescript/oxlint/lint` #0 no_match: the lint fails, printing nothing.
- `typescript/vue/typecheck` #0 match: the error was already at the turn start (the head holds it).
- `typescript/better-auth/schema-check` #0 match ("Could not load the Better Auth configuration": the config imports
  `@prisma/client`, never generated), #0 no_match (skips: no Better Auth config in the case).
- `typescript/tsc` #0 match: not reported.
