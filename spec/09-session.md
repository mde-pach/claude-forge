# 09. Session

Forge inside Claude Code: the hook events Forge registers, what each one does, which level answers what, the
turn, the responses, routing an ask, the reviewer, session state, budgets and failure. What a run judges and
how it disposes of candidates is chapter 08; the policies' deciders are chapter 04; capability selection is
chapter 05; the hook entries' place in the settings files is chapter 10.

## Definitions

- **Hook entry**: one command Forge registers for one Claude Code event and matcher, at one level (Formats,
  "Hook entries"). Every entry runs `claude-forge hook <event>` (project level) or
  `claude-forge hook --user <event>` (user level) through the hook wrapper (chapter 10).
- **Hook event**: the name `forge hook` is called with (`session-start`, `prompt`, `pre-tool`, `post-tool`,
  `post-tool-types`, `batch-end`, `stop`, `permission`, `subagent-start`, `subagent-stop`, `trigger`,
  `notification`, `session-end`). One hook process answers one call.
- **Level**: `project` (the entries in a repository's settings, answering for that repository) or `user` (the
  entries in Claude Code's user settings, answering in every directory). A session may run both.
- **Duty**: a concern exactly one level answers in a session: the **internals refusal**, the **command-line
  refusal**, **ask review** (routing an ask to the reviewer, permission requests included) and the
  **reviewer lifecycle**.
- **Deferral rule**: when the user level is applied on the machine (its record exists, chapter 10), the user
  level answers every duty and the project level gives no opinion on them; otherwise the project level answers
  them. A level's own policies are never deferred: each level runs its own.
- **Hook scope**: what a hook process knows about where it runs, resolved once per process: its level, the project
  (root, repository id, session store) when there is one, the plan of each level it reads, and its duties.
- **Project of a call**: the nearest directory, from the input's `cwd` (else `CLAUDE_PROJECT_DIR`, else the
  process's directory) upward and not past the git root, that holds `forge.lock`, else `forge.yaml`.
- **Session plan**: the plan (rules, policies, norms, capabilities and their decisions) of the repository as it is
  now, which the hooks read as its snapshot (09.20).
- **Tool kind**: the class the edge gives each tool call, once, from its tool name and input: `shell` (Bash),
  `read` (Read, Grep, Glob, a server's read tools), `edit` (Edit, Write, NotebookEdit, a server's edit tools),
  `server-other` (any other tool of a known server: it may read or change the files it names, 04.97), `agent` (Agent), `handback`
  (SubagentHandback), `message` (SendMessage), `other`. A server is known when a tool of any pack names
  it as an MCP server (`mcp`, chapter 06), which gives its tools' kinds and paths; it counts whoever set the server up,
  Forge or the person.
- **What a call does**: told once per call, and read by the internals refusal, the policies, the
  reviewer's gate, the test-edit ask, the snapshot of the tree and what follows an edit: the files it names and, for
  each, whether it reads it, changes it, writes it whole, or may do any of these. A file tool and a server's `read` and
  `edit` tools say which; a command reads the files its words name when its model says it only reads (09.43), writes
  those its model says it writes (`output`), else may do either; `<` reads its file, `>` writes it whole, `>>` changes
  it; a `server-other` tool may do either. What may be a change is held to what refuses a change. Each file is at every
  path it may be (04.101), as written and with symbolic links followed.
- **Actor**: who made a call: the **main agent**, a **subagent**, or the **reviewer** (a subagent of the reviewer
  agent type that Forge linked to a review).
- **Prompt**: a UserPromptSubmit input. A **person's prompt** is one the person wrote; a **delivered prompt** is
  one of Claude Code's own messages (05.22).
- **Turn**: the work from a person's prompt to the stop Forge lets through. Its states: **none** (no turn yet,
  or its snapshot could not be taken), **open** (with its base, its turn request, its stop record and its advice
  ledger, chapter 08), **ended**.
- **Turn snapshot (base)**: the state of the working tree when the turn opened: HEAD, a tree hash of HEAD and
  every uncommitted path, and what each uncommitted path was: deleted, there with a copy of its content, or there and
  not copied, as it is too large (its blob id only) or cannot be read, with whether git tracked it. It is the base of the turn's change (chapter 08).
- **Turn request**: the person's prompts of the turn, in order.
- **Stop record**: the turn's count of blocked stops and, per tree hash, the last outcome at Stop: **passed**,
  **failed** (its findings shown), **advised**.
- **Tree hash**: a hash of HEAD and the content of every uncommitted path, ignored files excluded.
- **Response**: the answer of one hook process, one of: **no opinion**, **allow**, **deny**, **ask** (each of the
  three with a reason), **rewrite** (a tool input replaced), **context** (text for the agent), **block** (keep the
  agent working, with text), **verdict** (a permission request's allow or deny), **wake** (text that wakes the
  agent after an asynchronous check), **message** (text for the person).
- **Guard answer**: what Forge decides about a tool call before it runs: no opinion, allow, deny or ask.
- **Ask**: a guard answer of `ask`, carrying the rule id, the concern (its reason) and the rule's `review` question
  when it has one.
