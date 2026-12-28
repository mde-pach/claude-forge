# 07 Decisions (`forge.yaml`)

`forge.yaml` is the project's configuration, at the repository root, committed. It selects packs beyond what
activation finds, decides who each rule, capability and setup binds, accepts single findings, changes file roles and
holds pack settings. `.forge/personal/forge.yaml` holds one person's own decisions.

## Definitions

- **Decision**: who an item binds: `project`, `personal` or `off` with a reason.
- **Decidable item** (in this chapter, **item**): an item a decision applies to: a rule, policy, capability,
  catalogue or setup.
- **Deciding entry**: the entry of `decisions` that decides an item: its own id's, else its nearest enclosing pack's.
- **Undecided**: an active item with no deciding entry.
- **Taken**: said of an item whose deciding entry in this person's personal file (its own id's, else its nearest
  enclosing pack's) is `personal`.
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
- **07.3** An unknown key, a value of the wrong shape, or an id that is not a valid id is refused, naming its path:
  `forge: forge.yaml: /<path>: <error>`. Every command that loads the file then exits 2; a hook decides nothing,
  records a `config` note, and the session says so (09.22).
- **07.4** `forge.yaml` is an input. Forge writes it only to record the person's answers in `decisions` (07.25); it
  keeps the rest of the file, comments and formatting included.
- **07.5** At user level there is no `forge.yaml`, no personal file and no active item (02.17): `forge apply --user` asks no decision.

### Pack selection

- **07.6** `packs.add: [<pack id>]` activates each pack, and every ancestor of a child pack, in every unit, whatever
  their conditions; `forge status` shows the cause `added in forge.yaml`.
- **07.7** `packs.remove: [<pack id>]` deactivates each pack everywhere, with every pack nested under it and every
  pack whose condition needs it to be active; `forge status` shows the cause `removed in forge.yaml`.
- **07.8** A pack in both `add` and `remove` is refused (07.3).

### Decisions

- **07.9** `decisions` maps a pack id or an item id to `project`, `personal` or `{off: <reason>}`; the reason is a
  non-empty string.
- **07.10** The deciding entry of an item is the entry of its own id, else of its nearest enclosing pack
  (`python/django` before `python` for `python/django/csrf-exempt`).
- **07.11** An entry naming a pack decides that pack's items and those of every pack nested under it that has no
  nearer entry. It never deactivates the pack: its norms stay.
- **07.12** An active item with no deciding entry is undecided: it binds as `project`, and `forge status` lists it
  under `undecided` until someone decides.
- **07.13** An id in `decisions`, `accept` (`rule`), `packs` or `roles` that names no known pack, item or role is a
  `config` note: `forge apply`, `forge diff` and `forge check` print it and exit 2 before doing anything else,
  `forge status` and `forge explain` report it, and a hook records it and reads the file as if the entry were absent.
  An entry naming a known item that is not active here says nothing.

### What each decision means, per kind

- **07.14** A rule decided `project` (or undecided) is enforced for everyone: in every person's sessions, in the
  commit check and in CI. It is part of the lock's rule set.
- **07.15** A rule decided `personal` is enforced only in the sessions and commit checks of the persons who take it;
  `forge check` in CI (no personal file) does not run it. It is never part of the lock: its settings entries go to
  `.claude/settings.local.json` and its tool settings to `.forge/personal/tools/`, recorded in the machine record
  (chapter 10).
- **07.16** A rule decided `off` is enforced by nothing. Its tool settings are no longer required of the project's
  configuration; Forge never switches the setting off in the tool, which keeps running the project's other settings.
- **07.17** A policy follows 07.14–07.16: `project` writes its permission entries to the shared settings (its sandbox
  entries go where 10.23 says) and decides tool calls in every session; `personal` writes them to `.claude/settings.local.json` and decides only
  in the sessions of those who take it; `off` writes and decides nothing.
- **07.18** A capability decided `project` (or undecided) is active; `personal`, active only in the sessions of the
  persons who take it; `off`, not active, and `forge status` lists it under `off` with its reason.
- **07.19** A setup decided `project` (or undecided) is proposed by `forge apply`; `off`, never proposed and not
  listed as open. A setup's own entry of `personal` is refused (07.3),
  and a setup decided `personal` by a pack entry is not proposed.

### The personal file

- **07.20** The personal file holds only `decisions`, whose values may only be `personal` or `{off: <reason>}`;
  anything else is refused: `forge: .forge/personal/forge.yaml: /<path>: only personal and off are decided here`.
