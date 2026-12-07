# 4. Every concept is a type, decided once

Status: accepted (rework, 2026-12-05)

## Context
The audits (design/audit/design-*.md) found the code's branching came from concepts with no type — run kind, base,
where a pack applies, which binary runs a tool, the turn, what apply owns — re-derived at each use; 50 sampled fix
commits each added a branch and none a type.

## Decision
The pipeline Wire → Catalog → ProjectFacts → Activation → Plan → Run → Disposition, with each stage a value built by
one function; the world through ports built once in forge-cli; the design rules of ARCHITECTURE.md apply to every crate.

## Consequences
Downstream code never re-derives a decision; a new case is a variant, a table cell or pack data. Mechanical checks
(clippy lints, layering test, literal grep) back the rules.
