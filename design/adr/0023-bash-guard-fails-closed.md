# 23. The Bash guard fails closed

Status: accepted (R0, 2026-12-05)

## Context
Principle: Forge failing never blocks the agent. But a crashed Bash guard would let any command through, the
guard being the only thing standing between the agent and a denied command.

## Decision
The `pre-tool` entry for Bash is `onFailure: block` (09.111): it is the one named exception to 01.4. Every other
hook fails open.

## Consequences
A guard crash is visible as a blocked command; the guard must stay small and fast. No other hook may fail closed
without a new ADR.
