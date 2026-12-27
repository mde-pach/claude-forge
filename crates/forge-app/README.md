# forge-app

Layer 6 of Forge: **the use cases** and **the session** (spec chapter 09). There is one function per command, and
`forge hook <event>` is one of them. Each takes the `Context` that the composition root (forge-cli) builds once: the
`World`, the forge-sdk `Registry`, the grammars, this executable and the ports. Each
returns an `Exit` (0, 1, 2 or 141, per 11.31) or an `AppError`, which renders as `forge: <error>` and exits 2 (141 for
a closed stdout). Use cases print only through `port::Out` and ask only through `port::Prompt`. There is no clap here.

## API

| Command | Function |
|---|---|
| `forge apply [--user\|--settings-local] [--dry-run] [--yes] [--force] [--pre-commit] [--capability-selector] [--upgrade]` | `apply::apply(ctx, ApplyFlags)` |
| `forge remove [...] [--dry-run] [--yes] [--force]` | `remove::remove(ctx, RemoveFlags)` |
| `forge status [--json]` | `status::status(ctx, Target, Render)` |
| `forge explain <id> [--json]` | `status::explain(ctx, Target, id, Render)` |
| `forge diff [--json]` | `status::diff(ctx, Target, Render)` |
| `forge check [--changed\|--since <ref>\|--all] [--rules] [--json]`, and the pre-commit check (`--changed`) | `check::check(ctx, &CheckFlags)` |
| `forge use <name> [<path>]` | `capability::use_named(ctx, name, path)` |
| `forge pack validate [<dir>] [--json]` / `test [<id>…] [--json]` / `dump` | `pack::validate`, `pack::test`, `pack::dump` |
| `forge types <op>` | `types::types(ctx, unit, op, fields)` |
| `forge serve <server>` | `servers::serve(ctx, words)` |
| `forge activate`, `forge exec <tool> <name> [args…]` | `activate::activate(ctx)`, `exec::exec(ctx, tool, name, args)` |
| `forge self update [--version <v>]` | `self_update::self_update(ctx, version)` |
| `forge statusline` | `hook::statusline(world, input)` |
| `forge hook [--user] <event>` | `hook::run(ctx, level, event, stdin)` → `Emitted` (stdout, stderr, exit code) |
| 11.30's refusal | `check::refuse_agent(ctx, words)` (`check::agent_may_run` for the hook, 09.46; one table of who may run each command) |

Ports (`port`):

- `Out`: stdout reports, plus stderr lines that the port prefixes with `forge: `.
- `Context::launcher`: the version launcher's note, which report commands show in their report (11.8).
- `Prompt`: `Terminal`, and `Question` (`YesNo`, `Line`, `Secret`) answered by a `Reply`.
- `Tour`: apply's questions on the whole terminal. `RulesStage` holds the Rules stage's answers and what follows what
  (10.80–10.82); the terminal only shows it.
- `hook::NoteStore`: the notes that hooks recorded, which `status` and `apply` take (11.9).

## Inside

- `project`: the level a setup command works on (`Target`), and its places: a command opens its forge-project
  `Project` (`project`), and `opened`/`within` hand the use case its stages with the places apply writes and records
  at that level (`Opened`). No use case loads the packs, reads `forge.yaml` or builds facts or a plan itself: it asks
  the `Project` or its `Stages` (ARCHITECTURE.md invariant 9).
- `wiring` (public for forge-cli: `FactsUnits`): the units forge-tools resolves in (`FactsUnits::of` over a plan),
  and the sandbox values; the tool table is the Project's (`Stages::tools`), and forge-model's `EcosystemCode` its
  pack host (`PackHost`).
