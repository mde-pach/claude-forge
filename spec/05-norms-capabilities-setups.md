# 05. Norms, capabilities, setups

Three kinds a pack provides besides rules and policies. A **norm** is text every session reads. A
**capability** is a procedure or tool given to the agent only when the task needs it. A **setup** is
a change Forge proposes to the project's own files. None of them enforces anything: what must hold is
a rule (chapter 04).

## Definitions

**Norm.** One entry of a pack's `norms:` list: a text and an optional `when` Condition. It states what
is true in a project where its pack is active, never what is checked.

**Norm holds.** A norm holds in a unit when its pack is active in that unit and its `when` (if any)
holds there. Its Condition is judged at plan time on committed facts only (chapter 03, EvalTime).

**Norms file.** `.claude/rules/forge-<pack id, "/" replaced by "-">.md`: the norms of one pack that
hold, as Claude Code loads them. An owned output (chapter 10). The path is Claude Code's rules
directory; the name "norms file" is Forge's.

**Defaults line.** The first line of the first norms file Claude Code always loads:
`These are this project's defaults. When the task or the user explicitly asks for something different, do what they ask and point out the conflict; never override an explicit instruction with these defaults.`

**Norm update.** Text the session gives the agent once when the norms it was given at session start no
longer match the plan (a pack became active or inactive, a norm stopped holding).

**Capability.** A file `capabilities/<name>.yaml` of a pack; id `<pack id>/<name>`. A procedure or a
tool the agent may use, with the statements that say when a task needs it. It never enforces and
never grants a permission.

**Capability name.** What the agent calls a capability: the last segment of its id when no other
active capability has that segment, else the whole id.

**Delivery.** How a selected capability reaches the agent: `inject` (its text, in the hook's
additional context) or `on-demand` (one line naming the capability, its description and the command
that prints its text).

**Gates.** The three tests a capability passes before it reaches the agent, each with one owner:
- **active**: its pack is active, its `when` holds, and its decision is not `off` (decided by the
  plan; the same on every machine);
- **available**: every tool it `needs` resolves on this machine without provisioning (decided by the
  ToolTable, chapter 06);
- **relevant**: the capability selector says one of its statements holds for the task (decided per
  trigger).

**Candidate.** An active, available capability not yet given in this session.

**Statement.** One entry of a capability's `relevant:` list: a single positive sentence about "the
task", read by the capability selector, never by the agent.

**Threshold.** The value, from 0 to 1, at or above which a statement holds. 0.7 when the file sets none.

**Trigger.** A hook event, read from its input, at which Forge asks the capability selector about the
candidates. Triggers are Forge's data (`triggers.yaml`, embedded in Forge, not a pack). A trigger
either **requests** (it has a request text: the selector is asked) or **keeps** (it stores text a
later trigger reads; the selector is not asked).

**Request.** The text a trigger takes from its hook input as what the task is now.

**Digest.** What the selector reads about the task: the request, the agent's previous answer and its
recent actions (05.32–05.35).

**Capability selector.** The port that decides the relevant gate. It receives a digest and statements
and returns one value per statement. Its implementation is the one the **selector configuration**
names; the engine holds no vendor client and no model.

**Selector configuration.** The machine's settings of the selector: protocol, endpoint, model, the
variable its key is read from, and the time it is waited for. Forge ships a default one as data.

**Disclosure.** The text that says what the selector is sent. Consent is given to one disclosure text.

**Given.** A capability is given once its text or its line has reached the agent in a session.

**Capability log.** The repository's record, in Forge's state, of each selector decision and each
load of a capability.

**Setup.** A directory `setups/<name>/` of a pack with a `setup.yaml` and its templates; id
`<pack id>/<name>`. A change Forge proposes to the project's own files: setup actions run in order,
under one question.

**Setup action.** One step of a setup: a structural edit of a file, a development dependency added,
a file created from a template, a tool operation run, a file deleted, or a pack extension of kind
`setup-action`.

**Include setup.** The setup Forge derives from each tool whose tool file declares a Forge settings
file (chapter 06): the one line or key in the project's config of the tool that includes
`.forge/tools/<file>`. Id `<pack id of the tool>/tools/<tool>`.

**Open setup.** A setup that is proposed (its pack is active, its decision is not `off`, its `when`
holds, and at least one of its actions has something to do) and has not been applied.

**Setup stage.** The part of `forge apply`, at project level, after Forge's own files are written,
where open setups are proposed.

