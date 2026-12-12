# Forge specification

The specification is in [`spec/`](spec/). It is normative: Forge is correct when it does exactly what it says. Each
chapter gives its Definitions, numbered behaviours `NN.M` (each one observable fact and one test, `sNN_M_<slug>`, in
`crates/forge-tests`), then the Formats of the files it defines. Rationale is in [`design/adr/`](design/adr/).

| Chapter | Covers |
|---|---|
| [01 Principles, concepts and glossary](spec/01-principles.md) | The principles, the concept model, the glossary. |
| [02 Packs](spec/02-packs.md) | Layout, identity by path, nested composition, levels, replacements, code entries, data, validation, `forge pack`. |
| [03 Conditions and project facts](spec/03-conditions-and-facts.md) | The `when:` condition, units, dependencies, facts, languages, file roles, `ecosystem.yaml`. |
| [04 Rules and policies](spec/04-rules-and-policies.md) | Rules, scope, severity, enforcements, actions, fixes, tests; permissions, command guards, sandbox, behaviours. |
| [05 Norms, capabilities, catalogues, setups](spec/05-norms-capabilities-setups.md) | Norms files; capabilities, triggers, the selector, `forge use`; catalogues; setups. |
| [06 Tools](spec/06-tools.md) | Tool files, resolution, operations, configs, readers, provisioning, the audit, servers. |
| [07 Decisions](spec/07-decisions.md) | `forge.yaml`, `project` / `personal` / `off`, the personal file, accept entries. |
| [08 Runs](spec/08-runs.md) | Triggers, the run policy, change and base, phases, attribution, disposition, the action contract. |
| [09 Session](spec/09-session.md) | Hook entries and events, the turn, the reviewer, session state and budgets. |
| [10 Apply](spec/10-apply.md) | Desired state, the record, drift, what apply writes, `forge diff`, `forge remove`, the user level. |
| [11 Outputs and the command line](spec/11-outputs-and-cli.md) | Findings, notes, the report, exit codes, every command, flag and environment variable. |
| [12 Distribution](spec/12-distribution.md) | Releases, install routes, the version launcher, self update, cache and state roots. |

The documentation site renders the same chapters under
[Reference › Specification](https://mde-pach.github.io/claude-forge/reference/spec/).
