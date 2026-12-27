# 05. Norms, capabilities, catalogues, setups

Four kinds a pack provides besides rules and policies. A **norm** is text every session reads. A
**capability** is a procedure or tool given to the agent only when the task needs it. A **catalogue**
is the list of what the project already holds of one kind, read from its files, so the agent reuses
rather than re-creates. A **setup** is a change Forge proposes to the project's own files. None of them
enforces anything: what must hold is a rule (chapter 04).

## Definitions

**Norm.** One entry of a pack's `norms:` list: a text and an optional `when` Condition. It states what
is true in a project where its pack is active, never what is checked.

**Norm holds.** A norm holds in a unit when its pack is active in that unit and its `when` (if any)
holds there, and no tool it names in `tools` is outside its tool file's span there (06.158). Its Condition is judged at
plan time, on repo facts only (chapter 03).

**Norms file.** A file of Claude Code's rules directory, `.claude/rules/forge-<pack id, "/" replaced
by "-">[-<unit set>].md`, holding the norms of one pack that hold in one set of units (05.3). An owned
output (chapter 10). The path is Claude Code's rules directory; the name "norms file" is Forge's.

**Defaults line.** The first line of the first norms file Claude Code always loads:
`These are this project's defaults. When the task or the user explicitly asks for something different, do what they ask and point out the conflict; never override an explicit instruction with these defaults.`

**Norm update.** Text the session gives the agent once when the norms it was given at session start no
longer match the plan (a pack became active or inactive, a norm stopped holding).

**Capability.** A file `capabilities/<name>.yaml` of a pack; id `<pack id>/<name>`. A procedure or a
tool the agent may use, with the statements that say when a task needs it. It never enforces and
never grants a permission.

**Capability name.** What the agent calls a capability: the last segment of its id when no other
active capability and no active catalogue has that segment, else the whole id.

**Delivery.** How a selected capability reaches the agent: `inject` (its text, in the hook's
additional context) or `on-demand` (one line naming the capability, its description and the command
that prints its text).

**Gates.** The two tests a capability passes before it reaches the agent, each with one owner:
- **active**: its pack is active, its `when` holds, and its decision is not `off` (decided by the
  plan; the same on every machine);
- **relevant**: the capability selector says one of its statements holds for the task (decided per
  trigger).

**Candidate capability.** An active capability not yet given in this session.

**Statement.** One entry of a capability's `relevant:` list: a single positive sentence about "the
task", read by the capability selector, never by the agent.

**Threshold.** The value, from 0 to 1, at or above which a statement holds. 0.7 when the file sets none.

**Trigger** (a capability trigger; chapter 01 has the one concept). A hook event, read from its input,
at which Forge asks the capability selector about the candidate capabilities. Triggers are Forge's
data (`triggers.yaml`, embedded in Forge, not a pack). A trigger either **requests** (it has a request text: the selector is asked) or **keeps** (it stores text a
later trigger reads; the selector is not asked).

**Request.** The text a trigger takes from its hook input as what the task is now. (A call to the
selector service is a **selector call**.)

**Digest.** What the selector reads about the task: the request, the agent's previous answer and its
recent actions (05.29–05.32).

**Capability selector.** The port that decides the relevant gate. It receives a digest and statements
and returns one value per statement. Its implementation is the one the **selector configuration**
names; the engine holds no vendor client and no model.

**Selector configuration.** The machine's settings of the selector: protocol, endpoint, model, the
variable its key is read from, and the time it is waited for. Forge ships a default one as data.

**Disclosure.** The text that says what the selector is sent. Consent is given to one disclosure text.

**Given.** A capability is given once its text or its line has reached the agent in a session.

**Capability log.** The repository's record, in Forge's state, of each selector decision and each
load of a capability.

**Catalogue.** A file `catalogues/<name>.yaml` of a pack; id `<pack id>/<name>`. What the project
holds of one kind (helpers, fixtures, hooks, routers), read from the files of its scope. It never
enforces, never blocks and is never a finding.

**Entry.** One match of a catalogue's `entry.rule` (an ast-grep rule, 04.21) in a file of its scope,
named by the text its `entry.name` metavariable binds. An entry is shown as its **entry line**:
`<path>:<line>  <signature>`, the signature being the match's first line, trimmed.