**Accepted / declined.** An accepted setup's actions ran; the record (chapter 10) holds its id and the
files it changed. A declined setup is decided `off` in `forge.yaml` with the person's reason.

## Behaviours

### Norms

**05.1** A norm without `when` holds in every unit where its pack is active.

**05.2** A norm with `when` holds in a unit where its pack is active and its Condition holds in that unit.

**05.3** A norm whose `when` names a fact read at run time (a machine fact) refuses the pack at load.

**05.4** For each active pack with at least one norm that holds in some unit, `forge apply` writes the
pack's norms file; a pack with none gets no norms file.

**05.5** A norms file holds the texts of the pack's norms that hold, in the order `norms:` lists them,
separated by one blank line.

**05.6** A norm whose text, trimmed, equals the text of a norm already written by a pack earlier in
pack-id order is left out.

**05.7** A pack active in some units and not at the root gets a norms file with `paths:` frontmatter,
one `"<unit dir>/**"` entry per unit, in path order.

**05.8** The first norms file in path order without `paths:` frontmatter starts with the defaults
line and a blank line; when every norms file has frontmatter, each starts with it after the
frontmatter.

**05.9** Two machines with the same committed files and different installed tools, environments or
ignored files write byte-identical norms files.

**05.10** A norms file whose pack is no longer active, or whose norms no longer hold, is deleted by the
next `forge apply`.

**05.11** At user level, norms files are written for the user-level packs into the user's
`.claude/rules/`, and only norms whose `when` reads no project fact can hold there.

