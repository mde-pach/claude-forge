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
| `forge self update [--version <v>]` | `self_update::self_update(ctx, version)` |
| 11.30's refusal | `check::refuse_agent(ctx)` |

Ports (`port`):

- `Out`: stdout reports, plus stderr lines that the port prefixes with `forge: `.
- `Prompt`: `Terminal`, and `Question` (`YesNo`, `Choice`, `Line`, `Secret`) answered by a `Reply`.
- `ServerFacets`: the active tools' MCP server entries that apply writes.
- `RecordedNotes`: the notes that hooks recorded, which `status` and `apply` take.

## Inside

- `project`: finds the level (`Target`) and loads the catalog, `forge.yaml` and the personal file (`Loaded`).
- `wiring`: adapters that connect the registry to forge-model's `EcosystemCode`, the sandbox values, the
  `UnitView`s, and the tool resolver of one invocation.
- `analysis::analyse`: one pass over a level. It computes the facts, the plan, the tool table, the active
  formatters (10.13), this machine's side of the desired state, the change set, and the open setups.
- `report`: the one report model (11.17). `SectionKey` is the single ordered table; text and JSON both render from
  it, so the section names match (11 Formats, "Report JSON"). `about(id)` gives `explain`'s view, `diff_text()` gives
  `diff`'s, and `unified` is the unified diff.
- `writing`: consent, stuck changes, and the write. `apply` and `remove` share it.
- `forge_yaml`: records decisions in place in block-style `decisions`. For a flow-style mapping, the entries are
  printed instead (07.27).

Resolution 121 is handled here in two places:

- `remove` keeps `~/.claude/agents/quality-reviewer.md` while the user record or any other machine record lists it.
- A declined setup (or include) is written to `forge.yaml` as `{off: <reason>}`, with the default reason
  `declined at forge apply`.

## Gaps

- forge-apply has no "release" operation. When remove keeps the shared reviewer, its record entry stays, so that
  record is not deleted.
- forge-services exposes no per-server notes (06.118), so `servers[].notes` is always empty. `forge check` does not
  start the type service (06.126), so `where` rules are reported as not enforced.
- Audits (06.104–113) have no runner, so status reports `skipped`/`unavailable` only.
- `pack test` has these gaps:
  - `tests.deps` is not written, because the manifest syntax belongs to each ecosystem.
  - A text case's path is guessed from the language's `example` and the scope's first glob.
  - Claude Code's `Bash` and file-input keys are local constants; forge-guard should export them.
- `self update` takes the "latest" release from `<url>/latest/download/SHA256SUMS`. This lookup is not specified.
- `use`'s 05.59 line gets the `forge: ` prefix of 11.13.
- forge-model's `EcosystemCode` does not match forge-sdk's form and lock contracts, so it is adapted in `wiring`.
