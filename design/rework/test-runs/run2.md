# Run 2 — 2026-12-05 23:45

Clean build (`cargo clean`, tool cache kept), no selector key set.

## forge binary (behaviour tests)

837 passed, 19 failed, 8 minutes (run 1: 552/854).

| Group | Tests | Owner |
|---|---|---|
| Include setups (apply, drift, remove, declined) | s05_90, s06_61_b, s10_31, s10_50, s10_62 | forge-apply / forge-app |
| Tool resolution and provisioning | s06_19, s06_24_c, s06_25, s06_99 | forge-tools / forge-packs |
| `forge add` | s05_82, s05_83 | forge-app / ecosystems |
| Session start and triggers | s09_27, s09_28, s09_40 | forge-hooks |
| Pack test | s04_85, s05_64, s06_112 | forge-app pack.rs |
| Facts | s03_34_a | forge-model / app |

## Pack cases

Not measured. The full `pack test --json` ran 45 minutes without one line of output and was stopped:
it prints only at the end, cases of all languages ran in sequence in one repository at a time, and a
typescript case takes seconds to tens of seconds. Round 4 fixes the runner (stream each case, run in
parallel, keep type services warm) before the pack cases are counted.
