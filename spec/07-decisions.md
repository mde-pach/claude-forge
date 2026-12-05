# 07 Decisions (`forge.yaml`)

`forge.yaml` is the project's configuration, at the repository root, committed. It selects packs beyond what
activation finds, decides who each rule, capability and setup binds, accepts single findings, changes file roles and
holds pack settings. `.forge/personal/forge.yaml` holds one person's own decisions.

## Definitions

- **Decision**: who an item binds: `project`, `personal` or `off` with a reason.
- **Decidable item** (in this chapter, **item**): an item a decision applies to: a rule, policy, capability or setup.
- **Deciding entry**: the entry of `decisions` that decides an item: its own id's, else its nearest enclosing pack's.
- **Undecided**: an active item with no deciding entry.
- **Taken**: said of a `personal` item that this person's personal file names, directly or by a pack.
- **Accept entry**: one entry of `accept`, setting aside the findings of one rule that match it.
- **Pack selection**: `packs.add` and `packs.remove`.
- **Role change**: one entry of `roles`, changing a file role's patterns for this project.
- **Pack settings**: a section of `settings`, keyed by pack id, in the shape the pack declares.
- **Personal file**: `.forge/personal/forge.yaml`.

## Behaviours

### The file

- **07.1** `forge.yaml` is optional. Without it, activation alone decides the packs, every active item is
  undecided, and nothing is accepted.
- **07.2** A `forge.yaml` holding nothing but comments is read as no file; a key with an empty value is read as
  absent.
- **07.3** `forge` is required: the Forge version the file is written for, `"<major>.<minor>"`. A value newer than
  the running Forge's is refused: `forge: forge.yaml: written for Forge <v>; this is Forge <w>`.
- **07.4** An unknown key, a value of the wrong shape, or an id that is not a valid id is refused, naming its path:
  `forge: forge.yaml: /<path>: <error>`. Every command that loads the file then exits 2; a hook stays silent and
  records a `config` note.
- **07.5** `forge.yaml` is an input. Forge writes it only to record the person's answers in `decisions` (07.27); it
  keeps the rest of the file, comments and formatting included.
- **07.6** At user level there is no `forge.yaml` and no personal file: every active user-level item binds the person.

### Pack selection

- **07.7** `packs.add: [<pack id>]` activates each pack, and every ancestor of a child pack, in every unit, whatever
  their conditions; `forge status` gives `forge.yaml` as the reason.
- **07.8** `packs.remove: [<pack id>]` deactivates each pack everywhere, with every pack nested under it and every
  pack whose condition needs it to be active.
- **07.9** A pack in both `add` and `remove` is refused (07.4).
- **07.10** An id in `packs` naming no known pack is a `config` note; the rest of the selection applies.

### Decisions

- **07.11** `decisions` maps a pack id or an item id to `project`, `personal` or `{off: <reason>}`; the reason is a
  non-empty string.
- **07.12** The deciding entry of an item is the entry of its own id, else of its nearest enclosing pack
  (`python/django` before `python` for `python/django/no-raw-sql`).
- **07.13** An entry naming a pack decides that pack's items and those of every pack nested under it that has no
  nearer entry. It never deactivates the pack: its norms stay.
- **07.14** An active item with no deciding entry is undecided: it binds as `project`, and `forge status` lists it
  under `undecided` until someone decides.
- **07.15** An entry naming no known pack or item is a `config` note; an entry naming a known item that is not active
  here says nothing.

### What each decision means, per kind

- **07.16** A rule decided `project` (or undecided) is enforced for everyone: in every person's sessions, in the
  commit check and in CI. It is part of the lock's rule set.
- **07.17** A rule decided `personal` is enforced only in the sessions and commit checks of the persons who take it;
  `forge check` in CI (no personal file) does not run it. It is never part of the lock: its settings entries go to
  `.claude/settings.local.json` and its tool settings to `.forge/personal/tools/`, recorded in the machine record
  (chapter 10).
- **07.18** A rule decided `off` is enforced by nothing. Its tool settings are no longer required of the project's
  configuration; Forge never switches the setting off in the tool, which keeps running the project's other settings.
- **07.19** A policy follows 07.16–07.18: `project` writes its permission and sandbox entries to the shared settings
  and decides tool calls in every session; `personal` writes them to `.claude/settings.local.json` and decides only
  in the sessions of those who take it; `off` writes and decides nothing.
- **07.20** A capability decided `project` (or undecided) is active; `personal`, active only in the sessions of the
  persons who take it; `off`, not active, and `forge status` lists it under `off` with its reason.
- **07.21** A setup decided `project` (or undecided) is proposed by `forge apply`; `off`, never proposed and not
  listed as open. A setup changes the project's shared files, so a setup's own entry of `personal` is refused (07.4),
  and a setup decided `personal` by a pack entry is not proposed.

### The personal file

- **07.22** The personal file holds only `decisions`, whose values may only be `personal`; anything else is refused:
  `forge: .forge/personal/forge.yaml: /<path>: only personal is decided here`.
