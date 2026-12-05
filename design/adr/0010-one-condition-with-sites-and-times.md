# 10. One Condition, Kleene truth, sites with a time

Status: accepted (R0, 2026-12-05)

## Context
`detect`, item `when`, offer `when`, signal conditions and `facts_any` were separate mini-languages, and
whether a condition could read the machine was decided case by case.

## Decision
Every `when:` is one Condition (03), judged per unit with Kleene truth: a run atom (`env`, `local_file`) or a machine
fact is `unknown` at plan time. Each site has a time in 03's sites table; a plan-time site rejects run atoms at load.
A fact is a machine fact when a signal uses a run atom; it is derived, never declared. Git-ignored files are reachable
only through `local_file`. Holding in the root unit means every unit.

## Consequences
Plans are the same on every machine; machine-dependent gates are deferred to the run and shown `(this machine)`.
A new site must be added to the sites table with its time.