**Reach.** Which entries a catalogue lists for one path: `project`, every entry of the catalogue in
the path's unit; `inherited`, the entries of the files whose directory is the path's directory or one
above it, in the path's unit.

**Distance.** Between a path and an entry: the directories climbed from the path's directory to the
deepest directory both are under, plus the directories descended from there to the entry's file.

**Added entry.** An entry of a file whose name the file's turn-base copy (chapter 09) holds no entry
of; every entry of a file absent from the base is added.

**Setup.** A directory `setups/<name>/` of a pack with a `setup.yaml` and the texts beside it; id
`<pack id>/<name>`. A change Forge proposes to the project's own files: setup actions run in order,
under one question.

**Setup action.** One step of a setup: values set in a config file (`set`), lines added to a text file
(`lines`), a dependency the project adds (`add`), a file created (`create`), a tool operation or a pack
extension of kind `setup-action` run (`run`), or a file deleted (`delete`).

**Include setup.** The setup Forge derives from each tool whose config Forge writes in
(chapter 06): the include line, the one line or key in the project's config of the tool that includes
Forge's layer. Id `<pack id of the tool>/tools/<tool>`. Once accepted, Forge owns the include
line (unlike every other setup change) and `forge remove` takes it out.

**Open setup.** A setup that is proposed (its pack is active, its decision is not `off`, its `when`
holds, and at least one of its actions has something to do) and has not been applied.

**Setup stage.** The part of `forge apply`, at project level, after Forge's own files are written,
where open setups are proposed.

**Accepted / declined.** An accepted setup's actions ran; its changes are the project's and nothing
records them, except an include setup's include line, recorded as `included` (chapter 10). A declined
setup is decided `off` in `forge.yaml` with the person's reason.

## Behaviours

### Norms

- **05.1** A norm without `when` holds in every unit where its pack is active and no tool it names in `tools` is
  outside its span (06.158).
- **05.2** A norm with `when` holds in a unit where its pack is active, its Condition holds and no tool it names in
  `tools` is outside its span (06.158).
- **05.3** For each active pack, `forge apply` writes one norms file `.claude/rules/forge-<pack>.md` for the norms
  that hold in every unit where the pack is active, and one norms file `.claude/rules/forge-<pack>-<unit set>.md`
  per distinct set of units for the norms that hold in only some of them; a set with no norm gets no file.
  `<pack>` is the pack id with each `/` written `-` (`forge-python-django.md`). `<unit set>` is the first 8
  lowercase hex digits of the sha256 of the bytes formed by each unit's repository-relative directory (no leading
  or trailing `/`; the root unit's is the empty string), in byte order, each followed by `\n` (units `a` and
  `b`: the sha256 of `a\nb\n`). A name says whose its norms are (02.70).
- **05.4** A norms file holds the texts of its norms, in the order `norms:` lists them,
  separated by one blank line.
- **05.5** A norm whose text, trimmed, equals the text of a norm already written by a pack earlier in
  pack-id order is left out.
- **05.6** A norms file whose units do not include the root unit starts with `paths:` frontmatter, one
  `"<unit dir>/**"` entry per unit, in path order (Formats).
- **05.7** The first norms file in path order without `paths:` frontmatter starts with the defaults
  line and a blank line; when every norms file has frontmatter, each starts with it after the
  frontmatter.
- **05.8** Two machines with the same committed files and different installed tools, environments or
  ignored files write byte-identical norms files.
- **05.9** A norms file whose pack is no longer active, or whose norms no longer hold, is deleted by the
  next `forge apply`.