- **07.21** A `personal` entry takes the items it decides (07.10: an item's own id, else its nearest enclosing pack)
  whose project decision is `personal` or `off`; an `off` entry leaves its items out of what a farther entry takes,
  with its reason (`python: personal` with `python/django: {off: "not for me"}` takes Python without Django).
  An entry for an item the project binds already changes nothing.
- **07.22** The personal file never changes what the project binds: a `project` rule stays enforced for everyone,
  whatever `off` says there.
- **07.23** `forge apply` writes `.forge/personal/.gitignore` holding `*`, so the directory is never committed.
- **07.24** `forge status` lists the items this person takes under `personal`, those the project left off among them;
  every report gives the decision in effect: `off, taken: <the project's reason>` for such an item (11, `decision`).

### Asking for decisions

- **07.25** At project level with a terminal, `forge apply` asks who the undecided rules bind in its tour's Rules
  stage (10.80): a pack at a time, a parent before its children, each pack and each of its rules answered `Project`,
  `Me` (each person) or `Off` (with a reason).
- **07.26** Each answer is recorded in `forge.yaml`'s `decisions` (the file is created when absent); a `Me` answer is recorded as `personal` there and
  also taken in the personal file; an `Off` answer leaves the item out there too when it would still be taken (10.82).
  Apply then plans again with the new decisions.
- **07.27** A mapping written on one line (`{git: project}`) is edited in place as any other. When `decisions` cannot be
  (an alias, a value that is no mapping), in `forge.yaml` or in the personal file, the new entries are printed for the
  person to add, and neither file is written.
- **07.28** With `--yes`, `--dry-run`, or no terminal, nothing is asked and undecided items stay undecided.

### Accept

- **07.29** An accept entry names `rule` (a rule id, never a pack id), `reason` (required, non-empty), and `files`, `text`
  or both; an entry with neither is refused: `give files, text or both`.
- **07.30** An entry holds for a finding when `rule` is the finding's rule, `files` (globs, repository-relative)
  match the finding's path, and `text` equals the finding's message, with or without its `path:line ` prefix,
  leading and trailing whitespace aside. A multi-line finding is matched by its whole message.
- **07.31** A finding about several files (a count; its location and related locations, 11.1) is held by `files`
  only when every one of its paths matches; a finding with no path is never held by an entry with `files`.
- **07.32** A held finding is dropped from the run: it neither fails its phase nor appears as advice, and the later
  phases run. `forge explain <rule>` and `forge status` show each entry with its reason (11.21, chapter 11 Formats).
- **07.33** An entry with only `file` holds every finding of its rule in those files until it is removed; a rule to
  set aside everywhere is decided `off` instead.

### Roles and pack settings

- **07.34** `roles: {<role>: {add: [glob]}}` adds patterns to a role's effective patterns; `{set: [glob]}` replaces
  them. One of `add` or `set` is required; both together are refused.
- **07.35** `settings: {<pack id>: <section>}` holds a pack's settings; the section is validated against the shape
  the pack declares in its `pack.yaml` (chapter 02): `forge: forge.yaml: /settings/<pack>/<key>: <error>`.
- **07.36** A section for a pack that declares no settings is refused (07.3). A section is read whether its pack is
  active or not.
- **07.37** A pack's settings are read only by that pack's own code and data, and by its rules' shell actions as
  `{setting.<key>}` (04.73); no other pack reads them.

## Formats

### `forge.yaml`

Schema: `schemas/forge.schema.json`, generated from the wire type.

```yaml
packs:
  add: [python/django]
  remove: [docker]
decisions:
  python: project
  python/django/csrf-exempt: {off: "webhook views check a signature instead"}
  typescript/biome: personal
accept:
  - rule: python/ruff
    files: "scripts/legacy/**"
    reason: "kept as it was imported; rewritten next quarter"
roles:
  python-migrations: {set: ["db/migrations/**"]}
settings:
  docker/compose: {not-dependencies: [mock-api]}
```

| Field | Type | Required | Meaning |
|---|---|---|---|
| `packs.add` | list of pack ids | no | Packs activated with their ancestors (07.6). |
| `packs.remove` | list of pack ids | no | Packs deactivated with what needs them (07.7). |
| `decisions` | map: pack or item id → decision | no | Who each item binds (07.9). |
| decision | `project` \| `personal` \| `{off: string}` | — | `off`'s string is the reason, non-empty. |
| `accept` | list of accept entries | no | Findings set aside (07.29). |
| `accept[].rule` | rule id | yes | The finding's rule. |
| `accept[].files` | glob, or a list | one of `files`, `text` | The finding's repository-relative path. |
| `accept[].text` | string | one of `files`, `text` | The finding's message. |
| `accept[].reason` | string, non-empty | yes | Why it is accepted. |
| `roles` | map: role name → role change | no | File role changes (07.34). |
| role change | `{add: [glob]}` \| `{set: [glob]}` | — | At least one glob. |
| `settings` | map: pack id → section | no | Pack settings, in each pack's declared shape (07.35). |

### `.forge/personal/forge.yaml`

Schema: `schemas/personal.schema.json`.

```yaml
decisions:
  typescript/biome: personal
  python: personal
  python/django: {off: "not for me"}
```

| Field | Type | Required | Meaning |
|---|---|---|---|
| `decisions` | map: pack or item id → `personal` \| `{off: string}` | no | The items this person takes, and those left out of a pack taken (07.21); `off`'s string is the reason, non-empty. |
