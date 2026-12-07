# Design C: the TOOL concept and the external-world boundary

Scope: adapter facets (driver, locator, config/includes, audit, readers/diagnostics, provisioning,
servers) and the boundary with the outside world (processes, git, HTTP, HOME/cache, env vars).
Read-only audit of `main` at 3525c260. Background audits (1 concepts, 2 packs, 3 architecture,
6 tests) are not repeated; this one is about *where decisions are made* and what the code should
look like so that each decision is made once, by a type.

---

## 0. Executive summary

1. **The engine is clean of tool names; it is not clean of tool *decisions*.** A scan of all
   non-test Rust for literal tool names finds one (`.get("ty")` in
   `forge-ecosystems/src/python/untyped.rs:209`). The owner's "Forge is the engine" principle holds
   at the level of *names*. The "if statements everywhere" complaint comes from somewhere else:
   **one question ("which binary runs tool T here, at which version, with which ops?") is answered
   by at least 9 different functions**, each with its own branch order, and each called again per
   file, per directory, per process.

2. **The adapter is deserialised and then interrogated, never resolved.** `Adapter`
   (`forge-packs/src/adapter.rs:569`) is 33 optional fields. Every consumer gets an
   `Arc<Adapter>` from a process-global cache (`Adapters::of(root)`, 33 production call sites) and
   re-derives what it needs with `if let Some(..)`, `match a.runner`, `a.pinned.is_some()`,
   `a.fallback`, `a.plugin`, `a.node`, `a.pick`. There is no `ResolvedTool` value. So every fix of
   resolution behaviour must be made in N places, and in practice is made in 1-3 of them (see §2).

3. **Several fields are one-tool policies encoded as general branches.** Of 96 adapters:
   `fallback` is used by 1 (ruff), `plugin` by 1 (docker), `node` by 1 (playwright),
   `engine` by 1 (tsc), `session_path` by 1 (uv), `pick` by 2 (terraform, kustomize). Each has
   its own `if` in 2-5 call sites. These are the "micro conditions". `runner: pinned` and
   `pinned: "x"` always co-occur (18/18): two fields for one fact, checked in different orders.

4. **Outcomes are encoded as notes and decoded again.** `resolve_words` returns
   `Err(Note{kind})`; `AdapterTools::run_env` turns it back into a state with
   `Err(n) if n.kind == NoteKind::MissingTool => ToolRun::Missing` (`builtins/domain.rs:166`).
   The audit translates the same `OpLookup` into its own messages (`probe.rs:686-708`). There is
   no `Resolution` enum that callers match on and render once.

5. **Policies live in environment variables and global mutable state.** Download permission is
   decided by `FORGE_NO_DOWNLOAD` (launcher), `FORGE_TOOL_DOWNLOAD` (set by the checker for Stop,
   read by builtins), a `download: bool` in `LocalTools`, another in `PinnedTools`, another
   parameter of `engine::config`, and an ad-hoc check in `cli/mcp.rs:install`. The process's own
   `PATH` is rewritten with `unsafe set_var` (`cli/provisioning.rs:66`) so that later lookups find
   Forge's uv: PATH is used as a hidden channel between provisioning and resolution.

6. **The external world has no ports.** 52 `Command::new` in production code, 37
   `Home::from_env()`, 4 process-global caches in this area (`Adapters::of` BY_REPO, `PARSED`,
   `Formats::of` BY_ROOT, `git_exe` OnceLock), env reads deep in libraries (`VIRTUAL_ENV` via
   ecosystem data in 3 places). The one existing port, `forge_core::tools::ToolResolver`, mixes
   *locating* with *installing* (`ensure`) and carries the download policy as a field.

7. **Target:** resolve tools once per run into a `ToolTable` of `ResolvedTool` values (or a typed
   `Unavailable` reason), built by one `ToolResolver` service from a validated `ToolSpec`;
   build `Invocation`s from `(ResolvedTool, Op, Args)`; run them through one `Proc` port returning
   `RawOutput`; turn output into findings through the reader (one place for usage errors); model
   config layering as a `ConfigLayering` enum with one `ConfigDialect` per format; make
   provisioning a state machine under an explicit `NetPolicy`; supervise servers as `Service`s
   with explicit lifecycle; and pass a `World { proc, git, http, fs, env, home, clock }` from the
   composition root. Because check commands call back into `claude-forge internal`, the
   `ToolTable` is persisted in the run's scratch directory and read, not recomputed, by builtin
   processes. Sections 4-6 give the types, before/after code, and the test seams this yields.

---

## 1. Facets: representation today and every site making each decision

### 1.1 Locator: "which executable runs tool T for directory D?"

**Representation.** Spread over `Adapter.{runner, pinned, fallback, verified, pick, environment,
packages, path_names, node, present, label}` (adapter.rs:569-686), `forge_core::tools::ToolCmd
{argv, bin}` (core/tools.rs:18) and `ToolResolver { project, on_path, pinned, ensure }`
(core/tools.rs:33). The source of a tool is never a value: it is implied by which branch returned.

**Decision sites** (each answers the question, or a sub-question, with its own branch order):

| # | Site | What it decides | Divergence |
|---|---|---|---|
| L1 | `check/adapters.rs:296 locate` | cmd + version for `forge_do`, readers, audits, `CheckerProbe::version` | the reference order: `pinned` → `fallback_pin` (not configured) → `Runner::Project` with 4-arm match incl. "outside repo and not launched → fallback" → `Path` → `Pinned(verified)` |
| L2 | `check/tools.rs:306 has_tool` | "is it here?" for missing-tool notes | re-implements L1's branches without version; `Runner::Path` asks the version itself (`ask_version`, bypasses the version cache) when `present: covered`; `Runner::Project` fallback logic written a second way |
| L3 | `check/builtins/machinery.rs:136 exec_tool` | what a bare `ruff …` word in a check command runs | **no fallback branch, no "machine copy outside the repo" rule, no pick for project tools**; `Runner::Pinned` without `pinned:` would use version `""` (`machinery.rs:169-171`) where L1 uses `a.verified` |
| L4 | `check/builtins/domain.rs:207 AdapterTools::pinned` | pinned version for a builtin | first `self.pins` (forge-tools catalog), else `Adapter::builtin(tool).pinned`: two sources for one fact |
| L5 | `check/tools.rs:239 LocalTools::pinned` | pinned binary | cache → (if no cache) ecosystem `run_pinned` (uvx) → copy on PATH *only if its version equals the pin* (`exe_version`, 7561b0ae) |
| L6 | `check/engine.rs:248-280 config` | the types engine's server binary | its own `if download { ensure } else { pinned }`, its own "single executable" test |
| L7 | `cli/mcp.rs:287 install` + `501 hub_path` | LSP hub server binaries / files | a fourth algorithm: ordered `LspCandidate`s (project glob with version gate, pinned tool + file, program on PATH via a private `which` at `mcp.rs:561`) |
| L8 | `capabilities/src/available.rs:31` | "is the capability's tool here?" | `Provisioner::resolve` only: ignores project installs and PATH |
| L9 | `check/tools.rs:338 tool_label` | how a missing tool is named | constructs a fresh `LocalTools::default()` (process PATH, no pins) to run `picked` |

`picked` (pick evaluation, which runs `git ls-files` per call, adapters.rs:75-112) is called from
13 production sites (tools.rs:315,343; readers.rs:83; adapters.rs:443; probe.rs:50,140;
machinery.rs:89,147; and the helpers/hooks crates). `Adapters::of(root)` from 33.

**Per-call cost of the missing resolution step.** `readers.rs:839` (`Run::exec`) calls
`resolve_words` for *every unit* of a reader (per file with `each: file`, per directory with
`each: dir`): pick (`git ls-files`), locate, version-cache read (JSON file parse) each time. And
it resolves with `cwd: &self.root` (readers.rs:834) regardless of the unit's directory, whereas
`forge_do` resolves with the caller's cwd: two different answers for one tool in one check.

