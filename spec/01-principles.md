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
| **Setup** | A change Forge proposes to the project's own files; once accepted, the files are the project's. |
| **Tool** | An external program Forge finds or supplies, drives through versioned operations, reads output from, audits the configuration of, and may run as a server. |
| **Project facts** | What Forge reads from the repository, and, marked as such, from the machine, to decide what applies where. |
| **Decision** | Who a rule, capability or setup binds: `project`, `personal` or `off` with a reason; `accept` sets one finding aside. |
| **Change** | What a run judges: an edit, a turn, a staged commit, a branch, or the whole project, against its base. |
| **Output** | What Forge says, typed by its reader: a finding or a capability for the agent, a note for the person. |
| **Session** | Forge inside one Claude Code session: hook events, turns, the guard, the reviewer and budgets. |

## Behaviours

### Readers and outputs

- **01.1** Every output has exactly one reader: a finding (the agent, about its change), a capability (the agent,
  before it works) or a note (the person). No output is shown to both.
- **01.2** A note never reaches the agent: no hook response, deny or ask reason, Stop reason or capability holds a
  note's text.
- **01.3** A finding never carries a rule id; the agent reads `path:line message` (chapter 11).
- **01.4** Forge's own failures never block: a failure of Forge itself (a service that did not start, a pack
  extension that broke, a budget spent, an unreadable record) is a note; it never fails a run, denies a command or
  blocks Stop.
- **01.5** A hook that cannot do its work exits 0 and prints nothing.
- **01.6** Success is silent: when a hook has nothing to report, the agent receives nothing.

### Rules are decided by deterministic facts

- **01.7** Whether a rule applies, and what it finds, depends only on the repository's content, the change, the
  decisions in `forge.yaml` and the personal file, and the releases of the tools it runs. The same inputs give the
  same findings on every machine.
- **01.8** No model, network answer or session history decides whether a rule applies. A behaviour policy counts
  the session's own recorded tool calls, which are facts of the session (chapter 04).
- **01.9** A fact read from the machine (not from committed files) is marked as a machine fact; a rule's activation
  never depends on a machine fact, and a run that uses one says so in its notes.
- **01.10** Enforcements match structure, never prose: code structure, parsed commands or scoped configuration
  files. A word in a comment, a commit message, a heredoc body or a quoted argument never triggers a rule.

### Capabilities never enforce

- **01.11** A capability never produces a finding, never denies or asks, never blocks Stop and never grants a
  permission. Whatever must hold is a rule; whatever is allowed is a policy.
- **01.12** The capability selector is the only place a model takes part, and it decides only which active,
  available capabilities reach the agent at a trigger.
- **01.13** A failure of the capability selector selects nothing for that trigger and never delays or blocks the
  agent beyond the selection budget.

### Forge is the engine; packs hold the knowledge

- **01.14** The engine names kinds, never things: no tool, language, framework, package manager, file role,
  command or behaviour is named in engine code. Everything about a technology is pack data.
- **01.15** A bundled pack and a project pack are loaded, validated and planned by the same loader, with the same
  schemas.
