# 10. Apply

`forge apply` makes a level's files match what the plan and the decisions want, and records what it wrote;
`forge diff` shows what it would change; `forge remove` undoes everything it did. What goes into the plan is
chapters 02–07; what the hook entries do is chapter 09; what apply prints is chapter 11; provisioning tools is
chapter 06.

## Definitions

- **Level**: `project` (one project; base: its directory, 11.47) or `user` (this machine's Claude Code; base:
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
- **Artifact change** (in this chapter, **change**): one difference between the desired state and the actual state,
  for one artifact: write or delete a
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
  round accepts no setup, at most three (05.80).

## Behaviours

### Apply

- **10.1** `forge apply` computes the change set of the level's desired state, writes its changes, and writes the
  record; it writes nothing that is not a change of the change set.
- **10.2** A second `forge apply` with nothing changed prints `forge: up to date`, writes nothing, and exits 0.
- **10.74** An apply that changed files ends with one line, `forge: applied <n> change(s)`, where `<n>` counts the
  change set's changes written. When some of the files are to commit, the line goes on with
  `; to commit: <file>, <file>…`: every shared project file apply wrote or deleted, every file an accepted setup
  changed (05.76), `forge.lock` when its content changed, and `forge.yaml` when apply recorded decisions in it;
  each named as git knows it (where the project's links lead), from the project's root (`../x` above it), sorted, each
  once. The machine's and this person's files, those git ignores and those outside the repository are not listed. An
  apply says it however it ends: before the error of a later round, after a write that failed (10.12), and with what a
  stopped command had written, when it settles it (10.90). `forge: up to date` is said only by an apply that had nothing
  to write and exits 0. `forge remove` counts the same way in `forge: removed <n> change(s)`.
- **10.76** At a terminal, an apply that wrote changes or accepted setups ends, after 10.74's line, with one line
  `forge: next: sessions started from now on use these rules`, and, when active rules are not enforced here,
  `; <n> are not enforced here (forge status says why)`.
- **10.77** A rule new since the last apply is an active rule or policy whose id the record's `rules` table does not
  hold and that a pack's entry (07.10) decides `project`. At a terminal they are marked `new` in
  the tour (10.81); otherwise, with a record holding a `rules` table, apply lists them before writing anything: `forge: <n> rules new since the last apply, bound by their
  pack's decision:` and one line each, `  <id> (<pack>: project): <description>`.
- **10.78** Listed, they are not asked about: the pack's decision binds them, and the list ends with
  `forge: forge check --all --rules <ids> shows what they find`.
- **10.3** The desired state depends only on the repository, the decisions, and this machine's facts; two runs
  on the same inputs give the same change set.
- **10.4** Shared artifacts depend only on the repository's content: two clones with the same commit and the same
  decisions get byte-identical shared artifacts and shared records.
- **10.5** With stuck changes, apply writes nothing, lists each stuck change with its drift and diff, prints
  `forge: stopped. Re-run with --force to overwrite, or move the files away.`, and exits 1.
- **10.6** `--force` makes apply overwrite modified and not-Forge's files; a block whose markers are gone is
  never overwritten and is reported with what to do.
- **10.7** A change needing consent is shown as a diff first; without consent (no terminal and no `--yes`), apply
  fails with `forge: <question> Re-run with --yes to confirm non-interactively.`, writes nothing, and exits 1.
- **10.8** Answering no prints `forge: cancelled; nothing written`, writes nothing, and exits 1; where the command had
  written something before the question (a decision, an earlier round), it prints `forge: cancelled; nothing more is
  written`, and says what it wrote (10.74).
- **10.9** At project level, machine-audience changes need no consent and are shown as this machine's (`(this
  machine, not committed)`); at user level, consent is as the Ownership table says.
- **10.10** A missing recorded owned file and a missing recorded entry are written again without stopping.
- **10.11** An entry overridden by the person is left as the person set it and reported, with the value Forge had
  written, whatever Forge wants there now.
- **10.12** When a write fails, apply records what it wrote before the failure, reports the failure, says what it wrote
  as a write that went through does (10.74), and exits 1; the next apply writes the rest, and `forge remove` undoes what
  was written. A failed `forge remove` does the same: the next one goes on from there.
- **10.85** A file Forge edits, makes or deletes for a project or a person (its artifacts, the setups' files,
  `forge.yaml` and the personal file, a file a tool's server formats) is the one its path leads to: where a symbolic
  link is, the file the link names is replaced whole or deleted, or made when it does not exist, and the link stays.
- **10.86** A project's file is written nowhere but in the project: where a symbolic link (the file's or a
  directory's) leads outside it, or back to itself, the write fails with an error naming the path, and a change set
  holding such a file is not written at all; a directory Forge deletes (10.33) is held to the same. In Claude Code's
  configuration directory a link may lead anywhere: the directory is the person's. Forge's own files are never written
  through a link (12.44).
- **10.13** Shared JSON and the setups' edits (include lines among them) are written as the project's formatter
  would leave them, where an active formatter covers the file: a formatter (06.148) that a rule binding everyone calls
  in effect in the file's unit, with the file in that rule's scope; the first such rule's tool formats it. No scope
  holds `.claude/`, `.forge/` (03.52) or a hidden path it does not name (03.16): the files there are written as Forge
  writes them. The recorded hash is that of the written bytes. `forge remove` and the user level format nothing.
- **10.14** Apply deletes the directories under `.forge/` that it emptied.

### Settings entries

- **10.15** An entry with an array value appends its items to the array at its path; an entry with a scalar or
  object value sets the path only when it is absent, or still holds what Forge wrote there (10.94).
- **10.16** Entries are edited into the file's text in place: comments, key order and the rest of the file stay as
  written; a file that is not a JSON(C) object is an error naming it.
- **10.17** An entry already present before Forge added it is neither recorded nor ever removed; without a record,
  10.93 says which are Forge's all the same.
- **10.18** Apply never changes or removes an entry it did not record.
- **10.19** A recorded entry the desired state no longer wants is removed, with the containers Forge made for it (10.88);
  a settings file Forge created that is left empty is deleted.
- **10.20** At project level, the shared entries go to `.claude/settings.json`; with `--settings-local`, they go to
  `.claude/settings.local.json` as machine entries instead.
- **10.21** Project-level entries always written: `permissions.ask` `Edit(forge.yaml)`, `Edit(forge.lock)`,
  `Edit(.forge/**)`, `Edit(.claude/rules/forge-*.md)`; user level: `permissions.ask` `Edit(~/.claude/forge-user.lock)`
  (`//<path>` when the base is outside the home directory).
- **10.22** Each policy case with `via: settings` (chapter 04) adds its `permissions.deny` or
  `permissions.ask` entry; one decided by the hook adds none.
- **10.23** Sandbox policies add their entries to `.claude/settings.local.json` as machine entries, whatever
  `--settings-local` says.
- **10.24** At project level, with an active capability or catalogue, apply adds `permissions.allow`
  `Bash(claude-forge use *)`.
- **10.25** A personal rule's entries are machine entries; a rule decided off adds none.

### Hook entries

- **10.26** Each row of chapter 09's hook entries for the level is one matcher group appended to `hooks.<Event>`,
  recorded as one entry.
- **10.27** Each command is the hook wrapper (Formats) for its hook event, with its timeout and options, and the
  `statusMessage` of its hook event: `forge: preparing the session` (`session-start`), `forge: checking the call`
  (`pre-tool`), `forge: checking the change` (`post-tool`), `forge: checking the turn's change` (`stop`); the other
  hook events have none.
- **10.28** With `claude-forge` not on PATH, the wrapper exits 0 silently, except for `session-start`, whose
  wrapper prints the not-installed message (Formats) and exits 0; it runs alike under `sh`, `dash` and
  `bash --posix`.
- **10.29** The wrapper is POSIX, uses only builtins when Forge is missing, and holds no single quote or
  backslash pair.

### Tool configs

- **10.30** For each tool an active enforcement runs whose tool has a `config` section (chapter 06), apply writes the
  owned, shared file `.forge/tools/<tool>.settings.<extension>`: the settings it starts with, then the settings of the rules the project
  enforces, merged.
- **10.31** The project's config of that tool, in each unit where the tool applies, gets the tool's include line (as its
  `extends` says, or, for a tool whose config includes no other file, the keys Forge owns), proposed as an
  include setup (chapter 05) needing consent; once accepted it is recorded as `included`, and where the tool is used
  and configured nowhere, the include is a new config holding only the include, recorded as created (`edited`). A config
  whose edit is refused (10.87) is said with the line to add by hand.

### Tool servers and plugins

- **10.32** For each active tool with an `mcp` section that the project has (06.141), apply adds its server to `.mcp.json`
  (`mcpServers.<server>`), and `enabledMcpjsonServers` `<server>` and `permissions.allow` `mcp__<server>` to
  `.claude/settings.json`; these are shared entries. A tool is active here when its pack is active (or it is the
  project's own). The `.mcp.json` entry is `{"command": "sh", "args": ["-c", <line>], "alwaysLoad": true}`, its
  line `command -v claude-forge >/dev/null 2>&1 && exec claude-forge serve mcp <server>; exec <run_once> <args>`:
  `<run_once>` is what runs the tool's pinned package without Forge, as the installer of its ecosystem says
  (`run_once`, chapter 06), or, for a pin that is a download, its program's name, and `<args>` the server's `args`, each word quoted for `sh` when it needs it. A tool with an `env`
  (06.44) has what it sets in the entry too (`"env"`), so that the server runs with it where Forge is not installed: a
  `${NAME}` as it is written, which Claude Code replaces by the machine's variable. A value that names `{home}` is a
  folder of one machine and stays out. `{name}` in one of its `files` is, as a JSON string, the name
  the file there already holds, else the repository's: the last part of its remote's address (`origin`, else the first
  one), else the directory of its main working tree, never that of a linked one; and `{languages}` is the JSON list of the languages that hold (06.141).
- **10.33** The server's files in the repository (`files`) are owned shared files; the directories of its `state` are recorded
  as runtime.
  Each file is below a dot directory of the repository (10.56): a tool file naming another place is rejected at load.
- **10.34** With `--settings-local`, no `.mcp.json` entry is written, and apply says the server is not set up.
- **10.35** For each Claude Code plugin a server conflicts with that the person's user settings enable,
  apply adds `enabledPlugins.<plugin>` `false` to `.claude/settings.local.json` as a machine entry. A plugin id is
  written as Claude Code writes it, `<plugin>@<marketplace>`; `conflicting_plugins` names plugins without
  the marketplace, and conflicts with every enabled id whose part before the first `@` equals the name. Enabled
  means the key `enabledPlugins.<plugin>@<marketplace>` of the user's `settings.json` (in `CLAUDE_CONFIG_DIR`, else
  `~/.claude`) holds `true`; the entry added has that same full id as its key.
- **10.36** A plugin entry is removed when the person's user settings no longer enable the plugin or the server is
  no longer active; a `false` the person wrote is never removed.

### The reviewer definition

- **10.37** Apply, at either level, writes the reviewer's definition `~/.claude/agents/quality-reviewer.md` as an
  owned machine file: `model` from `FORGE_REVIEW_MODEL` (else `inherit`), `effort` from `FORGE_REVIEW_EFFORT`
  (else `medium`), `background: false`, no `tools`, and a fixed short system prompt.
- **10.38** A file of that name Forge did not record is not Forge's: apply stops on it (10.5).
- **10.39** `forge remove` deletes the definition only when no other level applied on this machine still records
  it, as read from the user record and every machine record under the state root. When another record keeps it, the
  file stays and its entry leaves this level's record (it is released); a record left empty is deleted. A record that
  cannot be read may keep it: the file stays, and a note says so and names the record.

### The commit-time check

- **10.40** Apply proposes, needing consent, to check commits with `claude-forge check --changed`: git's pre-commit hook
  where the project uses no hook manager, else a block in the first hook manager found (the managers are pack
  data, by rank).
- **10.41** Git's pre-commit hook is created only when absent, as an owned machine file holding the script of
  Formats.
- **10.42** A block is added between the block markers of Formats, recorded with the hash of its lines; the rest
  of the file is never changed.
- **10.43** Nothing is proposed when the manager's file already runs the check (a line, comments left out, runs
  `forge check`, under either name of the program and with any options), when `core.hooksPath` is outside
  the repository, or without a terminal, `--yes` (the git hook) or `--pre-commit`. A manager's file the block cannot be
  added to (it is not YAML, its list or map of hooks is written on one line or is an alias; an empty `[]` or `{}` is
  filled) is left as it is, and apply says so with the line to add by hand.
- **10.44** A commit run by Claude Code (`CLAUDECODE` set), or without `claude-forge` on PATH, passes through the
  hook and the block; the git hook says when Forge is missing.

### Drift

- **10.45** Drift is computed only by the diff of the change set: apply, diff, status and remove report the same
  drift for the same state.
- **10.46** A recorded owned file whose content no longer has its recorded hash is modified drift.
- **10.47** A file at a path the desired state claims as owned, not in the record, is not-Forge's drift.
- **10.48** A recorded entry gone from its file is entry-missing drift; a recorded scalar entry with another value
  is entry-overridden drift.
- **10.49** A recorded block whose lines no longer hash to the record, or whose markers are gone, is
  block-modified drift.
- **10.50** A recorded include gone from, or changed in, the project's config is include-missing drift; apply
  proposes it again, needing consent. Where Forge owns only some keys of a file (06.64), each owned
  key is one `includes` entry of the record (`path` the key path, `value` its value), and drift is reported per
  key: the file, the owned key, its recorded value and its actual value (`absent` when gone); the project's other
  keys in the file are never drift.
- **10.51** A machine artifact never appears as drift on another clone or machine.
- **10.73** Each drift is one line, in these words (`<path>` repository- or level-relative as recorded, `<key>` the
  entry's key path, its segments joined by `.`, a segment quoted as chapter 04 Formats says, values as JSON):

  | Kind | Line |
  |---|---|
  | modified | `<path>: modified since forge wrote it` |
  | missing | `<path>: missing` |
  | not Forge's | `<path>: not forge's (forge would create it)` |
  | entry missing | `<file>: <key> <value> is missing` |
  | entry overridden | `<file>: <key> is <actual> (forge wrote <recorded>)` |
  | block modified | `<file>: forge's block was modified`; markers gone: `<file>: forge's block markers are gone; remove its lines by hand` |
  | include missing | `<file>: <key> is <actual> (forge wrote <recorded>)`; gone: `<file>: <key> is absent (forge wrote <recorded>)` |

### The record

- **10.52** The shared record lists exactly the shared artifacts apply put in place; the machine record exactly
  the machine ones; neither lists a setup-written change.
- **10.53** The shared record is the same on every machine for the same commit and decisions.
- **10.54** The record is written after the changes, which a journal holds until then (10.89); a record that would list
  no artifact is deleted rather than written. Its version keys and tables are those of the last apply that made every
  change; one that did not (10.12, 10.90) leaves those there were, and with none writes the version keys alone. So a
  shared record always names a Forge version, and a rule is new until an apply that wrote it all (10.77).
- **10.55** A record that does not parse, but for a conflict (10.92), fails every command that reads it with `<path>:
  <error>; <advice>`: for `forge.lock`, `restore it from git, or delete it and run `claude-forge apply``, as the
  launcher says (12.29); 10.93 is what the apply after a deletion does.
- **10.56** A record with an unknown key, a path outside the base, a path with `.`, `..`, an empty segment or a
  backslash, or an artifact of a kind Forge never writes at that path, is refused as a whole: `<path>: refused:
  <problems>`.
- **10.57** The record is complete for remove: `forge remove` reads only the record and the actual state, never
  the packs.

### A person's files

- **10.87** An edit of a file others also write (an entry, a block, an include, a decision) changes nothing but its own
  part: comments, order, layout, each line's ending, a byte order mark and a missing final newline stay, and a line
  added ends as its neighbour does. Each edited text is read again before it is written: one that its format's reader
  refuses, or whose value is not exactly the old value with Forge's part added or taken out, is never written, and is
  said instead, with the line to add by hand.
- **10.88** The record holds, for each such file, what Forge's edits replaced in it (`edited`): `forge remove` puts it
  back, so a file nobody changed since is byte for byte what it was before apply. In a file changed since, only
  Forge's own parts go, and what the person wrote stays; a container that held nothing before Forge's part keeps its
  empty value (`[]`, `{}`) where its reader refuses a null one.

### A command that is stopped

- **10.89** Before its first change, a write puts what it is about to do in the journal
  `<state>/<repo-id>/journal.json` (`<state>/user/journal.json` at user level), deleted once the record is written.
  INT, HUP and TERM wait until then: the files and the record agree, and the command ends as the signal asks. One
  apply or remove writes at a time; another waits up to 30 seconds, then exits 1 and says why. When its turn comes, it
  looks again at what it planned on (10.95).
- **10.90** The next apply or remove settles a journal it finds (its command was killed) before anything else: a file
  that is as the journal says it was before its change was not written, one that is not was, and the record is written
  to say so. It says `an earlier apply or remove was stopped before it was done: …`; with `--dry-run` it only says that
  one was. What the stopped command wrote is told with its own (10.74); a remove that finds
  nothing left once it settled a stopped remove exits 0. The files a stopped command left half written beside those it was changing are deleted, a setup's
  (10.91) as an apply's.
- **10.91** An accepted setup that is stopped is put back (05.75): on a signal, before the command ends; after a kill,
  by the next apply or remove, which keeps a copy of each file as it found it under `<state>/<repo-id>/kept/` and names
  it, as someone may have changed it since.

### A record in conflict, or gone

- **10.92** A `forge.lock` holding git's conflict markers is read as what either side records: everything one of them
  lists as Forge's is Forge's, and the version keys are those of the side pinning the newer Forge. An owned file that is
  itself in conflict is Forge's when every side of it is as recorded: a side someone edited is drift (10.46). Apply writes the record again from it, and says so; a
  conflict in `forge.yaml` or in a person's part of a file is theirs to settle.
- **10.93** Without a record, apply takes as its own what can only be Forge's: an include naming a file under `.forge/`,
  a hook or a server running `claude-forge`, a block between Forge's markers, an owned file with the very content it
  would write. A permission or another setting equal to one it would write may be the person's: apply says those were
  there already, each once, and that `forge remove` leaves them.

### What changed since

- **10.94** An entry with one value (10.15) whose value Forge wants changed is changed in place where the file still holds
  what Forge wrote: one change, and `forge remove` takes out the new value. Where a person changed it, it stays theirs
  (10.11).
- **10.95** What a write was planned on may change before it is this command's turn to write, while it waits for an
  answer or for another command: the records, or a file the plan read. Then it writes nothing and plans again on what is
  there, with the answers given (10.83, 10.65); so does an accepted setup, for the files it writes and deletes. After
  three plans in a row that found this, it writes nothing more, prints `forge: <file> changed while forge was planning;
  run the command again`, and exits 1. `forge remove` does the same; when another one removed everything meanwhile, it
  is done, and exits 0.

### At a terminal: the tour

- **10.79** At project level, with a terminal and without `--yes` or `--dry-run`, apply asks its questions in a tour
  that takes the whole terminal (the alternate screen) until apply ends; the lines apply prints meanwhile (11.13)
  are printed after it, in order. The tour shows a progress bar, a sidebar listing every step of its stages with
  each answer, and the step in focus. `↑`/`↓` move through the sidebar (the answered steps and the next one);
  `←`/`→` choose an answer; `Enter` confirms it and moves to the next unanswered step; `Tab` answers every
  remaining step of the stage with its default; `Esc` or `Ctrl-C` ends apply: what the earlier stages recorded or
  wrote stays, nothing more is, apply prints `forge: cancelled; nothing written` and exits 1.
- **10.80** The Rules stage opens whenever a rule or policy is active, so that any answer can be changed; it opens
  on the first unanswered pack, else the first with a rule new since the last apply (10.77), else the first. Its steps are the packs of the active rules and policies and the packs enclosing them, a parent before
  its children; each shows the pack's description, why it is active (as the `packs` section gives it), its number of
  rules, and the answers `Project (default)`, `Me` and `Off`. A pack decided by its own entry or an enclosing pack's
  is answered with that decision; another is unanswered, its default its parent's answer, else `Project`. `Off`
  asks the reason in place (empty: `off at forge apply`).
- **10.81** `Space` on a pack lists its rules under it in the sidebar, and again hides them. A rule shows its
  description, `forge explain <id>`, `new` when new since the last apply (10.77), and its answer as its dot's
  colour (green `Project`, blue `Me`, red `Off`); a rule follows its pack until `←`/`→` answer it alone.
- **10.82** When the Rules stage ends, its answers are recorded (07.26): a pack's answer when it differs from its
  decision before the tour (an unanswered pack's included) and from its parent's answer; a rule's when it differs
  from its pack's. An id `decisions` already holds is recorded whenever its answer differs from its entry, its
  parent's answer included, and replaces the entry in place, so the answer given is what holds. An id answered `Off`
  that was not, or that the `Me` answers now take, is off for this person too: its own `personal` entry leaves the
  personal file, and where an enclosing pack's would still take it, `{off: <reason>}` is recorded there (07.21); a
  later `Me` replaces it. Apply then plans again.
- **10.83** The Your files stage's steps are, in order: Forge's files needing consent (10.7), each listed as new or
  changed, answered `Write them` or `Cancel` (10.8); the commit check (10.40) and each include (05.72), answered
  `Accept` or `Skip`; each setup (05.70), with its diff and commands, answered `Accept` or `Skip`, `Skip` asking the
  reason in place (05.77). A step lists every file its answer covers, and an answer holds for the whole apply: found
  again in a later round (05.80, 10.95), a file, a proposal or a setup is not asked about again, but for files it did not
  show; a setup that now changes other files, or runs other commands, is asked whole. Of a file two tools' includes go
  in, a no to one leaves the other its place.
- **10.84** While the tools of 06.99 are looked for and installed, the tour's Tools stage lists those with a pin,
  each `waiting`, `installing…`, then `installed`, `already here` or `failed` (its note printed after the tour), and
  how many are done; the progress bar counts them.

### `forge diff` and `--dry-run`

- **10.58** `forge apply --dry-run` prints what `forge diff` prints (11.23), writes nothing, and exits 0.
- **10.59** `forge remove --dry-run` prints the change set of the empty desired state, writes nothing, and exits 0.

### `forge remove`

- **10.60** `forge remove` writes the change set of the empty desired state: it deletes every recorded owned file
  and runtime directory, removes every recorded entry, block and include, then deletes the record.
- **10.61** After `forge apply` then `forge remove` on a level, every file is as it was before the apply, but for
  setup-written changes.
- **10.62** A config Forge created (`edited`, `created`) that holds nothing else is deleted; otherwise only the include
  is taken out: as 10.88 says, else by the config's dialect (06.149).
- **10.63** `forge remove` never removes an entry, key or line it did not record.
- **10.64** Stuck changes stop `forge remove` as they stop apply (10.5); `--force` deletes modified owned files; a
  block whose markers are gone is left in place with instructions, and remove exits 1. A block whose file is gone is
  gone with it: there is nothing to say.
- **10.65** Consent for shared changes is asked as apply asks it.
- **10.66** With neither a shared record nor a machine record, `forge remove` prints `forge: no <record path>; nothing to
  remove` and exits 1. With the machine record alone (a remove that failed or was stopped, someone else's remove pulled),
  it removes what that one lists.
- **10.67** Without the machine record, the machine artifacts are left in place and remove says so with the `machine`
  note `this machine has no record of what forge added here; the files <machine record> would list are left as they
  are` (printed as 11.8 says): remove reads only the records and the disk (10.57), so it cannot name those files.
- **10.68** `forge remove` at project level leaves the user level's artifacts, and at user level the projects'.

### User level

- **10.69** `forge apply --user` writes `~/.claude/settings.json` (the always-written ask and the user hook entries),
  the reviewer definition, and `~/.claude/forge-user.lock`; no pack is active there (02.17).
- **10.70** The user level writes no norms file, tool config, include, block, server, permission or sandbox entry.
- **10.71** The user record's paths are relative to `~/.claude`.
- **10.72** The launcher never reads the user record.

## Formats

### Ownership

| Ownership | Paths | Audience | Recorded | Consent | Apply | Remove |
|---|---|---|---|---|---|---|
| owned | `.claude/rules/forge-*.md`, `.forge/tools/*`, a server's project files | shared | file, hash | no | writes the whole file | deletes it |
| owned | `.forge/personal/tools/**`, `.forge/personal/.gitignore`, git's pre-commit hook it created, `~/.claude/agents/quality-reviewer.md` | machine | file, hash | no | writes the whole file | deletes it |
| entry | `.claude/settings.json`, `.mcp.json` | shared | file, path, value; `edited` | yes | adds the entry | removes it |
| entry | `.claude/settings.local.json` (sandbox, plugins, `--settings-local`, personal rules) | machine | file, path, value; `edited` | no | adds the entry | removes it |
| entry | `~/.claude/settings.json` | machine (user record) | file, path, value; `edited` | yes | adds the entry | removes it |
| block | a hook manager's file | shared | file, manager, hash; `edited` | yes (terminal or `--pre-commit`) | adds the marked block | removes it, and the file when created and left empty |
| included | the project's config of a tool (its include key, or the keys Forge owns) | shared | file, tool, path, value; `edited` | yes | adds the include, or creates the config | removes it, or the config when created and left as created |
| runtime | the directories a server names as its `state` | machine | path | no | nothing | deletes them |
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

[rules]                             # each active rule and policy that binds the project -> sha256 of its definition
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
path = ["permissions", "ask"]
value = "Edit(forge.yaml)"          # a string; any other JSON value as json = "<JSON text>"

[[blocks]]
file = ".pre-commit-config.yaml"
manager = "pre-commit"
hash = "<sha256>"                   # of the block's lines, indentation removed

[[includes]]
file = "ruff.toml"
tool = "ruff"
path = ["extend"]
value = "./.forge/tools/ruff.settings.toml"    # a string; any other JSON value as json = "<JSON text>"

[[edited]]                          # each file holding an entry, a block or an include above
file = "ruff.toml"
created = false                     # whether Forge created it
hash = "<sha256>"                   # of the file as Forge left it

[[edited.undo]]                     # each part Forge's edits changed, for remove to put back (10.88)
at = 1                              # its first line, as Forge left the file
lines = 1                           # how many lines it has there
hash = "<sha256>"                   # of those lines
was = ""                            # the lines it was made from

[[runtime]]
path = ".serena/cache"
```

- `forge` is the first key, an exact version `MAJOR.MINOR.PATCH[-pre][+build]`; it is read as TOML, like the rest (12.21).
- Hashes are lowercase hex sha256 of the exact bytes written.
- Paths are relative to the level's base, `/`-separated.
- A key path (`path` of `entries` and `includes`) is the list of its segments, never a dotted string: a segment may
  hold dots (a plugin id under `enabledPlugins`). An `eslint-flat` include, an import, has the empty key path.
- Tables and arrays are in a stable order (by path, then by entry), so the same state writes the same bytes.

### Hook wrapper

Each entry's command is `sh -c '<script>'`:

- `session-start`: `command -v claude-forge >/dev/null 2>&1 || { printf "<json>\n"; exit 0; }; exec claude-forge
  hook session-start`, where `<json>` is `{"systemMessage":"Forge is not installed, so this project's checks
  are off. Install it with: curl -LsSf https://github.com/mde-pach/claude-forge/releases/latest/download/install.sh
  | sh"}` with its double quotes escaped and the apostrophe written `\047`;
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
# Generated by forge. Remove with claude-forge remove.
[ -z "$CLAUDECODE" ] || exit 0
command -v claude-forge >/dev/null 2>&1 || { echo "forge: claude-forge is not installed, so this commit is not checked" >&2; exit 0; }
exec claude-forge check --changed
```

A block, in a hook manager's file:

```text
# forge: begin (claude-forge remove deletes this block)
<the manager's form of: sh -c '[ -z "$CLAUDECODE" ] || exit 0; command -v claude-forge >/dev/null 2>&1 || exit 0; exec claude-forge check --changed'>
# forge: end
```