- `servers`: a project's servers from its plan, in one place (methods of `Checker`): the configuration each is handed as
  it starts (the type service's units, an MCP server's, an LSP client's relay), the type service `forge check` starts
  (06.126, `ensure_types`), and the MCP servers apply writes to `.mcp.json` (10.32).
- `audit`: the audits of `forge status` and `forge explain` (06.104–06.113): tests written in the unit where their rule names them, and removed,
  the audit operation run and read with `audit.findings`; the config the tool runs with, printed once per unit and place
  (`config.shown_by`) or read through the dialect; `forge_tools::audit::judge`.
- `analysis::analyse`: one pass over a level, made ready by `check::checking`. It resolves the plan's tools through the Project's tool table, the active
  formatters (10.13), this machine's side of the desired state, the change set, and the open setups.
- `report`: the one report model (11.17). A report is an ordered `Vec<Section>`; a section's JSON key is its variant
  and its text is one match, so the section names match (11 Formats, "Report JSON"). `about(id)` gives `explain`'s
  view, `sources::changes` `diff`'s sections, `diff_text` its text, each change's by `change_line`. A note is printed one way, wherever a
  report holds it (`note_text`), its next step under it.
- `check::ready`: the one builder of a level made ready (`Checker`: its plan, decisions, the Project's tool table,
  units), from the level's `Stages`; `check::checking` gives it a command's, `hook::runtime::checks` the session's. `forge check`, `forge serve`, the setup commands and the session run through it, and
  so does `forge pack test`: a case is written as a project (its head committed with the tool configs
  forge-apply's `tool_configs` gives), checked, and its findings compared with what the case expects (04.84).
- `writing`: whether the person accepts (`accepts`), the consent to a change set, stuck changes, and the write; the text
  of a setup as it is proposed (`setup_text`). `apply` and `remove` share it.
- `forge_yaml`: records decisions in place in block-style `decisions`. For a flow-style mapping, the entries are
  printed instead (07.27).

- `remove` keeps a machine-wide file (the reviewer) while the user record or any other machine record lists it, or cannot be read.
- `apply` keeps one `Totals` over its rounds: the answers, each with the files it covers, and what was made. What it says and how it exits come from there, however the rounds end. Both commands plan again on a stale plan, at most `writing::PLANS` times in a row.
- `apply` writes a declined setup (or include) to `forge.yaml` as `{off: <reason>}`, with the default reason
  `declined at forge apply`.

## Claude Code: `host`

`host` is the one module that knows Claude Code: its tool names by kind (the file tools are forge-packs'
`FileTool`, the vocabulary of permission rules), its tools' input keys, the hook JSON (`host::wire`), the hook
entries and wrapper Forge registers in its settings (`host::hooks`, spec 09 "Hook entries"), the transcript the
capability digest reads (`host::transcript`) and the reviewer agent's name and definition. No other module names a
Claude Code tool.

## The session: `hook`

- `Context::launcher`: what the version launcher said when it ran this Forge instead of the pinned one (forge-launcher's
  `LauncherNote::to_note()`). SessionStart shows that note's text as its message (09.30).
- `Settings::of(&world, launcher)`: chapter 09's environment rows; `hook::budgets`: its budget table, a constant each.
- `NoteStore::of(home, repo)` (`None`: the user level's): the one reader and writer of the notes file hooks record
  (`<state>/<repo-id>/notes/hooks.json`, `<state>/user/notes/hooks.json`; 09 Formats "Notes file"). `forge status`
  and `forge apply` take them (`taken`: read and cleared, 11.9).

### Flow of one hook call

1. `host::wire::parse` reads the input once into an `Envelope` (`hook/event.rs`: `EventName`, `HookEvent`, `Call`,
   `Tool`, `Actor`); `host::wire::render` writes the response.
2. `scope::resolve` finds the project of the call (`forge.lock`, else `forge.yaml`, under the git toplevel), whether
   each level is applied, which level holds the duties (09 "Deferral rule"), the session store and the notes file.
3. The session store (`store.rs`) is read once. One file per item (`turn.json`, `reviews.json`, `reviewers.json`,
  `told.json`, `counts.json`, `held.json`, `mirror.json` with `mirror/`, `norms.json`, `not_enforced.json`, `bash/`, `bases/`), private,
  written atomically, each under its own lock. An answer that depends on state the event changes is what one
  transition on the item returns, on the item as it is then (09.107); no lock covers a decision.
4. `decide::decide(&Ctx) -> Decision { response, effects }`, per event (`decide/`: `events.rs`, `pre.rs`,
   `agents.rs` for the reviewer and permissions, `stop.rs`). It reaches the world only through the narrow `Ports`
   trait and the store's transitions.
5. `runtime/` implements the ports and performs the effects. The catalog, configs, facts and plan are the stages
   of the call's forge-project `Project` (`Project::hook`, over the repository its scope resolved), each built
   lazily at most once, and the session plan's snapshot (`Stages::snapshot`, read while every question it was
   built from has the same answer, 09.20) answers most calls without them. It also carries the
   `config` notes of `forge.yaml` (07.13), every pack's holding norms (for the norm updates of 05.11–05.13, told once
   per session from `norms.json`, retractions first) and the exposed tools (06.101: the pinned tools an active rule
   calls, or whose `on_path_when` holds). Runs go
   through forge-check (`checks.rs`) with the turn's approved test edits; a turn-end run may download tools, an
   after-edit run never does. Capabilities go through forge-capabilities, and only when a trigger reads the event.
   The type service (`types.rs`) is started and registered with at SessionStart by the one starter, launched detached
   (`forge serve start types <session>`) and waited for within the start budget (09.29); told a new turn's changed
   files, started again when needed at Stop, asked after an edit, and left at SessionEnd.
6. A panic or failure inside becomes a `forge-failure` note (`notes/hooks.json`) and no opinion.

State machines: `turn.rs` (`Turn::{None, Open, Ended}`, its transitions `continued`, `opened`, `stopping`, `stopped` for 09.33–09.77) and
`review.rs` (`ReviewState::{Waiting, HandedOut, Answered}` and `Reviewer::{Running, Closing, Ended}`, the ask key, the
reviewer's prompt and answer; an answer names its review by the id the prompt gave, 09.92). The turn's snapshot is
forge-check's `TurnStart`, stored as it is. `Call::reading` (`event.rs`) is the one reading of a tool call, made once per
call for the hooks and for a policy's cases (04.126): what it does to the files it names (forge-guard's `Act`), the edit
it makes to one file (Claude Code's own or a server's, by its `mcp.tools.edit`), whether only a snapshot tells what it
changed (09.52), and the tool file refusing it. The internals refusal, the policies, the reviewer's gate, the test-edit
ask and what follows an edit all take it. The tests an edit was found to change are kept in the turn under the call's id
(`ComparedTests`), and approved when it ran (09.51). The per-call Bash trees are kept in a private index
and object directory (forge-core's `PrivateTrees`).

### After an edit

- `pre-tool`: the test-edit ask (09.50) compares the edit's resulting text (`EditChange`: Write's content, Edit's
  replacement, or what a server's call tells) with the turn's base by forge-check's `TestBlocks`, for a file an active
  rule running `test-edits` judges; it joins the policies' verdicts under the one precedence. An edit tool's write
  outside the repository mirrors the file's content first (`mirror.json`, once per turn, 09.60).
- `post-tool`: the call's tests changed against the base are approved for the turn (`turn.json`'s `approved`,
  09.51) before its after-edit run, which gets them as forge-check's `ApprovedTests` (so does Stop). A file written
  outside the repository is judged by an `outside` or `scratch` after-edit run against its mirrored copy. A
  command's changed files are kept (`BashSnap::Changed`) for the call's `post-tool-types` when the plan has a type
  check.
- `post-tool-types` (09.66–09.68): the call's files (waited for from `post-tool` for a command) whose active
  `typecheck` run is of a language a type-service tool serves are asked of the unit's running service
  (`diagnostics`, against base copies written under the store's `types/` for the call), never started; new errors
  wake the agent (stderr, exit 2). `claude -p` without streamed input (an ancestor's command line, through `ps`)
  answers at once unless `FORGE_EDIT_TYPECHECK=always`.

## Gaps

- The places of Claude Code's settings files and directories (`.claude/settings.json`, `agents/`, `rules/`) are
  forge-apply's (`place.rs`, `desired/norms.rs`), not `host`'s.
