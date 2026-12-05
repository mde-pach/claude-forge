# 26. Vocabulary renames

Status: accepted (R0, 2026-12-05)

## Context
Old names hid concepts (adapter, offer, place) or gave one word two meanings across chapters (change, review, verdict).

## Decision
One word per concept (PLAN §3, R0-consistency §1.2); the glossary in spec/01 is normative. Old → new:

| Old | New |
|---|---|
| context; "rules files"; local pack/rule; enforce `local`, `.forge/local/`, `--local` | norm, norms files; project pack/rule; `personal`, `.forge/personal/`, `--settings-local` |
| target; `check` target; guard `check:`; check stage | enforcement; `run`; `decider:`; phase |
| offer, `init/` templates; builtin/extension; `builtins/`; built-in pack | setup (actions, templates); engine function / pack extension; `data/`; bundled pack |
| types engine, `forge engine`; capability engine; moments | type service, `forge types`; capability selector; triggers |
| adapter (`runner`, `codes.history`); command-only adapter; ecosystem `launchers` | tool (`source`, `codes.renames`); command model; `tool_runs` |
| place; `check --all` "audit"; `examples`; `detect`/`when` variants | unit / config location; full report ("audit" = tool-config audit); `tests`; one `when:` |
| note kinds `environment`, `setup`; `history`/`once` rule; `once`; `after_edit` | `machine`, `config`; behaviour policy; `quiet`; rule `fix` |
| `forge.yaml` `enforce:`, `files:`; `forge test`; `forge mcp`/`lsp`/`types serve` | `decisions:`, `roles:`; `forge pack test`; `forge serve` |
| change (10's diff unit); candidate (05); request (08, 09, 05 calls) | artifact change; candidate capability; action request/response, turn request, selector call |
| verdict (08, 06, 09 stop); scope (09); permission (09); decision (04) | run result, audit status, outcome; hook scope; guard answer; policy decision |
| run trigger `review`; place (after-edit); status (08); code binding | `pull-request`; area; run status; code entry |

## Consequences
Code, packs, docs and messages use only the new names; with no users (ADR 3) nothing keeps an alias.