- **05.10** The user level writes no norms file.
- **05.11** When a pack became active during a session (a file of a role marked `packaging` changed), the next
  PostToolUse or Stop response's additional context gives, once per session, `This project now uses
  <last segment of the pack id>:` followed by its norms that hold, without the defaults line.
- **05.12** When a norm the session's norms file holds no longer holds, the agent is told once per
  session `This no longer applies: <norm text>`; when the file's pack is no longer active,
  `This project no longer uses <last segment of the pack id>.`
- **05.13** Norm updates that no longer hold come before those of packs that became active; a Stop that
  blocks puts all of them before its findings.
- **05.14** No hook writes or rewrites a norms file.

### Capabilities: gates

- **05.15** A capability is active when its pack is active, its `when` (if any) holds in a unit where
  the pack is active, and its decision is not `off`; decided `personal`, it is active only in the
  sessions of the persons who take it (07.18).
- **05.16** Each active capability is recorded in the shared record with the hash of its definition
  (chapter 10).
- **05.19** A capability is selected at a trigger when the selector gives one of its statements a value
  at or above its threshold.
- **05.20** A statement the selector's answer leaves out, or answers with a value outside 0 to 1, does
  not hold.

### Capabilities: triggers

- **05.21** `prompt` (UserPromptSubmit) requests with the prompt.
- **05.22** A prompt that is Claude Code's own message (one starting with `<local-command`,
  `<command-name>`, `<command-message>`, `<task-notification>`, `<agent-message` or `<system-reminder>`) is not a trigger.
- **05.23** `task-created` (TaskCreated) keeps the task's subject and description under its task id and
  asks nothing.
- **05.24** `task-started` (PostToolUse of TaskUpdate setting `status` to `in_progress`) requests with the
  update's subject and description, else with the text `task-created` kept for that task id; once per
  task id per session.
- **05.25** `todo-started` (PostToolUse of TodoWrite) requests with the `content` of each item whose
  `status` is `in_progress`; once per item content per session; several items are one request.
- **05.26** `plan-approved` (PostToolUse of ExitPlanMode) requests with the plan.
- **05.27** `subagent-started` (PreToolUse of the Agent tool, unless its `subagent_type` is Forge's
  reviewer) requests with the call's description and prompt; what is given reaches the agent that made
  the call, not the subagent.
- **05.28** `command-failed` (PostToolUseFailure of Bash) requests with the command's `description`,
  never its output.
- **05.29** The digest is: the request, its first 8,000 characters; the agent's last message in the
  transcript, its first 2,000 characters; the newest 30 tool calls of the last turn, each as its tool's name
  and its target (05.30).
- **05.30** A tool call's target is one of these, and nothing else of the call or of its output is sent:
  - its file path, normalised: relative inside the repository, `~/…` under the home directory, and outside both
    `…/<name>`, its last component alone;
  - for Bash, the program and subcommand of each command of the line, `; `-separated, at most 5, shell setup left
    out. The program is the one the command's wrappers run; a subcommand is one its command model names (04.103), so
    any other word is an argument and is not sent (`cat secrets` is `cat`), what a runner runs included
    (`npm run build` is `npm run`). A program that holds an expansion is left out;
  - none, for a call that names no file, a line that has a syntax error (04.108) and a line with no program to name:
    only the tool's name is sent.
- **05.31** On a session's first prompt (no transcript yet) the digest is the request alone.
- **05.32** The transcript's subagent records, meta records and compaction summary are not read into the
  digest.
- **05.33** With no candidate capability left at a trigger, the selector is not asked.
- **05.34** `FORGE_CAPABILITIES=off` in the session's environment makes no candidate capability, no
  request and no selector call.

### Capabilities: the selector

- **05.35** At a trigger, the selector receives the digest and every statement of every candidate
  capability, in one selector call, and returns a value from 0 to 1 per statement. The statements are numbered from
  0 in the call and the values come back under those numbers: no capability's or pack's id or name is sent. Besides
  them the call holds the configured model's name, fixed texts saying how to read it, and the key (05.41).
- **05.36** The selector is asked only on a machine where the person consented to the current
  disclosure and a key is stored; otherwise no selector call is made, no note is left per trigger, and
  `forge status` says capabilities are off here and why.
- **05.37** `forge apply --user` shows the disclosure and asks for consent once per machine; `y` at the
  terminal, or `--capability-selector`, consents; anything else leaves capabilities off and apply goes on.
- **05.38** A disclosure text different from the one consented to asks for consent again.
- **05.39** After consent, the key is read from the variable the selector configuration names, in
  apply's own environment, else typed at the terminal with echo off; a later `forge apply --user` with
  another value of that variable replaces it.
- **05.40** Consent and key are stored in `<state>/user/selector/` (chapter 12; directory mode 0700,
  files 0600), never in a repository or under `~/.claude`.
- **05.41** The key is sent only in the selector call's authorization; it never appears on a command line, in
  a log, a note, an error or the record.
- **05.42** The hooks never read the key from the session's environment.
- **05.43** A selector that does not answer within the configured time, or is unreachable, rate-limited
  or overloaded, selects nothing for that trigger and leaves one `machine` note for the person.
- **05.44** A refused key selects nothing and leaves one `config` note saying to give another key with
  `forge apply --user`.
- **05.45** Any other failure, or an answer that does not parse, selects nothing and leaves one
  `forge-failure` note.
- **05.46** A selector failure never reaches the agent, never delays the hook beyond the configured
  time, and is not retried.
- **05.47** A selector configuration at `<config>/selector.yaml` (the config root, chapter 12) replaces the
  shipped one, whole. While it cannot be read or is not valid, or the stored consent or key cannot be read, a
  trigger that would ask the selector selects nothing and leaves one note saying why (`config` for the
  configuration, `machine` for the store), and `forge status` says it too.
- **05.48** Each selector decision is one line in the capability log: the time, the session, the
  capability id, one value per statement in order (`-` for one left out), and `selected` or
  `not-selected`.
- **05.49** `forge status` lists each active capability with its delivery and, from the capability log, the triggers it was decided at, selected at, and its loads.

### Capabilities: delivery

- **05.50** The selected capabilities are the hook's additional context: the injected ones' texts in
  pack-id order separated by one blank line, then the on-demand ones under the line
  `Available if the task turns out to need them:`.
- **05.51** An on-demand line reads `- <capability name>: <description> To use it, run: claude-forge use <capability name>`.
- **05.52** A selected capability whose `yields_to` names a capability selected at the same trigger, or
  given earlier in the session, is not given; its decision is logged as selected.
- **05.53** A capability is given at most once per session.
- **05.54** After a compaction, SessionStart gives again the capabilities given in the current turn, as
  the agent read them.
- **05.55** The capabilities given at one trigger total at most 8,000 characters; injected ones that do
  not fit, in pack-id order, are given as on-demand lines, with a `machine` note naming them.
- **05.56** An on-demand line that does not fit is left out, not marked given, and named in a note.
- **05.57** `claude-forge use <name>` prints the capability's text on stdout, ending with a newline, and
  nothing else, for any active capability, selected or not.
- **05.58** `claude-forge use` writes nothing, downloads nothing, and finds the project from the working
  directory.
- **05.59** `claude-forge use` with a name that is not active, ambiguous or unknown, or
  outside a project, prints `forge: No capability named "<name>" is available here.` on stderr (11.13) and exits 1.
- **05.60** A Bash call the guard lets through that runs `claude-forge use <name>` logs a load of the
  capability the name resolves to.
- **05.61** No capability text, line or selector outcome ever blocks, asks or fails a hook.

### Capabilities: lint

- **05.62** A capability has no test cases. Whether a prompt selects it is the selector's judgement, an answer
  of a third-party service; Forge's tests check what Forge sends the selector and what it does with each kind of
  answer, against a selector they serve themselves, never the selector's judgement.
- **05.65** Two capabilities with a `relevant` statement of the same text give the warning
  `<capability id> has the same relevant statement (05.65)`.

### Catalogues

- **05.94** A catalogue is active as a capability is (05.15): its pack is active, its `when` holds in a unit
  where the pack is active, and its decision is not `off`.
- **05.95** A catalogue's entries are the matches of `entry.rule` in each repository file its scope holds
  (04.5–04.8) in a unit where it is active; a match whose `entry.name` metavariable binds nothing is not an
  entry. Two matches with the same file, line and name are one entry.
- **05.96** A catalogue whose `entry.rule` does not compile for its scope's language, or whose scope names no
  language, is refused at load; a catalogue whose `entry.name` is not a metavariable of `entry.rule` is
  refused at load.
- **05.97** The entries in reach of a path are listed by distance, then path, then line: nearest first.
- **05.98** An `inherited` catalogue never lists the entries of a directory beside the path's directory or
  below it.
- **05.99** `claude-forge use <name> [<path>]` prints, for an active catalogue, its description, then each
  entry line in reach of `<path>` (a repository path, file or directory, relative to the working directory;
  the working directory without one), and nothing else; a catalogue with no entry in reach prints its
  description and `(none yet)`.
- **05.100** A catalogue's name is the last segment of its id when no other active catalogue and no active
  capability has that segment, else its whole id. So a name `claude-forge use <name>` takes names one capability
  (05.57) or one catalogue; a segment two of them share is ambiguous (05.59), and the texts Forge gives name each
  by its whole id. A capability and a catalogue with the same id are refused at load.
- **05.101** After a call that changes repository files (the files the after-edit run judges, 09.57), each
  active catalogue whose scope holds one of them, and that has not been given in the current turn, is given
  when the file has an added entry and other entries of the catalogue are in reach of the file: one text
  `<path> adds <names>. <description> Already in reach of this file:` (the added names as `a`, `a and b`,
  `a, b and c`), then the entry lines in reach
  (the added entries left out), at most 40, then `(<n> more: claude-forge use <name> <directory>)` when some
  are left out.
- **05.102** A catalogue given in a turn is not given again in that turn; a new turn may give it again.
- **05.103** The catalogues given after a call follow the call's capability text in the hook's additional
  context, in catalogue-id order, separated by one blank line.
- **05.104** A catalogue that cannot be read (a file that does not parse, a turn-base copy that cannot be
  read) gives nothing for that file and leaves a `machine` note; it never blocks or fails a hook.
- **05.105** `forge status` lists each active catalogue with its reach and the number of its entries in the
  repository.
- **05.106** A catalogue has at least one test case; one without is refused at load. A case
  `{files, at, lists}` (its `files` written as a guard case's are and, as theirs, never its configuration, 04.126) passes when the names of the entries in
  reach of `at`, in order, are `lists`.
  `forge pack test` runs every case.

### Migrations

- **05.107** A move to what Forge prefers is declared where the old thing is described: a tool's `preferred`
  (another tool for the same job), a tool's `releases.migration` (from the release
  it is written at, up to the next one, to the newest release of `releases.sources`; one written before
  `releases.covers` is from the releases before those), and a
  pack's `migrations` (a library's releases, a package manager: `name`, `from`, `to`, `when`). Each gives a `guide`,
  written from the official migration documentation its `sources` name. Where the project is on the old thing (a
  tool's: the unit depends on its package, in the range, and not on the preferred tool's package; a pack's: its
  `when`), the pack holding it has the norm `This project uses <from>; Forge prefers <to>. Keep to <from> in this
  task; before a change that moves to <to>, read \`claude-forge use <pack>/migrate-<name>\`.`, and the on-demand capability
  `<pack>/migrate-<name>` holds `<from> → <to>`, the guide, and its sources. A tool's moves are named
  `<tool>-to-<preferred>`, `<tool>-before-<the major of covers>` and `<tool>-<the release it is from, dots as dashes>`. Forge
  never makes the move: the project's tool stays the one Forge runs until the project declares the other. A move's
  norm and capability are not set aside by the tool's span (06.158): the move is for the releases outside it. A tool with
  a migration and no `package`, or two moves of one name, are refused at load.
