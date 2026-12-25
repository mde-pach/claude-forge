# 01 Principles, concepts and glossary

Forge is one installed binary (`claude-forge`, also `forge`). It reads packs, generates and enforces a Claude Code
setup for one repository (project level) or one person's account (user level), and runs as Claude Code's hooks
during sessions. This chapter states the principles every other chapter obeys, the concept model, and the glossary:
the one place each term of the specification is defined.

## Definitions

The core concepts. Every other term is in the [Glossary](#glossary).

| Concept | Definition |
|---|---|
| **Pack** | A named bundle of knowledge about one technology, active in a unit when its own condition and its parent's hold. |
| **Rule** | A convention the project holds, decided only by deterministic facts, with the enforcements that check it, the tests that prove it and optionally a fix; policies are rules too. |
| **Norm** | Text every session reads while its pack is active: what is true here, never what is checked. |
| **Capability** | A procedure or tool the agent may use, selected at a trigger only when the task needs it; it never enforces. |
| **Catalogue** | What the project already holds of one kind, read from its files, listed for the agent so it reuses rather than re-creates; it never enforces. |
| **Setup** | A change Forge proposes to the project's own files (setup actions, setup templates, the tool-config include line); once accepted the files are the project's, except the include line, which Forge owns and `forge remove` takes out. |
| **Tool** | An external program Forge finds or supplies, drives through versioned operations, reads output from, audits the configuration of, and may run as a server. |
| **Project facts** | What Forge reads from the repository, and, marked as such, from the machine, to decide what applies where. |
| **Decision** | Who a rule, capability or setup binds: `project`, `personal` or `off` with a reason; `accept` sets one finding aside. |
| **Change** | What a run judges: an edit, a turn, a staged commit, a branch, or the whole project, against its base. |
| **Output** | What Forge says, typed by its reader: a finding, a capability or a catalogue for the agent, a note for the person. |
| **Session** | Forge inside one Claude Code session: hook events, turns, the guard, the reviewer and budgets. |

## Behaviours

### Readers and outputs

- **01.1** Every output has exactly one reader: a finding (the agent, about its change), a capability or a
  catalogue (the agent, as it works) or a note (the person). No output is shown to both.
- **01.2** A note never reaches the agent: no hook response, deny or ask reason, Stop reason, capability or catalogue holds a
  note's text.
- **01.3** A finding never carries a rule id; the agent reads `path:line message` (chapter 11).
- **01.4** Forge's own failures never block: a failure of Forge itself (a service that did not start, a pack
  extension that broke, a budget spent, an unreadable record) is a note; it never fails a run, denies a command or
  blocks Stop. The one exception: a Bash guard hook that does not answer at all blocks its command (09.111).
- **01.5** A hook that cannot do its work exits 0 and prints nothing.
- **01.6** Success is silent: when a hook has nothing to report, the agent receives nothing.

### Rules are decided by deterministic facts

- **01.7** Whether a rule applies, and what it finds, depends only on the repository's content, the change, the
  decisions in `forge.yaml` and the personal file, and the releases of the tools it runs. The same inputs give the
  same findings on every machine.
- **01.8** No model, network answer or session history decides whether a rule applies. A behaviour policy counts
  the session's own recorded tool calls, which are facts of the session (chapter 04).
- **01.9** A fact read from the machine (not from committed files) is marked as a machine fact; a rule's activation
  never depends on a machine fact, and an answer that uses one says nothing of it (04.12).
- **01.10** Enforcements match structure, never prose: code structure, parsed commands or scoped configuration
  files. A word in a comment, a commit message, a heredoc body or a quoted argument never triggers a rule.

### Capabilities never enforce

- **01.11** A capability or a catalogue never produces a finding, never denies or asks, never blocks Stop and never grants a
  permission. Whatever must hold is a rule; whatever is allowed is a policy.
- **01.12** The capability selector is the only place a model takes part, and it decides only which active
  capabilities reach the agent at a trigger.
- **01.13** A failure of the capability selector selects nothing for that trigger and never delays or blocks the
  agent beyond the selection budget.

### Forge is the engine; packs hold the knowledge

- **01.14** The engine names kinds, never things: no tool, language, framework, package manager, file role,
  command or behaviour is named in engine code. Everything about a technology is pack data. The one exception is the
  parsers built into the binary, each named by its language.
- **01.15** A bundled pack and a project pack are loaded, validated and planned by the same loader, with the same
  schemas.
