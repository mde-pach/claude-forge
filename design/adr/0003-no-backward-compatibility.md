# 3. No backward compatibility; the rework drops what doesn't fit

Status: accepted (owner, 2026-12-04, 2026-12-05)

## Context
Forge has no users besides the owner's benchmark. Compatibility code (the 0.5 migration, legacy protocols, old
formats still read) was growing and contradicting the design.

## Decision
Formats, texts and behaviour change in place: no shims, migrations or version bumps. In the rework, anything without
a clean place in the target model is dropped rather than ported.

## Consequences
The rework deletes the migration code, the `forge:` stdout protocol, the env-var builtin protocol and the old tests.
