# 11. The engine reads role markers, never role names

Status: accepted (R0, 2026-12-05)

## Context
The engine named roles (`tests`, `prose`, `excluded`, `env-files`, …) and rules like `forge/deleted-test` were
hardcoded, so pack authors could not rename or recompose them without changing Rust (ADR 2).

## Decision
A role file may carry markers from a closed list (`vendored`, `non_source`, `excluded`, `tests`, `prose`,
`tool_cache`, `type_environment`, `packaging`, 03.51); every engine behaviour reads a marker. `part_of` is the only
role composition; patterns never name roles. Deleted-test detection becomes a pack rule over a `tests` role.

## Consequences
Packs own role names. Adding an engine dependency on a kind of file means adding a marker to the closed list
and to 03.51, never matching a role's name.