- **01.16** Two powers are bundled-only: pack extensions (code ships inside the binary) and tool downloads (a
  project pack's tool cannot declare a `pin`).
- **01.17** A pack's identity is its path: pack id `python/django`, rule id `python/django/csrf-exempt`, tool id the
  file stem. No file repeats its id in a field.
- **01.18** Rules are data: one YAML file per rule, with tests that are its examples; adding a rule is adding a file.
- **01.19** A rule that runs a tool's configured checks holds one tool configuration (`<lang>/<package>/<tool>`);
  codes are grouped in one rule only when they are switched on together.

### Ownership

- **01.20** Forge writes the project's files only through an include line it owns or a setup the person accepts.
- **01.21** Every other file Forge writes is its own: the files it owns whole (the lock, norms files, its tool
  configuration files), the entries it appends to Claude Code settings, its marked block in a hook manager's file,
  and the include line of each accepted include setup. `forge remove` takes out exactly these and nothing else
  (chapter 10).
- **01.22** A value the project set is never changed by Forge, in a setup or anywhere else.
- **01.23** Forge follows the project's own choices: its package manager, its tool configurations and its tool
  releases are project facts, read and audited, never replaced.

### Internals stay internal

- **01.24** The repository holds only what people review: `forge.yaml`, `forge.lock`, `.forge/` (project packs and
  rules, Forge's tool configuration files, the git-ignored personal directory), Forge's entries in Claude Code
  settings and `.mcp.json`, the norms files, and accepted setups' changes. Forge's code, bundled packs, tool
  binaries and runtime state live in the binary and the per-user cache and state roots (chapter 12).
- **01.25** No agent-facing text names Forge's internals: its files (`.forge`, `forge.yaml`, `forge.lock`), its
  commands, its variables (`FORGE_*`), its cache or state paths, or `accept`. The exceptions are the command
  `claude-forge use <name>` (chapter 05) and the personal layer a tool must be run with (09.27).
- **01.26** The agent is refused Forge's cache and state roots with a neutral reason, whatever tool it reaches them
  with (chapter 09).
- **01.27** Run from an agent's command, Forge's command line refuses every command but the ones the session and
  the agent need (chapter 11).

### Norms are true everywhere

- **01.28** Everything Forge commits (norms files, `forge.lock`, settings entries, its tool configuration files)
  depends only on the repository's content and decisions, never on the machine: two machines applying the same
  commit write the same bytes.
- **01.29** A norm states what is true in the project; it never claims that something enforces it. Machine state
  (installed tools, versions) goes to `forge status`, never to a norm.

### Enforce close to the code, cheaply

- **01.30** A rule is enforced in the closest native place that can hold it, in this order: the project's own
  tools, Forge's structural patterns, Claude Code's permissions and sandbox, then Forge's hooks. A permission goes
  through Forge's hook instead of a settings entry when the agent must read the reason.
- **01.31** The same rules give the same findings on the same change in a session, at commit and in CI; only the
  run policy of the trigger (what runs, what blocks, what is written back) differs (chapter 08).
- **01.32** Hooks are cheap: every hook has a budget; hooks on the per-edit and per-command path never download.
  Downloads happen only where a person waits (`forge apply`, `forge check`, `forge pack test`, Stop) or in a process
  started at session start (a detached download, a server's start) (chapters 06, 12).

## Concept model

```
 Wire (YAML, private) ─► Catalog ─► ProjectFacts ─► Activation ─► Plan ─► Run ─► Disposition ─► Output
                         (validated,  (units, repo   (where each   (compiled  (Trigger→     (what each      finding (agent)
                          interned     files, roles,  pack applies  rules &    RunPolicy;    candidate       note (person)
                          ids, typed   facts by       and why)      policies,  RuleRun per   becomes, in     capability (agent)
                          code refs)   EvalTime)                    decisions) rule)         one order)
                                                                        │
 World (ports, built once in forge-cli): Proc · Git · Http · Fs · Env (read once, with the current executable) · Clock · Home
 Tools: Tool ───► ToolTable, one per Project (ResolvedTool with provenance | Unavailable, once per tool and unit)
 Session: HookEvent (parsed at the edge) ─► decide(event, scope, state, plan) ─► (Response, Vec<Effect>) ─► JSON at the edge
 Apply: Desired (from Plan + Decisions) × Actual × Record ─► ChangeSet of Change{Ownership} ─► one writer ─► Record (lock)
        remove = diff(Desired::empty);  drift = Actual vs Record
```

- **Load.** Pack files (bundled, then the project's) are read once into the catalog: every kind validated against
  its schema, ids interned, code references resolved. Nothing downstream sees a pack file (chapter 02).
- **Facts.** The repository is read into project facts: its units, files, file roles, dependencies, facts and
  languages, each fact with the time it is evaluated at (plan time or run time) (chapter 03).
- **Activation.** One condition language decides where each pack applies and why, from the facts and `forge.yaml`'s
  pack selection (chapter 03).
- **Plan.** The active rules, policies, norms, capabilities, setups and tools, with their decisions applied, compiled
  into what each unit enforces and what each session gives (chapters 04, 05, 07).
- **Run.** A trigger (an edit, the end of a turn, a commit, a pull request, the full report) fixes a run policy; the
  run executes each rule's enforcements on the change and settles each candidate finding into one disposition
  (chapter 08).
- **Session.** Each hook event is parsed once, decided against the plan and the session's state, and answered;
  decisions return effects that the runtime performs (chapter 09).
- **Apply.** The desired state (from the plan and decisions) is compared with the files on disk and the record of
  the last apply; the difference is one change set written by one writer, which records what it wrote. Remove is
  apply with nothing desired; drift is the disk against the record (chapter 10).
- **Tools.** Each tool the plan names is resolved once per unit into the executable that runs it, with where it came
  from, or why it is unavailable (chapter 06).
- **Outputs.** Every disposition, response and report ends as a finding, a note or a capability (chapter 11).

What a pack provides (its **kinds**) and where each is specified:

| Kind | File | Chapter |
|---|---|---|
| Pack manifest, norms, code entries | `pack.yaml` | 02, 05 |
| Rule | `rules/<name>.yaml` | 04 |
| Policy (permission, command guard, sandbox, behaviour) | `policies/<name>.yaml` | 04 |
| Capability | `capabilities/<name>.yaml` | 05 |
| Catalogue | `catalogues/<name>.yaml` | 05 |
| Setup | `setups/<name>/setup.yaml` and templates | 05 |
| File role | `roles/<name>.yaml` | 03 |
| Tool | `tools/<tool>.yaml` | 06 |
| Command model | `commands/<cmd>.yaml` | 06 (format), 04 (reading and matching) |
| Ecosystem data (ecosystems, package managers, facts, signals, dependency sources, workspaces, languages) | `ecosystem.yaml` | 03 |
| Data for pack extensions | `data/<name>.yaml` | 02 |

## Glossary

Each term once, one line, in the specification's vocabulary. The chapter that specifies it is in parentheses; a
chapter that restates a term uses this definition.

- **Accept entry**: an entry of `forge.yaml`'s `accept` that sets aside the findings of one rule matching a file glob,
  a text, or both, with a reason (07).
- **Action**: what a `run` enforcement or a fix executes: a tool operation, an engine function, a pack extension or a
  shell command (04).
- **Action request** / **action response**: the typed values an engine function or pack extension is called with and
  answers (08).
- **Activation**: the decision, per unit, of whether a pack is active there and why (03).
- **Actor**: who made a tool call: the main agent, a subagent, or the reviewer (09).
- **Actual state**: the files as they are on disk (10).
- **Advice**: a finding that never blocks on its own; the agent reads it with `Advice: ` before its message (08, 11).
- **Advice ledger**: the advice findings shown in the current turn, by rule and text, so each is shown once (08, 09).
- **After-edit run**: a run of trigger `after-edit`, which a PostToolUse hook starts on the files a tool call changed
  (08, 09).
- **Agent**: the Claude Code model working in the session, and any subagent it starts.
- **Agent text**: any text Forge gives the agent: findings, capabilities, deny and ask reasons, Stop reasons (11).
- **Apply**: `forge apply`: plan the level and write the difference between the desired state and the disk (10).
- **Archive**: one platform's `claude-forge` binary in a release, `claude-forge-<version>-<triple>.tar.gz` (12).
- **Area**: where an after-edit run's files are: `repo`, `outside` (outside the repository) or `scratch` (08).
- **Artifact**: one thing apply puts in place: a file, a settings entry, a marked block, an include line, a runtime
  directory (10).
- **Artifact change**: one difference between the desired state and the actual state for one artifact; chapter 10
  calls it a change (10).
- **Ask**: a guard answer of `ask`, carrying the rule id, the concern and the rule's `review` question (09).
- **Ask route**: where an ask goes: the person, the reviewer, or settled by an earlier verdict (09).
- **Atom**: a leaf of a condition that tests one thing about a unit, the plan or the machine (`files`, `dep`, …) (03).
- **Attended**: said of a session in which a person can answer an ask (09).
- **Attribution**: the decision of whether a candidate belongs to the change being judged, giving its origin (08).
- **Audience**: who an artifact is for: shared (committed, in the shared record) or machine (this clone only) (10).
- **Audit**: the tool-config audit: a check, at apply, status and explain, that the project's config of a tool reports
  a rule's expected code as an error; its audit statuses are `satisfied`, `unsatisfied`, `skipped`, `unavailable` (06).
- **Available**: said of a capability whose needed tools resolve on this machine without provisioning (05).
- **Base**: what a change is compared with: the turn snapshot, HEAD, a merge base, the branch start, or none (08).
- **Base copy**: a changed file's content in the base (08).
- **Base tree copy**: a copy of the repository with the change undone, on which a run reruns an action to see what was
  already there (08).
- **Base-relative enforcement**: one whose findings exist only against a base: a ratchet mode, a `keys` comparison,
  a `files` `pair` or `immutable` (04).
- **Behaviour policy**: a policy that counts the session's tool calls per agent and decides a call when a count is
  reached, then stays quiet for a time (04).
- **Budget**: a limit on time, count or size that a run (08.6) or a session (chapter 09, Budgets) keeps to; past it,
  Forge stops and leaves a note.
- **Bundled pack**: a pack of Forge's own `packs/` directory, built into the binary (02).
- **Cache root**: the per-user directory of re-downloadable files: Forge releases and tools (12).
- **Call matcher**: what a behaviour policy counts or decides: `tool: <name>` or `command: <matcher>`, optionally
  with `files` (04).
- **Candidate**: a finding before the run settles its disposition (08).
- **Candidate capability**: an active capability not yet given in this session (05).
- **Cap**: the most findings one rule run reports (08).
- **Capability log**: the per-repository log of the selector's decisions and the agent's loads (05).
- **Capability name**: a capability id's last segment when no other active capability has it, else the whole id (05).
- **Capability selector**: the port, with its configured implementation, that answers at a trigger how far each
  statement of each candidate capability holds for the task (05).
- **Catalogue**: a pack's list of what the project holds of one kind, read from its files, for the agent (05).
- **Catalog**: the set of every loaded pack and item, after validation (02).
- **Change set**: the artifact changes, the drift and the resulting record, computed by one diff of a desired state
  against the actual state and the record (10).
- **Child pack**: a pack directory directly inside another pack's directory, active only where its parent is (02).
- **Code**: a diagnostic identifier a tool reports (`S307`) (06).
- **Code entry**: one element of `pack.yaml`'s `code:` list: a code kind and a name, binding a pack extension (02).
- **Code kind**: the role a pack extension plays, from a closed list (`check`, `lock-reader`, `setup-action`, …) (02).
- **Code options**: the options a `tool` enforcement gives a code it switches on (`options`), written beside the
  code's level (04).
- **Code reference**: a field of an item that names a code entry by kind and name (02).
- **Command guard**: a policy entry that decides a parsed Bash command line, by command matchers and/or a decider (04).
- **Command model**: what the guard knows of one command's options, subcommands and what each does,
  `commands/<cmd>.yaml` (06 format, 04 reading).
- **Command position**: a place in a simple command where a command runs, as the command models say (04).
- **Commit check**: `forge check --changed`, a run of trigger `commit`, run by git's pre-commit hook or a hook
  manager's block (08, 10).
- **Composes**: pack `b` composes pack `a` when `a` is in `b`'s parent chain or `b`'s own `when` names `a` (02).
- **Condition**: the one `when:` expression, a tree of `all`, `any` and `not` over atoms, evaluated with a reason (03).
- **Config location**: a place where the project configures a tool: a file of its own, or a table or section of a
  shared file (06).
- **Config root**: the per-user directory of files the person edits, `$XDG_CONFIG_HOME/forge` or
  `~/.config/forge`; Forge never writes there (12).
- **Consent**: the person's yes to a change in a file others also write: at the terminal, `--yes`, or (a block)
  `--pre-commit` (10).
- **Coverage**: what a run judges: a change against a base, or the whole project (08).
- **Data name**: the stem of a `data/<name>.yaml`, a map merged by key across loaded packs and read through its
  consumer's schema by code entries, rule enforcements, tools and the engine (02).
- **Data table**: a data name a `grep` enforcement reads as records: a map of record key → fields (04).
- **Decidable item**: an item a decision applies to: a rule, policy, capability or setup (07).
- **Decider**: an engine predicate a command guard names (`decider:`) over the parsed command line, the command
  models and project facts (04).
- **Deciding entry**: the `decisions` entry that decides an item: its own id's, else its nearest enclosing pack's (07).
- **Defaults line**: the line opening the first norms file without frontmatter, telling the agent explicit requests
  win (05).
- **Deferral rule**: when the user level is applied, it answers every duty and the project level gives no opinion on
  them (09).
- **Delivery**: how a selected capability reaches the agent: `inject` or `on-demand` (05).
- **Dependency**: a package a unit's manifest declares, with its version resolved from a lock, else the lowest the
  declaration allows (03).
- **Dependency source**: an `ecosystem.yaml` entry saying which manifest keys declare dependencies (03).
- **Desired state**: the artifacts a level wants, from the plan, the decisions and this machine's facts; the **empty
  desired state** wants none (10).
- **Dialect**: how Forge reads and edits one config format structurally: `toml`, `json`, `yaml`, `eslint-flat` (06).
- **Digest**: what the capability selector reads about the task: the request, the agent's last answer, its recent
  calls (05).
- **Disclosure**: the text that says what the capability selector is sent; consent is given to one disclosure (05).
- **Disposition**: what a candidate becomes in a run: blocks, advice, accepted, out of scope, not the change's,
  already said, beyond the cap (08).
- **Downloads**: whether an invocation may download: `allowed` or `forbidden`, fixed once per invocation by the trigger
  it runs under (06, 08).
- **Drift**: a difference between the actual state and the record for a recorded artifact or a claimed path (10).
- **Duty**: a concern exactly one level answers in a session: the internals refusal, the command-line refusal, ask
  review, the reviewer lifecycle (09).
- **Ecosystem**: a package world (`pypi`, `npm`) with its naming, manifests, locks and environment, declared in an
  `ecosystem.yaml` (03).
- **Effective patterns**: a file role's patterns after its tool-config parts, its part roles and `forge.yaml` (03).
- **Enforcement**: one way a rule is checked (`ast-grep`, `grep`, `tool`, `keys`, `files`, `run`); a rule lists its
  enforcements under `enforce:` (04).
- **Engine**: Forge's code, as opposed to the packs it reads.
- **Engine data**: the data names the engine reads itself: `locks`, `config-formats`, `hook-managers`
  and `test-blocks` (03).
- **Engine function**: an action Forge itself provides, generic over pack data, from a closed list (`lock-sync`,
  `lock-updated`, `test-edits`) (04).
- **Entry** (of a catalogue): one match of a catalogue's entry rule, named by its name metavariable (05).
- **Evaluation time**: when a condition is judged: plan time (while planning) or run time (each time a run judges a
  change) (03).
- **Exit code**: the status a command ends with: 0, 1, 2 or 141 (11).
- **Exposed**: said of a pinned tool whose PATH directory a session puts on the agent's `PATH` (06).
- **Fact**: a named value per unit, declared in an `ecosystem.yaml` and set by signals; a repo fact or a machine
  fact (03).
- **File kind**: one of the closed list of files a pack may hold (02).
- **File role**: a named set of repository files (`python-tests`), defined by a role file and changed by tool configs
  and `forge.yaml` (03).
- **Files mapping**: a `run` enforcement's `files_via`: its files mapped through an entry of the `related` data, or
  left to the tool to find (`tool`) (04).
- **Finding**: a problem in the agent's change that it can fix, with a rule, a severity, a location and a message,
  read as `path:line message` (08, 11).
- **Fingerprint**: a sha256 of Forge's version and a server's full configuration; a running server with another is
  stale (06).
- **Fix**: an action a rule declares that repairs what it reports; runs apply it as their run policy allows (04).
- **Forge's layer**: `.forge/tools/<file>`, Forge's owned tool configuration of the settings the project's rules
  need (06).
- **Full report**: `forge check --all`, a run of trigger `full-report`: every active rule on every project file (08).
- **Gate**: one of the two tests a capability passes to reach the agent: active, relevant (05).
- **Given**: said of a capability whose text or line has reached the agent in this session (05).
- **Guard**: Forge's PreToolUse decision on a tool call, by the active policies (04, 09).
- **Guard answer**: what the guard decides about a tool call: no opinion, allow, deny or ask (09).
- **Held findings**: an after-edit run's findings, kept until the end of its call's tool batch (09).
- **Hidden directory**: a directory whose name starts with `.` (03).
- **Hook entry**: one command Forge registers for one Claude Code event and matcher at one level (09).
- **Hook event**: the name `forge hook` is called with (`session-start`, `pre-tool`, `stop`, …), one per Claude Code
  hook call it answers (09).
- **Hook scope**: what a hook process knows about where it runs: its level, project, plans and duties (09).
- **Hook wrapper**: the POSIX `sh -c` command of each hook entry, which runs `claude-forge hook` only when Forge is
  installed (10).
- **In effect here**: said of an enforcement of an active rule that applies in a unit (04).
- **Include line**: the one line or key of a project's tool config that includes Forge's layer; proposed as the
  include setup, then owned by Forge and taken out by `forge remove` (05, 06, 10).
- **Include setup**: the setup that adds a tool's include line, id `<pack of the tool>/tools/<tool>` (05).
- **Inject**: the delivery of a capability as its text, added to the agent's context at the trigger (05).
- **Install method**: how Forge was installed, read from the place of its executable: npm, PyPI, `cargo install`,
  `install.sh` or unknown (12).
- **Install state**: the state of one pin in the tool cache: absent, incomplete, installed or failed (06).
- **Installer**: a pinned tool that installs one ecosystem's packages into a tool directory, on a pinned runtime (06).
- **Invocation**: one process run of a resolved tool, through the one runner (06).
- **Item**: one definition in a pack: a rule, policy, capability, setup, role, tool, command model, norm, data key or
  code entry (02).
- **Item id**: `<pack id>/<file stem>` for rules, policies, capabilities and setups; the file stem for roles, tools
  and command models (02).
- **Kind**: a type of thing a pack provides: rule, policy, norm, capability, setup, role, tool, command model,
  ecosystem data, data (01).
- **Language**: a named set of source files with a grammar and a type-serving tool, declared in an `ecosystem.yaml`
  (03).
- **Launch candidate**: one place a server's program, or a file it needs, is looked for; the first there is is used
  (06).
- **Launcher (of a tool)**: the script on the agent's `PATH`, named as a tool's executable, that runs the agent's own
  call of the tool as Forge's rules run it (06.102).
- **Layering**: how Forge's settings reach a tool: `include` or `owned-keys` (06).
- **Level**: `project` (one repository) or `user` (the person's Claude Code configuration): where a pack applies, which
  hook entries answer, and where apply writes (02, 09, 10).
- **Load issue**: a problem found while loading packs, with its file, a JSON pointer and a message; it stops the
  command (02).
- **Location**: where a candidate is: a file (with a line or whole), several files, or nowhere (08).
- **Lock**: `forge.lock` (project) or `forge-user.lock` (user), the file of the shared record (10).
- **Relayed client**: an LSP client (an MCP server's language support) that `forge serve lsp` relays to a language server the type service runs, the one Forge's own checks ask (06).
- **Machine copy**: a tool executable found outside the repository; never the project's own (06).
- **Machine fact**: a fact one of whose signals uses a run atom or names a machine fact; its value is this machine's
  (03).
- **Machine record**: `<state>/<repo-id>/record.toml`, the record of a project's machine-audience artifacts (10).
- **Marked block**: Forge's block in a hook manager's file, between its begin and end markers (10).
- **Mode**: how a pattern enforcement counts: `forbid`, or a ratchet mode `no-increase` / `no-decrease` (04).
- **MSRV**: the minimum supported Rust version Forge builds with, workspace-wide: 1.90 (12).
- **Norm**: text every session reads while its pack is active: what is true here, never what is checked (05).
- **Norm holds**: said of a norm whose pack is active in a unit and whose `when` holds there (05).
- **Norm update**: text a session gives once when the norms it was given no longer match the plan (05).
- **Norms file**: `.claude/rules/forge-<pack>[-<unit set>].md`, one pack's norms that hold in one set of units (05).
- **Note**: a message for the person, with a kind, what it is about and a text; it never reaches the agent and never
  blocks (11).
- **Note kind**: one of `missing-tool`, `not-enforced`, `not-applicable`, `findings-left`, `machine`, `config`, `forge-failure` (11).
- **Off**: the decision that nobody is bound by an item, with its reason (07).
- **On-demand**: the delivery of a capability as one line naming `claude-forge use <name>` (05).
- **Open setup**: a setup proposed in a unit and not yet accepted or declined (05).
- **Operation**: a named action of a tool (`lint`, `format-check`), declared once and mapped to each range's
  arguments; an **operation call** is `{tool, op, args}` (06).
- **Origin**: why a candidate is the change's: in a changed file, caused elsewhere, self-attributed, unlocated, or
  the whole project (08).
- **Output**: anything Forge says, typed by its reader: a finding, a capability, a catalogue or a note (11).
- **Outside mirror**: the session's copies of files the agent writes outside the repository, the base they are judged
  against (09).
- **Override**: a project item with the id of a bundled or project-pack item, which takes its place whole (02).
- **Owner**: the pack an item belongs to, or the project for a project-owned item (02).
- **Ownership**: what Forge may do to an artifact: owned, entry, block, included, runtime; or a path it never
  records: setup-written, input, audited, untouched (10).
- **Pack**: a directory holding a `pack.yaml`, a named bundle of knowledge about one technology (02).
- **Pack extension**: a function compiled into Forge that a bundled pack binds in its `code:` list (02).
- **Pack id**: a pack's path below `packs/` or `.forge/packs/` (`python/django`) (02).
- **Pack selection**: `forge.yaml`'s `packs.add` and `packs.remove` (07).
- **Pack settings**: a pack's section of `forge.yaml`'s `settings`, keyed by pack id, in the pack's Shape (07).
- **Parent chain**: a pack's parent, that parent's parent, and so on to its root pack (02).
- **Parent pack**: the pack whose directory directly holds a child pack (02).
- **PATH directory**: `<cache>/path/<tool>/`, the links to a pinned tool's executables (06, 12).
- **Permission**: a Claude Code permission rule (`Tool(specifier)`) with a policy decision, enforced through Claude
  Code's settings or Forge's hook (04).
- **Permission policy**: a policy of `permissions` entries, written to Claude Code's settings or decided by Forge's hook
  when the reason must reach the agent (04).
- **Person**: whoever runs Forge's commands and reads its notes; the owner of the session.
- **Person text**: what a command prints for the person: its report on stdout, its `forge: ` lines on stderr (11).
- **Personal**: the decision that leaves an item to each person; it binds only those who take it (07).
- **Personal file**: `.forge/personal/forge.yaml`, the person's own decisions, never committed (07).
- **Personal layer**: `.forge/personal/tools/[<dir>/]<file>`, the tool configuration of the rules this person takes
  (06).
- **Phase**: when a `run` enforcement runs, in order: format, lint, codegen, typecheck, migration, test (08).
- **Pin**: the one release of a tool, or of Forge, that Forge supplies, with its checksum (06, 12).
- **Pinned version**: the Forge version a repository's lock names, which the version launcher runs (12).
- **Plan**: the compiled result of activation and decisions: what each unit enforces, writes and gives (01).
- **Plan atom** / **run atom**: an atom judged from the repository and the plan / one that reads the machine and is
  judged only at run time (03).
- **Platform**: an operating system and processor pair Forge publishes a binary for (12).
- **Policy**: a file `policies/<name>.yaml`: permissions, command guards, sandbox entries or a behaviour; a rule to
  the person (04).
- **Policy decision**: `deny` or `ask`, what a policy entry decides about a call; deny wins over ask over allow (04).
- **Presence check**: a `keys` assert with `present: required` or `present: forbidden` in place of an operation
  (04).
- **Project**: the decision that an item binds everyone on the repository (07).
- **Project facts**: what Forge reads from the repository, and, marked as such, from the machine, to decide what
  applies where (03).
- **Project layer**: the repository's `.forge/` directories that hold project items outside any pack (02).
- **Project of a call**: the nearest directory, from the call's working directory up to the git root, holding
  `forge.lock`, else `forge.yaml` (09).
- **Project pack**: a pack under the repository's `.forge/packs/` (02).
- **Project root**: of a unit, the unit whose workspace declaration names it, or the unit itself (03).
- **Project rule**: a rule file in `.forge/rules/`; likewise project policy, capability, setup (02).
- **Provenance**: where a resolved tool's executable came from: `repo`, `environment`, `launcher`, `machine`, `pin`,
  `pin-on-path` (06).
- **Provisioning**: Forge downloading and installing a pin into its tool cache (06).
- **Ratchet**: a pattern mode, or a `keys` comparison, that judges the change's count or value against its base's (04).
- **Reader**: a tool's declaration that turns an operation's output into candidates (06).
- **Reason tree**: the record of a condition's evaluation: each node's truth and what each atom observed (03).
- **Record**: what the last apply put in place: the shared record (the lock) and the machine record (10).
- **Refusal**: the typed reason an operation call cannot run: `unavailable`, `cannot`, `code-too-new` (06).
- **Release**: one published Forge version: archives, `install.sh`, `SHA256SUMS`, wheels, npm packages (12).
- **Relevant**: said of a capability one of whose statements the selector holds at or above its threshold (05).
- **Rename**: an entry of a tool's `renamed`: the release that gave a code another name, its old name and its new one (06).
- **Replacement**: an item's `replaces:` list, making each named item of its kind inactive where the replacing item's
  pack is active (02).
- **Repo fact**: a fact none of whose signals uses a run atom or names a machine fact (03).
- **Repo id**: the first 16 hex digits of the sha256 of a repository root's physical path (12).
- **Report**: the one model of a level's state that `forge status`, `forge explain` and `forge diff` render (11).
- **Repository files**: the files git lists as tracked, plus untracked files git does not ignore (03).
- **Request**: the text a capability trigger takes from its hook input as what the task is now (05).
- **Resolution**: which executable runs a tool in a unit: a resolved tool (with provenance and version) or an
  unavailable reason, once per tool per unit per run (06).
- **Response**: what a hook process answers: no opinion, allow, deny, ask, rewrite, context, block, verdict, wake or
  message (09).
- **Review**: one ask waiting for or under review by the reviewer: waiting, running, closing (09).
- **Reviewer**: Forge's subagent (`quality-reviewer`) that answers an ask for an unattended session (09).
- **Role change**: an entry of `forge.yaml`'s `roles` that adds to or sets a file role's patterns (07).
- **Role marker**: a `true` field of a role file from a closed list (`vendored`, `excluded`, `prose`, …), the only
  way the engine relies on a role (03).
- **Root pack**: a pack whose id has one segment (02).
- **Root unit**: the unit of the repository's root (03).
- **Round**: one plan, change set and write within one apply; at most three (10).
- **Rule**: a file `rules/<name>.yaml`: a convention the project holds, decided only by deterministic facts, with its
  enforcements, tests and optionally a fix; policies are rules too (04).
- **Rule run**: what became of one enforcement or fix of one rule in one unit in one run: not due, not applicable,
  skipped, or ran (08).
- **Rule state directory**: `<state>/<repo-id>/rules/<rule id>/`, kept across runs, `{state_dir}` to the rule's
  shell actions (04, 12).
- **Run**: one judgement of a coverage by the plan's rules, from one trigger, ending in a run result (08).
- **`run` enforcement**: an enforcement that runs an action in a phase (04).
- **Run policy**: everything a run may do, fixed by its trigger in one table (08.6) (08).
- **Run report**: the output of one `forge check`: its run status, findings, notes and what ran (11).
- **Run result**: a run's run status, findings, notes and rule runs (08).
- **Run scratch directory**: `<state>/<repo-id>/runs/<run-id>/`, a run's own directory (`{tmp}`, its tool
  resolutions), removed when the run ends (08).
- **Run status**: `pass`, `fail`, `advice-only` or `not-run` (08).
- **Runtime**: the pinned interpreter an installer runs on (06).
- **Sandbox entry**: a key and value a sandbox policy writes under Claude Code's `sandbox` settings (04).
- **Sandbox policy**: a policy of sandbox entries, written to Claude Code's sandbox settings (04).
- **Scope**: the files a rule judges: its language, file globs and roles, and whether it judges scratch files (04).
- **Scratch file**: a file the agent writes in the session's temporary directories, judged only by rules with
  `scope.scratch` (04, 09).
- **Search path**: Forge's exposed PATH directories, then the `PATH` Forge read at startup (06).
- **Section**: one named part of the report, rendered under the same name as text and as JSON (11).
- **Selected**: said of a capability the capability selector chose at the current trigger (05).
- **Selector call**: one call to the capability selector's service (05).
- **Selector configuration**: the machine's settings of the capability selector: protocol, endpoint, model, key
  variable, timeout; `<config>/selector.yaml` (05, 12).
- **Self update**: `forge self update`, replacing the installed binary with a release (12).
- **Server**: a long-lived process that runs a tool for Forge or Claude Code, of a server kind `types`, `lsp` or
  `mcp`, started by `forge serve` (06).
- **Served operation**: a tool operation a running server answers instead of its command line, its diagnostics
  read as the command line's output is (06.155).
- **Session**: Forge inside one Claude Code session: hook events, turns, the guard, the reviewer and budgets (09).
- **Session plan**: the plan the hooks decide with, rebuilt when one of its inputs changes (09).
- **Session store**: everything Forge keeps about one session, under the state root (09).
- **Settings entry**: one value Forge adds to a Claude Code settings file and records (10).
- **Setup**: a directory `setups/<name>/` of a pack: a change Forge proposes to the project's own files; once
  accepted the files are the project's, except the include line (05).
- **Setup action**: one step of a setup: a structural edit, a development dependency added, a file from a template,
  a tool operation, a file deleted, or a pack extension's action (05).
- **Setup stage**: the part of `forge apply`, at project level, where open setups are proposed (05).
- **Setup template**: a file beside `setup.yaml` that a setup action creates where no file exists (05).
- **Severity**: of a finding, `error` (blocks) or `advice`; of a rule, also `advice-in-turn` (04, 08).
- **Shape**: the JSON Schema subset in which a pack declares its settings (02).
- **Signal**: a ranked way to set a fact to a value in a unit when its condition holds (03).
- **Simple command**: one command a parsed command line runs, with its assignments, words, redirections and input
  (04).
- **Site**: a place a condition is written, which fixes its evaluation time and the atoms it may use (03).
- **Skip status**: exit status 77 of a shell action: the enforcement is skipped for the run, its stdout's first line
  the note's reason (04).
- **Stand-in**: a pattern enforcement used only where its rule's `tool` enforcement is not in effect (04).
- **State root**: the per-user directory of per-repository and per-session state (12).
- **Statement**: one sentence of a capability's `relevant` list, judged by the selector against a threshold (05).
- **Step**: a group of rule runs that ends together: ratchets, patterns, then one per phase (08).
- **Stop record**: the turn's count of blocked stops and, per tree hash, the last outcome at Stop (09).
- **Stuck change**: an artifact change to an artifact with drift of kind modified, not Forge's or block modified (10).
- **Substitute**: a tool that stands in for another in a unit where its condition holds (OpenTofu for Terraform) (06).
- **Summary line**: a line of tool output about the whole run; never a finding (06).
- **Supervision**: the one lifecycle every server follows, with one table of numbers (06).
- **Taken**: said of a `personal` item this person's personal file names (07).
- **Test case**: one input of an item's `tests`: `match` / `no_match`, for rules and policies (04).
- **Test-edit ask**: the ask the guard gives, where a rule runs the engine function `test-edits`, before an edit removes
  or changes a test that existed when the turn opened (09).
- **Threshold**: the value from 0 to 1 at or above which a statement holds; 0.7 by default (05).
- **Tool**: an external program Forge finds or supplies, drives through versioned operations, reads output from,
  audits the configuration of and may run as a server; one file `tools/<tool>.yaml` (06).
- **Tool cache**: the part of the cache root holding Forge releases and tool pins; `FORGE_TOOL_CACHE` adds a read-only
  one (06, 12).
- **Tool config**: a tool's configuration: the project's own, Forge's layer, and a person's personal layer (06).
- **Tool kind**: the class a hook gives each tool call: shell, read, edit, server-other, agent, handback, message,
  other (09).
- **Environment**: where a unit's package manager installed its packages and tools, found as that manager finds it (`environment` of an ecosystem and of a manager in `ecosystem.yaml`) (03).
- **Tool source**: the ordered list of where a tool's executable comes from: `project`, `pinned`, `path` (06).
- **Tool table**: the resolutions of one run (06).
- **Tree hash**: a hash of HEAD and the content of every uncommitted path, ignored files aside (09).
- **Trigger**: an event at which Forge acts: a run trigger (`after-edit`, `turn-end`, `commit`, `pull-request`,
  `full-report`; 08) or a capability trigger (`prompt`, `task-started`, `plan-approved`, …; 05).
- **Truth**: a condition's result: `true`, `false` or `unknown` (03).
- **Turn**: the work from a person's prompt to the stop Forge lets through: none, open or ended (09).
- **Turn request**: the person's prompts of the turn, in order (09).
- **Turn snapshot**: the working tree when the turn opened (HEAD, uncommitted paths, their copies), the base of the
  turn's change (09).
- **Type service**: the per-unit server that answers code questions for enforcements and settles operations (06).
- **Umbrella role**: a role that other roles declare themselves `part_of` (03).
- **Unavailable**: a typed reason a tool cannot run in a unit, each with its own note (06).
- **Undecided**: an active item with no deciding entry: it binds as `project` and `forge status` lists it (07).
- **Unit**: the repository root or one workspace package; conditions and facts are judged per unit (03).
- **Usage error**: a tool's refusal of its own command line; never a finding (06).
- **Vendored directory**: a directory inside which a path matches a role marked `vendored` (03).
- **Verdict**: the reviewer's answer to an ask: allow or deny, with a reason (09).
- **Version launcher**: the step before every command that runs the Forge version the repository's lock pins (12).
- **Version range**: a span of releases `[from, to)` driven the same way; **covered** releases are those from the
  oldest `from`; **verified** is the newest release proven (06).
- **Warning**: a content lint or a missing test; it never stops a command (02).
- **`when`**: the field holding a kind's condition (03).
- **Workspace package**: a unit other than the root, named by a workspace declaration or a project of its own (03).
