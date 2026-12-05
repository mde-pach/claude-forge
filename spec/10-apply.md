# 10. Apply

`forge apply` makes a level's files match what the plan and the decisions want, and records what it wrote;
`forge diff` shows what it would change; `forge remove` undoes everything it did. What goes into the plan is
chapters 02–07; what the hook entries do is chapter 09; what apply prints is chapter 11; provisioning tools is
chapter 06.

## Definitions

- **Level**: `project` (one repository; base: the repository root) or `user` (this machine's Claude Code; base:
  `$CLAUDE_CONFIG_DIR`, else `~/.claude`, written `~/.claude` below).
- **Artifact**: one thing apply puts in place, with a path, an ownership and an audience: a whole file, a
  settings entry, a marked block, an include, or a runtime directory.
- **Desired state**: the artifacts a level wants, computed from the plan, the decisions and this machine's facts
  alone. The **empty desired state** wants no artifact.
- **Actual state**: the files as they are on disk.
- **Record**: what the last apply put in place, in two stores of one format: the **shared record** (`forge.lock`
  at project level, `~/.claude/forge-user.lock` at user level) and, at project level, the **machine record**
  (`<state>/<repo-id>/record.toml`). The user record holds every user-level artifact.
- **Audience**: who an artifact is for. **Shared**: committed with the repository, the same for every clone;
  recorded in the shared record. **Machine**: this clone or this machine only; recorded in the machine record
  (at user level, in the user record).
- **Ownership**: what Forge may do to an artifact (Formats, "Ownership"): **owned**, **entry**, **block**,
  **included**, **runtime**; and for what Forge never records: **setup-written**, **input**, **audited**,
  **untouched**.
- **Change**: one difference between the desired state and the actual state, for one artifact: write or delete a
  file, add or remove an entry, add or remove a block, add or remove an include, delete a runtime directory.
- **Drift**: a difference between the actual state and the record, for one recorded artifact or one path the
  desired state claims. Its kinds: **modified** (an owned file's content differs from its recorded hash),
  **missing** (a recorded owned file is gone), **not Forge's** (a file exists where Forge would create an owned
  file, and the record does not list it), **entry missing** (a recorded entry is gone), **entry overridden** (a
  recorded scalar entry now holds another value), **block modified** (a recorded block's lines differ from its
  recorded hash, or its markers are gone), **include missing** (a recorded include is gone or changed).
- **Stuck change**: a change to an artifact with drift of kind modified, not Forge's or block modified.
- **Change set**: the changes, the drift, and the record that results, computed by one diff of a desired state
  against the actual state and the record. Apply, diff, status and remove read only the change set.
- **Consent**: the person's yes to changes in files others also write (Formats, "Ownership", column Consent):
  a yes at the terminal, or `--yes`; for a block, a yes at the terminal or `--pre-commit` only.
- **Round**: one plan, change set and write. Accepting a setup can change the plan, so apply runs rounds until a
  round accepts no setup, within the rounds budget.

## Behaviours

### Apply

- **10.1** `forge apply` computes the change set of the level's desired state, writes its changes, and writes the
  record; it writes nothing that is not a change of the change set.
- **10.2** A second `forge apply` with nothing changed prints `forge: up to date`, writes nothing, and exits 0.
- **10.3** The desired state depends only on the repository, the decisions, and this machine's facts; two runs
  on the same inputs give the same change set.
- **10.4** Shared artifacts depend only on the repository's content: two clones with the same commit and the same
  decisions get byte-identical shared artifacts and shared records.
- **10.5** With stuck changes, apply writes nothing, lists each stuck change with its drift and diff, prints
  `forge: stopped. Re-run with --force to overwrite, or move the files away.`, and exits 1.
- **10.6** `--force` makes apply overwrite modified and not-Forge's files; a block whose markers are gone is
  never overwritten and is reported with what to do.
- **10.7** A change needing consent is shown as a diff first; without consent (no terminal and no `--yes`), apply
  fails with `forge: <question> Re-run with --yes to confirm non-interactively.` and writes nothing.
