# forge-app

Layer 5 of Forge: **the use cases**. There is one function per command. Each takes the `Context` that the
composition root (forge-cli) builds once: the `World`, the forge-sdk `Registry`, the grammars, and four ports. Each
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
| `forge use <name>` | `capability::use_named(ctx, name)` |
| `forge pack validate [<dir>] [--json]` / `test [<id>…] [--json]` / `dump` | `pack::validate`, `pack::test`, `pack::dump`; `pack::schemas()` |
| `forge types <op>` | `types::types(ctx, unit, op, fields)` |
| `forge serve <server>` | `servers::serve(ctx, words)` |
| `forge self update [--version <v>]` | `self_update::self_update(ctx, version)` |
| 11.30's refusal | `check::refuse_agent(ctx)` |

Ports (`port`):

- `Out`: stdout reports, plus stderr lines that the port prefixes with `forge: `.
- `Context::launcher`: the version launcher's note, which report commands show in their report (11.8).
- `Prompt`: `Terminal`, and `Question` (`YesNo`, `Choice`, `Line`, `Secret`) answered by a `Reply`.
- `RecordedNotes`: the notes that hooks recorded, which `status` and `apply` take.

## Inside

- `project`: finds the level (`Target`) and loads the catalog, `forge.yaml` and the personal file (`Loaded`).
- `wiring` (public for forge-cli: `FactsUnits`): the units forge-tools resolves in (`FactsUnits::of` over a plan,
  `of_facts` over the session's facts), the sandbox values, and the tool resolver of one invocation. The registry is
  forge-model's `EcosystemCode` itself (forge-sdk, resolution 163).
- `servers`: a project's servers from its plan, in one place (`ProjectServers`): the `Prepare` that `forge serve`
  runs with (type service, LSP hub, MCP server), the type services `forge check` starts (06.126, `ensure_types`),
  and the MCP servers apply writes to `.mcp.json` (10.32, `mcp_servers`).
- `audit`: the audits of `forge status` and `forge explain` (06.104–06.113): tests written in the unit and removed,
  the audit operation run and read with `audit.report`, `effective.op` read, `forge_tools::audit::judge`.
- `analysis::analyse`: one pass over a level. It computes the facts, the plan, the tool table, the active
  formatters (10.13), this machine's side of the desired state, the change set, and the open setups.
- `report`: the one report model (11.17). `SectionKey` is the single ordered table; text and JSON both render from
  it, so the section names match (11 Formats, "Report JSON"). `about(id)` gives `explain`'s view, `diff_text()` gives
  `diff`'s, and `unified` is the unified diff.
- `check::checking`: a loaded project made ready to check (its plan, tools and units). `forge check` runs through
  it, and so does `forge pack test`: a case is written as a project (its head committed with the tool configs
  forge-apply's `tool_configs` gives), checked, and its findings compared with what the case expects (04.84).
- `writing`: consent, stuck changes, and the write. `apply` and `remove` share it.
- `forge_yaml`: records decisions in place in block-style `decisions`. For a flow-style mapping, the entries are
  printed instead (07.27).

Resolution 121 is handled here in two places:

- `remove` keeps `~/.claude/agents/quality-reviewer.md` while the user record or any other machine record lists it.
- A declined setup (or include) is written to `forge.yaml` as `{off: <reason>}`, with the default reason
  `declined at forge apply`.

## Gaps

- `forge check` starts the type services its rules ask (06.126), but forge-check still skips a `where` rule
  (`NeedsTypeService`): it asks no service yet.
- Audits read `effective` only through `effective.op`; a config read through the dialect (`effective.at` alone) is
  not done, and apply does not run audits (06.104 lists it).
- 12.6: `forge apply` refuses a Claude Code older than the minimum, but not yet a missing `claude` (the behaviour
  tests' PATH has none; the harness needs a `claude` stub first).
- `pack test` judges a rule of `tool` enforcements alone through the audit (`audit::case_hits`), not through a
  check run: forge-check runs a tool only from the rules that run it.
- forge-hooks still has its own copy of `needs_types` (forge-model's `RuleInUnit::asks_types` now) and of the
  Claude Code input keys (forge-guard's `ToolCall::PATH_KEYS`, `COMMAND_KEY`).
- A setup extension cannot give its own `why` (forge-sdk's `SetupResponse::Proposed` has none), so a setup `why`
  with `{why}` filled by no action is left out (05.70).