**05.12** When a pack became active during a session (its packaging files changed), the next
PostToolUse or Stop response's additional context gives, once per session, `This project now uses
<last segment of the pack id>:` followed by its norms that hold, without the defaults line.

**05.13** When a norm the session's norms file holds no longer holds, the agent is told once per
session `This no longer applies: <norm text>`; when the file's pack is no longer active,
`This project no longer uses <last segment of the pack id>.`

**05.14** Norm updates that no longer hold come before those of packs that became active; a Stop that
blocks puts all of them before its findings.

**05.15** No hook writes or rewrites a norms file.

### Capabilities: gates

**05.16** A capability is active when its pack is active, its `when` (if any) holds in a unit where
the pack is active, and `forge.yaml` does not decide it `off`.

**05.17** A capability whose `when` names a machine fact refuses the file at load.

**05.18** `forge.yaml` deciding a capability `personal` is refused at load:
`<capability id>: a capability is decided project or off`.

**05.19** Each active capability is recorded in the record (chapter 10); a capability whose file
changed since the last apply is drift.

**05.20** A capability is available when every tool in its `needs.tools` resolves on this machine
(chapter 06); deciding it downloads nothing, and `forge apply` provisions no tool for a capability.

**05.21** A capability not available is never a candidate; `forge status` gives the reason as
`<tool> is not installed on this machine` or `<tool> is not a tool of an active pack`.

**05.22** A capability is selected at a trigger when the selector gives one of its statements a value
at or above its threshold.

**05.23** A statement the selector's answer leaves out, or answers with a value outside 0 to 1, does
not hold.

### Capabilities: triggers

**05.24** `prompt` (UserPromptSubmit) requests with the prompt.

**05.25** A prompt that is Claude Code's own message (one starting with `<local-command`,
`<command-name>`, `<task-notification>`, `<agent-message` or `<system-reminder>`) is not a trigger.

**05.26** `task-created` (TaskCreated) keeps the task's subject and description under its task id and
asks nothing.

**05.27** `task-started` (PostToolUse of TaskUpdate setting `status` to `in_progress`) requests with the
update's subject and description, else with the text `task-created` kept for that task id; once per
task id per session.

**05.28** `todo-started` (PostToolUse of TodoWrite) requests with the `content` of each item whose
`status` is `in_progress`; once per item content per session; several items are one request.

**05.29** `plan-approved` (PostToolUse of ExitPlanMode) requests with the plan.

**05.30** `subagent-started` (PreToolUse of the Agent tool, unless its `subagent_type` is Forge's
reviewer) requests with the call's description and prompt; what is given reaches the agent that made
the call, not the subagent.

**05.31** `command-failed` (PostToolUseFailure of Bash) requests with the command's `description`,
never its output.

**05.32** The digest is: the request, its first 8,000 characters; the agent's last message in the
transcript, its first 2,000 characters; the newest 30 tool calls of the last turn, each as its tool
and its target.

**05.33** A call's target is its file path (relative inside the repository, `~/…` under the home
directory), or, for Bash, each parsed command's program and subcommand, `; `-separated, at most 5,
shell setup left out; never an argument beyond the subcommand, a file's content or a tool's output.

**05.34** On a session's first prompt (no transcript yet) the digest is the request alone.

**05.35** The transcript's subagent records, meta records and compaction summary are not read into the
digest.

**05.36** With no candidate left at a trigger, the selector is not asked.

**05.37** `FORGE_CAPABILITIES=off` in the session's environment makes no candidate and no request.

### Capabilities: the selector

**05.38** At a trigger, the selector receives the digest and every statement of every candidate, in
one request, and returns a value from 0 to 1 per statement.

**05.39** The selector is asked only on a machine where the person consented to the current
disclosure and a key is stored; otherwise no request is made, no note is left per trigger, and
`forge status` says capabilities are off here and why.

**05.40** `forge apply --user` shows the disclosure and asks for consent once per machine; `y` at the
terminal, or `--capability-selector`, consents; anything else leaves capabilities off and apply goes on.

**05.41** A disclosure text different from the one consented to asks for consent again.

**05.42** After consent, the key is read from the variable the selector configuration names, in
apply's own environment, else typed at the terminal with echo off; a later `forge apply --user` with
another value of that variable replaces it.

**05.43** Consent and key are stored in Forge's user state (directory mode 0700, files 0600), never in
a repository or under `~/.claude`.

**05.44** The key is sent only in the request's authorization; it never appears on a command line, in
a log, a note, an error or the record.

**05.45** The hooks never read the key from the session's environment.

**05.46** A selector that does not answer within the configured time, or is unreachable, rate-limited
or overloaded, selects nothing for that trigger and leaves one `machine` note for the person.

**05.47** A refused key selects nothing and leaves one note saying to give another key with
`forge apply --user`.

**05.48** Any other failure, or an answer that does not parse, selects nothing and leaves one
`forge-failure` note.

**05.49** A selector failure never reaches the agent, never delays the hook beyond the configured
time, and is not retried.

**05.50** A selector configuration in the user's Forge config replaces the shipped one, whole.

**05.51** Each selector decision is one line in the capability log: the time, the session, the
capability id, one value per statement in order (`-` for one left out), and `selected` or
`not-selected`.

**05.52** `forge status` lists each active capability with its delivery, whether it is available here,
and, from the capability log, the triggers it was decided at, selected at, and its loads.

### Capabilities: delivery

**05.53** The selected capabilities are the hook's additional context: the injected ones' texts in
pack-id order separated by one blank line, then the on-demand ones under the line
`Available if the task turns out to need them:`.

**05.54** An on-demand line reads `- <capability name>: <description> To use it, run: claude-forge use <capability name>`.

**05.55** A selected capability whose `yields_to` names a capability selected at the same trigger, or
given earlier in the session, is not given; its decision is logged as selected.

**05.56** A capability is given at most once per session.

**05.57** After a compaction, SessionStart gives again the capabilities given in the current turn, as
the agent read them.

**05.58** The capabilities given at one trigger total at most 8,000 characters; injected ones that do
not fit, in pack-id order, are given as on-demand lines, with a `machine` note naming them.

**05.59** An on-demand line that does not fit is left out, not marked given, and named in a note.

**05.60** `claude-forge use <name>` prints the capability's text on stdout, ending with a newline, and
nothing else, for any active, available capability, selected or not.

**05.61** `claude-forge use` writes nothing, downloads nothing, and finds the project from the working
directory.

**05.62** `claude-forge use` with a name that is not active, not available, ambiguous or unknown, or
outside a project, prints `No capability named "<name>" is available here.` on stderr and exits 1.

**05.63** A Bash call the guard lets through that runs `claude-forge use <name>` logs a load of the
capability the name resolves to.

**05.64** Where the project has an active capability, `forge apply` writes the project-level allow
entry `Bash(claude-forge use *)`.

**05.65** No capability text, line or selector outcome ever blocks, asks or fails a hook.

### Capabilities: tests

**05.66** `forge pack test` asks the selector each capability's `tests.selected` and
`tests.not_selected` prompts as a first prompt (the request alone), with the capability as the only
candidate; a selected prompt not selected, or a not-selected prompt selected, fails as
`FAIL <capability id> selected|not_selected "<prompt>": values <v,…>, threshold <t>`.

**05.67** When the selector cannot answer, each capability test case is reported
`NOT RUN <capability id> "<prompt>": <why>`, and the run's summary counts them.

**05.68** Two capabilities with a `relevant` statement of the same text fail the pack lint
`duplicate-relevant`.

### Setups

**05.69** A setup is proposed only at project level, by `forge apply`, in the setup stage.

**05.70** A setup is open when its pack is active, its decision is not `off`, its `when` holds, and at
least one of its actions has something to do; an action with nothing to do is left out of the
proposal.

**05.71** A rule a person decided `personal` counts as not active in a setup's `when`.

**05.72** `forge.yaml` deciding a setup `personal` is refused at load:
`<setup id>: a setup is decided project or off`.

**05.73** Open setups are proposed in `order`, then id; each is made from the repository as earlier
setups left it.

**05.74** A proposal shows the diff of its edits and the commands its actions run, then asks one
question: `forge: <what>, <what>… (<why>)? [y/N]`.

**05.75** `--yes` accepts every open setup without asking.

**05.76** Without a terminal and without `--yes`, nothing is written for an open setup, and apply
prints `forge: the project's <title> setup is incomplete; re-run with --yes to <what>`.