**Version.** Asked in `ask_version` (adapters.rs:114), `exe_version` (131), `package_version`
(159, walks up from the real path reading the ecosystem's manifest), memoised in
`<state>/facts/tool-versions.json` keyed by an mtime stamp (187) with an LRU (227-252). Bypass
conditions are spread: `launched(&cmd) || a.plugin` in L1 (adapters.rs:332), `a.plugin` again in
`exe_version` (139), no cache at all in L2's `present: covered` branch.

**`launched`** (tools.rs:159) re-derives *after the fact* whether a `ToolCmd` came from a
package manager's launcher, by pattern-matching its argv against the launcher table, because
`ToolCmd` does not record where it came from. L1 then uses it to decide the fallback
(adapters.rs:314) and caching (332).

### 1.2 Driver: version ranges and operations

**Representation.** `Range { from, to, source, ops: IndexMap<String, Option<String>> }`, ops are
free strings (`"lint-json-stdin"`), args are a space-joined template string with `{1}`, `{args}`,
`{base}` placeholders. `OpLookup { Args(String) | Cannot{need} | NotCovered{first} }`
(adapter.rs:687) is a good small type.

**Decision sites.**
- `Adapter::lookup` (adapter.rs:724): the one real decision. Good.
- Rendered into notes three times with different wording: `adapters.rs:463-480`
  ("not enforced: … cannot …"), `probe.rs:686-708` (audit statuses), `probe.rs:884-891`
  (`effective_on`: "cannot print the config it runs with").
- `readers.rs:182-186` reads the op's words **across all ranges** (ignoring the installed
  version) to count `{N}` placeholders and detect `{base}`. The arity of an op is a property the
  pack should state once, not something inferred from the union of templates.
- `Resolved::usage_error` (adapters.rs:381) special-cases ops by *name suffix*:
  `op.ends_with("-stdin")` (adapters.rs:390). Op names carry semantics (stdin mode) that the type
  does not.
- Op/tool names are strings end to end; a typo in a pack is caught by `Adapter::check` and
  tests, but in Rust `"lint"`, `"format-check"` etc. flow as `&str` (`probe.rs:35 do_uses` even
  regex-scans shell text for `forge_do <tool> <op>`).

**"Which tools does a check use?"** is derived three ways: `forge_detect::tools::tools_of_commands`
(regex per adapter, `named`/`run_by`), `probe.rs:35 do_uses` / `run_tools` (regex for
`forge_do X Y` only), and `probe.rs:205 pinned_tools` (a third regex whose last alternative
`([A-Za-z0-9_.-]+)` matches *every word* of the command, then filters by "is a pinned tool name").
`tool_configs.rs:47,88` decides "is this tool the project's" via `run_tools` (forge_do only), while
the checker's missing-tool logic uses `check_tools` (any naming). The same tool can be "used" for
one and "unused" for the other.

### 1.3 Invocation and running a process

There is no `Invocation` type. Four places build argv from `ToolCmd + op args + local args` and
spawn:

| Site | stdin | env | NO_COLOR | usage error | output cache |
|---|---|---|---|---|---|
| `adapters.rs:541 run_do` | piped/inherit | inherit | no | yes | no |
| `builtins/domain.rs:148 AdapterTools::run_env` | null | + caller's | yes | yes | no |
| `readers.rs:817 Run::exec` | null | + call env | yes | yes | yes (shared scratch JSON) |
| `probe.rs:413 run` (audits) | piped/null | inherit | no | **no** | no |
| `machinery.rs:34 exec` (bare tool word) | inherit | inherit | no | no | no |

