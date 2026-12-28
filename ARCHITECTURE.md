# Architecture

The map of Forge's code: the pipeline every command runs, what each crate owns, and the invariants that keep the
boundaries. What Forge *does* is in [`spec/`](spec/); why it is built this way is in [`design/adr/`](design/adr/);
how to work in the repository is in [`CONTRIBUTING.md`](CONTRIBUTING.md).

## The pipeline

Forge reads **packs**, learns the **project facts** of a repository, works out which packs and items apply where,
and then applies that plan (`forge apply`), runs rules on a change (`forge check`, the hooks), or answers a hook.
Each of these is the same pipeline. Each stage is one value, built by one function in one crate; `forge-project`
assembles Catalog, ProjectFacts and Plan for every caller (a command, a hook, a pack tool), each at most once:

```
Wire ─► Catalog ─► ProjectFacts ─► Activation ─► Plan ─► Run ─► Disposition ─► Output
```

| Stage | What it is | Built in |
|---|---|---|
| Wire | The YAML of pack files, `forge.yaml` and the personal file, as serde types. Private: never leaves the crate. | `forge-packs` (`wire`) |
| Catalog | Every loaded pack and item, validated once: interned ids, the one Condition AST, typed code references. Load issues carry file and JSON pointer. | `forge-packs` |
| ProjectFacts | Units (the root and workspace packages), repository files, file roles, dependencies, facts, each with the time it may be read. | `forge-model` |
| Activation | Where each pack is active and why, as a reason tree (nested packs: a child only where its parent is). | `forge-model` |
| Plan | Compiled rules, policies, capabilities and catalogues with their decisions (`project`, `personal`, `off`) and placement per unit. | `forge-model` |
| Run | One trigger (after an edit, the end of a turn, a commit, a pull request, the full report) under its run policy: the change and its base, one rule run per rule, phases in order. | `forge-check` |
| Disposition | What each candidate finding becomes, decided in one place: blocking, advice, accepted, attributed elsewhere, dropped. | `forge-check` |
| Output | A finding (for the agent), a note (for the person), a capability (for the agent, before work) or a catalogue (for the agent, after an edit adds to it), rendered at the edge: hook JSON, the report, the terminal. | `forge-app`, `forge-cli` |

Beside the pipeline:

```
World (ports, built once in forge-cli): Env · Home · Proc · Git · Http · Clock
Tools:   Catalog + PATH + version cache + provisioning (downloads: the trigger's run policy) ─► ToolTable, one per
         Project ─► each (tool, unit) resolved once: a tool with its provenance, or unavailable
Servers: Project.runtime() ─► the one Starter (fingerprint, supervision record, backoff, one deadline) ─► a server
         handed its configuration (the type service's units in `load`, an MCP server's at its start); none reads the
         project. A check reaches the type service only through the ToolTable's served port (forge-tools `Servers`,
         implemented by forge-services' `Running`)
Session: HookEvent (parsed at the edge) ─► decide(event, scope, state, Snapshot) ─► (Response, Effects) ─► JSON at the
         edge; the Snapshot read while every question it was built from has the same answer, else built once from the
         Project's stages and saved; an answer that depends on state the event changes is the return value of one
         transition on the store item, under that item's lock; an effect is an update whose result no answer reads
         (nothing slow under a lock, no lock over the session)
Apply:   Desired (from Plan + decisions) × Actual × Record ─► ChangeSet of Change{Ownership}
         ─► its turn (the plan's files and records unchanged, else planned again) ─► Journal ─► one writer ─► Record
         ─► the journal gone (a journal found is settled first)
         remove = apply(Desired::empty);  drift = Actual vs Record
```

## Crates