- **Ask route**: where an ask goes: the **person** (Claude Code's permission prompt), the **reviewer**, or
  **settled** (a verdict already reached for the same ask).
- **Attended**: a session in which a person can answer an ask. Unattended: `CLAUDE_CODE_ENTRYPOINT` is `sdk-cli`,
  `sdk-ts`, `sdk-py` or `claude-code-github-action`.
- **Reviewer**: Forge's own subagent (agent type `quality-reviewer`, defined by chapter 10) that answers one ask
  for an unattended session.
  Its states: **running** (with its start time and the number of its answers refused), **closing** (its answer
  recorded, told to end), **ended**.
- **Review**: one ask routed to the reviewer, with what its prompt says. Its states: **waiting** (for a reviewer),
  **handed out** (its prompt given to a reviewer that has not answered it), **answered** (with its verdict). Each
  hand-out gives the prompt an id of its own, drawn at random; the review keeps the last one, with the Agent call that
  got it.
- **Verdict**: `allow` or `deny`, with a reason.
- **Held findings**: the findings of an after-edit run, kept until the end of the tool batch of the call that
  caused them.
- **Session store**: everything Forge keeps about one session, in one place outside the repository (Formats).
- **Budget**: a cap on time, count or size in the session; every budget is in the Budgets table.

## Behaviours

### Entries and dispatch

- **09.1** `forge apply` at project level registers exactly the project-level hook entries of the Formats table;
  at user level, exactly the user-level ones.
- **09.2** Each tool name of a kind appears in the matcher of every entry that judges that kind; no matcher lists
  a tool name by hand outside the tool-kind table and the servers' tools.
- **09.3** A server tool's calls (`mcp__<server>__<tool>`) reach the same entries as Claude Code's own tools of
  the same kind.
- **09.4** A hook process reads its input as JSON from stdin; input that is not JSON is read as an empty input.
- **09.5** A field Claude Code leaves out never fails a hook; a call missing what an event needs is answered with
  no opinion.
- **09.6** An event name `forge hook` does not know is answered with no opinion.
- **09.7** A project-level hook outside any project answers no opinion and writes nothing.
- **09.8** Every hook exits 0, except a `post-tool-types` that wakes the agent, which exits 2.
- **09.9** A call of the reviewer is first judged by the reviewer lifecycle (09.87–09.98); a call it lets
  through then goes through the internals refusal, the command-line refusal and the
  policies, and never through after-edit runs, the test-edit ask, the turn, ask routing or the capability triggers.

### Levels

- **09.10** The project-level entries judge the project's policies; the user-level entries judge none (02.17).
- **09.12** With the user level applied, a call into Forge's internals is refused once, by the user level; the
  project-level entry gives no opinion on it.
- **09.13** Without the user level applied, the project level refuses the same call with the same reason.
- **09.14** With the user level applied, a permission request is reviewed once, by the user level.
- **09.15** With the user level applied, the reviewer's calls, start and stop are handled by the user level only; the
  project level reads the verdict of a review it asked for.
- **09.17** A hook resolves its project, its plans and its duties once per process.

### The session plan

- **09.18** The hooks judge with the session plan of the repository as it is now: a policy of a pack that became
  active during the session applies from the next call.
- **09.19** A project moved from one package manager to another during the session gets the new manager's command
  guard and loses the old one's at the next call.
- **09.20** The hooks read the session plan as its snapshot, one value saved under the state root (chapter 12)
  holding what their decisions read of it, each as the commands read it: the units, the vendored directories, the
  inner repositories (08.5) and the roles' effective patterns, which place any path; the policies in effect for someone, each with its units; the rules
  running `test-edits` in effect for someone, each with the files it judges; the units where a rule needs the type
  service (09.29); the repository facts at the root; whether each role a policy in effect names in its file patterns
  holds no file (04.123); the tools put on the agent's PATH (06.101); each pack's norms that
  hold (05.11); where each tool's root personal layer is and how the tool is given it (09.27); the `config` notes of
  07.13; and, of the packs, as their files write it: the command models, what each policy in effect judges calls by,
  what each capability in effect offers, the test blocks of each language (03.63), the known servers with their
  tools' kinds and paths, and the dependency sources (03.24). It is saved with what it was built from: this
  Forge's version; the digest of its bundled packs; the bytes, as the build read them, of the record, `forge.yaml`, the personal file and the project's
  packs and items (`.forge/`); and every question the build asked of the repository's files, with the answer it used:
  whether a path is a file, a file's text, where the inner repositories are (08.5), a pattern's first matching line in a file, the files or directories a list
  of patterns holds in a unit or anywhere. The files of roles marked `packaging` and whether a tool is configured
  (06.20) are such questions. A hook asks the same questions again of the files as they are now, listing the
  repository at most once: when every answer is the same it reads the snapshot without planning, otherwise it plans
  once, saves the new snapshot and reads it. A question one file answers (whether some file matches) has the same
  answer while that file is there. A change made during the build is found by the next hook. An edit that changes
  none of these answers leaves the snapshot as it is. A snapshot that cannot be saved is read by the hook that built
  it, with a `forge-failure` note.
- **09.112** A hook's own work after an edit does not grow with the size of the repository: the tools it runs
  aside, the same edit costs Forge about as much in a repository ten times larger.
- **09.21** Without a record, the project has no active policy and the project-level hooks give no opinion on tool
  calls.
- **09.22** The session plan fails to build when the packs do not load (a load error), `forge.yaml` or the personal
  file is refused (07.3), or git cannot list the repository's files. There is no fallback: the hook then answers no
  opinion on every tool call (09.108), and records a `forge-failure` note, except a refused `forge.yaml` or personal
  file, which records the `config` note of 07.3. While it fails, SessionStart and every person's prompt tell it, to the
  person as a message and to the agent as context: `Forge is off in this project: no policy or check applies until this is fixed:`, then
  the first 10 lines of the error a command prints. SessionStart's session line (09.113) does not repeat it.

### SessionStart (`session-start`)

- **09.23** The agent receives, as context, at most 20 lines: the branch, the number of changed files, the first
  10 changed paths, and the last 5 commits' short hash and subject (each at most 72 characters).
- **09.24** The context's first line is `Git branch <branch>, <n> changed file<s>:` (`file` when `<n>` is 1, `files`
  otherwise), followed by the changed paths, each on its own line indented two spaces, then `  (<m> more)` when
  more than 10 changed; with nothing changed the first line is `Git branch <branch>, 0 changed files.` and no path
  follows. `<branch>` is the branch's name, `(detached at <7 hex>)` on a detached HEAD, `(no commits yet)` in a
  repository with no commit. Then, with commits, the line `Last commits:` and one line per commit, indented two
  spaces, `<short hash> <subject>`.