- **07.23** A personal entry takes an item (by its id, or by a pack's) whose project decision is `personal` or `off`.
  An entry for an item the project binds already changes nothing.
- **07.24** The personal file never turns an item off and never changes what the project binds: a `project` rule
  stays enforced for everyone.
- **07.25** `forge apply` writes `.forge/personal/.gitignore` holding `*`, so the directory is never committed.
- **07.26** `forge status` lists the items this person takes under `personal`.

### Asking for decisions

- **07.27** At project level with a terminal, `forge apply` asks about the undecided rules a pack at a time, a child
  pack before its parent: `forge: <pack>: <n> rules undecided. Enforce them? [p]roject / [e]ach person / [o]ff /
  [c]hoose per rule`; `o` asks for the reason, `c` asks the same per rule.
- **07.28** Each answer is recorded in `forge.yaml`'s `decisions` (the file is created when absent, with `forge`
  set to the running version); an `e` answer is recorded as `personal` there and also taken in the personal file.
  Apply then plans again with the new decisions.
- **07.29** When `decisions` cannot be edited in place (a flow-style mapping), the entries are printed for the person
  to add, and nothing is written.
- **07.30** With `--yes`, `--dry-run`, or no terminal, nothing is asked and undecided items stay undecided.

### Accept

- **07.31** An accept entry names `rule` (a rule id, never a pack id), `reason` (required, non-empty), and `file`, `text`
  or both; an entry with neither is refused: `give file, text or both`.
- **07.32** An entry holds for a finding when `rule` is the finding's rule, `file` (a glob, repository-relative)
  matches the finding's path, and `text` equals the finding's message, with or without its `path:line ` prefix,
  leading and trailing whitespace aside. A multi-line finding is matched by its whole message.
- **07.33** A finding about several files (a count) is held by a `file` only when every one of its paths matches; a
  finding with no path is never held by an entry with `file`.
- **07.34** A held finding is dropped from the run: it neither fails its phase nor appears as advice, and the later
  phases run.
- **07.35** An entry with only `file` holds every finding of its rule in those files until it is removed; a rule to
  set aside everywhere is decided `off` instead.
- **07.36** An accept entry naming no known rule is a `config` note.

### Roles and pack settings

- **07.37** `roles: {<role>: {add: [glob]}}` adds patterns to a role's effective patterns; `{set: [glob]}` replaces
  them. One of `add` or `set` is required; both together are refused.
- **07.38** A role change naming no known role is a `config` note.
- **07.39** `settings: {<pack id>: <section>}` holds a pack's settings; the section is validated against the shape
  the pack declares in its `pack.yaml` (chapter 02): `forge: forge.yaml: /settings/<pack>/<key>: <error>`.
- **07.40** A section for a pack that declares no settings is refused (07.4). A section is read whether its pack is
  active or not.
- **07.41** A pack's settings are read only by that pack's own code and data; no other pack reads them.

### Permissions

- **07.42** The agent's edits of `forge.yaml` and of `.forge/**` ask the person first (chapter 04).

## Formats

### `forge.yaml`

Schema: `schemas/forge.schema.json`, generated from the wire type.

```yaml
forge: "0.7"
packs:
  add: [python/django]
  remove: [docker]
decisions:
  python: project
  python/django/no-raw-sql: {off: "the reporting module builds SQL by design"}
  typescript/biome: personal
accept:
  - rule: python/ruff
    file: "scripts/legacy/**"
    reason: "kept as it was imported; rewritten next quarter"
roles:
  python-migrations: {set: ["db/migrations/**"]}
settings:
  python: {untyped-packages: source}
```

| Field | Type | Required | Meaning |
|---|---|---|---|
| `forge` | string `^\d+\.\d+$` | yes | Forge version the file is written for (07.3). |
| `packs.add` | list of pack ids | no | Packs activated with their ancestors (07.7). |
| `packs.remove` | list of pack ids | no | Packs deactivated with what needs them (07.8). |
| `decisions` | map: pack or item id → decision | no | Who each item binds (07.11). |
| decision | `project` \| `personal` \| `{off: string}` | — | `off`'s string is the reason, non-empty. |
| `accept` | list of accept entries | no | Findings set aside (07.31). |
| `accept[].rule` | rule id | yes | The finding's rule. |
| `accept[].file` | glob | one of `file`, `text` | The finding's repository-relative path. |
| `accept[].text` | string | one of `file`, `text` | The finding's message. |
| `accept[].reason` | string, non-empty | yes | Why it is accepted. |
| `roles` | map: role name → role change | no | File role changes (07.37). |
| role change | `{add: [glob]}` \| `{set: [glob]}` | — | At least one glob. |
| `settings` | map: pack id → section | no | Pack settings, in each pack's declared shape (07.39). |

### `.forge/personal/forge.yaml`

Schema: `schemas/personal.schema.json`.

```yaml
decisions:
  typescript/biome: personal
```

| Field | Type | Required | Meaning |
|---|---|---|---|
| `decisions` | map: pack or item id → `personal` | no | The items this person takes (07.23). |