A crate depends on crates of lower layers, and inside its own layer only along the edges `deny.toml` lists. `deny.toml`
holds every allowed edge (each crate's allowed dependents) and `cargo deny check` enforces them in CI.

| Layer | Crate | Owns | Boundary |
|---|---|---|---|
| 0 | `forge-core` | Ids, outputs (Finding, Note, Severity), errors, the World ports and their real implementations, utilities (globs, JSONC, strict YAML, TOML/INI, numbers, version ranges, atomic writes, hashing, shell words), the cache and state paths. | The only crate that touches the environment, processes, HTTP or the wall clock. Monotonic time (`Instant`), server sockets and the terminal are read where they are used. |
| 1 | `forge-packs` | Wire types, the loader, schema generation, validation, the Catalog. | Wire types never leave; downstream sees the Catalog. |
| 1 | `forge-launcher` | The version launcher, a library `forge-cli` calls before any command: runs the Forge version the record pins, downloading it when allowed. | Depends on `forge-core` only. |
| 2 | `forge-model` | ProjectFacts, the Condition evaluator, Activation, Decisions, the Plan; `RepoFiles`, which records every question asked of the repository's files with its answer. | Pure: facts in, plan out. |
| 2 | `forge-guard` | Bash parsing with the command models, what a call does to the files it names (`Act`), policy deciders, behaviour counting. | Pure. |
| 3 | `forge-sdk` | The contract pack code is written against: typed requests and responses, context, data access; the registry of compiled code and what is wrong with it. | The only API pack code uses. |
| 3 | `forge-ecosystems`, `forge-extensions` | Pack code. `forge-ecosystems`: the manifests and locks a pack's words cannot read, name and version rules, installed modules, environment probes, base-tree preparation, the type servers' code, the machine values sandbox policies name. `forge-extensions`: the `check` and `setup-action` extensions. | Depend on `forge-sdk` and `forge-core` only. |
| 4 | `forge-tools` | The ToolTable (the catalog, search path, version cache, provisioning, one resolution per tool and unit), invocation and an operation's outcome, readers, config dialects and layers; the served port (`served::Servers`: what a run asks of a running server). | Every external tool runs through it. |
| 4 | `forge-services` | Supervised servers: the type service (and the LSP clients it relays), MCP servers; the one Starter; `Running`, the served port's implementation. Depends on `forge-tools`. | One lifecycle for every server; a server runs with the configuration its starter hands it. |
| 4 | `forge-check` | The Run: triggers, the run policy, the repository at a turn's start (`turn`: the one model of it, which the session stores as it is, and the working tree's state), the change against a base, executors, rule runs, attribution, dispositions; a catalogue's entries (`catalogue`: the entry reader on the linked ast-grep, reach and order). Depends on `forge-tools`, never on `forge-services`. | Reaches a server only through the served port it is handed. |
| 4 | `forge-capabilities` | Triggers, gates, the capability selector as the machine configures it. | No vendor client or model pin in code. |
| 4 | `forge-apply` | Desired, Actual, Record, ChangeSet, Ownership, the journal, the one writer, the generated files. | The only writer of files Forge owns. |
| 5 | `forge-project` | The Project: its inputs (the repository and level, `forge.yaml`, the personal file, the packs) and its stages (Catalog → ProjectFacts → Plan, with the Decisions, and the ToolTable under the trigger the Project is opened with), each built at most once in one scope (`Project::with`); one error type for all of them. Its `PackHost`: the one door into pack code. Its `Runtime`: where each server lives, the one Starter, the served port the ToolTable holds. Its `Snapshot`: what the hooks read of the session plan, taken from the stages' own answers and saved with the questions `RepoFiles` recorded while they were built (09.20). | The only crate that assembles the stages or starts a server; it re-exports their types, never their builders. |
| 6 | `forge-app` | Use cases: apply, status/explain/diff (one report model), remove, setups, pack validate/test/dump, use (a capability's text or a catalogue's listing), and the session (`hook`: HookEvent, scope, the session store, the turn, `decide` → response and effects, budgets). | Claude Code's hook protocol is known only in its `host` module: tool names, hook JSON, hook entries, transcript. The Claude Code files Forge writes are `forge-apply`'s. |
| 7 | `forge-cli` | clap, the composition root (builds the World and the registries) and the terminal (the tour, prompts). | No decision of its own. |
| — | `forge-tests` | The behaviour suite. | Only the binary and the hook protocol. |
| — | `forge-test-packs` | A test's pack files loaded in memory beside the bundled packs, for the crates' own `tests/`. | Built with the binary's own code registry; no crate depends on it but as a dev-dependency. |

## Invariants

1. Wire types exist only inside `forge-packs`; everything downstream works on the Catalog.
2. Each decision has one owner and one function: where a pack applies (Activation), a condition
   (`Condition::eval`), a run's powers (the run policy of its trigger), which binary runs a tool (`ToolTable::resolve`),
   what a finding becomes (the disposition), what a tool call touches (`Call::reading`, once per call), the turn (`Turn`), what apply writes (the change set). Its output
   carries the reason; nothing else recomputes it or branches on its reason text.
3. The environment, processes, HTTP and the wall clock enter through `forge-core`'s ports only, built once: no
   `std::env::var`, `Command::new`, HTTP client, `Home::from_env` or `SystemTime::now` elsewhere. Monotonic `Instant`
   is allowed.
