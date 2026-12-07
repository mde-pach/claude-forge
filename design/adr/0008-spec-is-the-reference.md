# 8. The spec is the reference, rewritten from scratch

Status: accepted (owner, 2026-12-05)

## Context
The old spec (81k words) and the docs site drifted from the code and from each other.

## Decision
`spec/` is normative, ordered by concept, with numbered behaviours that each become a test. The docs site keeps
tutorials, how-tos and explanations and generates its reference from the spec, the schemas and clap. Rationale lives
in ADRs, not in the spec.

## Consequences
A docs test fails on any cited pack path, rule id or CLI flag that doesn't exist.
