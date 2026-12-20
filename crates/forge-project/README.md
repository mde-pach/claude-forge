# forge-project

Layer 5 of Forge: **the Project**, the one place a repository's (or the user level's) stages are assembled
(ARCHITECTURE.md, invariant 9):

```text
Inputs (level, Repository, packs, listing)
   └─► Catalog ─► forge.yaml + personal file ─► Decisions
                       └─► ProjectFacts ─────────────┴─► Plan      (each built at most once)
   └─► ToolTable (the catalog's tools; downloads from the trigger's run policy, 06.96)
```

Every command, hook, pack tool and `forge internal` opens a `Project`; none loads the packs, reads `forge.yaml` or
builds facts or a plan itself. The builders (`Catalog::load`, `ProjectConfig::parse`, `PersonalConfig::parse`,
`Decisions::new`/`none`, `ProjectFacts::gather`/`user_level`, `Plan::build`, `ToolSpecs::from_catalog`,
`ToolTable::new`) are clippy `disallowed_methods`
everywhere else (`clippy.toml`), and forge-app depends on neither forge-packs nor forge-model (`deny.toml`).

## Public API

- Opening, one named constructor per caller:
  - `Project::command(world, code, level, trigger)`: at project level the repository of the working directory
    (`CLAUDE_PROJECT_DIR`, else the working directory, up to its git root; 11.36, 12.7, 12.20), at user level the
    bundled packs alone.
  - `Project::pack_tool(world, code, checked, trigger)`: `forge pack validate | test | dump`, `forge internal` and
    `forge explain` outside a repository: the repository's packs inside one, the bundled packs alone outside (02.58);
    `checked` checks the bundled files as the project's (02.57).
  - `Project::packs_dir(world, code, dir)`: `forge pack validate <dir>` (02.59).
  - `Project::hook(world, code, (level, trigger), repository)`: the level of a hook call, with the repository its
    scope resolved (09 "Project of a call").
  - Every Project runs under a trigger (08.69): a command's, a hook's and a pack tool's is given (`full-report` for
    `forge pack test` alone); `packs_dir`'s is `after-edit`, the cases' `full-report`.
  - `Project::case` / `Project::written_case`: a pack test case's repository over the test's catalog (04.84); a
    written case (a policy's or a catalogue's, 04.126, 05.106) lists the files it wrote and reads no configuration:
    its files are what it is about.
- What it is built from: `root()`, `base()` (the level's base and state id: the repository's, or Claude Code's
  configuration directory at user level), `repository()` (`Repository { root, id }`, found together), `catalog()` (loaded
  once; every load issue fails it, 02.51–02.53), `load_issues()`, `config()`, `config_exists()`, `unknown_ids()`
  and `refuse_unknown_ids()` (07.13).
- `project.with(|stages| ..)`: the scope the other stages live in. `Stages` builds `decisions()`, `repo_files()`,
  `facts()` and `plan()` at most once while the closure runs (the plan borrows the facts and the catalog, so they
  share that frame and never outlive the Project), `tools()`: the ToolTable every user of a tool in the scope asks
  (06.11), and records the tool table's answers the plan asked
  (`tool_answers()`, `ToolAnswer`).
- `project.runtime(forge)`: the repository's servers (`Runtime`): where each lives (`place`, `types_socket`), the one
  Starter (`start_types(configs, holder)`: started when none answers, the holder registered, each unit loaded with
  the configuration handed in, 06.124, 06.126), `types_answer(units, waits)` (a hook's wait for the starter it
  launched, 09.29), `types_client` (ask, never start), `status` (`forge status`), `serve_types` and `run_mcp`
  (`forge serve types | mcp`). The ToolTable's served port is this runtime's `Running`. `Place::of`, `Starter::of`,
  `Running::new`, `service::serve` and `mcp::run` are clippy `disallowed_methods` everywhere else.
- The hook cache's checks: `fingerprint(also, files)` over what the stages are built from, and the stages'
  `tools_same(answers)`, asked of the one tool table (09.20).
- `ProjectError`: why a Project or a stage failed, cloned so a stage fails the same way for every asker. A command
  prints it (`forge: <error>`, exit 2); a hook records it as a note, a refused `forge.yaml` or personal file as a
  `config` note (07.3, 09.22).
- `packs` and `model`: the stages' types the use cases read, re-exported by name (never a builder, never a whole
  module).

## Invariants

- One answer to no git, no working directory and outside a repository, for every caller (11.36, 12.7, 02.58).
- The repository's root and its id are found once, together (`Repository`); nothing above re-derives them.
- A stage is built only when asked, at most once per Project (the catalog, `forge.yaml` and the personal file) or
  per scope (the decisions, the listing, the facts, the plan).
- Every refusal of `forge.yaml` and the personal file is an issue of their parsers (07.3, 07.19, 07.20); the
  decisions are made from what parsed, and cannot fail.