4. No pack, tool, language or role name as a literal in an engine crate: they are pack data.
5. Pack code talks to the engine only through `forge-sdk`, and the engine calls it only through the pack host
   (`forge_project::PackHost`): every kind of it, from a check to a language server's code. The host looks it up, builds
   its request, gives its ports, catches its panics, and says what broke. The crates below forge-project receive it as
   a port (`forge_model::EcosystemCode`, `forge_check::PackCode`, `forge_services::types::service::LanguageCode`).
   Processes exchange typed JSON.
6. Every file apply touches is a `Change` with an `Ownership`; `remove` is applying the empty desired state and has
   no code of its own.
7. Hook decision code reaches the world only through its ports and the session store's transitions; it returns a
   response and effects, and the runtime performs the effects. Claude Code's
   tool names, hook JSON and transcript are known only in forge-app's `host` module (its event names in
   `hook::event`); `forge-apply` owns the Claude Code files Forge writes.
8. No compatibility code. No test in a library crate's `src/`, unit or doc: behaviour is tested through the binary, in
   `forge-tests`; a crate's own `tests/` holds only what the binary cannot show (load refusals, races in one process)
   or what a table shows best (a pure function over the cases the spec lists). ADR 0007.
9. A Project's stages are assembled in `forge-project` alone: `Catalog::load`, `ProjectConfig::parse`,
   `PersonalConfig::parse`, `Decisions::new`/`none`, `ProjectFacts::gather`, `Plan::build` and
   `ToolTable::new` are called there once each (clippy `disallowed_methods`, `clippy.toml`), and every command, hook and pack tool opens a
   `Project` (`deny.toml`: forge-app depends on neither forge-packs nor forge-model). Servers likewise: the type service's
   place (`Place::of`: its socket path, log and supervision record), the one `Starter`, `Running` (the served port)
   and running the type service or an MCP server are reached only through the Project's `Runtime`; the MCP launch
   command is written by `forge_services::mcp::entry` alone. Pack code likewise: `Registry::get`, `Ports::of` and
   `PackTools::new` are called once each, in the pack host (invariant 5).
10. A pack's text is parsed once, at load: `forge-packs` compiles its templates, regular expressions, globs, key paths
   and references into types, refuses at the load what does not compile, and gives a caller only the compiled value.
   Pack code reads its own `value` and data into such types where it is called. The one regular expression is
   `forge_core::pattern` (clippy `disallowed_methods`; `deny.toml`: `regex` and `fancy-regex` are forge-core's).

## Design rules

Every crate follows them and the invariants, and every review checks them. A number missing here is a rule the
invariants state. CI enforces a part:

- `cargo deny check` (`deny.toml`): the crate graph, which crates reach a regex engine (invariant 10), and the licences and
  advisories of the crates Forge is built from.
- clippy (`[workspace.lints]` in `Cargo.toml`, `clippy.toml`): the methods and types behind invariants 3, 9 and 10 used outside
  their place, `unwrap`, `unsafe`, unreachable `pub`, functions with too many arguments, functions and structs with too many
  `bool`s.
- `scripts/ci/architecture.py --strict`: outside `forge-packs`, sections read as JSON, private copies of wire types and
  files matching on enforcement kinds; Claude Code tool names outside `host`; names the packs define,
  as literals in engine crates (invariant 4); tests in `src/` (invariant 8) and `allow(dead_code)`; example code; unused dependencies;
  schema fields no bundled pack uses.

Review alone checks the rest.

- **1.** Parse, don't validate: wire → domain once, at load; downstream never sees a wire type.
- **3.** A new case is a variant, a table cell or pack data — never an inline `if` on a mode, stage or name.
- **4.** No booleans or `Option`s for meaning (`user: bool` → `Level`; `Option<Vec>` "everywhere" → `Where`).
- **5.** Make the impossible unrepresentable; no catch-all arms for kinds that "cannot be there".
- **7.** Failures stay typed until rendered at the edge; never match on note kinds or message text.
- **8.** Processes exchange typed JSON, never prose to re-parse. Text parsing only for third-party tool output, its quirks in tool data.
- **9.** State has one type and one owner; a file's existence never carries meaning by itself; one reader per on-disk format.
- **10.** Lifecycles (Run, Turn, Review, Install, Service) are state enums with one transition function.
- **13.** Numbers are policy (RunPolicy, PhaseTraits, the session's `budgets`), never bare literals in logic.
- **15.** A fix goes to the concept that owns the decision; commit messages name the concept.
- **16.** No dead code; `thiserror` enums per library crate.
