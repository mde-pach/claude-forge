# Audit 3: architecture and module boundaries (claude-forge Rust workspace)

Read-only audit of `crates/*` at commit 3525c260 (main). Every number comes from `cargo metadata --no-deps`, grep, or small Python scans over `crates/*/src`. "prodLOC" means lines before a file's first `#[cfg(test)]`, with `keys/tests.rs` excluded. Pub-item usage counts match by name, so they are approximate (an upper bound on use, which makes "unused externally" a lower bound).

---

## 0. Sizes

| crate | src LOC | prodLOC | tests/ LOC | pub fn | pub struct | pub enum | pub trait |
|---|---:|---:|---:|---:|---:|---:|---:|
| forge-check | 17 282 | 14 842 | 3 683 | 247 | 51 | 9 | 4 |
| forge-packs | 16 604 | 15 579 | 3 417 | 284 | 243 | 54 | 1 |
| forge-extensions | 9 315 | 8 151 | 2 441 | 174 | 41 | 5 | 1 |
| forge-cli | 7 479 | 6 982 | 6 634 | 93 | 15 | 5 | 1 |
| forge-hooks | 6 264 | 5 968 | 4 178 | 90 | 20 | 3 | 1 |
| forge-ecosystems | 4 570 | 4 232 | 1 292 | 65 | 12 | 1 | 0 |
| forge-render | 4 417 | 4 007 | 568 | 64 | 35 | 2 | 1 |
| forge-guard | 4 108 | 3 793 | 910 | 67 | 15 | 2 | 1 |
| forge-detect | 3 770 | 3 148 | 1 868 | 78 | 14 | 1 | 0 |
| forge-engine | 3 390 | 3 078 | 0 | 67 | 25 | 9 | 2 |
| forge-helpers | 3 035 | 2 115 | 0 | 48 | 5 | 0 | 1 |
| forge-capabilities | 2 325 | 1 613 | 0 | 41 | 14 | 3 | 2 |
| forge-tools | 1 736 | 1 634 | 1 274 | 50 | 10 | 4 | 0 |
| forge-launcher | 1 226 | 900 | 320 | 16 | 3 | 6 | 1 |
| forge-core | 946 | 745 | 0 | 30 | 7 | 6 | 2 |
| forge-home | 644 | 464 | 0 | 31 | 6 | 2 | 0 |

Two crates, check and packs, hold 41% of the code. Two build scripts generate code: `forge-packs/build.rs` (870 LOC, which produces 9 `include!`d registries from `packs/`) and `forge-core/build.rs` (54 LOC, which scans `packs/` for grep table names).

---

## 1. Dependency graph

### 1.1 Actual graph (normal deps, from Cargo.toml)

The level is the longest path to a leaf. "→" lists direct forge deps; the reduced column drops edges already implied transitively.

```
L0  forge-core          (none)
L0  forge-home          (none)
L1  forge-packs         → core
L1  forge-launcher      → home
L2  forge-engine        → core, packs
L2  forge-helpers       → core, packs
L2  forge-tools         → core, home, launcher, packs
L3  forge-ecosystems    → engine, packs   (+core as dev)
L4  forge-detect        → ecosystems, engine, packs
L5  forge-guard         → core, detect, packs                       [reduced: detect]
L5  forge-render        → core, detect, ecosystems, launcher, packs, tools  [reduced: detect, tools]
L6  forge-capabilities  → core, guard, home, packs, tools
L6  forge-check         → core, detect, ecosystems, engine, guard, helpers, home, packs, render
L7  forge-extensions    → check, core, detect, ecosystems, helpers, home, packs, tools
L7  forge-hooks         → capabilities, check, core, detect, engine, guard, home, launcher, packs, render, tools
L8  forge-cli           → every other crate (15)
```

```mermaid
graph BT
  core[forge-core]; home[forge-home]
  packs[forge-packs] --> core
  launcher[forge-launcher] --> home
  engine[forge-engine] --> packs
  helpers[forge-helpers] --> packs
  tools[forge-tools] --> launcher & packs
  eco[forge-ecosystems] --> engine
  detect[forge-detect] --> eco
  guard[forge-guard] --> detect
  render[forge-render] --> detect & tools
  caps[forge-capabilities] --> guard & tools
  check[forge-check] --> guard & helpers & render
  ext[forge-extensions] --> check
  hooks[forge-hooks] --> caps & check
  cli[forge-cli] --> ext & hooks
```

The graph is a near-linear chain nine levels deep (L0 to L8), not a layered fan. Transitive forge-crate counts: hooks 13, extensions 12, check 11, capabilities 9, render 8. A change to `forge-packs` rebuilds 14 of the 16 crates.

Cargo has no real cycles. The cycles below exist "in spirit": a lower crate's design refers to a higher one, and doc comments say so.

### 1.2 Cycles in spirit (a lower crate names a higher crate as its counterpart)

