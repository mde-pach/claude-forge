# 22. Duties and the deferral rule between levels

Status: accepted (R0, 2026-12-05)

## Context
With both the user level and a project level installed, cross-cutting concerns (refusing internals, ask review,
the reviewer) were answered twice, giving double refusals and double reviews, patched per handler.

## Decision
A duty is a concern exactly one level answers (09 Definitions). When the user level is applied on the machine it
answers every duty and the project level gives no opinion on them; otherwise the project level does. A level's own
policies are never deferred.

## Consequences
Handlers never check the other level. A new cross-cutting concern is added to the list of duties.
