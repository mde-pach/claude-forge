# Run 3 — final pass, 2026-12-06

Full behaviour suite and every bundled pack case, no selector key set.

## forge binary (behaviour tests)

854 passed, 1 failed, 7 min 42 s (run 2: 837/855; run 1: 552/854).

- s06_105_a regressed: R200's created config made a unit without Python "configure" ruff, so it was audited.
  Fix: create the config only where the tool applies by sources or deps (one owner, forge-tools).

## Pack cases

4,896 cases, 2 min 39 s: 4,287 passed, 609 failed — all 609 are capability cases without a recorded selector answer
(05.64: the owner runs `forge pack test --record <id>` with the selector key; tests never call the selector, R164).
Every rule and policy case passes (run 2 recount: 203 rule cases failing).
