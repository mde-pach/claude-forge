# Run 2 — pack cases (round 4 runner), 2026-12-06

`timeout 1800 claude-forge pack test --json` (debug build, every bundled pack, warm tool and test-project cache,
8 cores, machine shared with other agents' test runs): **2 min 40 s wall** (704 s user, 560 % CPU).
**4,901 cases: 4,088 passed, 813 failed.** Each case's line was streamed as it ended; the summary on stderr.

## Runner changes (round 4)

- The 45-minute run was one bug, not slow tools: the case repositories lived under `$TMPDIR` (`/var/folders/…`)
  while the type service resolves its root (`/private/var/…`); the tsserver path in the fingerprint never agreed, so
  every case waited the 60 s start wait and restarted the service. The scratch root is now canonicalized: a
  typescript case costs ~0.15–0.4 s (first case of a repository 1–7 s: tsserver start + project load).
- Streaming: each case's JSON line printed and flushed when it ends; `ms` per case; summary line (stderr with --json).
- Parallel: cases prepared on a pool (one worker per core, per-test-project install lock); each (language, deps)
  group split into repositories of ≤ 32 cases; repositories run on the pool, longest first.
- `git commit --amend` with `--allow-empty` (a case repeating the previous case's tree failed).
- A rule of `tool` enforcements alone is judged by handing the case to its tool as the audit does (04.85, s04_85).

## By item prefix

| Prefix | Passed | Failed |
|---|---|---|
| typescript | 1936 | 257 |
| python | 1143 | 60 |
| safety | 494 | 0 |
| code | 67 | 118 |
| docker | 91 | 0 |
| supply-chain | 73 | 0 |
| kubernetes | 28 | 44 |
| terraform | 43 | 9 |
| github-actions | 39 | 5 |
| go | 0 | 40 |
| git | 37 | 2 |
| gitlab-ci | 18 | 13 |
| sql | 18 | 13 |
| ai-models | 24 | 4 |
| secrets | 20 | 3 |
| openapi | 16 | 5 |
| php | 0 | 20 |
| release | 14 | 2 |
| dart | 0 | 16 |
| firebase | 0 | 16 |
| godot | 0 | 16 |
| graphql | 0 | 16 |
| docs | 12 | 0 |
| android | 0 | 12 |
| azure | 0 | 12 |
| datadog | 0 | 12 |
| dotnet | 0 | 12 |
| toolchain | 11 | 0 |
| mongodb | 0 | 9 |
| shopify | 0 | 9 |
| elixir | 0 | 8 |
| grafana | 0 | 8 |
| mcp | 0 | 8 |
| pre-commit | 4 | 0 |
| chrome-extension | 0 | 4 |
| cloudformation | 0 | 4 |
| confluent-flink | 0 | 4 |
| dbt | 0 | 4 |
| hyperframes | 0 | 4 |
| java | 0 | 4 |
| k6 | 0 | 4 |
| kotlin | 0 | 4 |
| neon | 0 | 4 |
| netlify | 0 | 4 |
| prometheus | 0 | 4 |
| ros2 | 0 | 4 |
| solana | 0 | 4 |
| supabase | 0 | 4 |
| swift | 0 | 4 |
| windmill | 0 | 4 |
| **total** | **4088** | **813** |

## Failures by kind

- 609: capability cases with no recorded answer (`record again: forge pack test --record …`): every capability
  pack (go, php, dart, firebase, …) has no `.answers.json` recordings yet — needs a person-run `--record`.
- 87: match case, no finding (pack content or rule logic; typescript 40-ish, code/kubernetes/sql the rest).
- 57: tool not installed (eslint, biome, … project-sourced tools the case's deps do not install).
- 35: rule run skipped for another reason.
- 10: tests.deps install failed (e.g. `typescript/no-deprecated`: no typescript 5.0.0 on the registry for bun).
- 8: no_match case reports an error; 6: rule not active in the case project; 1 policy case.

## Recount after commit (2026-12-06, main session)

4,089 passed, 812 failed in 159 s: 609 capability cases (no recording: the owner runs `--record`), 203 rule cases —
~110 tool unavailable or test-project install failing, ~93 no finding / skipped otherwise. Round 5 fixes them,
re-running only the failing ids.

## Round 6 input (re-run of the 90 failing items only, 30 s)

350 passed, 83 failed. List: scratchpad run3/r6-fails.json. Groups: typescript rules with no finding (type service
"No Project" after the case repo's tsconfig is rewritten; stand-in rules), format/turn-end (prettier, python/format,
terraform/fmt, helm), eslint/oxlint print nothing, jscpd report; pack data (kubernetes, release, terraform, alembic,
config-ratchet and deprecation-shim no_match cases reporting, nestjs, prisma, better-auth, vue, drizzle, angular ngc 0.0.0).