- **09.25** The SessionStart context holds repository facts only, besides the lines of 09.22, 09.27–09.28 and 09.114: no
  pack, rule, tool or Forge state.
- **09.26** For each tool the session plan exposes (06.101), its launchers are written and one
  `export PATH=<launcher dir>:$PATH` line is appended to `CLAUDE_ENV_FILE`.
- **09.27** For each personal layer (chapter 06) of a tool that reads its config path from a variable, one
  `export <variable>=<path>` line is appended to `CLAUDE_ENV_FILE`; for the other tools, the context tells the
  agent the option Forge passes (`run ruff with --config .forge/personal/tools/ruff.settings.toml`).
- **09.28** Without `CLAUDE_ENV_FILE`, the variables of 09.26, 09.27 and 09.114 are given in the context instead.
- **09.29** A rule needs the type service in a unit when, in that unit, an enforcement of it in effect asks a code
  question (an `ast-grep` `where`, chapter 04) or is a `typecheck` run of a language a type-service tool serves
  (03 `types`; the type check after an edit asks that service, 09.66). When some unit has an active rule that needs
  it, SessionStart and Stop launch the one starter detached (`forge serve start types <session>`, 06.115: it starts
  the service when none answers, with the service's own start wait, under the start lock, a start in progress waited
  for, never doubled; registers the session with the service that answers with the wanted fingerprint, never with a
  stale one about to be replaced; and loads every such unit with the configuration it prepares, 06.124, 06.126), and
  the hook waits, within the type-service start budget, for that service to answer (Stop: with every such unit
  loaded): a service started at SessionStart is registered in that same SessionStart. The budget bounds only the
  hook's wait, never the start: a service slower than it goes on starting and is used once it answers; at Stop, a
  code question it cannot answer by then is skipped with its note (08.29). At SessionStart, one that
  does not answer within the budget leaves the `machine` note `The type service did not answer within <n> s of the
  session's start, so the session is not registered with it; the next session start registers it.`
  `FORGE_SERVERS=off` never starts one (06.119).
- **09.30** When the version launcher ran this Forge instead of the version the record pins, the person receives,
  as the SessionStart message, the launcher's note (12.26–12.29) with exactly its text, also outside a project
  (12.52); for example `This project pins Forge 0.8.0, which is not downloaded yet, so Forge 0.7.0 ran instead.
  Forge 0.8.0 is downloading in the background. Run `forge apply` to get it now.`
- **09.113** When the notes file holds notes other than `not-applicable`, the SessionStart message holds the
  session line (11.42) after the launcher's note, if any, a blank line between them. Reading the notes for it clears none of them. Without a
  launcher note and without such notes, SessionStart gives no message.
- **09.114** For each ecosystem whose environment can be activated (03.71), the root unit's environment of it is
  activated in the agent's shell, and the context says ``The project's environment `<place>` is activated in the
  shell (PATH and <var>).`` (`<place>` relative to the repository root when inside it). The agent runs the
  project's commands (`pytest`, `python manage.py`) as a developer does in an activated environment. When the root
  unit uses the ecosystem and none of its environments is found (03.70), the context says `No environment with this
  project's <ecosystem> packages installed was found: ask the user before creating one or installing into one. Once one
  holds the project, the shell activates it before the next command.` (`<ecosystem>` its id, `pypi`; the last
  sentence only with `CLAUDE_ENV_FILE`). An environment found that cannot be activated (a manager's `launch`, a
  conda prefix) gives no line. Without `CLAUDE_ENV_FILE`, the lines are `export PATH=<root>/<bin>:$PATH` and
  `export <var>='<root>'` (09.28).
- **09.115** With `CLAUDE_ENV_FILE`, SessionStart appends `eval "$('<forge>' activate 2>/dev/null)"`, which Claude
  Code runs before each Bash command, when the root unit uses an ecosystem that can be activated. `forge activate`
  (hidden) prints the lines that give the shell the environments found now: `export PATH='…'` with their `bin`
  first and the directories it activated before taken out, `export <var>='<root>'`, and `unset <var>` for one it
  activated before that is gone and the variable still names. SessionStart and `forge activate` keep what they found
  with what finding it read (the directories a way lists or looks in, the paths tried, their package directories, the
  variables; 03.67) and the session plan's key, in `<state>/<repo-id>/activation.json`; while their identities (size and modification time)
  and the key are unchanged neither plans, else the environments are found again. A variable naming an
  environment it activated counts as unset. So an environment made during the session, whatever its name, is
  activated before the first command after the project is installed in it, and one removed is deactivated.