- **05.109** A text of a pack, one beside a `setup.yaml` among them, that gives the command `claude-forge use <name>` names an item that exists, by its whole id,
  which `use` takes whatever else is active (05.57); anything else is refused at load.

### Setups

- **05.108** A `setup-action` extension has 60 seconds; one that fails, or breaks, leaves its setup out of the
  proposal, with a note saying why.
- **05.66** A setup is proposed only at project level, by `forge apply`, in the setup stage.
- **05.67** A setup is open in a unit when its pack is active there, its decision is not `off`, its
  `when` holds in that unit (judged per unit, like every item; holding at the root does not open it in
  the other units, since it writes their files), and at least one of its actions has
  something to do there; an action with nothing to do is left out of the
  proposal. A setup's and an action's `when` are judged on this machine when apply proposes them: their run atoms
  (`environment`, `env`, `on_disk` files) answer there. A setup open in a unit and in units under it is proposed in
  the top one; the units under it are judged again in the next round (05.80), from what it wrote there (a tool's
  config they find above them, 06.63, leaves it no longer open).
- **05.68** A rule a person decided `personal` counts as not active in a setup's `when`.
- **05.69** Open setups are proposed in `order`, then id; each is made from the repository as earlier
  setups left it.
- **05.70** At a terminal, a proposal is a step of `forge apply`'s tour (10.83): it asks one question,
  `<what>, <what>… (<why>)?`, over the diff of its edits, the commands its actions run and the
  files they delete. `<why>` is the
  setup's `why` with `{why}` replaced by the `why` of the actions that make a change, with those an extension gives of
  what it adds, joined by `; `; without a setup `why`, it is those joined. A `why` whose `{why}` no action fills is not
  said, and the question ends at the last `<what>`.
