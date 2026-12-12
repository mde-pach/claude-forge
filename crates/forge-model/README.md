# forge-model

Layer 2 of Forge: what applies where, as values. It reads the loaded `Catalog` (forge-packs) and a repository's
files through ports, and computes, once per command:

```text
Catalog ─► ProjectFacts ─► Activation ─► Plan
                 │               ▲          ▲
                 └── Judge ──────┴──────────┘   (one three-valued evaluator)
Decisions (forge.yaml + personal file) ─────────┘
```

Callers: forge-check, forge-guard, forge-apply, the hooks and the reports read the `Plan`; none re-derives it.

## Ports (`ports`)

The crate does no I/O of its own. The caller builds these at the edge, with the World:

- `ReadFile`: a repository file's bytes by repository path (`WorkTree` reads a working tree).
- `Machine`: environment variables and machine-local files, for run-time atoms (`env`, `local-file`) and machine
  facts. Only `Plan::judge_at_run` uses it; at plan time those atoms are unknown.
- `EcosystemCode`: the ecosystem packs' `form`, `lock-reader` and `names` code (forge-ecosystems implements it).
- `ToolConfigs`: whether a tool is configured for a unit, answered by the tool table (forge-tools); the plan asks it
  for `tool` enforcements.

## Pieces

- `RepoFiles`: the repository's files (git's list) and memoised contents; vendored directories.
- `Units`: the root, project roots and workspace members (spec 03), discovered from the ecosystems' workspace
  sections. `Where` is a set of units, or everywhere.
- `Roles`: each role's effective patterns — defaults, the config parts that apply, `part_of`, `forge.yaml` `roles`.
  Each file's roles are read from one index (03.64). What was observed of the files (their identity, hash,
  pattern answers and roles) is kept between commands through the `RepoMemory` port (03.65); `RepoFiles` records
  what a computation read as a `Trace`, which the session plan replays to know whether it still holds (09.20).
- `ProjectFacts::gather`: units, dependencies (rank order, locks at the project root), libraries, publishing
  evidence and repository facts. `FactValue::Unknown` for machine facts at plan time. `FactNote`s list what could
  not be read; only a strict root manifest that does not parse is an error.
- `Judge`: evaluates any `Condition<Plan>` or `Condition<Run>` in a unit to a `Verdict` (`Truth::{True, False,
  Unknown}`) with a `Reason` tree whose atom leaves say what was `Seen`. `eval_units` judges a set of units.
- `Activation`: every pack's `PackState`: active where (`Where`) and why (`Cause`), or inactive and why (`Inactive`).
  Parents before children and before packs a `when` names; `packs.add` (and its ancestors) everywhere;
  `packs.remove` and everything under it off.
- `Decisions`: each item's `Binding` (what `forge.yaml` says, what the personal file says) and its `Audience`
  (`Everyone`, `ThisPerson`, `Nobody`). Refuses a setup decided `personal` (07.19). `Accepts::holding` matches a
  finding against the `accept` entries (07.30–07.31).
- `Plan::build`: every rule, policy, norm, capability, setup and `tool_off` entry placed (`Placement`), with
  `replaces` applied where the replacing item's pack is active. Each active rule is compiled per unit
  (`RuleInUnit`): its `Gate` (holds, or deferred to run time), its `UnitScope` (globs anchored at the unit, roles
  resolved, language) and each enforcement's `Effect` (in effect, some tool codes switched off, or not in effect:
  empty roles, every code off, extension pack inactive).

Whether a tool is configured in a unit, whether the type service has an enforcement's `needs`, and which stand-in
runs are the tool table's to decide (forge-tools), not this crate's.

