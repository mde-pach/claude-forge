# 14. Every rule and policy carries tests

Status: accepted (2026-12-05)

Superseded in part: a capability has no test cases (05.62). A catalogue has at least one (05.106).

## Context
Rules shipped with optional `examples`, and many had none, so a regex or a reader change broke them silently.

## Decision
A rule must have `tests` with at least one `match` case, and a policy its call cases; loading refuses otherwise. The
only exceptions are structural: a rule whose enforcements are all `tool` enforcements without `settings`, a rule
whose `when` reads a machine fact, and a policy made only of sandbox entries (04.82, 04.125). Behaviour policies get
call-sequence tests. Capabilities have `selected`/`not_selected` cases.

## Consequences
`forge pack test` proves every item; an untestable item must be made testable or fit an exception.
