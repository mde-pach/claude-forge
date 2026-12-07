# 5. Packs compose by nesting with one meaning

Status: accepted (owner, 2026-12-05)

## Context
The tree's nesting meant three things (language → library, library → feature, arbitrary intersection) and each child
detected itself ad hoc. A flat namespace with combination packs was proposed and rejected by the owner as weaker.

## Decision
`packs/a/b/` means "b applies only together with a": active in a unit iff a is active there and b's own condition
holds. Children inherit nothing and may `replaces:` rules of packs they compose. Peers with no natural host: the
framework or runner hosts the library; `a/…/b` and `b/…/a` cannot both exist.

## Consequences
React in Astro loads `react` and `astro/react`. Framework packs stay small; overlaps are explicit replacements.