- **09.31** The hook removes this session's Bash snapshots older than the sweep budget, and what has been untouched for
  longer than the session sweep budget: other sessions' stores, the run scratch directories (08.63) killed runs left,
  and the state directories (04.131) of rules no loaded pack has.

### UserPromptSubmit (`prompt`) and the turn

- **09.32** A delivered prompt neither opens nor continues a turn, is not added to the turn request, and asks the
  capability selector nothing.
- **09.33** A person's prompt with the turn none or ended takes a turn snapshot and opens a new turn whose turn
  request is the prompt.
- **09.34** A person's prompt with the turn open (queued while the agent worked, or sent after an interrupt)
  continues it: the base and the stop record stay, and the prompt is appended to the turn request.
- **09.35** The snapshot leaves out ignored files, `.git/`, `.claude/worktrees/` and submodules; an untracked repository
  is one path, as git gives it, whatever it holds (08.5). It copies each uncommitted file up to the copy budget. Of a
  larger one it keeps the blob id: whether the turn changed it is known, what it held is not. One that cannot be read
  is kept as such, and does not keep the turn from having a base. What needs its earlier text says nothing of it: no line of it counts
  as added by the turn (08.11), an edit of it asks nothing about its tests (09.50), gives no catalogue (05.101) and no
  type error (09.66).
- **09.36** A snapshot that cannot be taken (git fails) leaves the turn none and leaves a `forge-failure` note. A
  hook that reads a turn's copies holds them while it runs (a shared lock on their directory). Opening a turn removes
  every directory of copies of the session that is neither its own nor held: the earlier turns', and what a snapshot
  that failed left. One held then goes at the next opening, so a turn that opens during a stop's run never takes away
  what the run compares with.
- **09.37** Opening a turn resets the stop record, the turn's capabilities, the approved test edits (09.51) and
  the outside mirror's copies.
- **09.38** The turn request keeps the first characters of each prompt, up to the prompt budget.
- **09.40** Every person's prompt (one that continues the turn too) is a capability trigger (05.21).

### PreToolUse (`pre-tool`)

- **09.41** The internals refusal and the command-line refusal decide a call first; a call neither refuses is then
  decided by every active policy, the refusal of a server's tools and the test-edit ask together, with the precedence of 04.90 (deny wins over ask over no opinion, whatever
  the order).
- **09.42** A call that names a path inside Forge's cache or state roots, or changes a record file
  (`forge.lock`, the user lock) or may change one, is denied with: `Internal files of this project's quality tooling: its checks
  run by themselves after each edit and when you stop; nothing here is needed for your task.`
- **09.43** A read of a record file (Read, Grep, a server's read tool, or a Bash command that only reads: its
  model says `does: read` and no `writes` option is given, 04.104) is not refused, unless it is the file the command
  writes (`sort -o F`, `cp x F`: 06 Formats, `output`).
- **09.44** A read of a directory Forge puts on the agent's PATH is not refused; a change to it, or a path past it
  with `..`, is.
- **09.45** A path matches the internals lexically (after `..` and `~`, `$HOME`, `${HOME}` expansion) and
  physically (through symbolic links, and in the case the file system gives a file's name; a hard link made outside the
  session is not followed: it has no target to read). One in a directory not known matches a record file whose path ends
  with it (04.101).
