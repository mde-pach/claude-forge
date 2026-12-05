# Architecture

This document is the map of Forge's code: what each crate is for, the invariants that keep it healthy, and where
the boundaries are. What Forge *does* is in [`spec/`](spec/); why it is built this way is in
[`design/adr/`](design/adr/).

## Bird's-eye view

Forge reads **packs** (declarative YAML about technologies), learns the **project facts** of a repository, works out
which packs, rules, norms, capabilities and setups apply where, then:

- **applies** that plan: writes a small Claude Code setup (norms files, settings entries, hook entries, MCP entries,
  the commit-time hook) and records it;
- **runs** checks on a change (after an edit, at the end of a turn, at commit, in CI, or on everything);
- **answers hooks** inside Claude Code sessions (guard, permissions, behaviour, the turn gate, capabilities).

Every one of those is the same pipeline, each stage a value built by one function:

```
Wire ─► Catalog ─► ProjectFacts ─► Activation ─► Plan ─► Run ─► Disposition ─► Output
```

The outside world (processes, git, HTTP, files, environment, clock, home) enters only through **ports** built once in
`forge-cli` and passed down as a `World`.

## Code map

Layers point down only (checked by `crates/forge-tests/tests/…/layers` over `cargo metadata`).

| Layer | Crate | Purpose | Boundary |
|---|---|---|---|
| 0 | `forge-core` | Ids, outputs (Finding, Note), errors, the World ports and their real implementations, utilities (glob, jsonc, yaml, toml/ini, version ranges, atomic writes, hashing), home and cache paths. | Only place that touches `std::env`, `std::process`, HTTP, the clock. |
| 1 | `forge-packs` | Pack files → `Catalog`: private wire types, loading, schemas, validation. | Exports the Catalog only; wire types never leave. |
| 2 | `forge-model` | Project facts, the one Condition and its evaluator, activation, decisions, the compiled Plan. | Pure: inputs in, decisions out. |
| 2 | `forge-guard` | The command model: parsing shell commands, policy deciders, behaviour counting. | Pure. |
| 3 | `forge-sdk` | The contract pack code is written against. | The only API `forge-ecosystems` and `forge-extensions` may use. |
| 3 | `forge-ecosystems`, `forge-extensions` | Pack code: ecosystem readers, pack extensions. | Depend on `forge-sdk` (+ core) only. |
| 4 | `forge-tools` | Tool resolution, invocation, readers, config dialects and layers, provisioning. | Every external program runs through it. |
| 4 | `forge-services` | Supervised long-running servers: type service, LSP hub, MCP servers. | One lifecycle protocol. |
| 4 | `forge-check` | Runs: trigger and run policy, base, executors, rule outcomes, attribution, dispositions. | |
| 4 | `forge-capabilities` | Triggers, gates, the capability selector port. | |
| 4 | `forge-apply` | Desired state, record, change set, ownership, the one writer, generated files. | Only writer of files Forge owns. |
| 5 | `forge-hooks` | Hook events → pure `decide` → response and effects; session store, turn, budgets. | Claude Code's JSON is parsed and written only at its edge. |
| 5 | `forge-app` | Use cases: apply, status/explain/diff (one report model), remove, setups, pack validate/test, use. | |
| — | `forge-launcher` | The version launcher (rustup-style), a separate small binary. | |
| 6 | `forge-cli` | clap and the composition root. | Builds the World and the registries; no logic. |
| — | `forge-tests` | The behaviour suite. | Talks to Forge only through the binary and the hook protocol. |

## Invariants

1. Wire types (serde/schemars) exist only inside `forge-packs`. Everything downstream works on the Catalog and
   resolved types.
2. Each decision has one owner: run powers (`Trigger::policy`), conditions (`Condition::eval`), where a pack applies
   (`Activation`), which binary runs a tool (`ToolResolver`), what a finding becomes (`Dispositions::settle`), the
   turn (`Turn`), what apply writes (`diff`). Nothing else recomputes them.
3. No `std::env::var`, `Command::new`, HTTP client, clock or `$HOME` lookup outside `forge-core`'s ports.
4. No pack, tool, language or role name as a literal in engine crates.
5. Pack code talks to the engine only through `forge-sdk`, with typed JSON across process boundaries.
6. Every file apply touches is a `Change` with an `Ownership`; `remove` is applying an empty desired state.
7. Hooks' decision code is pure: it returns a response and effects; the runtime performs effects.
8. No compatibility code. No unit tests or doctests in library crates: behaviour is tested through the binary.

The full contributor rules are in [`design/rework/PLAN.md`](design/rework/PLAN.md) §6.
