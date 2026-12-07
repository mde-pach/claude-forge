# 9. Exit 1 means no, exit 2 means could not run

Status: accepted (R0, 2026-12-05)

## Context
Old Forge mixed "refused", "failed" and "could not check" across codes 1–4, and README documented an exit 3 that no
command returned. Scripts and CI could not tell a negative answer from a broken invocation.

## Decision
Every command ends 0 (done, nothing wrong), 1 (done, the answer is no: a blocking finding, a diff, a refusal) or 2
(could not run: usage, no git, a refused input, an unknown id, `not-run`, the agent calling it). No command exits 3
or 4; advice alone is 0 (11.31, 11.32).

## Consequences
A caller branches on two meanings only. Advice never changes an exit code. New failure cases must be placed in
one of the two rows, not given a new code.
