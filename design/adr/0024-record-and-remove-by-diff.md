# 24. Two records, one format; remove is a diff against nothing

Status: accepted (R0, 2026-12-05)

## Context
What Forge wrote was recorded in the committed lock, including per-clone artifacts like git's pre-commit hook,
so teammates saw drift; `forge remove` had its own logic and deleted modified owned files anyway.

## Decision
One record format in two stores: shared (`forge.lock`) and machine (`<state>/<repo-id>/record.toml`). Apply,
diff, status and remove read one change set (diff of a desired state against disk and record). Remove is the diff
against the empty desired state; stuck drift stops it as it stops apply. Plugin switch-offs are ordinary machine entries;
the shared reviewer definition is deleted by the last level that records it.

## Consequences
Drift is computed in one place and reported identically by every command.