- **01.16** Two powers are bundled-only: pack extensions (code ships inside the binary) and tool downloads (a
  project pack's tool cannot declare a `provision` section).
- **01.17** A pack's identity is its path: pack id `python/django`, rule id `python/django/no-raw-sql`, tool id the
  file stem. No file repeats its id in a field.
- **01.18** Rules are data: one YAML file per rule, with tests that are its examples; adding a rule is adding a file.
- **01.19** A rule that runs a tool's configured checks holds one tool configuration (`<lang>/<package>/<tool>`);
  codes are grouped in one rule only when they are switched on together.

### Ownership

- **01.20** Forge writes the project's files only through an include line it owns or a setup the person accepts.
- **01.21** Every other file Forge writes is its own: the files it owns whole (the lock, norms files, its tool
  configuration files), the entries it appends to Claude Code settings, and its marked block in a hook manager's
  file. `forge remove` takes out exactly these and nothing else (chapter 10).
- **01.22** A value the project set is never changed by Forge, in a setup or anywhere else.
- **01.23** Forge follows the project's own choices: its package manager, its tool configurations and its tool
  releases are project facts, read and audited, never replaced.

### Internals stay internal

- **01.24** The repository holds only what people review: `forge.yaml`, `forge.lock`, `.forge/` (project packs and
  rules, Forge's tool configuration files, the git-ignored personal directory), Forge's entries in Claude Code
  settings and `.mcp.json`, the norms files, and accepted setups' changes. Forge's code, bundled packs, tool
  binaries and runtime state live in the binary and the per-user cache and state roots (chapter 12).
- **01.25** No agent-facing text names Forge's internals: its files (`.forge`, `forge.yaml`, `forge.lock`), its
  commands, its variables (`FORGE_*`), its cache or state paths, or `accept`. The one exception is the command
  `claude-forge use <name>` (chapter 05).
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
  Downloads happen only where a person waits (`forge apply`, `forge check`, Stop) or in a detached process started
  at session start (chapters 06, 12).

## Concept model

```
 Wire (YAML, private) ─► Catalog ─► ProjectFacts ─► Activation ─► Plan ─► Run ─► Disposition ─► Output
                         (validated,  (units, repo   (where each   (compiled  (Trigger→     (what each      finding (agent)
                          interned     files, roles,  pack applies  rules &    RunPolicy;    candidate       note (person)
                          ids, typed   facts by       and why)      policies,  RuleRun per   becomes, in     capability (agent)
                          code refs)   EvalTime)                    decisions) rule)         one order)
                                                                        │
 World (ports, built once in forge-cli): Proc · Git · Http · Fs · Env (read once) · Clock · Home
 Tools: ToolSpec ─► ToolResolver ─► ToolTable (ResolvedTool with provenance | Unavailable)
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
| Pack manifest, norms, code bindings | `pack.yaml` | 02, 05 |
| Rule | `rules/<name>.yaml` | 04 |
| Policy (permission, command guard, sandbox, behaviour) | `policies/<name>.yaml` | 04 |
| Capability | `capabilities/<name>.yaml` | 05 |
| Setup | `setups/<name>/setup.yaml` and templates | 05 |
| File role | `roles/<name>.yaml` | 03 |
| Tool | `tools/<tool>.yaml` | 06 |
| Command model | `commands/<cmd>.yaml` | 04 |
| Ecosystem data (ecosystems, facts, signals, languages, locks) | `ecosystem.yaml` | 03 |
| Data for pack extensions | `data/<name>.yaml` | 02 |

## Glossary

Each term once, one line, in the specification's vocabulary. The chapter that specifies it is in parentheses.

- **Accept**: a `forge.yaml` entry that sets aside the findings of one rule matching a file glob, a text, or both,
  with a reason (07).
- **Activation**: the decision, per unit, of whether a pack is active there and why (03).
- **Actor**: who made a tool call: the main agent, a subagent, or the reviewer (09).
- **Advice**: a finding that never blocks on its own; the agent reads it with `Advice: ` before its message (08, 11).
- **After-edit run**: the run a PostToolUse hook starts on the files a tool call changed (08, 09).
- **Agent**: the Claude Code model working in the session, and any subagent it starts.
- **Agent text**: any text Forge gives the agent: findings, capabilities, deny and ask reasons, Stop reasons (11).
- **Apply**: `forge apply`: plan the level and write the difference between the desired state and the disk (10).
- **Archive**: one platform's `claude-forge` binary in a release, `claude-forge-<version>-<triple>.tar.gz` (12).
- **Artifact**: one thing apply puts in place: a file, a settings entry, a block, an include line (10).
- **Ask route**: where an ask goes: the person, the reviewer, or settled by Forge (09).
- **Atom**: one test inside a condition (`files`, `dep`, `facts`, `packs`, …) (03).
- **Attended**: said of a session where a person answers asks (09).
- **Attribution**: the decision of whether a candidate finding belongs to the change being judged (08).
- **Audience**: who a change is for: shared (committed, recorded in the lock) or machine (this clone only) (10).
- **Audit**: running a tool on a rule's tests with the project's configuration, to learn whether that configuration
  enforces the rule (06).
- **Available**: said of a capability whose needed tools are present on this machine (05).
- **Base**: the state a change is compared with: a commit, a merge base, or the turn snapshot (08).
- **Behaviour policy**: a policy decided by counting the session's recorded tool calls (04).
- **Budget**: the time a hook or run may spend before it stops and leaves a note (08, 09).
- **Bundled pack**: a pack shipped inside the Forge binary (02).
- **Cache root**: the per-user directory of re-downloadable files: Forge releases, tools, parsed packs (12).
- **Candidate**: a finding before its disposition is settled (08).
- **Capability log**: the per-repository log of the selector's decisions and the agent's loads (05).
- **Capability name**: a capability's id's last segment when unique among the active ones, else its whole id (05).
- **Capability selector**: the configured service that answers, at a trigger, which candidate capabilities the
  task needs (05).
- **Catalog**: the validated, resolved set of every loaded pack and its kinds (02).
- **Change set**: the list of changes apply, remove or diff computes, each with its ownership (10).
- **Child pack**: a pack nested under another (`packs/a/b/`), active only where its parent is (02).
- **Code binding**: an entry of `pack.yaml`'s `code:` list that binds a pack extension by typed reference (02).
- **Code entry**: one element of `pack.yaml`'s `code:` list: a code kind and a name, binding a pack extension (02).
- **Code kind**: the role a pack extension plays, from a closed list (`check`, `lock-reader`, `setup-action`, …) (02).
- **Command guard**: a policy that decides a parsed Bash command before it runs: allow, ask or deny, with a reason
  (04).
- **Command model**: what the guard knows of one command's subcommands and options, `commands/<cmd>.yaml` (04).
- **Commit check**: `forge check --changed`, run by git's pre-commit hook or a hook manager's block (08, 10).
- **Composes**: pack `b` composes pack `a` when `a` is in `b`'s parent chain or `b`'s `when` names `a` (02).
- **Condition**: the one `when:` expression language used by every kind, evaluated with a reason (03).
- **Config location**: one place a tool reads its configuration from, in its order of precedence (06).
- **Consent**: the person's yes to a change that needs one: a shared settings file, a setup, a hook manager's file
  (10).
- **Data**: a pack's `data/<name>.yaml`, read by a pack extension through a schema the extension declares (02).
- **Decidable item**: an item a decision applies to: a rule, policy, capability or setup (07).
- **Decider**: the function a command guard policy names to decide a command, `decider:` (04).
- **Deciding entry**: the `decisions` entry that decides an item: its own id's, else its nearest enclosing pack's
  (07).
- **Delivery**: how a selected capability reaches the agent: `inject` or `on-demand` (05).
- **Dependency**: a package a unit declares, read from its dependency sources (03).
- **Desired state**: everything apply would have on disk for the current plan and decisions (10).
- **Dialect**: the structural reader and editor of one configuration format (`toml`, `json`, `yaml`, `js-module`)
  (06).
- **Digest**: what the capability selector reads about the task: the request, the agent's last answer, its recent
  actions (05).
- **Disposition**: what a candidate finding becomes in a run: blocks, advice, accepted, out of scope, already said,
  beyond the cap, or not the change's (08).
- **Drift**: a file or entry Forge wrote whose content differs from its record (10).
- **Ecosystem**: a package ecosystem as packs describe it: its manifests, locks, installed form and tool runs (03).
- **Effective patterns**: a file role's patterns after tool configs, part roles and `forge.yaml` are applied (03).
- **Enforcement**: one way a rule is checked; a rule lists its enforcements under `enforce:` (04).
- **Engine**: Forge's code, as opposed to the packs it reads.
- **Engine function**: a generic function the engine offers to every pack's enforcements (04).
- **Engine role**: a file role the engine itself relies on, declared by packs, from a closed set (03).
- **Evaluation time**: when a condition's fact is read: plan time (at apply and activation) or run time (at each
  run) (03).
- **Exit code**: the status a command ends with: 0, 1, 2, 4 or 141 (11).
- **Fact**: a named value read from the project (repository fact) or from the machine (machine fact), per unit (03).
- **File role**: a named set of files (`@python-tests`) with default patterns that tools' configurations and
  `forge.yaml` can change (03).
- **Finding**: a problem in the agent's change that it can fix, read as `path:line message` (08, 11).
- **Fix**: an action a rule declares that brings a file back in line; after-edit runs apply it instead of reporting
  (04).
- **Forge's layer**: `.forge/tools/<file>`, Forge's tool configuration of the project rules' settings (06).
- **Full report**: `forge check --all`: every active rule on every project file, everything reported (08).
- **Gate**: one of the three conditions a capability passes to reach the agent: active, available, relevant (05).
- **Given**: said of a capability already delivered in this session; it is not given again (05).
- **Guard**: the PreToolUse decision on a tool call, made by the active policies (04, 09).
- **Hook entry**: one Claude Code settings entry that runs `claude-forge hook <event>` (09).
- **Hook event**: one Claude Code hook call, parsed once at the edge into a typed event (09).
- **Include line**: the one line or key Forge owns in a project's tool configuration that includes Forge's tool
  configuration file (06, 10).
- **Inject**: the delivery of a capability as its text, added to the agent's context at the trigger (05).
- **Install method**: how Forge was installed: `install.sh`, npm, PyPI or from source (12).
- **Item**: one definition in a pack: a rule, policy, capability, setup, role, tool, command model, norm, data key
  or code entry (02).
- **Kind**: a type of thing a pack provides: rule, policy, norm, capability, setup, role, tool, command model,
  ecosystem data, data (01).
- **Language**: the files, grammar and type service of one programming language, as packs declare it (03).
- **Level**: `project` (one repository) or `user` (the person's Claude Code configuration): where a pack applies and
  where apply writes (02, 10).
- **Load issue**: a problem found while loading packs, with its file, a JSON pointer and a message; it stops the
  command (02).
- **Lock**: `forge.lock` (project) or `forge-user.lock` (user), the file of the shared record (10).
- **Machine copy**: a tool executable found on the machine's PATH, never the project's own (06).
- **Machine record**: this machine's record of what apply wrote that is not committed: entries in
  `.claude/settings.local.json` and personal tool configuration (10, 12).
- **Marked block**: Forge's block in a hook manager's file, between its begin and end markers (10).
- **Network policy**: whether an invocation may download: allowed or cache-only, fixed once per invocation (06).
- **Norms file**: `.claude/rules/forge-<pack>.md`, the file holding one active pack's norms (05, 10).
- **Note**: a message for the person: a missing tool, something not enforced here, the machine, configuration to
  fix, or a failure of Forge; it never reaches the agent and never blocks (11).
- **Note kind**: one of `missing-tool`, `not-enforced`, `not-applicable`, `machine`, `config`, `forge-failure` (11).
- **Off**: the decision that nobody is bound by an item, with its reason (07).
- **On-demand**: the delivery of a capability as one line naming `claude-forge use <name>` instead of its text (05).
- **Open setup**: a setup that is proposed and not yet accepted or declined; `forge status` lists it (05).
- **Operation**: a named action of a tool (`lint`, `format-check`) mapped to each release's arguments (06).
- **Override**: a project item with the id of a pack item, which takes its place whole (02).
- **Ownership**: how Forge may touch an artifact: owned, entry, block, included or runtime; or a path it never
  writes (setup-written, input, audited, untouched) (10).
- **Pack cache**: the part of the cache root holding parsed packs (12).
- **Pack extension**: Rust code a bundled pack binds through its `code:` list, under the one pack-code contract (02).
- **Pack id**: a pack's path under `packs/` or `.forge/packs/` (`python/django`) (02).
- **Pack selection**: `forge.yaml`'s `packs.add` and `packs.remove` (07).
- **Pack settings**: a pack's section of `forge.yaml`'s `settings`, in the shape the pack declares (07).
- **Parent chain**: a pack's parent, that parent's parent, and so on to its root pack (02).
- **Parent pack**: the pack a child pack is nested under (02).
- **PATH directory**: `<cache>/path/<tool>/`, one tool's executables that a session may put on the agent's PATH (12).
- **Permission policy**: a policy that becomes a Claude Code permission entry, or Forge's hook when the reason must
  reach the agent (04).
- **Person**: whoever runs Forge's commands and reads its notes; the owner of the session.
- **Person text**: what a command prints for the person: its report on stdout, its `forge: ` lines on stderr (11).
- **Personal**: the decision that leaves an item to each person; it binds only those whose personal file takes it
  (07).
- **Personal file**: `.forge/personal/forge.yaml`, the person's own decisions, never committed (07).
- **Personal layer**: `.forge/personal/tools/`, the tool configuration of the rules this person takes (06).
- **Phase**: when a `run` enforcement runs, in order: format, lint, codegen, typecheck, migration, test (08).
- **Pin**: the exact release of a tool, or of Forge, that Forge supplies, with its checksum (06, 12).
- **Pinned version**: the Forge version a repository's lock names, which the version launcher runs (12).
- **Plan**: the compiled result of activation and decisions: what each unit enforces, writes and gives (04, 10).
- **Platform**: an operating system and processor pair Forge publishes a binary for (12).
- **Policy**: a rule in `policies/` that decides a tool call or a session behaviour: permission, command guard,
  sandbox or behaviour (04).
- **Project**: the decision that an item binds everyone on the repository; also the repository Forge is applied to
  (07).
- **Project layer**: the repository's `.forge/` directories that hold project items outside any pack (02).
- **Project level**: the setup of one git repository, written under its root (10).
- **Project pack**: a pack in the repository's `.forge/packs/` (02).
- **Project rule**: a rule in a project pack or in `.forge/rules/` (02).
- **Provenance**: where a resolved tool's executable came from: `repo`, `launcher`, `machine`, `pin`, `pin-on-path`
  (06).
- **Provisioning**: Forge downloading and installing a pinned tool into its cache (06).
- **Reader**: the part of a tool that turns its output into candidate findings (06).
- **Reason tree**: the explanation a condition's evaluation carries, shown by `forge status` and `forge explain` (03).
- **Record**: what the last apply wrote: the shared record (the lock) and the machine record (10).
- **Release**: one published Forge version: archives, `install.sh`, `SHA256SUMS`, wheels, npm packages (12).
- **Relevant**: said of a capability the capability selector judges the task needs (05).
- **Replaces**: a child pack's declaration that one of its rules takes the place of a rule of a pack it composes (02).
- **Repo id**: the identifier of one checkout in the state and cache roots (12).
- **Report**: the one model `forge status`, `forge explain` and `forge diff` render, as text or JSON (11).
- **Resolved tool**: the executable that runs a tool in a unit, with its provenance, or the reason it is unavailable
  (06).
- **Response**: what a hook answers: no opinion, allow, deny, ask, rewrite, context, block, verdict, wake or message
  (09).
- **Reviewer**: Forge's subagent that answers an ask when no person can (09).
- **Role change**: a `forge.yaml` entry that adds to or sets a file role's patterns (07).
- **Root pack**: a pack whose id has one segment (02).
- **Run**: one judgement of a change by the active rules, under the run policy of its trigger (08).
- **`run` enforcement**: an enforcement that runs a tool operation or a command in a phase (04).
- **Run policy**: everything a run may do, fixed by its trigger: phases, what blocks, writes, downloads, caps,
  budget (08).
- **Run report**: the result of one `forge check`: status, findings, notes, what ran (11).
- **Sandbox policy**: a policy that becomes Claude Code sandbox settings (04).
- **Scope**: the files a rule applies to: language, file roles, paths (04).
- **Scratch file**: a file the agent writes outside the project for its own use, judged only by rules that ask to be
  (08).
- **Section**: one named part of the report, rendered under the same name as text and JSON (11).
- **Selected**: said of a capability the capability selector chose for the current trigger (05).
- **Self update**: `forge self update`, replacing the installed binary with a release (12).
- **Service**: a long-lived process Forge supervises per repository: the type service, the language-server hub, a
  tool's server (06).
- **Session plan**: the plan a session's hooks decide with, rebuilt when the packaging files change (09).
- **Settings entry**: one value Forge adds to a Claude Code settings file and records (10).
- **Setup action**: one step of a setup: an edit of a file, a template, a command, or a pack extension's action (05).
- **Setup template**: a file a setup creates from its pack when it does not exist (05).
- **Severity**: `error` (blocks) or `advice` (never blocks alone) (08).
- **Signal**: a ranked condition that gives a fact its value in a unit (03).
- **State root**: the per-user directory of per-repository and per-session state (12).
- **Statement**: one sentence of a capability's `relevant` list, judged by the selector against a threshold (05).
- **Stop record**: the session's record of each tree state Stop passed, failed or advised on (09).
- **Substitute**: a tool that runs in place of another where the project uses it (OpenTofu for Terraform) (06).
- **Taken**: said of a `personal` item this person's personal file names (07).
- **Test** (of a rule or capability): an input it must or must not match (`match`, `no_match`), or a prompt that must
  or must not select it (`selected`, `not_selected`) (04, 05).
- **Tool cache**: the part of the cache root holding Forge and tool releases; `FORGE_TOOL_CACHE` adds a read-only
  one (12).
- **Tool config**: a tool's configuration: the project's own, and Forge's file of the settings the project's rules
  need (06).
- **Tool runs**: how a unit's ecosystem runs its tools (`tool_runs` in `ecosystem.yaml`) (03).
- **Tool server**: the facet of a tool that runs as a server for Claude Code or for Forge (06).
- **Tool source**: where a tool's executable comes from: the project, Forge's pin, or the PATH (`source`) (06).
- **Trigger**: an event at which Forge acts: after an edit, the end of a turn, a commit, a pull request, the full
  report (runs), or a prompt, a plan approved, a task started (capability selection) (05, 08).
- **Turn**: from a prompt to the Stop Forge lets through (09).
- **Turn snapshot**: the state of the uncommitted files at the start of a turn, the base of the turn's runs (08, 09).
- **Type service**: the per-repository service that answers type questions about code for enforcements (06).
- **Unavailable**: said of a tool that cannot run here, with a typed reason, each its own note (06).
- **Undecided**: an active item with no decision: it binds the project and `forge status` lists it (07).
- **Unit**: the repository root or one workspace package, each with its own facts (03).
- **Usage error**: a tool's refusal of its own arguments; never a finding (06).
- **User level**: the setup of one person's Claude Code configuration directory (10).
- **Verdict**: the reviewer's answer to an ask: allow or deny, with a reason (09).
- **Version launcher**: the installed binary's step that runs the Forge version the lock pins (12).
- **Warning**: a content lint or a missing test; it never stops a command (02).
- **`when`**: the field holding a kind's condition (03).
- **Workspace package**: a unit other than the root, declared by the root's workspace (03).
