# Forge

Forge gives a repository the rules, policies and capabilities of its stack, for Claude Code.

It is one binary, `claude-forge` (also installed as `forge`). It reads **packs** (YAML about one technology each:
Python, Django, Terraform, …), works out which of them apply to your repository and where, and then:

- `forge apply` writes a small Claude Code setup into the repository: norms files the agent reads
  (`.claude/rules/forge-*.md`), hook and permission entries in `.claude/settings.json`, MCP server entries, and,
  with your consent, a pre-commit check. It records what it wrote in `forge.lock`.
- During a session, Claude Code calls `claude-forge hook <event>`. Forge denies or asks about tool calls its
  policies cover, checks each edit, and blocks the end of a turn while the change breaks a rule.
- `forge check` runs the same rules on a staged commit (`--changed`), a pull request (`--since <ref>`) or the whole
  project (`--all`).

Documentation: <https://mde-pach.github.io/claude-forge/> (a guide, a page per pack, rule, policy and capability, and
the CLI, schemas and specification). The specification is [`spec/`](spec/).

## Install

Any one of (the last builds Forge, and needs a C compiler):

```sh
curl -LsSf https://github.com/mde-pach/claude-forge/releases/latest/download/install.sh | sh
uv tool install claude-forge
npm install -g @maximedepachtere/claude-forge
cargo install --locked --git https://github.com/mde-pach/claude-forge forge-cli
```

You need `git` and Claude Code 2.1.295 or later. Forge needs no Python, Node or Bun of its own: the tools its rules
run (ruff, ty, Biome, …) are pinned and downloaded into its cache when a plan needs them. Hook entries call
`claude-forge`, so another program named `forge` on your PATH (Foundry's) never runs in its place.

## A first run

```sh
cd my-app
forge apply            # plans the repository, asks for undecided decisions and proposed setups, writes the setup
forge status           # what is active where and why, what was written, drift, notes
```

`forge apply --dry-run` prints the change set and writes nothing; `--yes` confirms changes to shared settings files
and accepts proposed setups. Commit the files `forge apply` wrote. Then start Claude Code in the repository: the hook
entries are in place.

Once per machine, `forge apply --user` sets up the user level in `~/.claude`: its hooks, the reviewer and the
capability selector's consent.

| Command | Does |
|---|---|
| `forge apply` | Plans the level, asks for undecided decisions and proposed setups, writes the change set and the record, provisions the plan's tools. |
| `forge status` | The whole report: active packs and why, rules and their decisions, what is written, drift, notes. `--json`. |
| `forge explain <id>` | The report for one pack, rule, policy, capability or setup. |
| `forge diff` | What `apply` would change, and drift from the record. |
| `forge remove` | Takes out exactly what the record holds. |
| `forge check` | Runs the active rules: `--changed` (the staged commit), `--since <ref>` (a pull request), `--all` (every file, the default). `--rules <ids>`, `--json`. |
| `forge use <name>` | Prints a capability's text (the agent runs it when a capability is offered on demand). |
| `forge pack validate` / `test` / `dump` | Loads packs and prints load issues; runs their test cases; prints them as JSON. |
| `forge self update` | Replaces the installed binary with a release. |

Every command takes `--help`. Run from Claude Code's own shell (`CLAUDECODE` set), most commands refuse: the checks
run by themselves.

## The concepts

| Concept | What it is |
|---|---|
| **Pack** | A bundle of knowledge about one technology, active in a unit (the repository root or a workspace package) when its condition holds. A child pack (`packs/python/django/`) is active only where its parent is. |
| **Rule** | A convention the project holds, decided only by deterministic facts: its enforcements check it (codes of the project's own tools, patterns, configuration values, files, commands), its tests prove it, and it may carry a fix. |
| **Policy** | What the agent is refused or asks about (commands, files, tools, repeated calls), and sandbox settings. To you it is a rule like the others. |
| **Norm** | Text every session reads while its pack is active: what is true here. Never checked. |
| **Capability** | A procedure the agent gets only when the task needs it, chosen by the capability selector. It never enforces anything. |
| **Setup** | A change Forge proposes to the project's own files (a config, a template); once accepted, the files are yours. |
| **Tool** | An external program Forge finds or downloads, runs through versioned operations, reads output from, and audits the config of. |
| **Project facts** | What Forge reads from the repository to decide what applies where: units, dependencies, facts, languages, file roles. |
| **Decision** | Who a rule binds, in `forge.yaml`: `project`, `personal` or `off` (with a reason). |

The [introduction](https://mde-pach.github.io/claude-forge/guide/introduction/) explains them with examples;
[spec chapter 01](spec/01-principles.md) has the glossary.

## What lives where

In the repository:

```
forge.yaml                  your decisions and settings (optional)
forge.lock                  the record: what Forge wrote, the Forge version and tool pins
.forge/packs/<id>/          project packs (optional)
.forge/rules/, policies/ …  project rules and other project items (optional)
.forge/personal/            your personal decisions, not committed
.claude/settings.json       hook and permission entries
.claude/rules/forge-*.md    the norms files
```

Everything else is in Forge's cache and state roots (spec [12](spec/12-distribution.md)), never in the repository.

## Contributing

[`CONTRIBUTING.md`](CONTRIBUTING.md) covers the workspace, the tests and how packs are edited;
[`ARCHITECTURE.md`](ARCHITECTURE.md) is the map of the code. Pack authors: the
[writing packs](https://mde-pach.github.io/claude-forge/contributing/writing-packs/) pages.
