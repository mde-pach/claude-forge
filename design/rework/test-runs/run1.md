# Run 1 — first full behaviour-suite run (2026-12-05, 18:25)

`cargo nextest run -p forge-tests --no-fail-fast` against the first `claude-forge` binary.

| Binary | Passed | Failed | Total |
|---|---|---|---|
| forge (spec behaviours) | 552 | 302 | 854 |
| packs: rule/policy cases | 2,886 | 1,349 | 4,235 |
| packs: capability cases | 0 | 609 | 609 (no selector key in this environment) |

Failures per chapter (forge binary): 02 16/63 · 03 16/61 · 04 43/130 · 05 53/90 · 06 73/131 · 07 20/55 · 08 13/66 ·
09 22/106 · 10 23/72 · 11 10/38 · 12 13/41.

Next: triage each failure as test-wrong / code-wrong / spec-unclear; fix tests in place, list code bugs per crate,
then fix code by crate owner.
