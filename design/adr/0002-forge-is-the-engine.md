# 2. Forge is the engine; domain content lives in packs

Status: accepted (owner)

## Context
Tool names, languages, roles and behaviour rules hardcoded in Rust made every new technology an engine change and
mixed mechanisms with knowledge.

## Decision
Rust holds mechanisms (kinds); packs hold things (names, tools, languages, roles, rules, data). No pack, tool,
language or role name appears as a literal in engine crates; pack code (extensions, ecosystem code) is reached
through typed references declared in `pack.yaml` and talks to the engine only through `forge-sdk`.

## Consequences
A CI check greps engine crates for domain literals. New knowledge is a pack change; a new mechanism is a new kind,
said before it is built.
