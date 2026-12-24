# forge-check

Layer 4 of Forge: **runs** (spec chapter 08). Given a plan (forge-model) and a request, it works out the change and
its base, runs the rule runs of each step in order, attributes candidates to the change, settles what each one
becomes, and gives the run result and exit code.

## API

```rust
let functions = Engine::new(&catalog, &code, &approved_tests);
let check = Check { plan, decisions, settings, tools, registry, functions: &functions, code: &code, world, machine, git, repo_state, only, ledger };
let result: RunResult = check.run(&Request::Commit)?;   // Err(CheckError) = `not-run`
std::process::exit(result.exit_code());
```

- `Request`: `AfterEdit { area, files, turn, part }`, `TurnEnd { turn }`, `Commit`, `PullRequest { reference }`,
  `FullReport`. The hooks send the first two. forge-cli sends the others: `--changed`, `--since <ref>`,
  `--all`, and the pre-commit check.
- `TurnStart` (`turn.rs`) is the one model of the repository at a turn's start: HEAD, its tree hash, and what each
  uncommitted path was (deleted, copied, not copied). `TurnStart::take` makes it (09.35), `at_head` is a clean tree's,
  `before(git, paths)` says what a path was (`Before::{Absent, Content, Unknown}`, 08.11). The session stores it as it
  is. `TreeState` is the working tree now and its tree hash.
- The change a run judges is forge-sdk's `Change`, made by `change.rs` alone: its methods say whether a path is
  changed, existed, its base copy, its text there and its added lines, for the engine and for pack code.
- `TriggerPolicy::policy(&Trigger) -> RunPolicy` is the whole of 08.6, in one table. `traits(Phase) -> PhaseTraits`
  is 08.24. No other code branches on the trigger or the phase. Executors read policy fields instead.
- Decisions are the plan's: a rule decided `off`, or `personal` and not taken, has no units there and never runs.
- `Dispositions::settle` applies 08.50 in a fixed order: scope, attribution, accept, severity by policy, once (the
  `AdviceLedger`, keyed by rule and message without location), cap. The run status is computed from what it
  settles, and so is whether a step stops a run (08.20): an accepted finding stops nothing.
- `base: branch` enforcements in turn-end and commit runs judge the change since branch-start (`change.rs`
  `branch_change`, 08.15–08.18); their findings about files the run did not change are dropped.
- `RunResult` carries:
  - the status;
  - `Output` (shown findings and notes);
  - the `Settlement`;
  - every `RuleRunRecord`;
  - the checked rules and the not-applicable rules;
  - the files fixes rewrote;
  - the hints of the rules with a shown finding (04.18), for the caller to show once after their findings;
  - the step timings.
- Ports:
  - `Tools`: tool binding and resolution, with `ToolBench` built over the Project's tool table (each tool resolved once per unit and process, never stored).
  - `UnitViews`.
  - `PackCode` (forge-project's pack host): calls a pack extension or an engine function, and a `prepare`. `Engine`
    holds the engine functions (`lock-sync`, `lock-updated`, `test-edits`, in `functions/`: one table of name,
    declaration and function; `register` gives the declarations to the registry).
  - The forge-sdk `Registry`: pack code, the ecosystems' among it (forge-model's `EcosystemCode`, to read a
    manifest's dependencies at two moments, `manifest.rs`: `lock-updated`).
- `AstGrammars` holds the linked ast-grep grammars, plus the rule check the loader needs. Its type is
  `forge_sdk::Grammars`.

## Executors

| Kind | Where | Notes |
|---|---|---|
| `grep` | `exec/pattern.rs`, `exec/records.rs` | patterns, `table`/`rows`/`says`/`unless`, prose, ratchets; `records` with `key`/`after`/`installs` (forge-guard's command models) |
| `ast-grep` | `exec/astgrep.rs` | linked library, forbid and ratchets; `where` asks the unit's type service through the served port |
| `run`, tool op | `exec/action/tool.rs`, `exec/action/once.rs` | reader `writes`/`files`/`names`/`cannot`/`each`/`keep`/report, plain diagnostics, restore on commit |
| `run`, shell | `exec/shell.rs` | placeholders quoted, tool launchers on PATH, exit 0/1/77 |
| `run`, function / extension | `exec/action/code.rs` | `ActionRequest` with only what the entry declared; tools through `forge_tools::sdk::PackTools` |
| fix | `exec/action/fix.rs` | applied or not applied |
| `keys` | `exec/keys.rs`, `exec/keys/` | key paths, every op and `present`, formats, `config: <tool>` places; 04.54's setup edit is not written (only its value is read) |
| `files` | `exec/files.rs`, `exec/files/` | `pair`, `immutable`, `forbidden`, `related`, file sets and `compare` |
| `format_stdin` | `exec/filter.rs` | a tool's formatting operation (`formats: true`) through forge-tools' `Formatters`, or a shell filter; base copies' added lines (08.13), formatted in each run (08.14) |

A run reaches the type service only through the served port its ToolTable holds (`Check::servers`, forge-tools'
`served::Servers`, which forge-project hands in; it never starts one, 06.126): each `where` question is asked
within the time the budget has left. A service that cannot answer skips the rule with `NeedsTypeService(<why>)`; an
`unchecked` match is dropped with a note. forge-check does not depend on forge-services.

Readers (06.71, 06.72): a reader's `when` is judged at prepare time (a rule run skipped where it does not hold); a
`shared` reader's operation runs once per run (`SharedRuns`), and a `once` pattern is reported only by the first job,
in rule-id order, calling that operation in the unit (`Reads`). A call whose reader takes `args: codes` keeps only
those codes (`BoundOp::keeps`). An `in-set` with `workspaces: true` reads the set file in every unit of the job's
project (its project root and the root's members).

The steps run in 08.19 order. Inside a step, the following run alone and in rule-id order: fixes, format runs,
and, where rewrites are restored, any action that is given files. The other jobs run concurrently, at most one per
core, and their results are collected in rule-id order. The budget is a deadline, and each action's timeout is cut
to the time that remains.

When a `run`'s diagnostics name only unchanged files in a turn-end, commit or pull-request run, its action runs again
on a copy of the base tree (`base_tree.rs`, 08.43, 08.44) and only its new output counts; every tool run there sets
the variables the copy's environments need (a `prepare`'s `PYTHONPATH`). A by-key extension whose tool reads other
texts for files (`BaseRun::InPlace`, 08.71) runs again in the working tree instead: no copy is made. Files a fix
rewrote join the change (08.34). In a scratch run, a `lint` run runs only for tools scratch rules give codes, and only
those codes count (08.26).

A commit run sets unstaged edits aside in git's own directory of the working tree (`forge-unstaged.patch`) and puts them back afterwards (08.36,
08.37). INT, HUP or TERM during a commit run kills the actions' process groups, puts the edits back and ends `not-run`
(08.38): the run holds the signals with forge-core's `world::interrupt::Guard`; outside a commit run they end the
process as by default. The run's scratch directory is `<state>/<repo-id>/runs/<id>/`, and it is removed when the run ends.

