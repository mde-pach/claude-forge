# 19. Tool configs are edited through format dialects

Status: accepted (R0, 2026-12-05)

## Context
Forge edited tool configs by text search and inserted lines, which broke on computed or unusual configs.

## Decision
Every config edit, include detection and include following goes through a per-format dialect (06.61–06.63).
A dialect reports `already-included`, `edited`, `created` or `manual`; `manual` is a `config` note telling the
person what to add. Forge's settings reach a tool by `include` or, without an include mechanism, `owned-keys`, whose
drift is reported per key (10.50).

## Consequences
No config is changed by text matching; a format without a dialect is `manual`.