| Lower crate (file:line) | Names | Why it matters |
|---|---|---|
| forge-core/src/tools.rs:6-7 | `forge_check::tools::LocalTools`, `forge_tools::PinnedTools` | A core trait is specified in terms of its implementers. |
| forge-packs/src/reader.rs:7 | `forge_check::readers` | The data model of readers sits in packs, its semantics in check. The two halves of one concept are split across L1 and L6. |
| forge-packs/src/roles.rs:3 | `forge_detect::roles` | The role definition is in packs, the evaluator in detect, and a third "Roles" lives in check/scope.rs:85. |
| forge-packs/src/ecosystem.rs:606 | `forge_ecosystems::names` | The build-time registry in packs is fulfilled by ecosystems (via `for_each_*` macros). This is fine as inversion, but the macros live in the loader crate. |
| forge-render/src/hooks.rs:109 | `forge_hooks::agents` | Render writes the hook entries that hooks interprets: protocol knowledge is shared, with no common owner. |
| forge-core/build.rs | scans `packs/**` for `table:` | The base crate couples at build time to pack content. |

### 1.3 Inverted dependencies (low-level depends on high-level)

1. **forge-check → forge-render** (forge-check/src/select.rs:13-14, probe.rs:16-17). The checker gets its rule selection from `forge_render::plan::plan()`. "Which rules apply here" is a resolution concept, and it lives in the output-writing crate. As a result check, hooks, cli (`tool_configs.rs:13`, `forge_render::plan::Plan`) and extensions (transitively) all depend on the renderer. The `ToolProbe` trait in render/report.rs:48, implemented in check/probe.rs, is a correct inversion, but it does no good while check also imports render.
2. **forge-detect → forge-engine** (forge-detect/src/deps.rs:77-83): detection calls `forge_engine::types::{PackageLayout, package_in}` to find an installed package version. That pulls the types-engine daemon crate (socket daemon, LSP hub, rpc) into L4 detection. `package_in` is a pure filesystem helper sitting in the wrong crate.
3. **forge-guard → forge-detect** (forge-guard/src/examples.rs:60). It exists only for the examples runner (`read_project_facts`). The guard parser and matcher, used on the PreToolUse hot path, inherits detect → ecosystems → engine.
4. **forge-render → forge-tools** (render/src/plan.rs:202-207, `Catalog::builtin()` for an MCP server's pin) and **render → forge-launcher** (hooks.rs:293 `hook_wrapper`, lock.rs:382 test). The planner depends on the downloader.
5. **forge-ecosystems → forge-engine**. Ecosystem code implements the engine's `TypesServer` trait (engine/src/types.rs:218), so the plug-in depends on the host crate. That direction is fine, but because `forge-engine` also contains the daemon, every consumer of ecosystems (detect, render, check) links the daemon.
6. **forge-capabilities → forge-guard** (capabilities/src/digest.rs:15): it uses the bash parser only. The parser is a reusable leaf hidden inside the guard crate.
7. **forge-extensions → forge-check** (36 refs: `forge_check::builtins::{whole, ToolRun, read_op}`, `readers::{Read, Call}`, `scope::GlobList`). Extensions are plug-ins, so a plug-in depending on its host's SPI is acceptable. But the SPI is check's whole public surface (300 pub items) rather than a narrow contract crate.

### 1.4 Grab-bag crates

- **forge-packs (16.6k, 532 pub items, 36 pub modules).** It holds the YAML DTO/schema model (`model.rs` 1918), the loader, validation, lint, cache, schema generation, and nine build-time registries. It also holds general utilities used everywhere: `glob`, `jsonc`, `yaml`, `version`, `formats`, `table`, `keys/path`. On top of that come engine sub-domains: MCP server orchestration knowledge (`mcp.rs` 879), the command grammar for the guard (`cli.rs` 684), permission matching (`permission.rs`), `moments`, `provision`, `offer`, `settings`, and the types-engine config (`types_engine.rs`). Every crate except home and launcher imports it (check 143 references, cli 75, detect 61, hooks 56, extensions 54). `forge-detect` even re-exports packs utilities (`pub use forge_packs::jsonc; pub use forge_packs::version as versions;`, detect/src/lib.rs).
- **forge-check (17k).** It holds the change set, git, ast-grep, grep, adapters (`forge_do`), readers, builtins machinery, the types-engine client, the tool probe for `forge status` (probe.rs 1186, a person-facing report), selection, `tool_settings`, scratch, shell, and examples. `checker.rs` is 2473 lines, with one `impl Checker` block of about 1930 lines (340-2268) and 74 fns: a god object.
- **forge-helpers (3k).** Its own lib.rs:1-8 describes it as leftover: "keys" assertions, config edits, and `util` (git change listing, JSON value helpers). `keys` belongs with the keys target (check); `edits` with apply/offers; `util` is miscellaneous.
- **forge-cli (7.5k).** It is a frontend but holds application logic: `project/offers/mod.rs` 1086, `project/apply.rs` 836, `project/tool_configs.rs` 716 (generating tool configs, with ESLint/ruff/Biome include rules), and `mcp.rs` 776 (a long-running MCP proxy with restart/replay). None of this is argument parsing.
- **forge-core.** Mostly shared vocabulary (`Finding`, `Note`, `Report`, `Severity`), but also: the builtin subprocess env protocol with I/O (`BuiltinCtx::from_env`, notes-file appends, core/src/builtin.rs:1-70), the "internals" regex built from pack data, `template`, `text`, and `examples` result types.

### 1.5 Crates too thin to justify separately (or mis-cut)

- **forge-home (644 / 464 prod).** It is a coherent leaf (paths, repo id, validation), so keep it, but it should be the only reader of `FORGE_HOME`/XDG. It is: core/home lib.rs:56-59.
- **forge-launcher (1.2k).** Coherent: a rustup-style exec plus a minimal lock reader. Keep it separate so the launcher binary stays small. Its separate `Lock` (launcher/lock.rs:24, which reads only `forge`) duplicating render's full `Lock` (render/lock.rs:147) is deliberate and documented. Keep it.
- **forge-capabilities (2.3k).** One feature (§20) plus a vendor HTTP client (`jev.rs`). It is plausible as a feature crate, but it should depend on a shell-parse leaf rather than on guard.
- **forge-helpers (3k).** It has no identity of its own. Dissolve it (see §5).
- **forge-engine vs forge-ecosystems.** The split is "generic daemon" versus "language servers". It is reasonable, but the shared types (`TypesServer`, `Diagnostic`, `DiagFile`, `PackageLayout`) should be a small contract module that does not drag in the daemon.

### 1.6 What each crate should own vs what it holds

| crate | Should own | Also holds (misplaced) |
|---|---|---|
| core | Findings/notes/report vocabulary, ports (traits) | builtin env protocol I/O (builtin.rs), pack-data-derived internals regex (build.rs) |
| packs | Pack DTOs, loading, validation, lint, schema | glob/jsonc/yaml/version/formats utilities; MCP orchestration data; command grammar; permission matching; offers/provision/settings registries |
| detect | Facts, activation, placement, roles evaluation | re-exports packs utilities; depends on engine for `package_in` |
| engine | Types daemon + protocol | `PackageLayout`/`package_in` (fs helper used by detect), `OneOrMany` duplicate (spec.rs:10) |
| render | Writing `.claude/*`, lock, pre-commit | **rule selection/plan** (used by check, hooks, cli); tool-catalog lookup |
| check | Running checks on a change | person-facing tool probe (probe.rs), `tool_settings` used by cli, plan selection glue, examples harness |
| guard | Bash parse + structural match | examples runner pulling detect; the bash parser that capabilities reuses |
| hooks | Hook event handling | duplicate `git_exe` (proc.rs:141), 106 direct `fs::` calls |
| cli | Arg parsing, composition root | apply/offers/tool-config generation/MCP proxy logic (~3.4k LOC) |

---

## 2. Public API surface

### 2.1 Per crate (name-based scan)

| crate | pub items | used by another crate | used by exactly one other crate | used only by own tests/ | no external use |
|---|---:|---:|---:|---:|---:|
| forge-packs | 532 | 370 | 161 | 8 | **154** |
| forge-check | 300 | 191 | 64 | 9 | **100** |
| forge-extensions | 212 | 120 | 30 | 16 | **76** |
| forge-render | 131 | 68 | 41 | 5 | 58 |
| forge-hooks | 122 | 67 | 15 | 5 | 50 |
| forge-cli | 112 | 56 | 12 | 1 | 55 |
| forge-engine | 100 | 95 | 32 | 0 | 5 |
| forge-detect | 95 | 64 | 26 | 3 | 28 |
| forge-ecosystems | 86 | 46 | 10 | 0 | 40 |
| forge-capabilities | 82 | 60 | 19 | 0 | 22 |
| forge-guard | 75 | 60 | 18 | 2 | 13 |
| forge-tools | 67 | 37 | 10 | 11 | 19 |
| forge-helpers | 53 | 47 | 12 | 0 | 6 |
| forge-core | 51 | 50 | 8 | 0 | 1 |
| forge-home | 39 | 31 | 9 | 0 | 8 |
| forge-launcher | 29 | 16 | 8 | 4 | 9 |

Roughly 640 pub items (about 30%) are never named outside their crate. They are candidates for `pub(crate)`; `unreachable_pub` would flag them. Workspace-wide `pub(crate)` use is minimal (check 5, packs 3, extensions 3; hooks is the exception at 23). `forge-extensions` exposes every pack module (`pub mod python; pub mod docker; ...`, lib.rs) although the registry calls them through generated code. `forge-cli` is a lib with 112 pub items because its `tests/` import it.

Single-caller pub items: 161 in forge-packs are used by exactly one other crate. This is the shape of a crate whose modules belong to their single consumers (for example `packs::cli` → guard/hooks only, `packs::permission` → hooks, `packs::reader` → check, `packs::types_engine` → engine/ecosystems, `packs::mcp` → cli/render/hooks).

### 2.2 Leaky types

- **`forge_packs::model::Rule` / `Target` (serde + schemars DTOs) are the domain model everywhere.** `Rule` (model.rs:544) carries `#[serde]`/`#[schemars(pattern)]` attributes, and a "added by the loader" section (model.rs:583) mixes raw YAML fields with resolved ones. `Target` (model.rs:731) is a 12-variant enum of raw YAML shapes. It flows unchanged into check (`ActiveRule { rule: Rule, … }`, checker.rs:38), guard (`GuardSpec = forge_packs::model::GuardTarget`, guard/rule.rs:35, which also re-exports `CommandMatch, Decision, GuardCheck, OneOrMany` from packs), hooks (`model::{CallMatch, Decision, History, Target}`, hooks/behaviour.rs:16), render and cli. A field rename in the YAML schema touches 6 crates. References to `forge_packs::` per crate: check 143, cli 75, detect 61, hooks 56, extensions 54, render 33.
- **`serde_json::Value` as an internal currency.** Pub fns with `Value` in their signature: packs 20, detect 11, engine 9, helpers 9, ecosystems 6, check 5. Config readers (helpers/util.rs: "small config parsers (JSONC, INI, YAML, TOML) that read into `serde_json::Value`") make untyped JSON the interchange format between detect, helpers, check and extensions.
- **`toml::Table` in the lock model** (render/lock.rs `pub tools: toml::Table`) is a format type in a domain struct.
- **Raw env protocol.** The builtin subprocess protocol is split: `FORGE_ROOT/BASE/CHANGED/RULE/SCOPE/NOTES/ACCEPTED` in forge-core/src/builtin.rs:22-35, while `FORGE_FILES/SNAPSHOT/ROLES/ATTRIBUTED/CHECKS/MODE/WS_ROOT/TMP` are in forge-check/src/builtins/mod.rs:44-66. Two crates define halves of one wire protocol.

### 2.3 Duplicated types and concepts

Same name, same concept, defined twice:

| Type | Locations | Note |
|---|---|---|
| `OneOrMany<T>` | packs/model.rs:179, engine/spec.rs:10 | Identical impl. Engine already depends on packs. |
| `git_exe()` | check/change.rs:650, hooks/proc.rs:141 | About 45 lines copy-pasted (FORGE_GIT, macOS shim, state-root fact file). |
| `write_atomic` | check/engine.rs:441, hooks/state.rs:34, packs/cache.rs:94 | Three implementations. |
| is-executable | core/text.rs:75 `is_exe`, tools/fsutil.rs:133, launcher/lib.rs:104, guard/ctx.rs:25 | Four. |
| ureq agent with platform TLS and proxy | tools/http.rs:95-103, capabilities/jev.rs:50-55, extensions/supply_chain/new_deps.rs:110 | Three HTTP clients, no shared network port. |
| repo-root discovery | home/lib.rs:442 `find_repo_root`, cli/check.rs:83 `repo_root`, cli/test_cmd.rs:103 `repo_root` (both shell out to `git rev-parse`) | |
| git file listing | detect/lib.rs:34 `list_repo_files` (git), helpers/util.rs:72, extensions/support/data.rs:105, extensions/support/cx.rs:58, extensions/docs/mentions.rs:35, render/precommit.rs:158, cli/staged.rs:23, cli/mcp.rs:171, cli/project/apply.rs:344,467, cli/project/status.rs:109 | 16+ direct `git` spawns, no Git port. |

Same name, different concept (confusing, worth renaming):

| Name | Locations |
|---|---|
| `Finding` | core/lib.rs:34 (agent finding), packs/lint.rs:81 (pack lint finding), re-exported as `forge_packs::Finding` |
| `Note` | core/lib.rs:114 (person note), launcher/note.rs:17 (launcher note enum, carried as `forge_hooks::Runtime::launcher_notes`) |
| `Severity` | core/lib.rs:25 (enum), packs/reader.rs:162 (reader config struct) |
| `Place` | detect/facts.rs:381 (workspace package), helpers/keys/mod.rs:33 (settings file place), packs/loader.rs:49 (tree + prefix); plus `detect::Site`, `detect::CheckPlace`, `packs::ConfigPlace`, `render::Placed`, `capabilities::Places` |
| `Lock` | launcher/lock.rs:24, render/lock.rs:147, packs/ecosystem.rs:420, check/builtins/lock.rs:111 |
| `Roles` | detect/roles.rs:55 (`type Roles = BTreeMap<String, EffectiveRole>`), check/scope.rs:85 (struct of patterns); plus `packs::RoleDefs`, `packs::Role` |
| `Tree` trait | packs/tree.rs:11 (pack dir tree), helpers/keys/mod.rs:80 (change view) |
| `TypesServer` | engine/types.rs:218 (trait), packs/types_engine.rs:80 (config struct) |
| `Checker` | check/checker.rs:185 (struct), hooks/checker.rs:67 (trait over it) |
| `EngineError` | capabilities/engine.rs:33, engine/lib.rs:145 |
| `Decision` | capabilities/engine.rs:24, launcher/lib.rs:51, packs model (re-exported by guard) |
| `Env` | ecosystems/lib.rs:202, extensions/offer.rs:23 (trait), hooks/lib.rs:81 |
| `Options` | check/checker.rs:122, extensions/lib.rs:104, packs/lib.rs:92, packs/cli.rs:58 |

In total, 63 type names are declared `pub` in two or more crates.

Parallel models of the core concepts:
- **Rule:** `packs::Rule` (raw), `check::ActiveRule`, `check::CheckRule`, `check::GrepRule`, `check::RuleScope`, `guard::GuardRule`, `hooks::{StoredGuardRule, StoredFileRule, StoredBehaviourRule, TestEditRule}`, `render::RuleStatus`, `cli::check::Selected`, `render::rules::Selected`. There is no single resolved "active rule" type shared by check, hooks and render.
- **Tool:** `packs::{Adapter, ToolConfig, ToolEntry, ToolOp, Tools, ToolTarget}`, `core::{ToolCmd, ToolResolver}`, `check::{LocalTools, AdapterTools, BuiltinTools, ToolRun, ToolOutput}`, `tools::{Catalog, PinnedTools, Provisioner}`, `detect::tools`, `render::ToolProbe`.
- **Place/Site:** listed above (8 types).

---

## 3. Cross-cutting concerns

### 3.1 Error handling

- `thiserror` is used in exactly one file (packs/src/error.rs:18). `anyhow` is used nowhere.
- 10 hand-written `impl std::error::Error` (detect roles/facts, check change, home ×2, launcher ×2, packs jsonc, render settings, tools http).
- `Result<_, String>` in production code: packs 68, ecosystems 39, check 34, cli 27, engine 13, extensions 13, render 10, guard 9. That is about 220 sites where errors are strings, so callers cannot match on them. Several error types are thin `String` newtypes: `RoleError(pub String)` (detect/roles.rs:58), `SettingsError(pub String)` (render/settings.rs:34).
- Panics in production code are rare. Production `.unwrap()` is 0 in every crate (the 22 in ecosystems are in an inline test module). `expect` appears 2-31 times per crate. That is good discipline, enforced only by review and clippy `-D warnings` (ci.yml:39). There is no `unwrap_used` lint.
- The domain rule "Forge's own failures are notes, never failing findings" is consistent (core lib.rs, check lib.rs, engine `judge`). It is implemented by convention in each crate, not by a type (no `ForgeFailure → Note` conversion trait).

### 3.2 I/O and process spawning

Production code (before `#[cfg(test)]`):

| crate | `fs::` calls | `Command::new` | env reads |
|---|---:|---:|---:|
| forge-check | 145 | 15 | 7 |
| forge-hooks | 106 | 6 | 4 |
| forge-cli | 72 | 12 | 14 |
| forge-ecosystems | 38 | 4 | 2 |
| forge-tools | 32 | 2 | 1 |
| forge-extensions | 27 | 4 | 1 |
| forge-engine | 23 | 3 | 2 |
| forge-detect | 17 | 2 | 1 |
| forge-packs | 14 | 0 | 0 |
| others | ≤9 | ≤2 | ≤5 |

Process spawns are spread over 11 crates: `git` ~20 sites, `/bin/sh` (check/shell.rs:158, check/builtins/machinery.rs:218, render/precommit.rs:717,793), tool argv (check/adapters.rs:115,551, check/readers.rs:857, check/probe.rs:415, check/builtins/domain.rs:169, check/builtins/machinery.rs:35, cli/project/offers/mod.rs:900), `kill` (engine/lib.rs:407, hooks/proc.rs:75), `ps` (hooks/events.rs:702), `claude` (cli/project/mod.rs:323), servers (engine/hub.rs:300, engine/lsp.rs:39, ecosystems).

Existing seams (ports) are partial:
- `core::tools::ToolResolver` (core/tools.rs:33): where a tool is. Good.
- `guard::Lookup` / `FsLookup` (guard/ctx.rs:11): fs existence checks for the guard. Good.
- `hooks::Checker` trait plus `NoChecker` (hooks/checker.rs:67), `hooks::Env` "kept apart from std::env for tests" (hooks/lib.rs:79), `capabilities::Engine` / `Scripted`, `capabilities::Judge`, `launcher::Fetcher` / `NoFetcher`, `render::report::ToolProbe`, `check::astgrep::TypeOracle`, `check::builtins::{CheckBuiltin, BuiltinTools}`, `helpers::keys::Tree`, `packs::tree::Tree`, `engine::rpc::Protocol`, `engine::types::TypesServer`.
- **Missing:** filesystem (beyond guard's lookup), process runner, git, clock, and HTTP ports. As a result, integration tests build real temp repos (215 `tempdir()`/`TempDir::new` sites; 16 test files spawn real `git`) and gate real-tool and network paths behind env flags (`FORGE_TEST_UPSTREAM`, `FORGE_TEST_NETWORK`, ..., CONTRIBUTING.md:20).

### 3.3 Global state

- About 40 regex `LazyLock`s. Harmless.
- Process-wide mutable caches keyed by repository path: `packs::adapter` `PARSED`/`BY_REPO` (adapter.rs:1010,1095), `packs::cli::PARSED` (cli.rs:570), `packs::builtin_data::BUILTIN` (Mutex<HashMap>, builtin_data.rs:75), `detect::facts::PLACES` (facts.rs:467), `check::diagnostics::BY_ROOT` (diagnostics.rs:139). In the one-process-per-hook model these are fine. In a test binary they are shared across tests and never invalidated: a test that edits an adapter in a temp repo whose path gets reused could see stale data. They also block a future long-running mode (MCP proxy, daemon).
- `OnceLock<PathBuf>` git exe ×2 (above), memoized forever per process.
- `thread_local!` in guard/parse.rs:218 (tree-sitter parser reuse). Fine.

### 3.4 Environment variables

There are 47 distinct `FORGE_*`/`CLAUDE_*` names. Direct `env::var` reads appear in 13 crates (46 sites). The hooks crate centralises its own reads in `Env::from_process()` (hooks/lib.rs:109). No other crate does: `Home::from_env()` is called 25× in cli, 10× in check (readers.rs:480,930; change.rs:667; adapters.rs:183; engine.rs:100,337,354; machinery.rs:118,336; examples.rs:284), and once each in hooks and launcher. Library code deep in check resolves the user's home on its own instead of receiving a `Home`. `FORGE_GIT` is read in two places (the duplicated `git_exe`), and `PATH` in 7.

### 3.5 Config loading paths

- Packs: `forge_packs::load`, `load_builtin`, `load_project_config`, plus a parsed-tree cache (`cache.rs`, keyed by `FORGE_PACKS_BUILD_ID`).
- `forge_packs::load_builtin(Options::default())` is called ad hoc from hooks (2), extensions (4), and cli. Builtin data is read lazily through globals (`builtin_data::builtin`, `roles::builtin`, `ecosystem::builtin`, `adapter` registry, `mcp` ALL, `settings` ALL). There is no single "Loaded world" value threaded through: each layer reaches for a global or reloads.
- Lock: `render::lock` (full) and `launcher::lock` (minimal) by design.
- Project config: `forge.yaml` via `packs::load_project_config` (used by check/select.rs, ecosystems, cli).

---

## 4. Domain content hardcoded in Rust

The scan covered string literals of tool, language and manifest names in production code. Engine crates are largely clean: no rule ids or pack paths appear as literals outside forge-extensions and forge-ecosystems (scan of `"python/…"`, `"docker/…"` and similar found 0 hits). `forge-tools` is generic as documented (tools/lib.rs:5-7).

Findings, in order of how much they break the "Forge is the engine" principle:

1. **ESLint flat-config format in the engine.** `ConfigFormat::EslintFlat` (packs/adapter.rs:225-233) and `eslint_include` (cli/project/tool_configs.rs:571-576, with literal JS shapes `"tseslint.config("`, `"defineConfig(["`, `"module.exports = ["`). This is one tool's config dialect in the loader enum and the CLI. It is pack code and should be a declared `offer_code`/extension, or a generic "js-array-export" format described by data.
2. **The capability engine vendor (TypeSafe "Jev") is hardcoded.** capabilities/jev.rs (408 LOC: `POST /v1/systemone`, `noul` question shape) and `CAPABILITY_MODEL = "jev-1.14.0"` (tools/catalog.rs:71, inserted into `forge.lock` by `lock_pins`, catalog.rs:78). A third-party service and its model pin are engine code, while every other pinned tool comes from adapter `provision` data.
3. **The linked grammar list is duplicated in three places:** `GRAMMARS` (packs/language.rs:20: python, typescript, tsx, yaml), `astgrep::grammar` (check/astgrep.rs:20-26), and `lang_key` (check/checker.rs:2338-2341). This is unavoidable insofar as grammars are compiled in, but it should be one table owned by the crate that links ast-grep.
4. **Shell builtin word list** `SHELL_SETUP` (capabilities/digest.rs:84: `cd, pushd, export, source…`) and `CWD_AGNOSTIC_HELPERS` (detect/tools.rs:141). These are shell semantics, so arguably engine. They are fine, but they would sit better next to the bash parser.
5. **`.forge`/`forge.lock`/`forge-user.lock` literals** (hooks/guard.rs:357) are Forge's own files. Acceptable.
6. **forge-ecosystems (4.2k prod) and forge-extensions (8.2k prod) are, by design, "pack code in Rust".** They contain `"pyproject.toml"`, `"tsconfig.json"`, `"site-packages"`, `"node_modules"`, `"uv"`, `"poetry"`, `"npm"`/`"pypi"` protocols (extensions/supply_chain/new_deps.rs:91,125,335,358), `"helm"`, `"alembic"` and so on: 35 literal hits in production code. CONTRIBUTING.md:38-42,58 sanctions this ("one tool's quirk, or real parsing, is code the pack declares"). The architectural issue is not the literals but placement: these modules live in the workspace with full access to every engine crate. Nothing stops them reaching past the declared contract (extensions import `forge_check::builtins::*`, `forge_detect::deps::Deps`, `forge_helpers::*`, `forge_tools::Catalog`, `forge_packs::load_builtin`). There should be a narrow "pack-code SDK" crate that is the only thing they may depend on.
7. **forge-core/build.rs** reads `packs/**` to bake grep table names into the internals regex. The base crate knows pack layout. It should move to forge-packs' build (which already scans `packs/`) and be exposed as data.

---

## 5. Proposed target architecture

### 5.1 Principles

- Dependencies point down only. Each layer exposes a narrow API and depends on ports (traits), not on effects.
- Raw YAML DTOs stay in the pack-format layer. Everything above it works on resolved domain types.
- One composition root (forge-cli `main`/`hook`), which builds the real adapters (fs, process, git, http, home, env) and injects them.
- Pack code (ecosystems, extensions) depends only on an SDK crate, never on engine internals.

### 5.2 Target layout

```
L0  foundation
    forge-core        Finding, Note, Report, Severity, ids, OneOrMany, text/template,
                      error types (thiserror), the PORTS:
                        Fs, Proc (spawn/output with timeout), Git, Http, Clock, EnvVars,
                        ToolResolver; ForgeFailure→Note
    forge-util        (new, or folded into core) glob, jsonc, yaml-strict, toml/ini readers,
                      version ranges (from forge-packs), write_atomic, is_exe, shell-word parse
                      (the tree-sitter bash parser lifted out of forge-guard)
    forge-home        unchanged (paths, repo id); the only reader of FORGE_HOME/XDG

L1  pack format
    forge-packs       DTOs + schema + loader + validate + lint + cache + build-time registries.
                      Exposes `Loaded` (the world). No utilities, no mcp/permission/grammar logic.

L2  domain / resolution  (pure: inputs in, decisions out; fs only through ports)
    forge-model       (new) resolved domain types: ActiveRule (one type for check/hooks/render),
                      Target kinds as resolved structs, Tool/Adapter view, Place/Site, Roles,
                      LockModel. Converts from packs DTOs once.
    forge-detect      facts, activation, placement, roles evaluation (package_in moved here)
    forge-plan        (new; render/plan.rs + render/rules.rs + check/select.rs) which rules apply,
                      where, enforced by what. Consumed by render, check, hooks, cli.
    forge-guard       structural matcher over parsed commands (examples runner moved out)

L3  pack-code SDK + pack code
    forge-sdk         (new) the extension and ecosystem contract: Ext/CheckCtx, RunFn, Declared,
                      data_of, TypesServer/Diagnostic/DiagFile, LockFn/FormFn, Report helpers.
                      Depends on core, util, model only.
    forge-ecosystems  depends on forge-sdk only
    forge-extensions  depends on forge-sdk only (mods pub(crate); registry via build-time macros)

L4  services (effects through ports)
    forge-check       change set, ast-grep/grep, adapters/forge_do, readers, builtins machinery.
                      Split checker.rs into stages/{format,lint,typecheck,check}.rs + attribution.rs
                      + ratchet.rs. probe.rs moves to forge-status (or render).
    forge-engine      daemon/hub/lsp/rpc (protocol types live in forge-sdk)
    forge-render      writes .claude/*, lock, settings, pre-commit; gets a Plan, never computes one
    forge-tools       provisioning; implements Http port; uses launcher's Fetcher port
    forge-capabilities gates + engine trait; the Jev client becomes an adapter behind Http
    forge-launcher    unchanged

L5  application
    forge-app         (new, or a module tree in forge-hooks + forge-cli split) apply, offers,
                      tool_configs, status/report, test, mcp proxy: the use cases currently in
                      forge-cli/project/* and forge-cli/mcp.rs
    forge-hooks       hook events, on top of check/guard/capabilities via traits (already has
                      Checker/Env/Engine seams)

L6  frontend / composition root
    forge-cli         clap + wiring only (Registry of extensions, real port impls)
```

```mermaid
graph BT
  core & util & home
  packs --> core & util
  model --> packs
  detect --> model
  plan --> detect
  guard --> model & util
  sdk --> model & util
  eco[ecosystems] --> sdk
  ext[extensions] --> sdk
  check --> plan & guard & sdk
  engine --> sdk
  render --> plan
  tools --> core & home & launcher
  caps[capabilities] --> guard & core
  app --> check & render & tools & caps & engine
  hooks --> check & guard & caps
  cli --> app & hooks & eco & ext
```

What merges, splits and moves:
- **Dissolve forge-helpers.** `keys` goes to check (it is the keys target), `edits` to app (offers/apply), the `util` readers to forge-util.
- **Split forge-packs:** utilities go to forge-util. `mcp`, `permission`, `cli` (command grammar) and `moments` keep their DTO/data part in packs, while the matching logic moves to the consumer (guard for grammar, hooks for permission/moments, app for mcp).
- **Extract forge-plan** from render (plan.rs, rules.rs), with check/select.rs as its consumer adapter. This removes the check → render inversion.
- **Extract forge-sdk** from check's builtins SPI and engine's TypesServer types. This removes ecosystems → engine and extensions → check, and lets detect drop engine.
- **Move the guard examples runner** to forge-check/examples (or forge-app's `test` use case). Lift the bash parser to forge-util so capabilities stops depending on guard.
- **forge-model:** one `ActiveRule` replacing `check::ActiveRule`, `hooks::Stored*Rule`, `render::RuleStatus` and `cli::Selected`. Rename the colliding types (lint `Finding` → `LintFinding`, launcher `Note` → `LaunchNote`, reader `Severity` → `LevelMap`, the three `Place`s → `WorkspacePackage`/`SettingsLocation`/`TreeMount`).
- **Ports in forge-core:** `trait Proc` (spawn with argv/env/cwd/timeout; used by check/adapters, shell, engine, ecosystems), `trait Git` (one impl owning `git_exe`, rev-parse, ls-files, diff; replaces about 20 spawn sites), `trait Fs` (read/write/exists/atomic; start with check and hooks, which have 251 calls between them), `trait Http` (tools, capabilities, extensions' registry), `trait EnvVars` (generalise `hooks::Env`). Pass `&Home` explicitly instead of `Home::from_env()` in libraries.
- **Errors:** adopt `thiserror` per crate (one `Error` enum per crate at L1-L4), keep `String` only at the CLI boundary, and add a `From<Error> for Note` where a failure becomes a person-facing note.

### 5.3 Mechanical enforcement

1. **cargo-deny `[bans]` with `wrappers`.** Deny `forge-render` except for `forge-app`/`forge-cli`; deny `forge-engine` except for `forge-cli`/`forge-hooks`/`forge-app`; deny `forge-check` in `forge-extensions`; and so on. `deny.toml` does not exist today.
2. **A workspace layering test** (`tests/layers.rs` at the root, or an xtask). It runs `cargo metadata`, assigns each crate a layer number from a table, and fails if any normal dependency points to an equal or higher layer, or if a crate in `{ecosystems, extensions}` depends on anything but `forge-sdk`/`forge-core`/`forge-util`. That is about 60 lines, runs in CI, and needs no extra tool.
3. **`[workspace.lints]`** with `rust.unreachable_pub = "warn"`, `clippy.unwrap_used = "deny"` (prod), `clippy.disallowed_methods` for `std::process::Command::new`, `std::env::var`, `std::env::var_os` and `forge_home::Home::from_env`, allowed only in the port-implementation modules via `#[allow]`. Add `clippy.disallowed_types` for `serde_json::Value` in public signatures of L2+ (or a review rule).
4. **A grep test against domain literals.** Extend the existing internals idea: a test that scans `crates/*/src` (excluding ecosystems/extensions and `#[cfg(test)]`) for tool and manifest literals from the packs' adapter and language tables, and fails if one appears. This enforces "Forge is the engine" without human review.
5. **cargo-machete / `cargo udeps`** in CI to catch dead edges (for example forge-cli has `forge-core` and `forge-capabilities` listed in both deps and dev-deps).

### 5.4 Migration sequence (each step builds, tests stay green, no behaviour change)

1. **Guardrails first.** Add the layering test in report-only mode, encoding today's graph as the allowlist, plus `[workspace.lints] unreachable_pub = "warn"`. Freeze the current edges so nothing new gets worse. Very low risk.
2. **De-duplicate leaf helpers.** Move `git_exe`, `write_atomic`, `is_exe`/`is_executable`, `OneOrMany`, repo-root discovery and the ureq agent builder into forge-core/forge-util; delete the copies (check/change.rs:650, hooks/proc.rs:141, cli/check.rs:83, cli/test_cmd.rs:103, engine/spec.rs:10…). Purely mechanical.
3. **Extract forge-util from forge-packs** (glob, jsonc, yaml, version, formats, table, keys/path) and from forge-guard (bash parse). Re-export temporarily from the old paths, then remove the re-exports in the same PR series. Since no backward compat is required, a direct rename is acceptable. Capabilities drops its guard dependency.
4. **Move `package_in`/`PackageLayout`** from engine to detect (or util). Detect drops engine. Move `forge_guard::examples` to check/examples or the `test` use case; guard drops detect.
5. **Extract forge-plan** (render/plan.rs + rules.rs + check/select.rs). Check, hooks and cli depend on plan; check drops render. Move check/probe.rs (person-facing) next to render/report.rs.
6. **Introduce forge-sdk** with the extension/ecosystem contract (Ext, RunFn, Declared, data_of, ToolRun, read_op, Read/Call reader types, TypesServer/Diagnostic/DiagFile, Form/Lock/Prepare fns). Point extensions and ecosystems at it. Then ban everything else for those two crates in the layering test. Make extension modules `pub(crate)`.
7. **Ports.** Add `Proc` and `Git` traits in core, with real impls in one adapter module. Convert check (15 spawns) and hooks (6) first, then cli/render/extensions. Thread `&Home` and an `EnvVars` snapshot from the composition root. Turn on `disallowed_methods`.
8. **Resolved model.** Introduce forge-model's `ActiveRule` and resolved target structs, converted once from packs DTOs. Migrate check (the `ActiveRule { rule: Rule }` wrapper) first, then hooks' stored rules, then render. Rename the colliding type names.
9. **Split the big modules.** checker.rs's 1930-line `impl Checker` becomes per-stage modules; packs/model.rs is split per target kind. Move cli/project/{apply, offers, tool_configs} and mcp.rs into forge-app. Move EslintFlat into pack code.
10. **Errors.** Add per-crate `thiserror` enums, replacing `Result<_, String>` in packs (68), ecosystems (39) and check (34) first.
11. **Flip the layering test** from report-only to enforcing, and add the cargo-deny bans.

Order rationale: steps 1-4 cut the worst transitive weight (guard, capabilities and detect stop pulling engine/daemon and detect/ecosystems) and are mechanical. Step 5 removes the one real inversion. Step 6 secures the "packs are code" boundary. Steps 7-10 are the larger refactors and can run in parallel per crate once the boundaries exist.