**05.77** `forge status` lists each open setup under `Setup:` as `<title>: <what>`, or `Setup: complete`.

**05.78** An accepted setup's actions run in order; each edit is made on the file as it is when the
action runs.

**05.79** An action that fails stops its setup, puts back every file the setup's actions changed
(including manifests and locks its tool operations may change), and prints
`forge: <title>: <failed text> (<error>)`.

**05.80** An accepted setup is recorded in the record with its id and the files it changed; those
files are listed in apply's `to commit` line.

**05.81** A declined setup is written to `forge.yaml` as `off` with the reason the person types (empty:
`declined at forge apply`), and is not proposed again while that decision stands.

**05.82** After acceptance, the files a setup changed are the project's: they are not drift, `forge
diff` does not show them, and `forge remove` does not revert them.

**05.83** An accepted setup is proposed again only when its `when` holds and an action has something
to do again.

**05.84** An accepted setup that changes the project facts (a dependency added, a lock created) makes
apply plan again, write what the new plan adds and propose the setups it opens, at most three rounds
in one apply.

**05.85** An edit action adds only what the file lacks: a key, value or item the project set is never
changed, and the file's formatting and comments outside the edit are kept.

**05.86** `add` adds each package not declared in the unit with the unit's package manager's `add-dev`
operation (chapter 06); a declared package is left as it is.

**05.87** `add` with `tool:` adds that tool's package at the oldest release its tool file drives
(`<package>>=<first>` in the ecosystem's syntax).

**05.88** In a unit whose package manager is unknown or has no `add-dev` operation, `add` has nothing
to do.

**05.89** `template` creates its file from the template beside `setup.yaml` only when no file exists
at that path.

**05.90** `operation` runs a tool operation (chapter 06); with `creates:`, it has nothing to do when
that file exists.

**05.91** An include setup is open in a unit where Forge writes `.forge/tools/<file>` for a tool and
the project's config of that tool there does not include it; accepted, it adds the tool's include
with the tool's config dialect, or creates the tool's config holding only the include where the unit
has none.

**05.92** An include setup that cannot be made on the project's config (a form the tool's dialect
does not edit) is reported with the change to make, and has nothing to do.

**05.93** `forge remove` takes out the include lines the record holds as accepted, and nothing else
of the project's configs.

**05.94** Setups never run in hooks.

## Formats

### `norms:` in `pack.yaml`

A list; each entry:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `text` | string | yes | What is true here, for the agent. Agent-facing lints apply (chapter 02). |
| `when` | Condition | no | Where it holds (chapter 03); plan-time facts only. |

### `capabilities/<name>.yaml`

| Field | Type | Required | Meaning |
|---|---|---|---|
| `description` | string, one line | yes | Agent-facing; shown in the on-demand line. |
| `relevant` | list of strings, ≥1, one line each | yes | Statements about the task, read by the selector. |
| `threshold` | number 0–1 | no | Default 0.7. |
| `deliver` | `inject` \| `on-demand` | yes | How it reaches the agent once selected. |
| `text` | string | yes | What the agent gets (injected, or printed by `claude-forge use`). |
| `when` | Condition | no | Active gate; plan-time facts only. |
| `needs.tools` | list of tool ids | no | Available gate; each a tool of an active pack, each once. |
| `yields_to` | list of capability ids | no | More specific capabilities for the same job; each a known capability, once. |
| `tests.selected` | list of prompts | no | Prompts that must select it. |
| `tests.not_selected` | list of prompts | no | Prompts that must not. |
| `replaces` | capability id | no | A capability of a pack this one composes (chapter 02). |

Unknown fields are refused.

### `triggers.yaml` (embedded in Forge)

```yaml
triggers:
  - id: task-started
    event: PostToolUse
    tools: [TaskUpdate]
    match: {tool_input.status: in_progress}
    request:
      - [tool_input.subject, tool_input.description]
      - [{kept: task-created, key: tool_input.taskId}]
    once: tool_input.taskId