- **05.71** `--yes` accepts every open setup without asking.
- **05.72** Without a terminal and without `--yes`, nothing is written for an open setup, and apply
  prints `forge: the project's <title> setup is incomplete; re-run with --yes to <what>`; when nothing else is left to
  write, `forge: up to date` follows. An include setup's `<what>` names every file it goes in, here and in 05.73.
- **05.73** `forge status` lists each open setup in its `setups` section as `<id>: <what>`, or
  `Setups: complete` (chapter 11).
- **05.74** An accepted setup's actions run in order; each edit is made on the file as it is when the
  action runs. Its edits are written first, then its commands run and its files are deleted, in order: a command can
  read the file a later action deletes, which need not be text and may be gone by then. A setup with an action that
  writes a file one before it deletes is not proposed, and a note says so. A setup whose files a setup accepted before
  it in the same round changed is proposed again on them as they are, before it is asked; so is every setup after one that
  ran a command, on the environments as they are then (what is installed, 03.74).
- **05.75** An action that fails stops its setup, puts back every file the setup's actions changed
  (including manifests and locks its tool operations may change), and prints
  `forge: <title>: <failed text> (<error>)`: the `failed` text of the action that failed, else its `what`
  (`{files}` there is the file the action names, else `the files it changes`). The files
  are put back byte for byte; one that cannot be is named after the error (`; not put back: <file>: <why>`), and a file
  that cannot be read beforehand stops the setup before it changes anything. A setup that is stopped is put back too
  (10.91). The other setups still run, and apply exits 1, never saying `forge: up to date`.
