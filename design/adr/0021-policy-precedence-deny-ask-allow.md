# 21. Policy precedence: deny over ask over allow

Status: accepted (R0, 2026-12-05)

## Context
The guard answered with the first policy in a fixed order, so a behaviour's `ask` could hide another policy's
`deny`, and 09 and 04 each had their own ordering.

## Decision
Every active policy judges a call on its own; the answer is deny if any denies, else ask if any asks, else Claude
Code decides, whatever the evaluation order, behaviours included (04.90). One function computes it everywhere.

## Consequences
Policy authors need not reason about order. The reason shown is that of the first deciding policy by id.
