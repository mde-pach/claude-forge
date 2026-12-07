# The Forge rework: the reference every step works from

Branch `forge/rework`. Owner's mandate (2026-12-05): rework, not incremental improvement. Forge has no users: nothing
is kept for compatibility, and anything without a clean place in the target model is dropped. Progress is in
[LOG.md](LOG.md). The audits that motivate this are in [`design/audit/`](../audit/); the plan as reviewed is the
artifact "Forge rework plan".

## 1. Decisions (settled; do not re-open)

| # | Decision |
|---|---|
| D1 | Vocabulary: seven concepts (Pack, Rule, Norm, Capability, Setup, Tool, Project facts) plus Decision, Change, Output, Session. All the renames in §3. |
| D2 | Permission, command-guard, sandbox and behaviour rules are **rules to users** (same ids, same decisions in `forge.yaml`, same status) but live in `policies/` with their own schema and compile to their own type (`Policy`, a decider). |
| D3 | **Nested composition.** `packs/a/b/` means "b applies only together with a". It is active in a unit iff `a` is active in that unit and `b`'s own condition holds. React installed → `react`; Astro → `astro`; React in Astro → `react` + `astro/react`. A child adds knowledge, inherits nothing implicitly, and may `replaces:` a rule of a pack it composes (its parent chain or the pack its condition names), checked at load and shown in status. For two peers with no natural host, the framework or runner hosts the library (`flask/sqlalchemy`, `pytest/asyncio`); the loader rejects `a/…/b` and `b/…/a` both existing. A tool's adapter lives in the pack of that tool. |
| D4 | About 16 crates cut on real boundaries (§5). |
| D5 | Tests run **one way**: one command runs everything; no fakes of tools, no tiers, no env-gated or skipped-when-missing tests. Real tool binaries run; downloads are cached once (shared, pinned, checksummed cache) and reused. Behaviour tests only, through the binary and the hook protocol. The current tests are deleted, not ported. |
| D6 | One long-lived branch `forge/rework`, merged when the spec's behaviours pass and the benchmark runs. |
| D7 | The spec (`spec/`) is the reference, **rewritten from scratch**; the docs site teaches and generates its reference from the spec, schemas and clap. |

Triage (owner, 2026-12-05). **Drop:** the 0.5/TypeScript migration (code, spec §19, old-layout fixtures); the `forge:`
stdout note protocol; the env-var/marker-file builtin protocol; the four builtin interfaces (→ one); `id`/`name`/`tool`
fields repeating the path; per-runner copies of test-integrity rules; the three "advice once" mechanisms (→ one);
`forge-helpers`; `forge packs dump --json`; global caches. **Redesign:** single-tool adapter fields (`fallback`,
`plugin`, `node`, `engine`, `session_path`, `pick`) into general concepts; `models.tsv` + table-expanded grep into
`data/` YAML; tool-config editing by text search into structural per-format dialects; the MCP proxy into the Tool
**server** facet (one supervised Service shared with the types engine and LSP hub); behaviour rules (`history`/`once`,
used by `code/use-serena`) into a typed behaviour policy; `after_edit` (used by `python/uv/lock-sync`) into a rule
**fix** applied by after-edit runs; the capability selector (vital) behind a `CapabilitySelector` port with a
configured implementation, no vendor client or model pin in engine code.

Standing owner rules (memory): rules are decided only by deterministic facts; capabilities never enforce; Forge is
the engine — no domain content (tool, language, role names, behaviour) hardcoded in Rust; one rule per tool config
(`<lang>/<package>/<tool>` grain); propose Forge kinds from engineering practices.

## 2. The concept model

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

Core concepts (what users and pack authors learn):