- **05.76** The files an accepted setup changed are listed in apply's `to commit` line, with the others to
  commit (10.74); the record lists none of them (chapter 10).
- **05.77** A declined setup is written to `forge.yaml` as `off` with the reason the person types (empty:
  `declined at forge apply`), and is not proposed again while that decision stands. It is written however the apply
  ends after the answer. An include setup skipped for some of its files and accepted for others is not declined.
- **05.78** After acceptance, the files a setup changed are the project's, but for the include line
  (05.89): they are not drift, `forge diff` does not show them, and `forge remove` does not revert them.
- **05.79** An accepted setup is proposed again only when its `when` holds and an action has something
  to do again.
- **05.80** An accepted setup that changes the project facts (a dependency added, a lock created) makes
  apply plan again, write what the new plan adds and propose the setups it opens, at most three rounds
  in one apply. Each round installs the tools its own plan needs (06.99) before planning again, so what one apply
  installed is said whichever round installed it; what a round leaves to the person (an include to add by hand) is
  said once, however many rounds find it. A setup accepted in an earlier round and found open again just as it was
  changed nothing: it is not run again.
- **05.81** `set` and `lines` add only what the file lacks: a key, value or line the project wrote is never
  changed, and the file's formatting, comments, order and line endings outside the edit are kept. A path of `set` that
  already holds something, whatever it is, is left as it is: a map written as one value is not completed key by key
  (each key a setup adds by itself has its own path). A file that is not of its format, or has no place for the edit (a
  YAML value on one line, where a block goes), is left as it is, and the note says so.
- **05.110** `set` names one file, another file being another action, and each value by its path. The file's name gives
  its format (the `config-formats` data, 03.59): TOML, JSON, YAML, INI or `key=value` lines; a file whose format is not
  known, or is `text`, is refused at load. A path is a key path (chapter 04 Formats) that names one key, a key with a
  dot in it quoted: `tool.uv.exclude-newer`. In an INI file it is `<section>.<key>`; in a file of `key=value` lines
  (`.npmrc`) one key, added before the first section header if there is one. The tables on the way are created. `null`
  in a TOML file, and a list or a map in an INI file or `key=value` lines, are refused at load.
- **05.82** Forge never installs a package. The packages a setup needs (`add`'s, an extension's) that the unit
  does not declare make it wait: it is not proposed, writes nothing and runs nothing, and `forge status` and
  `forge apply` say `<setup>: waiting for <test|development> dependencies: <package><version>, …; add them where this
  project keeps its <test|development> dependencies, install them, then run forge apply`. Once the unit declares
  them all, it is proposed as any other; declining it stays `off: <reason>` (05.77).
