# 11 Outputs, reports and the command line

What Forge says and to whom, the one report model behind `forge status`, `forge explain` and `forge diff`, the run
report of `forge check`, the exit codes, and every command and flag.

## Definitions

- **Output**: anything Forge says, typed by its reader: a finding, a capability or a note.
- **Finding**: a problem in the agent's change that it can fix, with a rule, a severity, a location and a message.
- **Advice**: a finding of severity `advice`: it never blocks on its own.
- **Agent text**: the text of findings and capabilities as the agent reads it, and the reasons of denies, asks and
  Stop blocks.
- **Note**: a message for the person, with a kind, an optional rule or tool it is about, and a text.
- **Person text**: what a command prints for the person: its report on stdout, its messages on stderr.
- **Report**: the model of one level's state that `forge status`, `forge explain` and `forge diff` render.
- **Section**: one named part of the report, rendered under the same name as text and as JSON.
- **Run report**: the result of one `forge check`: its status, findings, notes and what ran.
- **Exit code**: the status a command ends with (11.31).

## Behaviours

### Findings

- **11.1** The agent reads a finding as `<path>:<line> <message>`; `<path> <message>` when it has no line; the
  message alone when it has no path. Paths are repository-relative. A finding has at most one primary location;
  the other places it is about (its related locations) follow the message as ` (also <path>:<line>, <path>)`, in
  order, each in the same form.
- **11.2** The agent reads advice as `<path>:<line> Advice: <message>`, with the same forms as 11.1.
- **11.3** A finding's agent text never holds its rule id, and no agent text names Forge's internals (01.25).
- **11.4** The agent receives findings only through hook responses: the context added after a tool call, a Stop
  reason, and the asynchronous type check's wake-up (chapter 09). A deny or ask reason is a policy's reason, never a
  note.
- **11.5** A person reads a finding with its rule id first: `<rule id> <path>:<line> <message>`; the full report
  (11.28) groups findings by rule and then by place instead.

### Notes

- **11.6** A note has one kind:

  | Kind | Says |
  |---|---|
  | `missing-tool` | a tool a rule or capability needs is not on this machine; what needs it is skipped here |
  | `not-enforced` | an active rule cannot be enforced here: the installed release cannot do what it asks, the tool config lacks what it needs, or a service is unavailable; or the check ended before the rule's step (08.20) |
  | `not-applicable` | a rule has nothing to hold against this run: it holds what a change does and the run has no change, or it ran and found only warnings |
  | `findings-left` | Claude was let stop with the Stop check's findings left (09.72, 09.73) |
  | `machine` | the machine or the network got in the way: a download failed, a service of the machine is missing, the capability selector did not answer in time |
  | `config` | configuration the person must fix: `forge.yaml`, the personal file, a project pack, a checksum that does not match, a refused key |
  | `forge-failure` | Forge itself failed: a pack extension broke, a budget ran out, a service crashed |

- **11.7** A note never reaches the agent (01.2), never fails a run and never denies a command.
- **11.8** A command that renders a report (`forge check`, `forge status`, `forge explain`) prints its notes in that
  report on stdout, never on stderr: as text under `Notes:` (11.25, 11.19), as JSON under the report's `notes` key
  (11.26, Formats). Every other command (`forge apply`, `forge diff`, `forge remove`, `forge use`, `forge pack …`,
  `forge self update`) prints each of its notes on stderr as one line `forge: note: <about>: <text>`, or
  `forge: note: <text>` for a note about no item. The version launcher's note (12.26–12.29) goes with the command it
  ran: in the report of a report command, on stderr for the others, and as the SessionStart message for a hook
  (09.30).
- **11.9** A hook records its notes in the repository's state (chapter 12); `forge status` (text) and `forge apply` print
  them and then clear them; a report printed as JSON, the SessionStart message (09.113) and `forge statusline`
  read them and clear none.
- **11.10** A note recorded again with the same kind, `about` and text replaces the earlier one and is the newest
  (the last): a hook repeated a hundred times leaves one note, and two different failures about one item are two
  notes. Every list of notes keeps this one rule: a run's, the notes file (09 Formats), a server's (06.118).