```

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | string | yes | The trigger's name. |
| `event` | hook event name | yes | The hook event read. |
| `tools` | list | for tool events | The tools whose calls it reads (the hook entry's matcher). |
| `each` | dot path | no | Read on each item of this array. |
| `match` | map dot path → string | no | Each path must equal its string. |
| `unless` | map dot path → string | no | No path may equal its string. |
| `request` | list of alternatives | one of `request`, `keep` | Each alternative a list of dot paths or `{kept, key}`; the first giving text is the request; parts joined by a blank line. |
| `keep` | `{key, text}` | one of `request`, `keep` | Text kept under the key's value for a later trigger. |
| `once` | dot path | no | Holds once per session per value. |

The triggers: `prompt`, `task-created`, `task-started`, `todo-started`, `plan-approved`,
`subagent-started`, `command-failed` (05.24–05.31).

### Selector configuration (`<forge config>/capability-selector.yaml`, else Forge's shipped default)

| Field | Type | Required | Meaning |
|---|---|---|---|
| `protocol` | string | yes | The port implementation that speaks to the service. |
| `endpoint` | URL | yes | Where requests go. |
| `model` | string | yes | The model the service is asked to use. |
| `key_variable` | string | yes | The variable `forge apply --user` reads the key from. |
| `timeout_ms` | integer | no | Time waited per request; default 1500. |

### The disclosure (shown by `forge apply --user`)

On each prompt, and when Claude leaves plan mode, starts a subagent or a task, or runs a command that
fails, Forge asks the capability selector (`<endpoint>`) which capabilities not given yet the task
needs. Each request sends the first 8,000 characters of the prompt (or of the plan, the subagent's
task, the task's title and description, or the failed command's description), Claude's last answer's
first 2,000, the newest 30 tool calls of the last turn (each as the tool and its file, or a command's
program and subcommand) and the capabilities' relevance statements; never a file's content, a
command's arguments or a tool's output.

### Capability log line

```text
<unix time>	<session>	decision	<capability id>	<value>,<value>…	selected|not-selected
<unix time>	<session>	load	<capability id>
```

### `setups/<name>/setup.yaml`

| Field | Type | Required | Meaning |
|---|---|---|---|
| `title` | string | yes | Whose setup, for the person (`uv`, `pytest`). |
| `order` | integer | no | Proposal order; default 100. |
| `when` | Condition | no | When it is proposed (chapter 03). |
| `why` | string | no | Said in the question; `{why}` joins the actions' `why`. |
| `actions` | list of actions | yes | In order. |
| `replaces` | setup id | no | A setup of a pack this one composes (chapter 02). |

Each action has exactly one action key and these fields:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | string | no | Named by a later action's `after`. |
| `when` | Condition | no | The action has something to do only when it holds. |
| `after` | list of action ids | no | Only when those actions made a change. |
| `what` | string | yes | What it does, for the person (`{files}`: the files it changes). |
| `why` | string | no | Why, for the person. |
| `failed` | string | no | What to do when it fails. |

Action keys:

| Key | Value | Does |
|---|---|---|
| `toml` | `{file, table, keys}` | Adds the keys the table lacks. |
| `json` | `{file, pointer, value}` | Adds the value where the pointer has none. |
| `yaml` | `{file, list, key, value}` | Adds the key to each item of the list that lacks it. |
| `ini` | `{file, section, keys}` | Adds the keys the section lacks. |
| `ignore` | `{file \| per, header, patterns, unless}` | Appends the ignore patterns the file lacks under the header; `per`: one file per file of a role. |
| `tool-config` | `{tool, settings}` | Adds the settings to the config the tool reads, in its config location and dialect (chapter 06). |
| `add` | `{packages: [{name, version}]}` or `{tool}` | Development dependencies, with the unit's package manager. |
| `template` | `{file, template}` | Creates the file from the template beside `setup.yaml`. |
| `operation` | `{tool, op, creates?}` | Runs a tool operation. |
| `delete` | path | Deletes the file. |
| `extension` | `{name, value}` | A pack extension of kind `setup-action` bound in `pack.yaml`'s `code:`; its value is typed by the extension. |