- **09.46** A Bash command that runs a Forge command 11.30 refuses, or `forge statusline` (the person's, 11.44), is denied with: `This project's checks run by
  themselves after each edit and when you stop; they are not run by hand.`, followed, where capabilities are on, by
  the on-demand capabilities offered so far and how to load each.
- **09.47** A policy that counts calls is decided from the counts of the agent that made the call (the main agent and
  each subagent counted apart); a call no policy counts reads no session state.
- **09.48** A policy the hook decides (every case without `via: settings`, chapter 04) refuses or asks with its reason, never with
  Claude Code's own words.
- **09.49** A server's tool that its tool file refuses (`mcp.tools.refused`) is denied with the reason it `says`. So is it
  at user level (09.2), and whatever the project decides of the pack that has the file: it is no policy.
- **09.50** At project level, an edit of a repository file (an edit tool's call, Claude Code's or a server's) that an active rule running the engine
  function `test-edits` (04.72) judges (the file in the rule's scope and in a role marked `tests`) compares the
  file's text after the edit (Write's content, or Edit's replacement applied to the file as it is now; for a server's
  tool, what its `mcp.tools.edit` reads of the call's input, 06.142) with its text at the turn's base (HEAD before the first prompt), by the `test-blocks` data (03.63). When it
  removes, or changes beyond formatting, a test the base had and whose edit is not approved (09.51), the call asks
  with the reason `Changing tests that existed before this turn needs approval: <file>: "<test>" changed, "<test>"
  removed.` (each such test once, `changed` or `removed`, in the blocks' order), the rule's id and its `review`
  question. New tests and support code do not ask; an edit whose text after it cannot be told before it runs (a
  replacement whose text is not in the file, line ends compared as `\n`; a notebook cell, a server's edit by pattern or by symbol) does not ask: Stop
  judges what it did.
- **09.51** The tests such a comparison found changed or removed are kept under the call's `tool_use_id`; when that call
  ran, they are approved for the rest of the turn: no later edit asks about them, and neither the call's
  after-edit run nor Stop reports them. A test changed by any other means (a shell command, an edit that could not be
  compared before it ran) is not approved.
- **09.52** Before a shell call that is not denied, or a call of a known server's tool that may change files and is not
  declared as the edit of a file it names, the hook snapshots the working tree
  without writing the repository's index or object store; it does again after it.
- **09.53** A Bash snapshot past the snapshot budget is recorded as skipped and leaves a `machine` note once per
  session; the call's changes are then left to Stop.
- **09.54** A reason the agent reads names no rule id, no path or command of Forge's internals, and does not name
  Forge. An ask's reason in an attended session is the person's (09.81), not the agent's.

### PostToolUse and PostToolUseFailure (`post-tool`)

- **09.55** The files a call changed are: the file it edits (an edit tool's, or a server's tool declared as one); for a
  call snapshotted (09.52), the files added or modified between its two snapshots that still exist. A symbolic link an edit is made through
  stands for the file it leads to (08.70). When git cannot read some files into a snapshot, the others are compared, with
  a `machine` note giving what git said; when it fails otherwise, nothing is judged after the call, with a
  `forge-failure` note, and Stop judges the change.
- **09.56** A failed or interrupted Bash call's changes are collected the same way.
- **09.57** Files under `.forge/`, `.claude/` or `.git/` at any depth (03.52), files of an inner repository, and files of roles marked `excluded`,
  are never collected (08.5). When which files these are cannot be told, none is judged after the edit, with the
  `forge-failure` note `Which of the edited files are judged could not be told: <error>`; Stop judges them.
- **09.58** At most the edit-files budget of files are judged per call; Stop judges the rest.
- **09.59** The collected files are judged by an after-edit run against the turn's base (before the first
  prompt, against HEAD), and the run's fixes are written to the files at once. A `files` check that judges a file
  against the change's other files (`needs`, `beside`) is not run there: the turn's other edits are not made yet, so
  Stop judges it. After a Bash call, the files its
  formatters rewrote are said as context, one line per formatter: `` `a.py` was formatted with ruff. `` (its tool,
  else its rule); after an edit tool, Claude Code says it itself.
- **09.60** A file an edit (09.55) writes outside the repository is judged by an after-edit run with the project's rules
  (area `outside`, chapter 08), against its previous copy in the session's outside mirror, and its findings are
  given under its real path. The mirror takes the previous copy at the PreToolUse of the turn's first edit
  that is not denied for that path: the file's content then (up to the copy budget; a larger or unreadable file is
  judged whole), or that it did not exist. A scratch file (under `CLAUDE_CODE_TMPDIR` or `TMPDIR`, the session's
  temporary directories) is judged with area `scratch`: only by rules with `scope.outside_repository`, and never rewritten.
- **09.61** A call with a `tool_use_id` gives no findings itself: they are held for its batch.
- **09.62** A call without a `tool_use_id` gives its findings at once, as context.
- **09.63** A clean run gives nothing to the agent. A rule an after-edit run was due to judge and could not (its tool
  cannot run here, its machine condition does not hold, its check could not start, its type service did not answer,
  its tool failed: the note it gives, 08.29, 08.33) is not enforced; one it judged is enforced again. When a run
  changes which rules are not enforced, the agent is told at once, as context, in one line: `Forge is not checking
  these rules now: <rule> (<why>); ….`, or `Forge checks every rule again.` when none is left. The session store
  keeps what it was last told.

### PostToolBatch (`batch-end`)

- **09.64** The batch's held findings are given as context: for each file, the findings of the last run of the
  batch that judged it, at most the after-edit lines budget (`(<n> more lines)` last when cut).
- **09.65** A batch with no held findings answers no opinion; held findings whose batch never ended are dropped
  after the held-findings sweep.

### Asynchronous type check (`post-tool-types`)

- **09.66** Once a batch of calls has ended (PostToolBatch, so one call's error that a later call of the batch fixes
  is never reported), the files its calls changed (09.55: the file it edits; for a call snapshotted, the
  files its `post-tool` collected, waited for within the post-tool wait budget), collected as 09.57 and 09.58 say,
  each once, are type checked when an active rule's `typecheck` run judges them with the tool that serves their language's types (a
  run of another type checker, such as mypy where ty serves the types, gives no after-edit check): the hook asks
  the type service for each file's unit, with the language the tool serves (`language_server.language`), for the
  errors the edit added against the file's text at the turn's base (HEAD before the first prompt; a file the base
  did not have: all its errors), within the type question budget. When there are any, it exits 2 with
  `The edited files have type errors:` then at most the after-edit lines budget of lines
  `<path>:<line>:<column>: <message>` (` [<code>]` appended when the diagnostic has a code), `(<n> more lines)`
  last when cut, on stderr.
- **09.67** It never starts the type service and never runs a type checker itself; with no service running, a
  service still loading the language, or a service that has not loaded the file's unit (the next Stop or `forge
  check` loads it), it answers no opinion silently. A service that fails to answer otherwise
  leaves the note of its failure (06.132) and no opinion.
- **09.68** In an unattended `sdk-cli` session without streaming input, it answers no opinion at once;
  `FORGE_EDIT_TYPECHECK=always` runs it anyway, `never` never runs it.

### Stop (`stop`)

- **09.69** A stop that does not continue a blocked one resets the turn's block count.
- **09.70** With the tree hash equal to the base's, the stop is let through without a run.
- **09.71** A tree that already passed is let through without a run.
- **09.72** A tree that already failed, and whose findings the agent was shown, is let through with the
  `findings-left` note `Claude stopped with the Stop check's findings left after being shown them once; run forge
  check to see them.`, which ends with `; not checked: <steps> (the check ends at the first step that fails).` when
  that check left due steps unreached (08.20). The agent is not told: its next stop checks them once the findings are
  fixed.
- **09.73** With the block count at the stop-blocks budget, the stop is let through with the `findings-left` note `The
  Stop check failed <n> times in one turn, so Claude was let stop; the tree as it is now was not checked: run forge
  check to see what is left.`
- **09.74** Otherwise the turn's change is run (chapter 08): error findings block with the findings (errors
  first, then advice, within the stop text budget) and record the tree as failed; advice only blocks once and
  records the tree as advised, after which the same tree is let through; anything else is let through and records
  the tree as passed.
- **09.75** A Stop run that cannot run (the working tree or the turn's base cannot be read, the packs do not load,
  the run cannot start or crashes) lets the stop through, records no outcome for the tree, and leaves the
  `forge-failure` note `The Stop check could not run: <error>`. A run that overruns its budget ends with the rule
  runs not yet finished skipped (08.29) and is judged by what finished, as 09.74 says; a run that ends `not-run`
  (08.6) lets the stop through and records the tree as passed.
- **09.76** A blocked stop keeps the turn open and adds one to the block count; a stop let through ends the turn.
- **09.77** Without a turn snapshot, Stop runs on every uncommitted change.
- **09.78** Stop never judges files outside the repository.
- **09.79** A commit made during the turn is part of the turn's change.

### Routing an ask

- **09.80** An ask is routed to the reviewer when the session is unattended or `FORGE_ASK_REVIEW=always`, and the
  session's permission mode is not `dontAsk`; `FORGE_ASK_REVIEW=never` routes every ask to the person.
- **09.81** An ask routed to the person is answered `ask` with its reason; in an attended session the reason is
  the concern, then the rule's `review` question on a line of its own when it has one, then a line `forge: <rule id>`.
- **09.82** An ask whose review is already answered for the same rule, tool input (whitespace aside), concern and turn
  request is settled: answered `allow` or `deny` with `Reviewed by an independent session, nobody being there to
  answer: <reason>`.
- **09.83** An ask routed to the reviewer with no verdict yet is answered `deny` with: `An independent review is
  needed before this call: call the Agent tool with subagent_type "quality-reviewer" (any prompt: the tooling sets
  it), then retry the same call unchanged.`, and its review waits for a reviewer: a new one, or the ask's own when it
  has one not answered yet, also when a reviewer was given it; its prompt then says what the ask made again says, with
  the files the turn changed by then.
- **09.84** A reviewer's own ask is never routed to a reviewer: it is denied with its reason.
- **09.85** A new person's prompt makes earlier verdicts of the turn no longer settle an ask whose turn request
  changed. An unanswered review of a turn request that is no longer the current one is dropped at the next ask or Agent
  call for the reviewer: no ask could use its verdict.
- **09.86** A permission request is routed the same way (with its own key: tool, input, turn request) and judged
  against the fixed permission criteria; its answer is a verdict.

### The reviewer

- **09.87** The main agent's Agent call for the reviewer agent type is rewritten: its prompt replaced by a review's,
  its model removed, and it runs in the foreground. The call hands the review out, in one transition (09.107), under a
  new random id: the waiting one whose call was refused last, as an earlier one may be of a call the agent gave up (two
  calls made at once still give two reviews); with none waiting, the one handed
  out the longest ago and not answered yet, as its reviewer may never have started. The id of an earlier hand-out of the
  review settles nothing from then on. No reviewer starts without Forge's prompt: with no review left to answer the call
  is denied with `No call waits for a review: the reviewer is called only when a refused call asks for it. Go on, or
  retry the refused call unchanged.`; when the review cannot be handed out (the session store fails), with `The review
  could not be given to the reviewer, so it is not started: call it again.` and a `forge-failure` note. A reviewer's own
  Agent call for the reviewer agent type is denied with `You are the reviewer: give your own answer, never another
  reviewer's.`
- **09.88** The review prompt holds the hand-out's id (a line `Review: <id>`, 12 random hex digits), the repository, the
  tool and its input, the concern and question, the turn request (in `<request>` tags, `(not recorded)` when none), and
  the files the turn created, changed and deleted (08.7, those changed since HEAD without a turn; at most the
  reviewer-facts budget of each), or `The files this turn changed could not be read: <why>`; never the agent's
  conversation or reasons. It is the same for a permission request.
- **09.89** SubagentStart of the reviewer agent type, while a review given to a reviewer is not answered, makes it one of the session's
  reviewers, running. Claude Code gives that event no prompt and no `tool_use_id`, so nothing says then which review
  the reviewer was given: its answer does, by the id its prompt gave it (09.92). Reviewers may start and answer in any
  order.
- **09.90** The reviewer's edit calls, and a server's tools other than its read tools, are denied with `You never
  change the project's files.`
- **09.91** Past the review budget, every call of the reviewer but its hand-back (09.94) is denied with `Time is up: end now with your
  answer as it stands.`
- **09.92** At SubagentStop, an answer that is not one JSON object `{review, decision: allow|deny, reason}` in exactly
  one ```` ```json ```` block (with `reason` a non-empty text and `review` the id an unanswered review was last handed out under) is
  refused. The review-answers budget (3) counts refused answers: the 1st and 2nd are sent back (block) with what is
  wrong; the 3rd ends the reviewer with no verdict (09.98) and lets it stop (no opinion). What is wrong is one of
  `Your answer holds <n> json blocks.`, `The json block does not parse (<error>).`, `` `decision` must be "allow" or
  "deny".``, `` `reason` must say why.``, `` `review` must be the id your prompt gives.``, each followed by ` Answer
  with one JSON object in a json block: {"review": "<id>", "decision": "allow" or "deny", "reason": "<why>"}.`
- **09.93** A valid answer records the verdict of the review it names, which is answered, and makes the reviewer
  closing: the reviewer is sent back once
  with `Your answer is recorded. End now with only the word: done.`, its calls are denied meanwhile, and its next stop
  ends it.
- **09.94** A reviewer's hand-back (SubagentHandback) is its answer, handled as at SubagentStop.
- **09.95** PostToolUse of the main agent's Agent call for the reviewer gives `The review is recorded: retry the
  same call unchanged.` when the review handed out to that call is answered, else `The reviewer ended without a verdict,
  so the call is still refused: retry it unchanged to ask for another review.`
- **09.96** A SendMessage to a reviewer of the session, and any SendMessage of a reviewer, is denied with `Messages to
  or from the reviewer are not allowed.`; messages between other agents are left alone. The recipient is the call's
  `tool_input.to`; it names a reviewer when it equals the `agent_id` a reviewer's
  SubagentStart gave. A SendMessage without it is to no reviewer.
- **09.97** Every verdict reached is logged, one line each: time, session, verdict, tool, input, reason.
- **09.98** A review with no verdict leaves the ask refused, and can be given to another reviewer (09.87).

### Capability triggers (`trigger` and the events above)

- **09.99** A trigger on an event an entry already answers is answered by that entry, in the same response.

### PermissionRequest, Notification, SessionEnd

- **09.100** PermissionRequest (`permission`) answers only for the level that holds the ask-review duty, and only
  when the request is routed to the reviewer; otherwise no opinion.
- **09.101** Notification (`notification`, user level) answers a terminal sequence: OSC 9 when `TERM_PROGRAM` is
  `iTerm.app` or `WezTerm`, else OSC 777, with the input's message stripped of control characters, at most 200
  characters, `Claude Code needs your attention` when empty.
- **09.102** SessionEnd (`session-end`) unregisters the session from the type service and removes the session's
  Bash snapshots; it answers no opinion.

### Session state

- **09.103** The session store lives under Forge's state root (`<state>/<repo-id>/sessions/<session>/`, or
  `<state>/user/sessions/<session>/` outside a project), never in the repository.
- **09.104** The store's directories are readable by the user only (0700); every write goes through a temporary
  file and a rename.
- **09.105** `<session>` is the input's `session_id` with characters outside `[A-Za-z0-9_-]` replaced by `_`,
  cut to its first 120 characters (`default` when absent); `<repo-id>` is the root's repo id (chapter 12).
- **09.106** The store holds exactly the items of the Formats table; no item is meant by a file's existence alone.
- **09.107** Two concurrent hook processes of one session never lose each other's update of the same item, and never
  answer from the same state of it: each update is one transition made on the item as it is then, under that item's
  lock (12.44), and an answer that depends on what the event changes (a behaviour's count and its limit, the review an
  Agent call hands out, the turn a prompt joins, the stop count, what is told once) is what the transition returns.
  Nothing slow (a run, a listing, a plan, the selector) happens inside a transition, and no lock covers the session.

### Failure

- **09.108** A failure inside Forge (a missing record, an unreadable plan, git failing, the type service or the
  capability selector failing, a run crashing) answers no opinion and leaves a `forge-failure` note; it never
  denies, asks or blocks, except the Agent call that would start a reviewer without Forge's prompt (09.87).
- **09.109** A panic in a hook is caught and answered with no opinion and a `forge-failure` note.
- **09.110** Hooks never print notes (the session line of 09.113 and the lines of 09.22 aside): they record them for `forge status` (chapter 11), keeping the newest
  notes-budget of them, each note once (11.10: its kind, `about` and text).
- **09.111** The `pre-tool` entry for Bash fails closed (`onFailure: block`): only a hook process that does not
  answer at all (killed, timed out) blocks the command.

## Formats

### Hook entries

Matchers named in angle brackets are generated from the tool-kind table and the known servers' tools.

| Claude Code event | Matcher | Hook event | Levels | Timeout | Options |
|---|---|---|---|---|---|
| SessionStart | `startup\|resume\|clear\|compact` | `session-start` | project | 10 s | |
| UserPromptSubmit | | `prompt` | project | 10 s | |
| PreToolUse | `Bash` | `pre-tool` | project, user | 180 s | `onFailure: "block"` |
| PreToolUse | `<read>\|<edit>\|<server-other>\|<agent>\|<handback>\|<message>` | `pre-tool` | project, user | 180 s | |
| PostToolUse | `<edit>\|Bash\|<server-other>\|<agent>` | `post-tool` | project | 60 s | |
| PostToolUse | `<agent>` | `post-tool` | user | 30 s | |
| PostToolUseFailure | `Bash` | `post-tool` | project | 60 s | |
| PostToolBatch | | `batch-end` | project | 30 s | |
| PostToolBatch | | `post-tool-types` | project | 300 s | `asyncRewake: true` |
| Stop | | `stop` | project | 600 s | |
| PermissionRequest | | `permission` | project, user | 180 s | |
| SubagentStart | `quality-reviewer` | `subagent-start` | project, user | 30 s | |
| SubagentStop | `quality-reviewer` | `subagent-stop` | project, user | 30 s | |
| Notification | `permission_prompt\|idle_prompt` | `notification` | user | 5 s | |
| SessionEnd | | `session-end` | project | 10 s | |
| a trigger's event | the trigger's tools | `trigger` | project | 10 s | one entry per (event, tools) no entry above answers |

### Responses

| Response | Event | Output (stdout JSON, exit 0 unless stated) |
|---|---|---|
| no opinion | any | nothing |
| allow / deny / ask | PreToolUse | `{"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "<allow\|deny\|ask>", "permissionDecisionReason": "<reason>"}}` |
| rewrite | PreToolUse | `{"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "allow", "updatedInput": {…}}}` |
| context | SessionStart, UserPromptSubmit, PostToolUse, PostToolUseFailure, PostToolBatch, a trigger's event | `{"hookSpecificOutput": {"hookEventName": "<event>", "additionalContext": "<text>"}}` |
| block (main agent) | Stop | `{"hookSpecificOutput": {"hookEventName": "Stop", "additionalContext": "<text>"}}` |
| block (subagent) | SubagentStop | `{"decision": "block", "reason": "<text>"}` |
| verdict | PermissionRequest | `{"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": {"behavior": "allow"}}}`, or `"behavior": "deny", "message": "<reason>"` |
| wake | PostToolBatch (asynchronous) | the text on stderr, exit 2 |
| message | SessionStart, UserPromptSubmit | `{"systemMessage": "<text>"}` (with a context, both keys in one object) |
| terminal | Notification | `{"terminalSequence": "<sequence>"}` |

Who reads what: the agent reads reasons, context, block text and wake text; the person reads messages, the
permission prompt of an `ask`, terminal sequences, and the notes `forge status` prints.
A context or message made of several parts (findings, capabilities, norms, the environment lines, the launcher's
note and the session line) holds them in order, each once, a blank line between two parts; an empty part is left
out, and a response with no part left gives no context or message.

### Session store

| Item | Holds | Lifetime |
|---|---|---|
| turn | state (none, open, ended), base snapshot, turn request, stop record, advice ledger (chapter 08), approved test edits (path and test, 09.51), the tests each compared edit changes, per `tool_use_id` (09.51) | replaced when a turn opens |
| reviews | each review: ask key, what its prompt says (tool, input, concern, question, turn request, files), state (the last hand-out's id and Agent call; its verdict and reason once answered) | the session |
| reviewers | per agent id of the session's reviewers: state, start time, answers refused | the session |
| told | norms given and retracted, capabilities given, the turn's capabilities, trigger memory (kept task texts, once keys), the rules told as not enforced and why (09.63) | the session |
| call counts | per agent and policy that counts calls: the counts, last counted call, quiet period end | the session |
| held findings | per `tool_use_id`: files judged, findings | until its batch ends, or the held-findings sweep |
| Bash snapshots | per `tool_use_id`: before tree, or skipped (until its post-tool); the files its post-tool collected, when the plan has a type check and `FORGE_EDIT_TYPECHECK` is not `never` (until its post-tool-types) | as said, or the Bash sweep |
| outside mirror | per absolute path written outside the repository this turn: its previous copy, absent, or not copied (09.60) | replaced when a turn opens |
| type-check copies | the base copies one post-tool-types call compares with | that call |

Per repository (`<state>/<repo-id>/`, chapter 12): the session plan's snapshot, the notes file, the verdict log and the
capability log.

### Notes file

The notes hooks record (09.110): `<state>/<repo-id>/notes/hooks.json` for a repository, `<state>/user/notes/hooks.json`
outside any project. It is one JSON array, oldest first, of at most the notes budget of objects:

| Field | Value |
|---|---|
| `at` | when it was recorded, in whole seconds since the Unix epoch |
| `kind` | the note's kind (chapter 11 "Note kinds": `missing-tool`, `not-enforced`, `not-applicable`, `findings-left`, `machine`, `config`, `forge-failure`) |
| `about` | the id of the rule, capability or tool it is about, or `null` (each note is 11 Formats' `<note>`, with `at`) |
| `text` | what it says; no two notes of the file have the same kind, `about` and text (one recorded again moves to the end, 11.10) |
| `next` | its next step (11.40), `{"by": "claude" \| "person", "say": str}`; absent when it has none |

It is written privately (0600) through a temporary file and a rename. `forge status` and `forge apply` read it and
remove it (11.9); a missing file holds no note.

### Budgets

| Budget | Value |
|---|---|
| stop blocks per turn | 3 |
| files judged per call | 20 |
| after-edit lines given (findings, type errors) | 20 |
| post-tool wait (post-tool-types waiting for its call's post-tool) | the `post-tool` timeout (60 s) |
| type question after an edit | 120 s, under the entry's 300 s |
| type-service start at SessionStart and Stop (09.29) | 5 s, under the entry's 10 s at SessionStart |
| stop text | 40 lines, 6000 characters |
| capabilities per event | 8000 characters |
| prompt kept per prompt | 8000 characters |
| file copied into a snapshot or the mirror | 1 MiB |
| Bash snapshot | 3 s |
| after-edit run | the after-edit budget of 08.6 (45 s), under the entry's 60 s |
| Stop run | the turn-end budget of 08.6 (300 s), under the entry's 600 s |
| review | the `pre-tool` timeout less 10 s (170 s) |
| review answers | 3 |
| reviewer facts (files created, files changed) | 20 each |
| capability selector wait | the selector configuration's `timeout` (default 1.5 s, chapter 05) |
| notes kept per repository | 50 |
| Bash snapshot sweep | 1 day |
| held-findings sweep | 1 hour |
| session sweep | 3 days |

### Environment

The variables the session reads are the rows of chapter 11's environment table (11 Formats, "Environment") whose
Chapter column names 09; that table says what each does.
