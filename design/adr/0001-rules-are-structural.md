# 1. Rules are decided only by deterministic facts

Status: accepted (owner, 2026-11)

## Context
A rule blocks the agent. If a model, a heuristic or a guess decided whether a rule applies, the agent could be blocked
for reasons nobody can reproduce, and the person could not predict Forge.

## Decision
Whether a rule applies, where, and what it judges is decided only from facts Forge reads deterministically: files,
manifests, locks, declared dependencies, configuration, the change. The engine never decides by judgement whether a
rule applies. Capabilities may be selected by a model; they never enforce.

## Consequences
Every condition is evaluable and explainable (`forge explain` shows the reason tree). Anything fuzzy is a capability
or a norm, never a rule.