- **10.8** Answering no prints `forge: cancelled; nothing written` and writes nothing.
- **10.9** Machine-audience changes need no consent and are shown as this machine's (`(this machine, not
  committed)`).
- **10.10** A missing recorded owned file and a missing recorded entry are written again without stopping.
- **10.11** An entry overridden by the person is left as the person set it and reported.
- **10.12** When a write fails, apply records what it wrote before the failure, reports the failure, and exits 1;
  `forge remove` then undoes what was written.
- **10.13** A setup accepted in a round that changes the plan (a dependency added makes a pack active) is followed
  by another round in the same run; after the rounds budget, apply stops planning and reports the open setups.
- **10.14** Shared JSON and the setups' edits are written as the project's formatter would leave them, where an
  active formatter covers the file; the recorded hash is that of the written bytes.
- **10.15** Apply deletes the directories under `.forge/` that it emptied.
- **10.16** A project-level command outside a git repository fails with `forge: not inside a git repository (use
  --user for the user-level setup)`.

### Norms files

- **10.17** Each active pack whose norms render non-empty gets one owned, shared file
  `.claude/rules/forge-<pack id, "/" replaced by "-">.md` holding its norms in the pack's order.
- **10.18** A pack active in some units only gets `paths:` frontmatter listing each unit's `<dir>/**`.
- **10.19** The first norms file by name without `paths:` frontmatter starts with the defaults line (Formats);
  when every norms file has frontmatter, each starts with it.
- **10.20** A norms file of a pack no longer active, or whose norms no longer render, is deleted.
- **10.21** The user level writes no norms file.

### Settings entries

- **10.22** An entry with an array value appends its items to the array at its path; an entry with a scalar or
  object value sets the path only when it is absent.
- **10.23** Entries are edited into the file's text in place: comments, key order and the rest of the file stay as
  written; a file that is not a JSON(C) object is an error naming it.
- **10.24** An entry already present before Forge added it is neither recorded nor ever removed.
- **10.25** Apply never changes or removes an entry it did not record.
- **10.26** A recorded entry the desired state no longer wants is removed; containers it leaves empty are removed;
  a settings file Forge created that is left empty is deleted.
- **10.27** At project level, the shared entries go to `.claude/settings.json`; with `--settings-local`, they go to
  `.claude/settings.local.json` as machine entries instead.
- **10.28** Project-level entries always written: `permissions.ask` `Edit(forge.yaml)`, `Edit(forge.lock)`,
  `Edit(.forge/**)`, `Edit(.claude/rules/forge-*.md)`; user level: `permissions.ask` `Edit(~/.claude/forge-user.lock)`
  (`//<path>` when the base is outside the home directory).
- **10.29** Each permission policy decided by settings (chapter 04) adds its `permissions.deny` or
  `permissions.ask` entry; one decided by the hook adds none.
- **10.30** At user level, sandbox policies add their entries to `~/.claude/settings.json`; at project level, to
  `.claude/settings.local.json` as machine entries, whatever `--settings-local` says.
- **10.31** A sandbox entry whose value names a machine value (chapter 04) holds this machine's value; with none
  found, the entry is left out and apply warns with the value's `missing` text.
- **10.32** A sandbox policy with `os` adds its entries only on that system.
- **10.33** At project level, with an active capability, apply adds `permissions.allow` `Bash(claude-forge use *)`.
- **10.34** A personal rule's entries are machine entries; a rule decided off adds none.

### Hook entries

- **10.35** Each row of chapter 09's hook entries for the level is one matcher group appended to `hooks.<Event>`,
  recorded as one entry.
- **10.36** Each command is the hook wrapper (Formats) for its hook event, with its timeout and options.
- **10.37** With `claude-forge` not on PATH, the wrapper exits 0 silently, except for `session-start`, whose
  wrapper prints the not-installed message (Formats) and exits 0.
- **10.38** The wrapper is POSIX, uses only builtins when Forge is missing, and holds no single quote or
  backslash pair.

### Tool configs

- **10.39** For each tool an active enforcement runs whose tool has a config facet (chapter 06), apply writes the
  owned, shared file `.forge/tools/<file>`: the facet's base, then the settings of the rules the project
  enforces, merged.
- **10.40** The project's config of that tool, in each unit where the tool applies, gets the tool's include (the
  facet's include key, or, for a tool whose config includes no other file, the table Forge owns), proposed as a
  setup needing consent; once accepted it is recorded as an include.
- **10.41** Where the tool is used and configured nowhere, the include is a new config holding only the include,
  recorded as created.
- **10.42** A config Forge cannot edit structurally is reported with the change to make, and nothing is written
  to it.
- **10.43** For a person's personal rules, apply writes the machine file `.forge/personal/tools/[<unit>/]<file>`,
  which includes the project's config of the tool, and `.forge/personal/.gitignore` holding `*`; it deletes them
  when no personal rule needs them.

### Tool servers and plugins

- **10.44** For each active tool with a server facet, apply adds its server to `.mcp.json`
  (`mcpServers.<server>`), and `enabledMcpjsonServers` `<server>` and `permissions.allow` `mcp__<server>` to
  `.claude/settings.json`; these are shared entries.
- **10.45** The server's project files the facet names are owned shared files; the directories it names as its
  runtime state are recorded as runtime.
- **10.46** With `--settings-local`, no `.mcp.json` entry is written, and apply says the server is not set up.
- **10.47** For each Claude Code plugin a server facet conflicts with that the person's user settings enable,
  apply adds `enabledPlugins.<plugin>` `false` to `.claude/settings.local.json` as a machine entry.
- **10.48** A plugin entry is removed when the person's user settings no longer enable the plugin or the server is
  no longer active; a `false` the person wrote is never removed.

### The reviewer definition

- **10.49** Apply, at either level, writes the reviewer's definition `~/.claude/agents/quality-reviewer.md` as an
  owned machine file: `model` from `FORGE_REVIEW_MODEL` (else `inherit`), `effort` from `FORGE_REVIEW_EFFORT`
  (else `medium`), `background: false`, no `tools`, and a fixed short system prompt.
- **10.50** A file of that name Forge did not record is not Forge's: apply stops on it (10.5).
- **10.51** `forge remove` deletes the definition only when no other level applied on this machine still records
  it.

### The commit-time check

- **10.52** Apply proposes to check commits with `claude-forge check --changed`, as a setup: git's pre-commit hook
  where the project uses no hook manager, else a block in the first hook manager found (the managers are pack
  data, by rank).
- **10.53** Git's pre-commit hook is created only when absent, as an owned machine file holding the script of
  Formats.
- **10.54** A block is added between the block markers of Formats, recorded with the hash of its lines; the rest
  of the file is never changed.
- **10.55** Nothing is proposed when the manager's file already runs the check, when `core.hooksPath` is outside
  the repository, or without a terminal, `--yes` (the git hook) or `--pre-commit`.
- **10.56** A commit run by Claude Code (`CLAUDECODE` set), or without `claude-forge` on PATH, passes through the
  hook and the block; the git hook says when Forge is missing.

### Setups

- **10.57** Changes a setup makes to the project's own files are setup-written: never recorded, never drift,
  never undone by `forge remove`.
- **10.58** A setup is never proposed for a personal decision.

### Drift

- **10.59** Drift is computed only by the diff of the change set: apply, diff, status and remove report the same
  drift for the same state.
- **10.60** A recorded owned file whose content no longer has its recorded hash is modified drift.
- **10.61** A file at a path the desired state claims as owned, not in the record, is not-Forge's drift.
- **10.62** A recorded entry gone from its file is entry-missing drift; a recorded scalar entry with another value
  is entry-overridden drift.
- **10.63** A recorded block whose lines no longer hash to the record, or whose markers are gone, is
  block-modified drift.
- **10.64** A recorded include gone from, or changed in, the project's config is include-missing drift; apply
  proposes it again, needing consent.
- **10.65** A machine artifact never appears as drift on another clone or machine.

### The record

- **10.66** The shared record lists exactly the shared artifacts apply put in place; the machine record exactly
  the machine ones; neither lists a setup-written change.
- **10.67** The shared record is the same on every machine for the same commit and decisions.
- **10.68** The record is written after the changes; a record that would list no artifact is deleted rather
  than written.
- **10.69** A record that does not parse fails every command that reads it with `<path>: <error>; fix it or delete
  it`.
- **10.70** A record with an unknown key, a path outside the base, a path with `.`, `..`, an empty segment or a
  backslash, or an artifact of a kind Forge never writes at that path, is refused as a whole: `<path>: refused:
  <problems>`.
- **10.71** The record is complete for remove: `forge remove` reads only the record and the actual state, never
  the packs.

### `forge diff` and `--dry-run`

- **10.72** `forge diff` prints every change of the change set (files as unified diffs; entries, blocks and
  includes as diffs of their files; machine changes marked as this machine's), then every drift, and writes
  nothing.
- **10.73** `forge diff` exits 1 when there is a change or drift, else 0.
- **10.74** `forge apply --dry-run` prints what `forge diff` prints, writes nothing, and exits 0.
- **10.75** `forge remove --dry-run` prints the change set of the empty desired state, writes nothing, and exits 0.

### `forge remove`

- **10.76** `forge remove` writes the change set of the empty desired state: it deletes every recorded owned file
  and runtime directory, removes every recorded entry, block and include, then deletes the record.
- **10.77** After `forge apply` then `forge remove` on a level, every file is as it was before the apply, but for
  setup-written changes.
- **10.78** A recorded include whose config Forge created and that holds nothing else is deleted; otherwise only
  the include is taken out.
- **10.79** `forge remove` never removes an entry, key or line it did not record.
- **10.80** Stuck changes stop `forge remove` as they stop apply (10.5); `--force` deletes modified owned files; a
  block whose markers are gone is left in place with instructions, and remove exits 1.
- **10.81** Consent for shared changes is asked as apply asks it.
- **10.82** With no shared record, `forge remove` prints `forge: no <record path>; nothing to remove` and exits 1.
- **10.83** Without the machine record, the machine artifacts are left in place and remove says so: `forge: note:
  this machine has no record of what forge added here; <files> are left as they are`.
- **10.84** `forge remove` at project level leaves the user level's artifacts, and at user level the projects'.

### `forge use`

- **10.85** `claude-forge use <name>` prints the text of an active, available capability (chapter 05) on stdout
  and nothing else, a newline added when the text has none.
- **10.86** `<name>` is the capability id's last segment when it is unique among the active capabilities, else
  the whole id; both are accepted.
- **10.87** Any other name prints `No capability named "<name>" is available here.` on stderr and exits 1.
- **10.88** `claude-forge use` writes nothing, downloads nothing, and runs for the agent.

### User level

- **10.89** `forge apply --user` writes `~/.claude/settings.json` (the user level's permission and sandbox entries,
  the always-written ask, the user hook entries), the reviewer definition, and `~/.claude/forge-user.lock`.
- **10.90** The user level writes no norms file, tool config, include, block or server entry; a user-level pack
  with an enforcement only the project level runs is reported with a warning.
- **10.91** The user record's paths are relative to `~/.claude`.
- **10.92** The launcher never reads the user record.
- **10.93** `--user` and `--settings-local` together are a usage error.

## Formats

### Ownership

| Ownership | Paths | Audience | Recorded | Consent | Apply | Remove |
|---|---|---|---|---|---|---|
| owned | `.claude/rules/forge-*.md`, `.forge/tools/<file>`, a server's project files | shared | file, hash | no | writes the whole file | deletes it |
| owned | `.forge/personal/tools/**`, `.forge/personal/.gitignore`, git's pre-commit hook it created, `~/.claude/agents/quality-reviewer.md` | machine | file, hash | no | writes the whole file | deletes it |
| entry | `.claude/settings.json`, `.mcp.json` | shared | file, path, value | yes | adds the entry | removes it |
| entry | `.claude/settings.local.json` (sandbox, plugins, `--settings-local`, personal rules) | machine | file, path, value | no | adds the entry | removes it |
| entry | `~/.claude/settings.json` | machine (user record) | file, path, value | yes | adds the entry | removes it |
| block | a hook manager's file | shared | file, manager, created, hash | yes (terminal or `--pre-commit`) | adds the marked block | removes it, and the file when created and left empty |
| included | the project's config of a tool (its include key, or the table Forge owns) | shared | file, tool, path, value, created | yes | adds the include, or creates the config | removes it, or the config when created and left as created |
| runtime | the directories a server facet names as its state | machine | path | no | nothing | deletes them |
| setup-written | what an accepted setup changed (edits, created templates, dependencies, locks) | shared | no | yes | the setup writes it | nothing |
| input | `forge.yaml`, `.forge/` packs, rules and decisions, `.forge/personal/` decisions | — | no | — | reads | nothing |
| audited | tool configs and manifests the audits read | — | no | — | reads | nothing |
| untouched | everything else (`CLAUDE.md`, other `.claude/rules/*`, skills, git config, CI files) | — | no | — | nothing | nothing |

### The record

TOML. The shared record's first line is `# Generated file: do not edit.`; the machine record has the same tables
and no version keys.

```toml
# Generated file: do not edit.
forge = "0.7.0"                     # the Forge version that wrote it; the launcher reads only this key
claude_code_min = "2.1.295"         # the Claude Code minimum of that version
plan = "<sha256>"                   # fingerprint of the plan: active packs, rules, roles' patterns

[rules]                             # each active rule and policy id -> sha256 of its definition
"python/ruff" = "<sha256>"

[capabilities]                      # each active capability id -> sha256 of its definition
"acme/web-browser" = "<sha256>"

[roles]                             # each file role the active rules use -> its patterns
alembic-migrations = ["alembic/versions/**"]

[tools]                             # the tool pins of this Forge version
uv = "0.13.1"

[[files]]                           # owned files
path = ".claude/rules/forge-python.md"
hash = "<sha256>"

[[entries]]                         # settings entries
file = ".claude/settings.json"
path = "permissions.ask"
value = "Edit(forge.yaml)"          # a string; any other JSON value as json = "<JSON text>"
file_created = false                # whether Forge created the settings file

[[blocks]]
file = ".pre-commit-config.yaml"
manager = "pre-commit"
created = false
hash = "<sha256>"                   # of the block's lines, indentation removed

[[includes]]
file = "ruff.toml"
tool = "ruff"
path = "extend"
value = ".forge/tools/ruff.toml"    # a string; any other JSON value as json = "<JSON text>"
created = false

[[runtime]]
path = ".serena/cache"
```

- `forge` is the first key, an exact version `MAJOR.MINOR.PATCH[-pre][+build]`.
- Hashes are lowercase hex sha256 of the exact bytes written.
- Paths are relative to the level's base, `/`-separated.
- Tables and arrays are in a stable order (by path, then by entry), so the same state writes the same bytes.

### Hook wrapper

Each entry's command is `sh -c '<script>'`:

- `session-start`: `command -v claude-forge >/dev/null 2>&1 || { printf "<json>\n"; exit 0; }; exec claude-forge
  hook session-start`, where `<json>` is `{"systemMessage":"Forge is not installed, so this project's checks
  are off. Install it with: <install command>"}` with its double quotes escaped and the apostrophe written
  `\047`;
- every other event: `command -v claude-forge >/dev/null 2>&1 || exit 0; exec claude-forge hook <event>`;
- at user level, `hook --user <event>` in place of `hook <event>`.

A matcher group as written:

```json
{"matcher": "Bash", "hooks": [{"type": "command", "command": "sh -c '…'", "timeout": 180, "onFailure": "block"}]}
```

`matcher` is absent for an event without one; `onFailure` and `asyncRewake` only where chapter 09 gives them.

### Commit-time check

Git's pre-commit hook:

```sh
#!/bin/sh
# Generated by forge. Remove with forge remove.
[ -z "$CLAUDECODE" ] || exit 0
command -v claude-forge >/dev/null 2>&1 || { echo "forge: claude-forge is not installed, so this commit is not checked" >&2; exit 0; }
exec claude-forge check --changed
```

A block, in a hook manager's file:

```text
# forge: begin (forge remove deletes this block)
<the manager's form of: sh -c '[ -z "$CLAUDECODE" ] || exit 0; command -v claude-forge >/dev/null 2>&1 || exit 0; exec claude-forge check --changed'>
# forge: end
```

### Norms file

```markdown
---
paths:
  - "<unit dir>/**"
---
These are this project's defaults. When the task or the user explicitly asks for something different, do what they ask and point out the conflict; never override an explicit instruction with these defaults.

<norm>

<norm>
```

The frontmatter only for a pack active in some units; the defaults line only as 10.19 says.
