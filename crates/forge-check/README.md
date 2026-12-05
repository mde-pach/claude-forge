# forge-check

Layer 4 of Forge: **runs** (spec chapter 08). Given a plan (forge-model) and a request, it works out the change and
its base, runs the rule runs of each step in order, attributes candidates to the change, settles what each one
becomes, and gives the run result and exit code.

## API

```rust
let check = Check { plan, decisions, settings, tools, registry, functions, world, machine, git, repo_state, only, ledger };
let result: RunResult = check.run(&Request::Commit)?;   // Err(CheckError) = `not-run`
std::process::exit(result.exit_code());
```

- `Request`: `AfterEdit { area, files, turn, part }`, `TurnEnd { turn }`, `Commit`, `PullRequest { reference }`,
  `FullReport`. forge-hooks sends the first two. forge-cli sends the others: `--changed`, `--since <ref>`,
  `--all`, and the pre-commit check.
- `TriggerPolicy::policy(&Trigger) -> RunPolicy` is the whole of 08.6, in one table. `traits(Phase) -> PhaseTraits`
  is 08.24. No other code branches on the trigger or the phase. Executors read policy fields instead.
- `Dispositions::settle` applies 08.50 in a fixed order: scope, attribution, accept, severity by policy, once (the
  `AdviceLedger`), cap. The run status is computed from what it settles.
- `RunResult` carries:
  - the status;
  - `Output` (shown findings and notes);
  - the `Settlement`;
  - every `RuleRunRecord`;
  - the checked rules and the not-applicable rules;
  - the deferred rules (the after-edit type check, which chapter 09 runs);
  - the files fixes rewrote;
  - the step timings.
- Ports:
  - `Tools`: tool binding and resolution, with `ToolBench` built over forge-tools' resolver and the process's tool table (resolved per process, never stored, R101).
  - `UnitViews`.
  - `EngineFunctions`, with `NoEngineFunctions` as the default.
  - The forge-sdk `Registry`, for pack extensions.
- `AstGrammars` holds the linked ast-grep grammars, plus the rule check the loader needs. Its type is
  `forge_sdk::Grammars`.

## Executors

| Kind | Where | Notes |
|---|---|---|
| `grep` | `exec/pattern.rs` | patterns, `table`/`rows`/`says`/`unless`, prose, ratchets |
| `ast-grep` | `exec/astgrep.rs` | linked library, forbid and ratchets; `where` is skipped (type service) |
| `run`, tool op | `exec/action.rs` | reader `writes`/`files`/`names`/`cannot`/`each`/`keep`/report, plain diagnostics, restore on commit |
| `run`, shell | `exec/shell.rs` | placeholders quoted, tool launchers on PATH, exit 0/1/77 |
| `run`, function / extension | `exec/action.rs` | `ActionRequest` with only what the entry declared; tools through `forge_tools::sdk::PackTools` |
| fix | `exec/action.rs` | applied, not applied, or the `needed` finding naming the command |
| `keys`, `files` | `exec/keys.rs`, `exec/files.rs` | not yet run: skipped with a note |

The steps run in 08.19 order. Inside a step, the following run alone and in rule-id order: fixes, format runs,
and, where rewrites are restored, any action that is given files. The other jobs run concurrently, at most one per
core, and their results are collected in rule-id order. The budget is a deadline, and each action's timeout is cut
to the time that remains.

A commit run sets unstaged edits aside in `.git/forge-unstaged.patch` and puts them back afterwards (08.36,
08.37). The run's scratch directory is `<state>/<repo-id>/runs/<id>/`, and it is removed when the run ends.

## Example

```sh
cargo run -p forge-check --example check -- [<work dir>]
```

The example writes a small Python project and commits it as the base, then edits it. It then runs a turn-end check,
a commit check (one file staged) and the full report. All three use this repository's packs, with tools resolved for
real.