- **05.83** `add: <tool>` needs that tool's package of the ecosystem `adds_to` names, at the oldest release its tool
  file drives (`<package>>=<first>` in the ecosystem's syntax); `add: <ecosystem>:<name> <versions>` (chapter 02
  Formats, "Package") needs that package at those versions, any without them (a tool's plugin or stubs:
  `pypi:django-stubs`). A package of another ecosystem than `adds_to`'s is refused at load.
- **05.84** A setup with an `add` action says which dependencies its packages are added to, `adds_to: {<ecosystem>:
  <test|dev>}`, the words of its waiting line; the loader refuses one without, and one that names several ecosystems.
  A setup whose extension gives packages says it too.
- **05.85** `create` creates its file with the text of the file at the same path beside `setup.yaml`, or at the path
  `from` gives (a `.gitignore`, a `package.json` would act on the pack it lies in), only when no file exists at the
  created file's path in the unit; without such a text it is refused at load. A `setup-action` extension is given
  the texts beside its `setup.yaml`, and writes them on the same terms.
- **05.86** `run: <tool>/<operation>` runs a tool operation (chapter 06). One that makes a file says in its `when` that
  the file is not there: `{not: {files: [uv.lock], on_disk: true}}`, `on_disk` so that one git ignores counts.
- **05.111** `run: forge/<name>` runs the pack's own code: a `setup-action` extension bound in a pack's `code:`
  (chapter 02), given the value of `with`, whose shape is the extension's. `with` beside a tool's operation, or
  without `run`, is refused at load.
- **05.87** An include setup is open in a unit where Forge writes Forge's layer for a tool and
  the project's config of that tool there does not include it; accepted, it adds the tool's include
  with the tool's config dialect, or creates the tool's config holding only the include where the unit
  has none.
- **05.88** An include setup that cannot be made on the project's config (a form the tool's dialect
  does not edit) is reported with the change to make, and has nothing to do.
- **05.89** An accepted include setup's line is recorded as `included` (chapter 10): `forge remove`
  takes it out, and nothing else of the project's configs.
- **05.90** Where an include setup is declined, the tool's audit (chapter 06) is unsatisfied for the
  rules that need the include, and `forge status` says so with a `config` note naming the setup.