`local_args` (the person's `.forge/local/tools` layer) is appended in `resolve` (adapters.rs:428),
in `probe.rs:721` and in `probe.rs:904`, but **not** in `readers.rs:839` (uses `resolve_words`,
then rebuilds args with `self.words`) and **not** in `exec_tool`. So whether a person's own rules
apply depends on which entry point ran the tool.

Exit status: `code().unwrap_or(128 + 9)` is written 4 times; `Err(_) => 127` once.

### 1.4 Config places and Forge's tool-config layers

**Representation.**
- `ToolConfig { places: Vec<ConfigPlace{file, section?, table?, always, ends_search}>, unprefixed }`
  (adapter.rs:184-223): where the project configures the tool.
- `ForgeConfig { format, table?, base?, include?: Include, owned?: Owned, replaces, create,
  local_arg?, local_env? }` (adapter.rs:240-276). `include` and `owned` are mutually exclusive
  (doc: "for a tool that includes no other file") but both `Option`: an implicit enum.
- `AuditPlaces.files` (adapter.rs:476) is a *second* list of the tool's config file names, used
  for placement, beside `ToolConfig.places`.
- Constants: `TOOLS_DIR = ".forge/tools"` (cli/project/tool_configs.rs:18), `LOCAL_TOOLS =
  ".forge/local/tools"` (check/adapters.rs:490), plus string literals in
  `hooks/events.rs:25,45` and `render/changes.rs:107`.

**Decision: "which config file does tool T read for directory D?"**
1. `forge_detect::place::tool_config_file` (detect/place.rs:44): the walk-up. Good.
2. `forge_ecosystems::python::untyped::ty_config` (untyped.rs:206): **re-implements** it for ty,
   root only, no walk, no `section`, no `ends_search`.
3. `probe.rs:982 read_chain` re-reads the chosen file and follows the include key, but only for
   paths starting with `.` (`probe.rs:1009`), while apply writes includes with or without `./`
   according to `Include.dot`.
4. `tool_configs.rs:493 find_config` wraps (1) and relativises.

**Decision: "which local (personal) layer applies?"**
- `check/adapters.rs:495 local_config`: nearest `.forge/local/tools/<dir>/<file>` walking up from cwd.
- `hooks/events.rs:24 local_tools` (SessionStart): **root only** `.forge/local/tools/<file>`.
- `cli/project/tool_configs.rs:86 local`: writes `.forge/local/tools/<dir>/<file>` per tool dir.
- `probe.rs:943`: local file first, else project config.
So a personal layer written for `packages/api` is used by Forge's runs there but never exported to
the agent's session (`TY_CONFIG_FILE`), which looks only at the root.

**Decision: "how is Forge's file included / written?"** `match fc.format` appears 5 times in
`tool_configs.rs` (183, 236, 274, 395, and the EslintFlat arms) plus `include` vs `owned`
branches at 143/233/302. Each `ConfigFormat` arm re-encodes the dialect: how to write an include
line, how to detect it, how to add to a list, how to create a fresh config. This is a missing
`ConfigDialect` trait with three implementations, not a list of conditions.

### 1.5 Audit

`probe.rs:616 audit_target` (≈250 lines) does: find adapter → locate (L1) → explain locate
failure by re-inspecting the adapter (`a.pinned.is_some()`, `fallback_pin`, `why.ends_with("is
not installed")` — **string matching on an error message** to pick a branch, probe.rs:654-657)
→ lookup op → translate OpLookup → code-history gate (`a.pinned.is_none() && …`) → local args →
config place → `unprefixed` snippet rewrite → `effective_on` (op-printed config vs Forge-read
chain) → examples → verdicts. Each step is an early-return `if`. The audit result statuses
(`Unavailable/Skipped/Unsatisfied/Satisfied`) are a decent enum but are produced from
stringly-reasoned branches.

### 1.6 Output: readers, diagnostics, usage errors

- **Findings readers** (`Adapter.findings: IndexMap<op, Reader>`, reader.rs:459) are structured
  and per-op. `readers.rs:172 read` is a 200-line pipeline with ~15 early returns deciding
  whether the reader runs at all (`uses_base && all(env)`, `unattributed && all && !whole`,
  `requires`, empty files…). These are *preconditions of a reader* and could be one
  `Reader::applicable(&RunScope) -> Result<(), Skip>`.
- **Diagnostics** (`Adapter.diagnostics`, packs/diagnostics.rs:23) are **merged across all
  adapters** into one `Formats` (check/diagnostics.rs:79) cached per root in a global
  (`BY_ROOT`, 139). The free-text output of a shell check is parsed with the union of every
  tool's patterns, because the shell boundary loses which tool produced which line. `DiagLine`'s
  kind is encoded as flags (`header?`, `location`, `error`, `test`) and decoded by a `match`
  guard chain (diagnostics.rs:86-91).
- **Usage error** ("the adapter does not fit the installed version") is checked in 3 of 5 spawn
  sites (§1.3).
- **Engine-settled ops**: `machinery.rs:47 forge_do` picks a backend by a chain of
  `Option`-returning attempts: `engine_do` (types engine) → `readers::forge_do` (has a reader) →
  `run_do` (raw). `engine_do` itself has 6 early `return None` conditions and recomputes the
  engine socket from `Home::from_env()` (machinery.rs:118) like `check/engine.rs:99`.

### 1.7 Provisioning, pins, downloads, PATH directories

**Representation.** Pack side: `Provision { version?, release?, package?, installs?, path }`
(packs/provision.rs:29), compiled at build time to `Pin { tool, version, source: Source{Release |
Package}, path, installs }` (packs/provision.rs:243-295). This is the cleanest part of the area:
`Source` is a real enum, `Provisioner::ensure` (tools/provision.rs:453) is lock + check + install
+ marker, `resolve` is stat-only. Good model to extend.

Weak points:
- **Install state is implicit**: "complete" = `dir.join(MARKER).is_file() && is_executable`
  (provision.rs:150-160), recomputed per call; there is no `InstallState` value, so callers cannot
  distinguish *absent*, *incomplete*, *checksum failed last time*, *offline*.
- **Pin version, three sources**: adapter `pinned`/`fallback` (YAML), `provision.version`, catalog
  `Pin.version`; reconciled by a test (`cli/provisioning.rs:131 adapter_pins_are_the_catalog_pins`)
  and by `PinnedTools::spec_at` refusing another version at runtime (provision.rs:577).
- **Download policy** is decided in 7 places: `forge_launcher::downloads_off()` (env
  `FORGE_NO_DOWNLOAD`), `provisioning::tools(download)` (cli/provisioning.rs:80),
  `builtin_tools()` reading `FORGE_TOOL_DOWNLOAD` (94), `checker.rs:2060` setting it for Stop,
  `LocalTools.download` (tools.rs:31) and `PinnedTools.download` (provision.rs:565) *both*
  checked, `engine::config(download)` (engine.rs:256), `cli/mcp.rs:290-298` (resolve, then
  `downloads_off`, then `use_forge_path`, then ensure). `test_cmd.rs:217` passes
  `!downloads_off()`; `with_engine` (check.rs:307) and `engine_start` (check.rs:359) pass it again.
- **Fallback to uvx** when there is no cache (`tools.rs:254-268`): a second provisioning path
  that may download outside the provisioner and outside the policy.
- **PATH directories**: `Provisioner::link_path_dir` (provision.rs:181) maintains
  `<cache>/path/<tool>/`; `cli/provisioning.rs:38 use_forge_path` prepends them to this process's
  PATH (unsafe `set_var`) so that L5/`on_path` and installers find Forge's uv;
  `hooks/events.rs:76-90` exports them to the agent through `CLAUDE_ENV_FILE` where
  `session_path` facts hold. Three consumers of one notion ("Forge's tool on a PATH") with three
  representations (a directory on disk, the process env, a file of exports).

### 1.8 Servers: types engine daemon, LSP hub, MCP (Serena)

- **Types engine.** `check/engine.rs:206 config` (≈125 lines) builds `EngineConfig` with nested
  `let … else { continue }`; `forge_engine::ensure` (engine/lib.rs:370) is a lock-dir + pid +
  `kill -0` + ping/poll loop; `start` (engine.rs:367) writes the config file and spawns
  `claude-forge engine serve`. Its state (absent / starting / running(want) / stale(want') /
  failed) exists only as control flow. `want` is a hash of the config (`forge_engine_want`,
  engine.rs:345) computed with `DefaultHasher` (not stable across Rust versions; fine within one
  binary, but it is a fingerprint of a config that could be a type).
- **LSP hub.** `cli/mcp.rs:352 lsp`: a *second* start protocol (a `.starting` directory with a
  15 s mtime freshness rule and a thread that removes it, mcp.rs:401-427) beside the engine's
  pid-lock protocol. `hub.rs:739 shim` polls with sleeps.
- **MCP/Serena.** `cli/mcp.rs:306 write_config` installs each language's tools (L7), writes a
  settings file with its own tmp+rename.
- **The `FORGE_ENGINE=off` switch** is read only in `hooks/lib.rs:128` (SessionStart).
  The LSP hub and Serena are separate start paths; audit-6 observed `ty server`/`tsserver` running
  in tests despite the switch. Without one `Service` registry there is no single place to apply it.

### 1.9 The external-world boundary

| Concern | Today | Count (production, in or near scope) |
|---|---|---|
| Process spawn | `Command::new` | 52 sites across 11 crates; 5 for tool ops (§1.3) |
| git | `git_exe()` OnceLock in check/change.rs:650 (reads `FORGE_GIT`, PATH, a facts file) and a copy in hooks/proc.rs; plain `"git"` elsewhere (cli/mcp.rs:171) | ~20 sites |
| HTTP | `forge_tools::Http` (good: one type, sha-checked download) | 1 type, but `Provisioner::new` builds its own `Http::new()` and `Platform::current()`, so it cannot be injected except via `Provisioner::with` |
| HOME / cache dirs | `forge_home::Home::from_env()` | 37 calls, 10 inside forge-check library code (readers.rs:480,930; adapters.rs:183; engine.rs:100,337,354; machinery.rs:118,336; change.rs:667; examples.rs:284) |
| Env vars driving behaviour | `FORGE_NO_DOWNLOAD`, `FORGE_TOOL_DOWNLOAD`, `FORGE_ENGINE`, `FORGE_GIT`, `FORGE_LSP_TRACE`, `FORGE_TIMINGS`, `VIRTUAL_ENV` (data-named), `PATH` (read in 5 crates, written in 1) | |
| Global caches | `Adapters::of` BY_REPO + `builtin_adapter` PARSED (adapter.rs:1010,1095), `Formats::of` BY_ROOT (diagnostics.rs:139), `forge_detect::tools` BUILTIN patterns, `git_exe` OnceLock, `tool-versions.json` on disk | never invalidated within a process |
| Clock | `SystemTime::now()` in adapters.rs:253 (version LRU), mtime freshness in mcp.rs:407 | |

### 1.10 Summary of "micro conditions" in this area

| Field / special case | Adapters using it | Branch sites in Rust |
|---|---|---|
| `fallback` | 1 (ruff) | adapters.rs:306-322 (3 arms), 346; tools.rs:324-331; probe.rs:229, 654 |
| `plugin` | 1 (docker) | adapters.rs:139, 332 |
| `node` | 1 (playwright) | tools.rs:197-201 |
| `engine` (EngineOps) | 1 (tsc) | machinery.rs:81-131, adapters.rs:21-33 |
| `session_path` | 1 (uv) | hooks/rules cache, events.rs:76 |
| `pick` | 2 | adapters.rs:98, 13 call sites |
| `present: covered` | few | tools.rs:319-321 |
| `runner: pinned` + `pinned:` | 18/18 redundant | adapters.rs:301,329; machinery.rs:143; tools.rs:255,323 |
| `include` xor `owned` | 6 | tool_configs.rs:143,233,302 |
| `op.ends_with("-stdin")` | name convention | adapters.rs:390 |
| `why.ends_with("is not installed")` | error-string matching | probe.rs:657 |

None of these are wrong as *data*. They are wrong as *control flow*: each should be consumed in
exactly one place (the resolver, the dialect, the reader) and produce a value.

---

## 2. History: what the last two months of fixes compensated for

`git log --since=2.months` over forge-tools, forge-engine, check/adapters.rs, check/readers.rs,
cli/provisioning.rs, cli/project/tool_configs.rs: 67 commits. Ten fix commits, classified:

| Commit | Symptom | Patch | What it compensated for |
|---|---|---|---|
| `e23460ee` (11-13) | machine's old ruff on PATH used for a project that configures ruff | 4th arm in L1's `Runner::Project` match: `!c.bin.starts_with(root) && !through_uv(&c)` | **No `Source` provenance.** `ToolCmd` cannot say "this came from PATH / an active venv / the repo / a launcher", so provenance is re-derived from the path prefix and argv. Not applied to L2, L3. |
| `7561b0ae` (11-15) | offline, PATH ruff 0.9.3 stood in for pinned 0.17.1 | L5 asks the PATH copy's version (`exe_version`, new function) and refuses a mismatch | **Pinned-vs-found is not a typed state**; "a copy whose version equals the pin" needed a new version-asking path (a 4th one) |
| `2cc28a8b` (11-01) | configured-but-not-installed ruff turned linting off | fallback branches added to L1, L2, audit | **One-tool policy (fallback) as branches in 3 files** |
| `c07485e5` (11-12) | declared-but-not-installed pytest skipped | `through_manager` (+97 lines in tools.rs), version not cached for launched cmds | **Launcher source not modelled**; `launched()` must later reverse-engineer it |
| `9bf173f2` (11-24) | docker compose plugin version cached by docker's exe | `plugin: true` field, 2 branches | **Version identity ≠ executable identity**; the cache key is the executable stamp, so any tool whose version isn't the binary's needs a flag |
| `448e1587` (10-29) | a frequently used tool's version evicted | LRU in the facts file | **Hand-rolled on-disk cache** with no owner type |
| `66af8a84`/`07bcc0d9` (10-30/31) | uv just installed reported missing; checks ran machine's uv, Claude ran Forge's | `use_forge_path()` rewriting process PATH at main and after apply | **PATH as a hidden channel**; no `Env` value passed to the resolver; agent's PATH and Forge's PATH computed separately |
| `5c412018` (12-05) | agent got Forge's uv in a Poetry project | per-tool directories under `<cache>/path/`, PATH rebuilt from them | same as above; the notion "which Forge tools does this session expose" is spread over provisioner, CLI and hooks |
| `cf7979da` (12-05) | person's own rules needed a tool config layer | `local_config` (check), `local` (cli), `local_tools` (hooks): three readers of one layout, two walk rules | **No `ConfigLayers` type**; each consumer re-derives paths (and they already disagree: root-only in hooks) |
| `283b8810`/`b0678ae9` (12-03) | TypeScript installed under an alias, or only in a workspace package | `find_package` + `in_packages` + alias reading in engine/types.rs | **Package location is a third locator** (beside L1 and L7) with its own workspace walk |
| `2d7bff6d` (12-03) | person's `UV_PYTHON_DOWNLOADS=never` broke Forge's installs | env `unset` in uv.yaml installs data | correct fix in data; shows the **ambient environment leaks into Forge's processes** because there is no constructed child environment |

Pattern: 8 of 10 add a branch to one or two of the nine locator/policy sites, never to all, and
never introduce a type. The remaining two (LRU, uv env) patch infrastructure that has no owner.

---

## 3. Root causes (concept gaps)

1. **No resolution phase.** Specs (YAML) go straight to use. Missing: `ToolSpec` (validated,
   invariants enforced, illegal combinations unrepresentable) → `ResolvedTool` (one per tool and
   place per run).
2. **No provenance.** `ToolCmd {argv, bin}` loses *where it came from*, so later code guesses.
3. **Outcome-as-text.** Failures become `Note`s or `String`s at the point of detection, then are
   pattern-matched back (`n.kind == MissingTool`, `why.ends_with(...)`).
4. **Policy as ambient state.** Download permission, engine on/off, PATH, git exe, HOME: read
   where needed from env/globals instead of fixed once in a `RunPolicy` and passed.
5. **Shell boundary without a contract.** Check commands are shell; `ruff` becomes
   `forge_exec_tool ruff` → a new `claude-forge internal` process that re-derives everything
   from env vars. The only things crossing are env vars (`FORGE_TOOL_DOWNLOAD`, `FORGE_TMP`, …).
   Decisions cannot be "made once" unless they are *written* where the child reads them.
6. **Dialects as matches.** Config formats and output formats are handled by `match` in each
   consumer instead of one implementation per dialect.
7. **Two lifecycles hand-rolled.** Engine daemon and LSP hub each have their own start lock,
   liveness test and polling; neither has a state type.

---

## 4. Target domain model

Principles: one decision → one function returning one value; data from packs is validated into
types whose shape makes wrong combinations unrepresentable; everything outside the process goes
through a port; policies are values fixed at the composition root.

### 4.1 From pack data to a validated spec

```rust
// forge-packs (data layer). Deserialised YAML stays as is (schema-stable); a
// `TryFrom<Adapter> for ToolSpec` is the only consumer of the raw struct.

pub struct ToolName(Arc<str>);          // newtype; constructed only from a loaded adapter
pub struct OpName(Arc<str>);
pub struct Version(semver-ish, 3 ints); // parsed once; `cmp_version` becomes Ord

pub struct ToolSpec {
    pub name: ToolName,
    pub source: SourceSpec,              // replaces runner + pinned + fallback + verified + present
    pub naming: Naming,                  // named + run_by + direct + path_names + label
    pub driver: Option<Driver>,          // None = found and reported only (`python`)
    pub config: Option<ConfigSpec>,      // ToolConfig + ForgeConfig, see 4.4
    pub audit: Option<AuditSpec>,
    pub readers: IndexMap<OpName, Reader>,
    pub diagnostics: Option<Diagnostics>,
    pub supply: Option<Pin>,             // provision; version is THE pin
    pub services: Vec<ServiceSpec>,      // types_engine / lsp / mcp
    pub commands: IndexMap<String, Cli>, // guard grammar; a spec with only this is a CommandSpec
}

pub enum SourceSpec {
    /// The project's install (env bins, launchers, workspace hoisting).
    Project {
        environment: Option<Ecosystem>,
        packages: IndexMap<Ecosystem, String>,
        /// Where the project does not configure the tool, or only the machine has it:
        /// Forge's pin runs instead (ruff). Not an `Option<String>` beside `runner`.
        unconfigured: Unconfigured,      // enum { Skip, UsePin }
        node_runtime: bool,              // playwright; consumed only by Launcher selection
    },
    /// The executable on PATH; `pick` chooses which tool name; `present` how it counts.
    Path { pick: Vec<Pick>, counts: Presence /* Found | VersionCovered */ },
    /// Forge's pinned release only.
    Pinned,
}

pub struct Driver {
    pub ranges: Ranges,                  // validated: sorted, contiguous, last open
    pub version_query: VersionQuery,     // enum { Args(Vec<String>), PackageManifest, PerRun(Args) }
                                         //   PerRun replaces `plugin: true`
    pub usage: Option<UsagePattern>,     // compiled Regex
    pub ops: IndexMap<OpName, OpSpec>,   // declared once, with arity and io mode
}

pub struct OpSpec {
    pub arity: u8,                       // max {N}; today inferred from the union of templates
    pub io: OpIo,                        // enum { Files, Stdin, None }; replaces ends_with("-stdin")
    pub uses_base: bool,                 // today: scan for "{base}"
    pub settled_by_engine: Option<EngineOps>, // today: Adapter.engine.ops contains op
}
```

`Ranges::lookup(&Version, &OpName) -> OpSupport` keeps today's `OpLookup` (it is good),
renamed and with `Version`s.

Validation (in one `TryFrom`, replacing `Adapter::check` + `check_pins` + scattered tests):
pins agree with `supply.version`; ops named in `engine`, `audit.op`, `codes.op`, readers'
`first.op` exist in some range; `Project{unconfigured: UsePin}` requires `supply`.

### 4.2 Resolution: decided once per (tool, place) per run

```rust
/// Where an executable came from: recorded, never re-derived (kills `launched()` and the
/// `starts_with(root)` test).
pub enum Provenance {
    RepoInstall { env: Ecosystem },          // node_modules/.bin, .venv/bin, hoisted
    ActiveEnv { var: String },               // $VIRTUAL_ENV
    Launcher { manager: String },            // uv run --frozen, bun run --bun
    MachinePath,                             // PATH outside the repo
    ForgePin { state: Installed },           // Forge's cache
    PinOnPath,                               // PATH copy that says the pinned version
}

pub struct Exe {
    pub argv: Vec<String>,                   // words before the tool's own args
    pub identity: PathBuf,                   // what a version is cached against
    pub provenance: Provenance,
}

pub struct ResolvedTool {
    pub spec: Arc<ToolSpec>,
    pub name: ToolName,                      // after pick
    pub exe: Exe,
    pub version: Version,
    pub local_layer: Option<PathBuf>,        // the person's .forge/local/tools file, if any
}

pub enum Unavailable {
    NoAdapter,
    NotInstalled { looked: Vec<Provenance> },
    PinMissing { pin: Version, offline: bool, path_copy: Option<Version> },
    VersionUnreadable,
    NotCovered { found: Version, first: Version },
}

pub type Resolution = Result<ResolvedTool, Unavailable>;

/// The one place that answers "which binary, which version".
pub struct ToolResolver<'w> {
    world: &'w World,                        // ports: fs, proc, env (see 4.7)
    specs: &'w ToolSpecs,
    store: &'w dyn ToolStore,                // Forge's cache (Provisioner), read side
    versions: &'w VersionCache,
    policy: NetPolicy,
}

impl ToolResolver<'_> {
    pub fn resolve(&self, tool: &ToolName, place: &Place) -> Resolution;
}

/// A run's resolutions, keyed by (tool, place). Built lazily, memoised, serialisable.
pub struct ToolTable { entries: BTreeMap<(ToolName, PlaceId), Resolution> }
```

Then every consumer becomes a lookup:

```rust
impl ToolTable {
    pub fn get(&self, t: &ToolName, p: &Place) -> &Resolution;
    pub fn op(&self, t: &ToolName, p: &Place, op: &OpName) -> Result<BoundOp, OpRefusal>;
    pub fn is_present(&self, t, p) -> bool { self.get(t, p).is_ok() }   // has_tool
    pub fn label(&self, t, p) -> String;                                  // tool_label
}

pub enum OpRefusal {
    Unavailable(Unavailable),
    Cannot { tool: ToolName, version: Version, op: OpName, need: Option<Version> },
    CodeTooNew { code: String, since: Version },                          // audit's code-history gate
}
```

**Rendering**: `impl Display for Unavailable` / `OpRefusal` produces the person-facing sentence
in one place; `impl From<&OpRefusal> for NoteKind` gives the note kind; the audit maps
`OpRefusal` to its `AuditStatus` with one `match`. No more `n.kind == MissingTool` decoding or
`why.ends_with(...)`.

**Crossing the shell boundary.** The checker writes the run's `ToolTable` (serde) to
`$FORGE_TMP/tools.json` before spawning check shells; `claude-forge internal exec_tool|do|pinned`
reads it (keyed by tool + its cwd's place) and falls back to resolving only for a (tool, place)
the table lacks, then appends it. `FORGE_TOOL_DOWNLOAD` disappears: the `NetPolicy` is a field
of the persisted table. This is what makes "decided once per run" real, and it removes the
per-unit `git ls-files` + version-cache parse in readers.

### 4.3 Invocation, the one runner, raw output

```rust
pub struct Invocation {
    pub exe: Exe,
    pub args: Vec<String>,                   // op words filled + caller args + local layer
    pub cwd: PathBuf,
    pub stdin: Stdin,                        // enum { Null, Inherit, Bytes(Vec<u8>) }
    pub env: ChildEnv,                       // constructed, see 4.7: NO_COLOR, extra vars, unset
    pub timeout: Option<Duration>,
}

impl BoundOp {
    /// The only place that fills op templates ({1}, {args}, {base}, {file}, {dir}) and
    /// appends the person's layer. Replaces build_args + local_args + Run::words.
    pub fn invocation(&self, call: &OpCall) -> Invocation;
}

pub struct RawOutput { pub status: ExitStatus, pub stdout: Vec<u8>, pub stderr: Vec<u8>, pub took: Duration }
pub enum ExitStatus { Code(i32), Signal(i32), TimedOut, SpawnFailed(io::ErrorKind) }

pub enum OpOutcome {
    Ran(RawOutput),
    Rejected { why: String },                // usage error: the adapter does not fit
}

impl BoundOp {
    /// Runs through the Proc port and classifies a usage error. The 5 spawn sites become 1.
    pub fn run(&self, proc: &dyn Proc, call: &OpCall) -> OpOutcome;
}
```

Who executes an op (`forge_do`'s chain engine → reader → raw) becomes an explicit choice:

```rust
pub enum Backend<'a> { Engine(&'a EngineOps), Reader(&'a Reader), Raw }
impl BoundOp { pub fn backend(&self, scope: &RunScope) -> Backend<'_>; }
```

with `EngineOps::applicable(&ChangeSet) -> Result<Vec<DiagFile>, WhyNot>` holding the six
conditions now in `engine_do`.

### 4.4 Config places and Forge's layers

```rust
pub struct ConfigSpec {
    pub places: Vec<ConfigPlace>,            // ToolConfig.places, used also for placement
    pub dialect: Dialect,                    // enum { Toml{table: Option<TablePath>}, Json, EslintFlat }
    pub layering: Layering,
    pub base: Option<String>,
    pub create: String,
    pub replaces: IndexMap<KeyPath, KeyPath>,
    pub personal: Option<PersonalLayer>,     // local_arg + local_env, together
}

pub enum Layering {
    /// The project's config includes Forge's file (ruff extend, biome extends, eslint import).
    Include { file: String, key: Option<String>, list: bool, dot: bool },
    /// The tool includes nothing: Forge owns keys in the project's config (ty rules table).
    OwnedKeys { table: String, level: String },
}

pub struct PersonalLayer { pub arg: String, pub env: Option<String> }

/// One trait, three implementations: everything `tool_configs.rs` and `read_chain` match on.
pub trait ConfigDialect {
    fn forge_file(&self, base: Option<&str>, snippets: &[&str]) -> Option<String>;
    fn fresh_project_config(&self, include: &IncludeRef) -> String;
    fn ensure_included(&self, text: &str, at: Option<&TablePath>, inc: &IncludeRef)
        -> IncludeEdit;      // enum { AlreadyThere, Edited(String), Manual(String) }
    fn includes(&self, text: &str, at: Option<&TablePath>) -> Vec<String>;   // for read_chain
    fn read_as_json(&self, text: &str) -> Option<serde_json::Value>;
}

/// The resolved layers for (tool, dir): computed once, used by apply, the session and runs.
pub struct ConfigLayers {
    pub project: Option<FoundConfig>,        // file + table (place::tool_config_file)
    pub forge: Option<PathBuf>,              // .forge/tools/<file>
    pub personal: Option<PathBuf>,           // nearest .forge/local/tools/<dir>/<file>
}
pub fn layers(spec: &ConfigSpec, repo: &RepoLayout, dir: &RelDir) -> ConfigLayers;
```

`RepoLayout` owns the paths `.forge/tools`, `.forge/local/tools`, `.forge/adapters`
(today three constants in three crates plus literals). The SessionStart export uses
`layers(..).personal` for every tool dir, ending the root-only divergence.
`ty_config` in forge-ecosystems calls `layers()` instead of its own loop.

### 4.5 Provisioning as a state machine under a policy

```rust
pub enum NetPolicy { Allowed, CacheOnly { why: OfflineReason } }
pub enum OfflineReason { DisabledByEnv, HotPath /* after an edit, before a command */, Test }

pub enum InstallState {
    Absent,
    Incomplete,                              // dir without marker: rebuild
    Installed { exe: PathBuf },
    Failed { at: SystemTime, note: Note },   // remembered, so a hook does not retry every edit
}

pub trait ToolStore {                        // read side; used by the resolver
    fn state(&self, pin: &Pin) -> InstallState;
}

pub struct Provisioner<'w> { world: &'w World, catalog: Catalog, platform: Option<Platform> }
impl Provisioner<'_> {
    pub fn ensure(&self, pin: &Pin, policy: NetPolicy) -> Result<PathBuf, ProvisionError>;
    pub fn expose(&self, pins: &[&Pin]) -> PathDirs;   // <cache>/path/<tool>; replaces link_path_dir
}

pub enum ProvisionError {
    Offline(OfflineReason),
    NoAsset { platform: Option<Platform> },
    Download(DownloadError),
    Checksum { want: String, got: String },
    Installer { by: ToolName, last_line: String },
    Io(io::Error),
}
```

- `NetPolicy` is computed **once** in the composition root from (command, hook phase,
  `FORGE_NO_DOWNLOAD`) and passed down; it replaces the 7 sites in §1.7. The uvx fallback
  (tools.rs:254) becomes a `Provenance::Launcher` candidate *only* under `NetPolicy::Allowed`.
- `PathDirs` is a value: the hooks write it to `CLAUDE_ENV_FILE`; the resolver receives it as
  part of `ChildEnv`/`World.env` instead of the process PATH being mutated
  (`use_forge_path` and its `unsafe set_var` go away).
- Pins have one source: `ToolSpec.supply.version`. `pinned:`/`fallback:` in YAML become
  `source: pinned` / `source: project, unconfigured: use-pin` without a version, or the schema
  keeps them and validation asserts equality (no backward compat needed: change in place).

### 4.6 Servers as supervised services

```rust
pub struct ServiceSpec { pub kind: ServiceKind, pub socket: SocketName, pub start: StartSpec }
pub enum ServiceKind { TypesEngine { lang: Lang }, LspHub { language: String }, Mcp { server: String } }

pub enum ServiceState {
    Absent,
    Starting { by_pid: u32, since: Instant },
    Running { fingerprint: Fingerprint },    // today's `want`, a stable hash (sha256) of the config
    Stale { running: Fingerprint, wanted: Fingerprint },
    Failed(StartError),
    Disabled(DisabledBy),                    // FORGE_ENGINE=off, policy, tests
}

pub trait Supervisor {
    fn state(&self, svc: &ServiceSpec) -> ServiceState;
    fn ensure(&self, svc: &ServiceSpec, cfg: &ServiceConfig, wait: Duration) -> Result<Client, StartError>;
    fn stop(&self, svc: &ServiceSpec);
}
```

One start protocol (lock dir + pid + liveness through `Proc::alive(pid)` rather than spawning
`kill -0`), used by the engine daemon, the LSP hub and Serena's servers. `Disabled` is decided
from `RunPolicy.services` at the root, so `FORGE_ENGINE=off` (or a test policy) stops *every*
server start path, closing audit-6's leak. Server binaries come from `ToolTable` (L6 and L7 merge
into the resolver: an `LspCandidate` becomes an ordered list of `Provenance` candidates, the same
type the resolver already iterates).

### 4.7 Ports and the composition root

```rust
pub trait Proc: Send + Sync {
    fn run(&self, inv: &Invocation) -> RawOutput;
    fn spawn_detached(&self, inv: &Invocation) -> io::Result<u32>;
    fn alive(&self, pid: u32) -> bool;
}
pub trait Git: Send + Sync {
    fn toplevel(&self, cwd: &Path) -> io::Result<PathBuf>;
    fn ls_files(&self, root: &Path, q: &LsFiles) -> io::Result<Vec<String>>;  // NUL-separated
    fn run(&self, root: &Path, args: &[&str]) -> io::Result<RawOutput>;
}
pub trait Http: Send + Sync {
    fn download(&self, url: &Url, to: &Path, max: u64) -> Result<Sha256, DownloadError>;
    fn get_text(&self, url: &Url) -> Result<String, DownloadError>;
}
pub trait Fs: Send + Sync { /* read, write_atomic, is_exe, metadata, read_dir, canonicalize */ }

/// The ambient environment, read ONCE (replaces 37 Home::from_env and env::var in libraries).
pub struct Env {
    pub path: Vec<PathBuf>,
    pub active_envs: BTreeMap<Ecosystem, PathBuf>,  // VIRTUAL_ENV etc., by the ecosystem data
    pub git_exe: PathBuf,
    pub claude_env_file: Option<PathBuf>,
    pub vars: BTreeMap<String, OsString>,          // for ChildEnv construction
}
pub struct RunPolicy { pub net: NetPolicy, pub services: ServicesPolicy, pub phase: Phase }

pub struct World {
    pub proc: Arc<dyn Proc>, pub git: Arc<dyn Git>, pub http: Arc<dyn Http>,
    pub fs: Arc<dyn Fs>, pub clock: Arc<dyn Clock>,
    pub env: Env, pub home: Home, pub policy: RunPolicy,
}
```

Composition root (forge-cli `main` and `hook`), the only place that touches `std::env`:

```rust
fn world(cmd: &Cli) -> World {
    let env = Env::from_process();                     // one read of PATH, HOME, FORGE_*, VIRTUAL_ENV…
    let home = Home::from_env_vars(&env)?;
    let policy = RunPolicy::for_invocation(cmd, &env);  // net, services, phase: one match
    World { proc: Arc::new(RealProc), git: Arc::new(RealGit::new(&env)),
            http: Arc::new(HttpsOnly::new()), fs: Arc::new(RealFs), clock: Arc::new(SystemClock),
            env, home, policy }
}
// then: let specs = ToolSpecs::load(&world, repo)?;   // replaces Adapters::of globals
//       let store = Provisioner::new(&world);
//       let resolver = ToolResolver::new(&world, &specs, &store);
//       checker.run(&world, &resolver, …)
```

`RunPolicy::for_invocation` mirrors `forge_launcher::policy::on_missing` (launcher/policy.rs),
which is already the right shape: classify the invocation, return an enum, decide nothing else.

### 4.8 Test seams this yields (answers audit-6 §5.6 without new env vars)

| Need | Seam |
|---|---|
| Fake tools dir | `Env.path = vec![fixtures/bin]` and a `FakeStore` implementing `ToolStore` returning `Installed{exe: fixtures/bin/ruff}`; no PATH mutation, no `FORGE_TOOLS_DIR` |
| Offline | `RunPolicy.net = CacheOnly{Test}`: every provisioning path, uvx candidate, installer offer refuses with a typed `ProvisionError::Offline` |
| Mirror | `Http` impl rewriting the base URL, or a `MirrorHttp` serving from a directory (replaces `FORGE_FETCH_BASE_URL`) |
| No servers | `RunPolicy.services = Disabled(Test)`; `Supervisor` asserts no spawn |
| No real process | `ScriptedProc` mapping `Invocation` → `RawOutput` (the reader, usage-error and attribution logic become unit-testable without tempdirs) |
| No real git | `FakeGit` with an in-memory file list (pick conditions, ls-files) |
| Version cache | `VersionCache` over `Fs` + `Clock` (LRU tests without `SystemTime`) |
| Cache isolation | no process globals: each test builds its own `ToolSpecs`; `Adapters::of` BY_REPO goes |

---

## 5. Before → after, on real code

### 5.1 Three locators become one lookup (L1 `locate`, L2 `has_tool`, L3 `exec_tool`)

Before (abridged; check/adapters.rs:296-342, tools.rs:306-334, machinery.rs:136-165):

```rust
// L1
if let Some(pin) = &a.pinned { return Ok((tools.pinned(&a.tool, pin)?, pin.clone())); }
if let Some(pin) = fallback_pin(a, cwd, root) { return Ok((tools.pinned(&a.tool, pin)?, pin.into())); }
let cmd = match a.runner {
    Runner::Project => match (tools.project(root, cwd, &a.tool), &a.fallback) {
        (Some(c), Some(pin)) if !c.bin.starts_with(root) && !crate::tools::launched(&c) =>
            return Ok((tools.pinned(&a.tool, pin)?, pin.clone())),
        (Some(c), _) => c,
        (None, Some(pin)) => return Ok((tools.pinned(&a.tool, pin)?, pin.clone())),
        (None, None) => return Err(format!("{} is not installed", a.tool)),
    },
    Runner::Path => tools.on_path(&a.tool).map(ToolCmd::exe).ok_or_else(|| …)?,
    Runner::Pinned => tools.pinned(&a.tool, &a.verified)?,
};
let v = if crate::tools::launched(&cmd) || a.plugin { ask_version(&cmd, &args) }
        else { cached_version(&cmd.bin, &args, ask) }.ok_or_else(|| …)?;

// L2: the same tree again, without the "outside the repo" arm, with its own version ask
// L3: pinned → run_pinned (version from Adapter::builtin, "" if absent); Path → picked+on_path;
//     else tools.project(...) — no fallback, no provenance rule, no local layer
```

After:

```rust
impl ToolResolver<'_> {
    pub fn resolve(&self, tool: &ToolName, place: &Place) -> Resolution {
        let spec = self.specs.get(tool).ok_or(Unavailable::NoAdapter)?;
        let name = self.pick(spec, place);                         // pick evaluated once
        let exe = self.candidates(spec, &name, place)              // ordered by SourceSpec
            .find_map(|c| self.find(c, place))
            .ok_or_else(|| self.why_absent(spec, place))?;
        let version = self.versions.of(&exe, &spec.driver_version_query())?;
        Ok(ResolvedTool { spec: spec.clone(), name, exe, version,
                          local_layer: layers(..).personal })
    }

    fn candidates(&self, spec: &ToolSpec, name: &ToolName, place: &Place) -> Vec<Candidate> {
        match &spec.source {
            SourceSpec::Pinned => vec![Candidate::ForgePin, Candidate::PinOnPath],
            SourceSpec::Path { .. } => vec![Candidate::MachinePath(name.clone())],
            SourceSpec::Project { unconfigured, .. } => {
                let use_pin = *unconfigured == Unconfigured::UsePin;
                if use_pin && !place.configures(spec) { return vec![Candidate::ForgePin]; }
                let mut c = vec![Candidate::RepoInstall, Candidate::ActiveEnv, Candidate::Launcher];
                c.push(if use_pin { Candidate::ForgePin } else { Candidate::MachinePath(name.clone()) });
                c
            }
        }
    }
}

// L1, L2, L3, L9 are now:
table.get(tool, place)                     // Resolution
table.is_present(tool, place)              // has_tool
table.label(tool, place)                   // tool_label
```

The ruff "machine copy outside the repo" rule (e23460ee) is now the *absence* of
`MachinePath` from a `UsePin` project tool's candidate list: no path-prefix test, no
`launched()`. The version-cache bypass (`launched || plugin`) is `VersionQuery::PerRun` on the
spec or `Provenance::Launcher` on the exe, decided in `VersionCache::of`, one place.

### 5.2 Outcome as a type instead of a decoded note (builtins/domain.rs:148-190, adapters.rs:463-480, probe.rs:686-708)

Before:

```rust
// adapters.rs: detection renders text immediately
OpLookup::Cannot { need } => return Err(note(NoteKind::NotEnforced,
    format!("not enforced: {name} {version} cannot {op}{need}"))),
// domain.rs: the caller decodes the note back into a state
let r = match resolve(tool, op, args, &ctx) {
    Ok(r) => r,
    Err(n) if n.kind == NoteKind::MissingTool => return ToolRun::Missing(n.text),
    Err(n) => return ToolRun::Unsupported(n.text),
};
// probe.rs: the audit re-derives why from the adapter and the error string
let detail = if a.pinned.is_some() { … } else if fallback_pin(..).is_some() { … }
             else if why.ends_with("is not installed") { … } else { why };
```

After:

```rust
let op = match table.op(tool, place, op_name) {
    Ok(op) => op,
    Err(refusal) => return ToolRun::Refused(refusal),     // carries the typed reason
};
// rendering, once:
impl fmt::Display for OpRefusal { … }                      // "not enforced: ruff 0.1.10 cannot …"
impl OpRefusal { pub fn note_kind(&self) -> NoteKind { match self {
    OpRefusal::Unavailable(_) => NoteKind::MissingTool,
    OpRefusal::Cannot { .. } | OpRefusal::CodeTooNew { .. } => NoteKind::NotEnforced } } }
impl From<&OpRefusal> for AuditStatus { … }                // Skipped / Unavailable
```

The audit's "Forge runs its pinned X where the project does not configure it" explanation is
`Unavailable::PinMissing{..}`'s Display, written once.

### 5.3 Config dialects instead of `match fc.format` ×5 (cli/project/tool_configs.rs)

Before (tool_configs.rs:263-300, creating a config where none exists):

```rust
let after = match (fc.format, &inc.key) {
    (ConfigFormat::Toml, Some(k)) => format!("{k} = \"{rel}\"\n"),
    (ConfigFormat::Json, Some(k)) if inc.list => format!("{{\n  \"{k}\": [\"{rel}\"]\n}}\n"),
    (ConfigFormat::Json, Some(k)) => format!("{{\n  \"{k}\": \"{rel}\"\n}}\n"),
    (ConfigFormat::EslintFlat, _) => format!("import forge from \"{rel}\";\n\nexport default [...forge];\n"),
    _ => continue,
};
```
…and four more matches on the same triple in `setup_tool`, `local_file`, `include_in`, plus the
include-following in `probe.rs:read_chain` with its own idea of the key.

After:

```rust
let dialect = spec.config.dialect.imp();                   // &dyn ConfigDialect
match &spec.config.layering {
    Layering::Include(inc) => {
        files.insert(forge_file, dialect.forge_file(spec.config.base.as_deref(), &snippets)?);
        for dir in dirs {
            let edit = match layers(&spec.config, repo, dir).project {
                Some(found) => dialect.ensure_included(&read(&found)?, found.table.as_ref(), &inc.at(&found)),
                None => IncludeEdit::Create(dialect.fresh_project_config(&inc.at_new(dir))),
            };
            out.push(edit);                                // AlreadyThere | Edited | Create | Manual
        }
    }
    Layering::OwnedKeys { table, level } => out.extend(owned_keys(dialect, dirs, table, level)),
}
```

`(Json, None)`-style impossible pairs (today the `_ => continue` arm) disappear because the
dialect owns whether a key exists. `read_chain` calls `dialect.includes()`, so the reader and
writer of the include relation are the same code.

### 5.4 One download policy (cli/provisioning.rs, checker.rs:2060, engine.rs:256, mcp.rs:287)

Before:

```rust
// cli: tools(download) && !downloads_off(); builtins: env FORGE_TOOL_DOWNLOAD == "1";
// checker: env.insert(ENV_DOWNLOAD, "1") if phase == Stop; LocalTools.download and
// PinnedTools.download both consulted; engine: if download { ensure } else { pinned };
// mcp: resolve(), then if downloads_off() Err, then use_forge_path(), then ensure().
```

After:

```rust
// composition root
let policy = RunPolicy::for_invocation(&inv, &env);  // e.g. Hook(PostToolUse) → CacheOnly{HotPath}
// everywhere else
provisioner.ensure(pin, world.policy.net)?;          // the only door to the network
// child builtins read world.policy from $FORGE_TMP/tools.json, not from an env flag
```

The provisioning decision tree collapses to `RunPolicy::for_invocation`, a pure function with a
table test, like `launcher::policy::on_missing`.

---

## 6. Migration order (each step compiles and keeps behaviour; owner's go needed per memory rule "say before changing the engine")

1. **Types without behaviour change**: `Version`, `ToolName`, `OpName`; `Provenance` recorded on
   `ToolCmd` at construction in `LocalTools` (deletes `launched()`); `Display` for refusals.
2. **`ToolSpec` validation layer** (`TryFrom<Adapter>`), `SourceSpec` folding
   `runner/pinned/fallback/verified/present`; YAML changed in place (`source:`), schema regenerated.
3. **`ToolResolver::resolve` + `ToolTable`**, then rewrite L1-L3, L9 as lookups; L4/L6 via the
   table; delete `has_tool`, `fallback_pin`, `exe_version`'s duplicate path.
4. **Persist the table in `$FORGE_TMP`**; `internal` builtins read it; delete `FORGE_TOOL_DOWNLOAD`.
5. **`Invocation` + one `BoundOp::run`** through a `Proc` port; delete the 5 spawn sites' copies.
6. **`ConfigSpec`/`Layering`/`ConfigDialect`, `ConfigLayers`, `RepoLayout`**; rewrite
   tool_configs.rs, read_chain, hooks' local_tools, ty_config.
7. **`NetPolicy` + `InstallState` + `ProvisionError`**; delete `use_forge_path`, uvx side path
   under `Allowed` only.
8. **`Supervisor` + `ServiceState`**; engine and hub share one start protocol; L7 merges into the
   resolver.
9. **`World` and the composition root**; remove `Home::from_env` from libraries, remove the
   `Adapters::of`/`Formats::of` globals (pass `ToolSpecs`).

---

## 7. Design rules for contributors

1. **Resolve, then use.** No code outside `ToolResolver` may branch on `SourceSpec`, pins,
   PATH, provenance or version. Consumers take a `&ResolvedTool` or a `&ToolTable`. A new source
   rule is a new `Candidate`, added in `candidates()`, nowhere else.
2. **One decision, one function, one value.** If you are about to write a second `match` on the
   same enum (or the same `Option` pair) in another file, the first one should have returned a
   value. Grep for the field before adding a branch.
3. **Make wrong combinations unrepresentable.** Two `Option` fields of which exactly one must
   be set are an enum (`Layering`, `LspCandidate`'s project/tool/program). A bool that changes
   what another field means is an enum variant (`plugin` → `VersionQuery::PerRun`). A field that
   repeats another (`runner: pinned` + `pinned:`) is deleted.
4. **A single-tool field is a smell until it is a concept.** Before adding an adapter field for
   one tool, name the concept it is an instance of (provenance, version identity, launcher
   runtime) and put it in the type that owns that concept. Its branch lives in that type's one
   function.
5. **Failures are typed until rendered.** Return `Unavailable`, `OpRefusal`,
   `ProvisionError`, `StartError`; render to `Note`/text at the edge with `Display`. Never
   match on `NoteKind` or on message text to recover a state.
6. **Dialects are implementations, not matches.** A config or output format is a
   `ConfigDialect` / reader implementation; adding a format adds an impl, not arms in N files.
7. **The world enters through ports, once.** No `std::env::var`, `Home::from_env`,
   `Command::new`, `reqwest`/`ureq`, `SystemTime::now` in library crates. They take `&World`
   (or the one port they need). `std::env` is read in `Env::from_process()`; nothing mutates the
   process environment.
8. **Policies are values fixed at the root.** Network, services, phase: decided by
   `RunPolicy::for_invocation` and passed. A child process receives them in its run file, not as
   a new env flag.
9. **Decisions that cross the shell boundary are written, not re-derived.** If a builtin
   process needs a decision the checker made, the checker persists it in the run directory.
10. **No process-global caches of repository data.** Memoise in a value with an owner and a
    lifetime (`ToolSpecs`, `ToolTable`, `VersionCache`), passed explicitly.
11. **Lifecycles are state enums.** A server, an install, a download has a `…State` enum and one
    transition function; polling, locks and liveness live in that function only.
12. **The pack states it; Rust does not infer it.** Op arity, stdin mode, whether an op uses the
    base, which ops the engine settles: declared on the op in the pack, validated at load, never
    inferred from template text or op-name suffixes.

---

## Appendix: key file:line references

- Adapter model: `crates/forge-packs/src/adapter.rs:44 Runner, 184 ToolConfig, 240 ForgeConfig, 569 Adapter, 687 OpLookup, 724 lookup, 1094 Adapters::of`
- Locators: `crates/forge-check/src/adapters.rs:98 picked, 131 exe_version, 296 locate, 346 fallback_pin, 413 resolve, 432 resolve_words, 495 local_config, 534 run_do`; `crates/forge-check/src/tools.rs:79 elsewhere, 108 through_manager, 159 launched, 184 project, 239 pinned, 306 has_tool, 338 tool_label`; `crates/forge-check/src/builtins/machinery.rs:47 forge_do, 81 engine_do, 136 exec_tool, 168 run_pinned`; `crates/forge-check/src/builtins/domain.rs:148 run_env, 166 note-kind decode, 207 pinned`; `crates/forge-cli/src/mcp.rs:287 install, 441 hub_command, 501 hub_path, 561 which`
- Spawns: `adapters.rs:551`, `domain.rs:169`, `readers.rs:857`, `probe.rs:415`, `machinery.rs:35`
- Config layers: `crates/forge-detect/src/place.rs:44`, `crates/forge-ecosystems/src/python/untyped.rs:206`, `crates/forge-check/src/probe.rs:873 effective_on, 982 read_chain`, `crates/forge-cli/src/project/tool_configs.rs:45,86,132,224,383,493`, `crates/forge-hooks/src/events.rs:24`
- Provisioning/policy: `crates/forge-tools/src/provision.rs:150,171,181,439,453,563`; `crates/forge-cli/src/provisioning.rs:38,80,94,101`; `crates/forge-check/src/checker.rs:2060`; `crates/forge-check/src/engine.rs:206,256,367`; `crates/forge-launcher/src/lib.rs:45`, `policy.rs` (good model)
- Servers: `crates/forge-engine/src/lib.rs:370 ensure`; `crates/forge-engine/src/hub.rs:140,300,739`; `crates/forge-cli/src/mcp.rs:352 lsp`
- Diagnostics union: `crates/forge-check/src/diagnostics.rs:79,138`
- Tool-use derivations: `crates/forge-detect/src/tools.rs:90`, `crates/forge-check/src/probe.rs:35,193,205`