- **11.40** A note may carry a next step: `claude`, with the sentence the person can give Claude to fix it, or
  `person`, with the command the person runs. A `missing-tool` note about a tool the project's environment lacks
  (06's `<label> is not installed`) carries `claude`: `install this project's development dependencies (<label> is
  missing here)`; one about a Forge pin not installed carries `person`: `forge apply`. Every other note carries
  none. A note's step is printed on the line under it, two spaces further in: `next: tell Claude: "<sentence>"` or
  `next: run <command>` (in a report `    next: …` under `  <about>: <text>`; on stderr `forge:   next: …` under
  `forge: note: …`).
- **11.41** Forge never sends a next step to the agent: the person gives the sentence, or runs the command.
- **11.42** The session line is `Forge: <about>: <text>` (`Forge: <text>` for a note about no item) for each of the
  first two notes (newest first, `not-applicable` left out), each followed by its next step on the line under it,
  `  next: …`, then `Forge: and <n> more (forge status)` when more wait.
### Capabilities

- **11.11** A capability reaches the agent only as added context at a trigger (chapter 05): its text (`inject`), or
  one line naming `claude-forge use <name>` (`on-demand`).
- **11.12** A capability's text is its file's own; Forge's only words around it are the heading and the on-demand
  line's suffix (chapter 05).

### Person text

- **11.13** Every line a command prints on stderr starts with `forge: `. Reports go to stdout.
- **11.14** An error is one line on stderr, `forge: <error>`, and the command exits 2 (or 1 when 11.31 says so).
- **11.15** Help and `--version` name the program as it was invoked (`forge` or `claude-forge`). They go through
  the version launcher (11.35) like any command, so they show the Forge that would run.
- **11.46** A command a text tells the person to run (a next step, an advice, a heading's hint, a launcher's note) is
  written with the program name every install puts on the search path, `claude-forge` (12.5): this spec writes
  `forge` for short (`(forge status)` prints `(claude-forge status)`). The `forge: ` prefix of 11.13 and the
  status line's `forge` label are not commands and stay as they are; nor is a reason Forge records in `forge.yaml`
  (`declined at forge apply`, 05.77, 10.80).
- **11.16** A command whose stdout is closed early (`forge status | head`) ends quietly with exit 141.

### The report

- **11.17** `forge status`, `forge explain` and `forge diff` render one report, built once per command from the
  plan, the decisions, the record and the disk; the same state gives the same report from each.
- **11.18** Each section is rendered as text under its heading and, with `--json`, under its key in one JSON
  object; a section the text shows the JSON holds, and the reverse.
- **11.19** `forge status` renders every section, in the order of the section table (Formats). A section with
  nothing to say is one line (`Drift: none`).
- **11.45** The named states, in this order, each holding when: `every rule decided` (nothing undecided),
  `every setup complete` (no open setup), `every audit satisfied` (no audit `unsatisfied`), `every move taken or
  declined` (no open move), `commit check on` (the commit check is installed). One that does not hold says why:
  the count of what is left (`18 undecided`, `2 open`), or the commit check's state.
- **11.20** `forge status` exits 0 whenever it can build the report.
- **11.21** `forge explain <id>` takes a pack, rule, policy, capability or setup id. It prints the item's file, then
  every section's entries about that item: for a rule, its decision, the units it is active in, each enforcement
  enforced here or why not, its audit, and its accept entries, each with its reason (07.29); for a capability, its
  decision, delivery, availability and counts; for a setup, its decision and whether it is open, with what it would
  change; for a pack, why it is or is not active, and its items.
- **11.22** `forge explain` of an id that names nothing: `forge: unknown id <id>`, exit 2. Outside a git repository
  it prints a bundled item's file alone, exit 0.
- **11.23** `forge diff` renders the `changes` and `drift` sections: each change as a unified diff of its path (a
  settings entry, an include line or a marked block as the diff of its file), each drift as its line. It writes
  nothing.
- **11.24** `forge diff` exits 1 when there is a change or a drift, else 0.

### The run report

- **11.25** `forge check` prints, for the person, on stdout: the findings that block, then the advice, each as in
  11.5; then, when there is a note, `Notes:` and one line per note indented two spaces, `  <about>: <text>`
  (`  <text>` for a note about no item); nothing when there is none.
- **11.26** With `--json`, `forge check` prints one object: `status` (the run status after 08.6's last row: `pass`, `fail`, `not-run`), `exit`,
  `findings` (each `rule`, `severity`, `path`, `line`, `message`, `agent_text`; `column` and `code` when known;
  `related`, a list of `{path, line, column?}`, when the finding has related locations), `notes` (each a `<note>`
  of Formats: `kind`, `about`, `text`, `next` when it has one), `ran` (the rules whose enforcements ran) and `timings_ms` (`forge`, `tools`).
- **11.27** A rule whose enforcements did not run (a missing tool, a condition that does not hold) is not in `ran`.
- **11.28** The full report's text (`--all`) starts with `Full report: <n> errors, <n> advice, from <n> rules, in
  <n> files.` and `Ran: <n> rules, <n> passed: <rules>`; then `Not covered (install what is missing, then run it
  again):` with the `missing-tool`, `not-enforced` and `forge-failure` notes; then `Not applicable without a change:
  <rules>`; then `By rule:`, each rule's count of errors and advice and of files, rules with errors first; then each
  rule's findings, `<rule> (<n>)`, a message several findings share said once with each place below it as
  `- <path>:<line>`; then the other notes.
- **11.29** When the commit check fails, its text (not `--json`) ends with the accept entries that would set aside
  the failing findings, each once, ready to paste into `forge.yaml`: `{rule: <id>, files: "<path>", reason: "<why>"}` (a
  character of the path that means something in a glob written as itself, `app/[[]slug[]]/page.tsx`), or
  `{rule: <id>, text: "<message>", reason: "<why>"}` for a finding with no path or about several files (07.31); under `accept:` where `forge.yaml` is
  absent or has no `accept`, else as the entries alone.

### Refusal to the agent

- **11.30** Run from an agent's command (`CLAUDECODE` set, non-empty), every command except `activate`, `exec`, `hook`, `statusline`,
  `internal`, `reap`, `serve`, `types`, `use`, `pack validate`, `pack test` and `pack dump` prints `forge: This project's checks run by
  themselves after each edit and when you stop; they are not run by hand.` on stderr (11.13) and exits 2, before doing
  anything else. The first word decides, whatever follows it; a line that names no command (`--version`, `--help`)
  runs.

### Exit codes

- **11.31** Every command ends with one of these codes:

  | Code | Meaning | When |
  |---|---|---|
  | 0 | done, nothing wrong | the command did its work; `forge check` ended `pass` (advice only included, 08.6) |
  | 1 | done, the answer is no | `forge check` has a blocking finding; `forge diff` has a change or drift; `forge apply` stopped on drift or a conflict, or was answered no; a write or a setup of `forge apply` or `forge remove` failed (05.75, 10.12), another one was writing (10.89), or files kept changing under it (10.95); a confirmation was needed without a terminal; `forge remove` left a block in place, or found nothing to remove (10.66); `forge pack validate` found a load issue; `forge pack test` had a failing case; `forge self update` refused |
  | 2 | could not run | a usage error; not inside a git repository; Claude Code missing or too old for `forge apply` (12.6); no cache or state root (12.43); an input refused (`forge.yaml`, the personal file, the lock, the machine record); an unknown id (`forge explain`, 07.13); the packs did not load; no merge base; `forge check` ended `not-run`; run by the agent (11.30) |
  | 141 | stdout closed | 11.16 |

- **11.32** No command exits 3 or 4.
- **11.33** `forge hook` exits 0 for every event, except the asynchronous type check, which exits 2 to wake the
  agent (chapter 09).

### The command line

- **11.34** The binary runs the same program as `forge` and as `claude-forge`.
- **11.35** Every command first runs the version launcher (chapter 12), `serve` included, except `exec`, `internal`,
  `reap` and `types`, which the running binary started for itself; `forge self …`, `--user` commands and user-level hooks run
  the installed Forge (12.50, 12.51).
- **11.36** A project-level command outside a git repository fails: `forge: not inside a git repository (use --user
  for the user-level setup)`, exit 2.
- **11.47** A project-level command acts on the nearest directory, from the working directory up to the git root, that
  holds `forge.lock`, else `forge.yaml`, as a hook does (chapter 09, "Project of a call"); where none does, on the git
  root.
- **11.37** `--user` and `--settings-local` together are a usage error.
- **11.38** `forge pack dump` prints the loaded packs (bundled and project) as one JSON object, each pack with its
  manifest and every item of every kind as its file writes it; a move's capability (05.107), which no file writes, as
  Forge made it. It is what the documentation site reads.
- **11.39** With `FORGE_DEBUG` naming an absolute path, every command and hook appends to that file one JSON line
  for each process it ran (`ran`, `args`, `cwd`, `exit`, `ms`, `stdout_bytes`, `stderr_bytes`, and the full `stdout`
  and `stderr` of one that did not exit 0) and one for itself
  when it ends (`forge`: its arguments, `exit`, `ms`, and `cpu_ms`, its own CPU time without the processes it ran,
  where the system gives it), and one for each state file it found unreadable (`state`: its path, `unreadable`:
  why, 12.44), each with its `pid`; what it prints is unchanged.
- **11.48** `FORGE_SERVERS` and `FORGE_CAPABILITIES` switch off with the value `off` alone. A non-empty value that a
  `FORGE_*` variable does not take changes nothing and gives, in `forge apply` and `forge status`, the `config` note
  `<variable>="<value>" is not valid: expected <values>`.

- **11.43** `forge statusline` reads Claude Code's status line input on stdin (its `session_id` and
  `workspace.current_dir`) and prints one line for the person, the first that holds: `forge ✗ stop blocked` (the
  session's last Stop blocked), `forge ✗ findings left (forge check)` (its last Stop let the turn end with
  findings, 09.72 or 09.73), `forge ⚠ failed (forge status)` (a `forge-failure` note waits), `forge ◐ <n> not
  checked here` (`<n>` distinct items of waiting notes 11.28 lists as `Not covered`: `missing-tool` and
  `not-enforced` ones, a `forge-failure` having said `failed` first), else `forge ●`. Outside a project Forge
  applied, it prints nothing. It reads only the session store and the notes file, never plans, clears nothing,
  and exits 0.
- **11.44** Forge never writes Claude Code's `statusLine` setting: it is the person's; `forge statusline` is a
  segment their own status line command prints.
## Formats

### Commands

| Command | Does | Chapter |
|---|---|---|
| `forge apply` | Plans the level, asks for undecided decisions and proposed setups, writes the change set and the record, provisions the plan's tools, reports. | 10, 05, 07 |
| `forge diff` | Renders the report's `changes` and `drift` (11.23). | 10 |
| `forge status` | Renders the whole report (11.19). | 11 |
| `forge explain <id>` | Renders the report for one item (11.21). | 11 |
| `forge remove` | Applies an empty desired state: takes out exactly what the record holds. | 10 |
| `forge check [--changed \| --since <ref> \| --all] [--rules <ids>] [--json]` | Runs the active rules on a change, or on the whole project (`--all`, the default), and prints the run report. | 08 |
| `forge statusline` | Prints Forge's status line segment for Claude Code (11.43). | 11 |
| `forge use <name> [<path>]` | Prints an active capability's text (05.57), or an active catalogue's entries in reach of a path (05.99). | 05 |
| `forge pack validate [<dir>] [--json]` | Loads the bundled and project packs (or `<dir>` as a packs directory) and prints every load issue and warning (02.58–02.61). | 02 |
| `forge pack test [<id>…] [--json]` | Runs the test cases of every loaded rule, policy and catalogue, or of the packs and items named (02.62–02.67). | 02 |
| `forge pack dump` | Prints the loaded packs as JSON (11.38). | 02 |
| `forge self update [--version <v>]` | Replaces the installed binary with a release. | 12 |
| `forge hook [--user] <event>` | Hidden. Answers one Claude Code hook call, at project level or (`--user`) user level: input on stdin, response on stdout. | 09 |
| `forge internal download-forge <version>` | Hidden. The version launcher's detached download (12.33). | 12 |
| `forge exec <tool> <name> [<words>]` | Hidden. The agent's own call of a tool's executable `name`, as its launcher on the session's `PATH` runs it (06.102). | 06 |
| `forge activate` | Hidden. The shell lines that give the agent's shell the project's environments found now, run before each Bash command (09.115). | 09 |
| `forge serve types` | Hidden. Runs the repository's type service (06.124): it runs the units its starters load, never reading the project. `forge serve` is the one command that starts every supervised server. | 06 |
| `forge serve start types` | Hidden. Starts the repository's type service as every starter does (06.115), loads each unit whose rules need it (06.124, 06.126) and exits: what SessionStart launches detached (09.29). | 06, 09 |
| `forge serve lsp <language>` | Hidden. An LSP client's stdio relay to the server the type service runs for the language in the root unit (06.133). | 06 |
| `forge serve mcp <server>` | Hidden. A bundled tool's MCP server for Claude Code, as `.mcp.json` names it (06.138). | 06 |
| `forge types <op>` | Hidden. Asks the running type service one question for the unit (06 Formats, "Type service requests"), JSON in and out. | 06 |

Every command takes `--help`; `forge --version` prints the running version (11.15).

### Flags of the setup commands

| Flag | `apply` | `diff` | `status` | `explain` | `remove` | Effect |
|---|---|---|---|---|---|---|
| `--user` | ✓ | ✓ | ✓ | ✓ | ✓ | The user level instead of the repository's. |
| `--settings-local` | ✓ | ✓ | ✓ | | ✓ | Settings entries go to `.claude/settings.local.json` (a repository the person does not own), recorded in the machine record. |
| `--force` | ✓ | | | | ✓ | Overwrite drifted files and files that exist and are not Forge's; with `remove`, delete modified owned files (10.64). |
| `--dry-run` | ✓ | | | | ✓ | Print the change set; write nothing, ask nothing. |
| `--yes`, `-y` | ✓ | | | | ✓ | Confirm changes to shared settings files and accept proposed setups (not a hook manager's file, 10.43). |
| `--pre-commit` | ✓ | | | | | Consent to the commit check: git's pre-commit hook or a block in the hook manager's file. |
| `--capability-selector` | ✓ (with `--user`) | | | | | Consent to the capability selector on this machine without a terminal. |
| `--upgrade` | ✓ | | | | | Run the installed Forge even where the lock pins another, so the lock pins the installed one (chapter 12). |
| `--json` | | ✓ | ✓ | ✓ | | Render the report as one JSON object. |

### Flags of `forge check`

| Flag | Effect |
|---|---|
| `--changed` | The commit check: the staged change against `HEAD` (chapter 08). |
| `--since <ref>` | Everything since `git merge-base <ref> HEAD` (a pull request in CI). |
| `--all` | The full report: every project file (the default). |
| `--rules <ids>` | Run only these rules (comma-separated), whether or not they are active. |
| `--json` | Print the run report as JSON (11.26). |

`--changed`, `--since` and `--all` exclude each other.

### Report sections

In this order, as text heading and JSON key:

| Key | Text | Holds |
|---|---|---|
| `forge` | `forge <version>: <level> level, <base>`, then `applied with forge <v>` or `not applied yet (run forge apply)` | `version`, `level`, `base`, `applied_with` |
| `counts` | `Rules: <active> active, <enforced> enforced here, <not_enforced> not enforced here` | `active`, `enforced`, `not_enforced` |
| `progress` | `Recommended setup: <n> of 5 hold` and `  ✓ <state>` or `  ○ <state>: <why>` | the named states (11.45), each holding or not, with why |
| `packs` | `Packs:` and `<id> (<reasons>)`; inactive ones as `<id>: not active (<why>)` | active packs with reasons (`when` with its units and reason, `forge.yaml`); inactive packs that `forge.yaml` removes or whose parent is active |
| `rules` | `Rules:` and each rule with its decision and one line per enforcement | rules and policies: `id`, `kind`, `origin` (`bundled`, `project`), `decision`, `units`, `enforcements` (each `kind`, `enforced`, `why`, `audit`), `replaces`, `replaced_by`, `overridden_by` |
| `undecided` | `Undecided:` | item ids |
| `personal` | `Personal:` | items left to each person, each with `taken`, or `off` and its reason (07.21) |
| `off` | `Off:` and `<id>: <reason>` | item ids with reasons |
| `accepted` | `Accepted:` and `<rule> (<files, text or both>): <reason>` | the accept entries of `forge.yaml`, each with its reason (07.29) |
| `not_applicable` | `Not applicable here:` and `<id>: <why>` | active rules whose run-time condition does not hold here, with the condition's reason; the rules of active packs set aside because the project's version of a tool is outside Forge's span, with 06.158's reason |
| `capabilities` | `Capabilities (<selector state>):` and one line per capability | `selector` (`on` or why not), each active capability's `id`, `delivery`, `selected`, `decided`, `loaded`; inactive ones with `why` |
| `catalogues` | `Catalogues:` and `<id> (<reach>): <n> entries` | each active catalogue's `id`, `reach`, `entries` (05.105) |
| `moves` | `Moves:` and `<from> → <to> (claude-forge use <name>)`, or `<from> → <to>: declined: <reason>` | each move whose capability is active (open) or decided `off` (declined) |
| `setups` | `Setups (forge apply proposes them):` and `<id>: <what>`, or `Setups: complete` | open setups; a declined include setup's `config` note (05.90) |
| `roles` | `Roles:` and `<role>: <patterns>` | effective patterns and where each came from (pack, tool config, `forge.yaml`), then its notes (03.47) |
| `audits` | `Audits:` | each audited enforcement: its audit status (`satisfied`, `unsatisfied`, `skipped`, `unavailable`), with why |
| `tools` | `Missing tools:`, `Tool versions:`, `Tool pins:` (`Tool pins: as this Forge pins them` when every pin agrees), then `Replaced tools:` when a project file replaces a bundled tool | `missing`, `versions` (what an installed release cannot do), `pins` (`tool`, `locked`, `forge`), `replaced_tools` (`tool`, `file`) |
| `servers` | `Servers:` and `<server>: <state>`, then its notes, each as 11.25 prints one | each of the repository's servers: `name`, `state` (06.114), `why`, and its notes (06.118) |
| `commit_check` | `Commit check: <state>` | installed, or why not and how to install it |
| `ci` | `CI:` and the commands to run | `claude-forge check --since origin/<default branch>`, `claude-forge check --all` |
| `changes` | `<n> file(s) differ from what apply would write (forge diff)` | each change: `path`, `ownership`, `kind`, `diff` |
| `drift` | `Drift:` and one line each, or `Drift: none` | each drift (chapter 10) |
| `notes` | `Notes:` | each note: `kind`, `about`, `text` |

### Report JSON

`forge status --json` prints one object holding every section's key, in the order above (`catalogues` only when a
catalogue is active); `forge explain <id> --json` prints `file` (the item's
file, as shown), `text` (its content) and then only the sections that have an entry about the item; `forge diff
--json` prints `changes` and `drift`.
Fields marked `?` are left out when they have no value; `null` is written where the shape says so. `<unit>` is a
unit's repository-relative directory, `""` for the root.

| Key | JSON |
|---|---|
| `forge` | `{"version": str, "level": "project" \| "user", "base": str, "applied_with": str \| null}` (`null`: not applied yet) |
| `counts` | `{"active": int, "enforced": int, "not_enforced": int}` |
| `progress` | list of `{"state": str, "holds": bool, "why"?: str}` |
| `packs` | list of `{"state": "active", "id": str, "reasons": [str]}` or `{"state": "inactive", "id": str, "why": str}` |
| `rules` | list of `{"id": str, "kind": "rule" \| "policy", "origin": "bundled" \| "project", "decision": str, "units": [<unit>], "enforcements": [{"kind": str, "enforced": bool, "why"?: str, "audit"?: str}], "replaces": [id], "replaced_by": [id], "overridden_by"?: str}` |
| `undecided` | list of item ids |
| `personal` | list of `{"id": str, "taken": bool, "off"?: str}` (`off`: why this person leaves it out, 07.21) |
| `off` | list of `{"id": str, "why": str}` |
| `accepted` | list of `{"rule": str, "files"?: str, "text"?: str, "reason": str}` |
| `not_applicable` | list of `{"id": str, "why": str}` |
| `capabilities` | `{"selector": str, "active": [{"id": str, "delivery": "inject" \| "on-demand", "selected": int, "decided": int, "loaded": int}], "inactive": [{"id": str, "why": str}]}` |
| `catalogues` | `[{"id": str, "reach": "project" \| "inherited", "entries": int}]` |
| `moves` | list of `{"id": str, "from": str, "to": str, "state": "open" \| "declined", "why"?: str}` (`id`: the move's capability) |
| `setups` | `{"open": [{"id": str, "why": str}], "notes": [str]}` (`why`: the setup's `<what>`; `notes`: the `config` notes' texts, 05.90) |
| `roles` | list of `{"role": str, "empty": bool, "patterns": [{"pattern": str, "from": str}], "notes"?: [<note>]}` (`empty`: it matches no file here; `notes`: what reading its config said, 03.47) |
| `audits` | list of `{"rule": str, "tool": str, "status": "satisfied" \| "unsatisfied" \| "skipped" \| "unavailable", "why"?: str}` |
| `tools` | `{"missing": [{"tool": str, "unit": <unit>, "why": str}], "versions": [str], "pins": [{"tool": str, "locked": str \| null, "forge": str \| null}], "replaced_tools": [{"tool": str, "file": str}]}` |
| `servers` | list of `{"name": str, "state": str, "why"?: str, "notes": [<note>]}` (`name` as 06.119 gives it, `state` one of 06's supervision states) |
| `commit_check` | `{"installed": bool, "state": str}` |
| `ci` | list of command lines |
| `changes` | list of `{"path": str, "ownership": str, "kind": str, "diff": str}` |
| `drift` | list of drift lines (10.73) |
| `notes` | list of `<note>` |

`<note>` is `{"kind": <note kind>, "about": str \| null, "text": str, "next"?: {"by": "claude" \| "person", "say": str}}` (`about`: the rule, policy, capability, setup
or tool id the note is about). `decision` is one of `project`, `undecided`, `personal`, `personal, taken`,
`personal, off: <reason>` (left out in the personal file, 07.21), `off: <reason>`, `off, taken: <reason>` (taken in the
personal file, 07.24). An enforcement's `kind` is its key (`grep`, `ast-grep`, `settings`,
`files`, `run`), or `tool <tool>` for a `tool` enforcement; a policy's `units` and `enforcements` are empty lists.
A change's `path` is the file's path, followed by ` (this machine, not committed)` for a machine artifact;
`ownership` is one of `owned`, `entry`, `block`, `included`, `runtime`; `kind` is its edits joined by `, `, each
`write`, `delete`, `add <key>`, `remove <key>`, `add <manager> block`, `remove <manager> block`, `add <tool>
include`, `remove <tool> include` or `delete runtime directory`; `diff` is the file's unified diff. `forge check --json`'s notes are
`<note>`s too (11.26): every note Forge writes as JSON or stores (the notes file, 09 Formats; an action response, 08
Formats) has this one form.

### Environment

Forge reads its environment once, at start.

| Variable | Effect | Chapter |
|---|---|---|
| `CLAUDECODE` | Set by Claude Code in the agent's commands: the refusal of 11.30; a commit it runs is not checked (10.44). | 10, 11 |
| `CLAUDE_CODE_ENTRYPOINT` | Whether the session is attended; the asynchronous type check. | 09 |
| `CLAUDE_PROJECT_DIR` | The repository a hook or the launcher works in, else the working directory. | 09, 12 |
| `CLAUDE_CONFIG_DIR` | The user level's directory, else `~/.claude`. | 10 |
| `CLAUDE_ENV_FILE` | The session's environment file, given to SessionStart. | 09 |
| `TMPDIR`, `CLAUDE_CODE_TMPDIR` | The session's temporary directories, whose files are scratch files (09.60); a long socket path's directory. | 06, 09 |
| `TERM_PROGRAM` | The notification's terminal sequence. | 09 |
| `FORGE_HOME`, `XDG_CACHE_HOME`, `XDG_STATE_HOME`, `HOME` | The cache and state roots. | 12 |
| `XDG_CONFIG_HOME` | The config root (12.49). | 05, 12 |
| `FORGE_TOOL_CACHE` | A read-only directory of tools and releases looked up before the cache root's. | 12 |
| `FORGE_NO_DOWNLOAD` | Non-empty: Forge downloads nothing. | 06, 12 |
| `FORGE_DOWNLOAD_URL` | Where Forge's own releases are downloaded from. | 12 |
| `FORGE_LAUNCHED_VERSION` | Set by the version launcher on the binary it runs. | 12 |
| `FORGE_CAPABILITIES` | `off`: no capability is selected; no trigger asks or gives anything (05.34, 11.48). | 05, 09 |
| `FORGE_REVIEW_MODEL`, `FORGE_REVIEW_EFFORT` | The reviewer's model and effort. | 09, 10 |
| `FORGE_ASK_REVIEW` | `always` / `never`: where an ask is routed. | 09 |
| `FORGE_EDIT_TYPECHECK` | `always` / `never`: the type check after an edit. | 09 |
| `FORGE_DEBUG` | An absolute path: the debug log (11.39). | 11 |
| `FORGE_SERVERS` | `off`: no server of any kind is started (06.119, 11.48). | 06, 09 |
| `HTTPS_PROXY`, `ALL_PROXY`, `NO_PROXY` | Proxies for every download. | 06, 12 |
| the selector configuration's `key_variable` | Read by `forge apply --user` only, for the capability selector's key (05.39); never by a hook. | 05 |
| `FORGE_VERSION`, `FORGE_INSTALL_DIR` | Read by `install.sh` only: the version to install, the directory to install into. | 12 |