- **05.91** Setups never run in hooks.
- **05.92** In a YAML file, the path `<list>.*.<key>` of `set` adds the key to each item of that top-level list that
  lacks it, after the item's last line at its keys' column, the items located by the YAML parser (lists, text and
  comments inside an item are the item's); the edit is kept only when the file then reads back with the key in every
  item. Any other path that names several keys is refused at load.
- **05.93** `lines` adds the lines of `add` that a text file lacks, at its end, under its `header` (a comment line,
  written unless the file has it); a file whose text one of the regexes `unless` matches is left alone. The file is one
  of the unit: the first of `file` that exists, else the last, created. With `each: "@<role>"` it is done for each file
  of that role in the unit, and `file` is relative to the repository: `{path}` is the role file's path, `{dir}` its
  directory with a trailing `/`, empty at the root. `{path}` or `{dir}` without `each`, a role that is not loaded, an
  empty `file` or `add`, and a `{name}` in a line or the `header`, where no placeholder stands, are refused at load;
  `*.{js,ts}` and `${HOME}` are text, and `\{name}` writes `{name}`.

## Formats

### `norms:` in `pack.yaml`

A list; each entry:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `text` | string | yes | What is true here, for the agent. Agent-facing lints apply (chapter 02). |
| `when` | Condition | no | Where it holds (chapter 03); plan-time facts only. |
| `tools` | list of tool ids | no | The tools it is about: it does not hold where one is outside its span (06.158). A norm about a tool names it. |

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

The frontmatter only as 05.6 says; the defaults line only as 05.7 says.

### `capabilities/<name>.yaml`

| Field | Type | Required | Meaning |
|---|---|---|---|
| `description` | string, one line | yes | Agent-facing; shown in the on-demand line. |
| `relevant` | list of strings, ≥1, one line each | yes | Statements about the task, read by the selector. |
| `threshold` | number 0–1 | no | Default 0.7. |
| `deliver` | `inject` \| `on-demand` | yes | How it reaches the agent once selected. |
| `text` | string | yes | What the agent gets (injected, or printed by `claude-forge use`). |
| `when` | Condition | no | Active gate; plan-time facts only. |
| `yields_to` | list of capability ids | no | More specific capabilities for the same job; each a known capability, once. |
| `replaces` | list of capability ids | no | Capabilities of packs this one composes (02.20). |

Unknown fields are refused.

### `catalogues/<name>.yaml`

| Field | Type | Required | Meaning |
|---|---|---|---|
| `description` | string, one line | yes | Agent-facing: what one entry is and where they live. |
| `scope` | `{language, files?}` | yes | As a rule's (04.5–04.8); `language` is required. |
| `entry.rule` | ast-grep rule object | yes | What one entry is (04.21). |
| `entry.name` | metavariable name | yes | The metavariable that names the entry. |
| `entry.constraints` | map: metavariable → rule object | no | ast-grep's `constraints` on the rule's metavariables. |
| `reach` | `project` \| `inherited` | yes | Which entries a path lists (05.97, 05.98). |
| `when` | Condition | no | Active gate; plan-time facts only. |
| `tests` | list of `{files, at, lists}`, ≥1 | yes | `files`: path → content; `at`: a file path, or a directory ending with `/`; `lists`: entry names, in order. |
| `replaces` | list of catalogue ids | no | Catalogues of packs this one composes (02.20). |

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
| `request` | list of alternatives | one of `request`, `keep` | Each alternative a list of dot paths or `{kept, key}`; the first giving text is the request; parts joined by a blank line. |
| `keep` | `{key, text}` | one of `request`, `keep` | Text kept under the key's value for a later trigger. |
| `once` | dot path | no | Holds once per session per value. |

The triggers: `prompt`, `task-created`, `task-started`, `todo-started`, `plan-approved`,
`subagent-started`, `command-failed` (05.21–05.28).

### Selector configuration (`<config>/selector.yaml`, else Forge's shipped default)

| Field | Type | Required | Meaning |
|---|---|---|---|
| `protocol` | string | yes | The port implementation that speaks to the service. |
| `endpoint` | URL | yes | Where selector calls go. |
| `model` | string | yes | The model the service is asked to use. |
| `key_variable` | string | yes | The variable `forge apply --user` reads the key from. |
| `timeout` | duration (chapter 04, Formats) | yes | Time waited per selector call (the shipped file: `1500ms`). |

### The disclosure (shown by `forge apply --user`)

On each prompt, and when Claude leaves plan mode, starts a subagent or a task, or runs a command that
fails, Forge asks the capability selector (`<endpoint>`) which capabilities not given yet the task
needs. Each call sends the first 8,000 characters of the prompt (or of the plan, the subagent's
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
| `replaces` | list of setup ids | no | Setups of packs this one composes (02.20). |
| `adds_to` | `{<ecosystem>: test \| dev}` | with `add`, or an extension that gives packages | The dependencies its packages are added to: the project adds and installs them, the setup waits (05.82–05.84). |

Each action does one thing, one of the action keys below, and has these fields:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | string | no | Named by a later action's `after`, and by a `settings` rule's `new_file_gets` (04.54). |
| `when` | Condition | no | The action has something to do only when it holds. |
| `after` | list of action ids | no | Only when those actions made a change. |
| `what` | string | yes | What it does, for the person (`{files}`: the files it changes). A placeholder a text of a setup does not have is refused at load. |
| `why` | string | no | Why, for the person. |
| `failed` | string | no | What to do when it fails. |

Action keys:

| Key | Value | Does |
|---|---|---|
| `set` | `{<file>: {<path>: <value>}}` | Adds each value whose path the file lacks; the file's name says its format (05.110). |
| `lines` | `{file, each?, header?, add, unless?}` | Adds the lines a text file lacks, under the header: `file`, `add` and `unless` one or a list; `each: "@<role>"` once for each file of the role (05.93). |
| `add` | `<tool>` or `<ecosystem>:<name> <versions>` | The tool's package, or that package, which the setup waits for until the project declares it (05.82, 05.83). |
| `create` | path | Creates the file with the text at the same path beside `setup.yaml`, or at the path `from` gives (05.85). |
| `run` | `<tool>/<operation>` or `forge/<name>` | Runs a tool operation (05.86); or the pack's own code, given `with` (05.111). |
| `delete` | path | Deletes the file, after what the actions before it do (05.74). |