| Concept | Definition |
|---|---|
| **Pack** | A named bundle of knowledge about one technology, active in a unit when its condition (and its parent's) holds. |
| **Rule** | A convention the project holds, decided only by deterministic facts, with the enforcements that check it, the tests that prove it, and optionally a fix. Policies (permission, command guard, sandbox, behaviour) are rules too. |
| **Norm** | Text every session reads while its pack is active: what is true here, never what is checked. |
| **Capability** | A procedure or tool the agent may use, selected only when the task needs it (at triggers); it never enforces. |
| **Setup** | A change Forge proposes to the project's own files (setup actions, templates, the tool-config include line); once accepted the files are the project's, except the include line, which Forge owns (recorded as `included`) and `forge remove` takes out. |
| **Tool** | An external program Forge finds or supplies, drives through versioned operations, reads output from, audits configuration of, and may run as a server. |
| **Project facts** | What Forge reads from the repository (and, marked, the machine) to decide what applies where: units, ecosystems, dependencies, facts, languages, file roles. |
| **Decision** | Who a rule binds: `project`, `personal` or `off` (with a reason); plus `accept` for one finding. |
| **Change** | What a run judges: the edit, the turn, the staged commit, the branch, or everything, against its base. |
| **Output** | A finding (for the agent; advice is a finding that never blocks), a note (for the person), or a capability (for the agent, before work). |
| **Session** | Forge inside Claude Code: hook events, the turn, the guard, the reviewer, budgets. |

## 3. Vocabulary and renames (D1)

| Old | New |
|---|---|
| context, context item, `context:` | **norm**, `norms:` |
| "rules files" `.claude/rules/forge-*.md` | **norms files** (path stays: Claude Code needs it) |
| local pack / local rule (`.forge/packs`, `.forge/rules`) | **project pack / project rule** |
| enforce `local`, "just me", `.forge/local/` | **`personal`**, `.forge/personal/` |
| `--local` | `--settings-local` |
| target | **enforcement** |
| `check` target | **`run`** |
| guard `check:` field | **`decider:`** |
| check stage | **phase** (format, lint, codegen, typecheck, migration, test) |
| offer, offer action, `init/` templates | **setup**, setup action, setup templates |
| builtin function / extension / machinery | **engine function** / **pack extension** (one contract) |
| `builtins/` data | **`data/`** |
| built-in pack | **bundled pack** |
| types engine, `forge engine`, `FORGE_ENGINE` | **type service**, `forge types` |
| capability engine (Jev) | **capability selector** |
| moments, `lifecycle/moments.yaml` | **triggers** |
| adapter | **tool** (file `tools/<tool>.yaml`); command-only adapters → **command model** `commands/<cmd>.yaml` |
| adapter `runner` | tool `source` |
| ecosystem `launchers` | `tool_runs` |
| adapter `codes.history` | `codes.renames` |
| place | **unit** (root or workspace package); config **location** |
| `forge check --all` "audit" | **full report**; "audit" = tool-config audit only |
| rule/capability `examples` | **`tests`** (rules: `match`/`no_match`; capabilities: `selected`/`not_selected`) |
| `detect`, context `when`, rule `when`, offer `when`, signal conditions | one **`when:`** Condition |
| Note kind `environment` | `machine` |
| `history`/`once` behaviour rule | **behaviour** policy |
| `after_edit` | rule **`fix`** applied by after-edit runs |

## 4. Pack format v2 (normative detail lives in spec chapter 02)

```
packs/<pack>[/<child>…]/
  pack.yaml               description, when (own condition), level, norms: [...], code: [...]
  rules/<name>.yaml       code & change checks: scope, when, enforce: [...], tests, fix, replaces
  policies/<name>.yaml    permission · command guard · sandbox · behaviour
  capabilities/<name>.yaml
  roles/<name>.yaml
  tools/<tool>.yaml       one tool: source, versions/operations, config, audit, read, provision, serve
  commands/<cmd>.yaml     command model for the guard
  setups/<name>/setup.yaml + templates
  ecosystem.yaml          ecosystems, facts, signals, languages, locks, import names
  data/<name>.yaml        data for pack extensions, each name with a schema from its consumer
```
Identity is the path: pack id `python/django`, rule id `python/django/no-raw-sql`, tool id = file stem. No `id`,
`name` or `tool` fields. Every kind has a schema generated from its Rust wire type; `build.rs` and the loader share
those types. One `code:` list in `pack.yaml` binds pack extensions (kinds: check, lock-reader, setup-action,
sandbox-value, …) through typed references checked at load; rules reference code structurally, never by searching
shell text. `scope.language` optional. Per-runner duplicate policies become one rule scoped by an umbrella role.

## 5. Crate map (D4)

Layers point down only; checked by a layering test over `cargo metadata`.

| L | Crate | Owns |
|---|---|---|
| 0 | `forge-core` | ids, Finding/Note/Output/Severity, errors, the **World ports** (traits) and their real impls behind one module, util (glob, jsonc, yaml-strict, toml/ini, version ranges, atomic write, hashing, shell words), Home/paths |
| 1 | `forge-packs` | private wire types, loader, schema generation, validation (`Issues`), **Catalog** (interned ids, typed code refs) |
| 2 | `forge-model` | ProjectFacts (units, RepoFiles, roles, facts with EvalTime), **Condition** (one AST, one evaluator, reason tree), Activation, Decisions, **Plan** (CompiledRule, Policy, placement) |
| 2 | `forge-guard` | bash parsing (command model), policy deciders, behaviour counting |
| 3 | `forge-sdk` | the pack-code contract (extensions, ecosystem code): typed request/response, context, data access |
| 3 | `forge-ecosystems`, `forge-extensions` | pack code; depend only on `forge-sdk` (+ core) |
| 4 | `forge-tools` | ToolSpec → ToolResolver → ToolTable, Invocation, one runner, readers, config dialects & layers, provisioning (state machine, NetPolicy) |
| 4 | `forge-services` (was forge-engine) | supervised Services: type service daemon, LSP hub, MCP servers (Serena) |
| 4 | `forge-check` | the Run: Trigger, RunPolicy, Base/TurnSnapshot, executors, RuleRun, attribution, Dispositions |
| 4 | `forge-capabilities` | triggers, gates, the CapabilitySelector port |
| 4 | `forge-apply` (was forge-render) | Desired, Actual, Record, ChangeSet, Ownership, the one writer, generated files |
| 5 | `forge-hooks` | HookEvent, Scope, SessionStore, Turn, decide → Response + Effects, Budgets |
| 5 | `forge-app` | use cases: apply, status/explain (one report model), remove, diff, setups, pack test/validate, use |
| — | `forge-launcher` | rustup-style version launcher (small, separate binary) |
| 6 | `forge-cli` | clap + composition root (World, registries); the binary |
| — | `forge-tests` | the behaviour suite (two test binaries) |

Dropped: `forge-helpers` (split into its owners), `forge-detect` (into forge-model), `forge-render`/`forge-engine`
(renamed), `forge-home` (into forge-core).

## 6. Design rules (every crate, every review)

1. Parse, don't validate: wire → domain once, at load; downstream never sees a wire type.
2. One decision, one function, one value; its output carries the reason; nobody re-derives it or branches on reason text.
3. A new case is a variant, a table cell or pack data — never an inline `if` on a mode, stage or name.
4. No booleans or `Option`s for meaning (`user: bool` → `Level`; `Option<Vec>` "everywhere" → `Where`).
5. Make the impossible unrepresentable; no catch-all arms for kinds that "cannot be there".
6. The world enters through ports, once. No `std::env::var`, `Command::new`, HTTP client, `Home::from_env`, clock in library crates (clippy `disallowed_methods`).
7. Failures stay typed until rendered at the edge; never match on note kinds or message text.
8. Processes exchange typed JSON, never prose to re-parse. Text parsing only for third-party tool output, its quirks in tool data.
9. State has one type and one owner; a file's existence never carries meaning by itself; one reader per on-disk format.
10. Lifecycles (Run, Turn, Review, Install, Service) are state enums with one transition function.
11. Every apply write is a `Change` with an `Ownership`; remove has no code of its own.
12. Decision code returns effects; the runtime performs them.
13. Numbers are policy (RunPolicy, PhaseTraits, Budgets), never bare literals in logic.
14. The engine names kinds; packs name things. No pack/tool/language/role literal in engine crates (CI grep).
15. A fix goes to the concept that owns the decision; commit messages name the concept.
16. No compatibility branches, no dead code, `unreachable_pub`; `thiserror` enums per library crate, `anyhow` only in the binary.

## 7. Tests (D5)

`crates/forge-tests` with two test binaries: `forge` (behaviours, one module per spec chapter, each test named after
its spec behaviour id) and `packs` (one generated trial per rule/capability test case via `forge pack test --json`).
Library crates: `test = false`, `doctest = false`. A shared fixture layer builds temp projects, packs and hook
sessions; each test has its own HOME and project but shares a read-only **tool cache** (real pinned binaries,
downloaded once, kept across runs and in CI's cache) and the parsed-pack cache. Snapshots only of outputs, on small
test packs, with redactions. Runner: cargo-nextest. Target: well under a minute after the first download.

## 8. Spec rules (D7)

`spec/NN-name.md`, written from scratch in the §3 vocabulary, ordered by concept. Each chapter: **Definitions**, then
numbered **behaviours** `NN.M` (one observable fact each; each becomes a test named `sNN_M_<slug>`), then
**Formats** where it defines a file. No rationale (that goes to `design/adr/`), no history, no implementation
detail beyond what's observable. Chapters:

01 principles & concepts & glossary · 02 packs · 03 conditions & project facts · 04 rules, enforcements, policies ·
05 norms, capabilities, setups · 06 tools · 07 decisions (`forge.yaml`) · 08 runs (`forge check`, triggers,
phases, disposition) · 09 session (hooks) · 10 apply (generated files, record, drift, remove, levels) ·
11 outputs & reports & CLI · 12 distribution (install, launcher, platforms).

## 9. Roadmap and checklist

Tracked in [LOG.md](LOG.md).

- [ ] R0 spec 01–12 · glossary · ARCHITECTURE.md · ADRs · consistency review
- [ ] R1 workspace skeleton (16 crates, layering test, lints) · World ports · fixture layer + tool cache · behaviour tests from spec
- [ ] R2 forge-packs (Catalog) → forge-model (facts, condition, activation, plan) → forge-guard → forge-sdk → forge-tools → forge-check
- [ ] R3 forge-services · forge-capabilities · forge-apply · forge-hooks · forge-app · forge-cli
- [ ] R4 packs migrated to v2 (scripted + model changes) · ecosystems & extensions ported to forge-sdk
- [x] R5 docs site regenerated · README · CI · benchmark · full suite green · merge
