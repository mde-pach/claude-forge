# 6. Policies are rules to users, a separate kind in packs

Status: accepted (owner, 2026-12-05)

## Context
Permission, command-guard, sandbox and behaviour rules shared the rule schema though they have no language or file
scope and are tested with commands, forcing `scope.language: any` on 294 rules.

## Decision
They live in `policies/` with their own schema and compile to `Policy` (a decider), but keep rule ids, decisions in
`forge.yaml` and status lines like any rule.

## Consequences
One mental model for users; exact schemas for authors; no catch-all arms in the guard.
