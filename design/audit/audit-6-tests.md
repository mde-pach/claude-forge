# Audit 6: the test suite of the claude-forge workspace

Repo: `/Users/maximedepachtere/project/claude-forge` at `main` (3525c260). Read-only audit; date 2026-12-05.
Measured on the owner's Mac with other agents running clippy on the same `target/` simultaneously, so the absolute times are somewhat inflated. The relative weights are reliable.

---

## 0. Headline numbers

| Metric | Value |
|---|---|
| `#[test]` functions | **804** = 329 inline unit tests (in 137 `src/` files) + 475 integration tests (in `crates/*/tests/`) |
| Test executables linked by `cargo test --workspace` | **78** (16 lib unit-test binaries + 2 bin unit-test binaries + **60** `tests/*.rs` binaries), plus 16 doc-test runs that hold **0** doc tests |
| Size of those 78 executables | **2.1 GB** in total, mostly 50–62 MB each: every `tests/*.rs` statically links the whole graph (packs, tree-sitter, ast-grep, ureq, …) |
| `cargo test --workspace --no-run` (deps warm, all 16 workspace crates recompiled = what any change to forge-core/forge-packs causes) | **67 s** wall (160 s user) |
| `cargo test --workspace --no-fail-fast` (build already fresh) | **351 s wall** (5 min 51 s); the binaries' own "finished in" times sum to 346 s. Cargo runs binaries one after the other, so wall time ≈ the sum |
| Share of execution spent in **forge-cli's 4 CLI test binaries** (`hook`, `spec_cli`, `check`, `apply`) | **223 s of 346 s (64 %)** |
| Share in **5 individual tests** | ~210 s serial (see §3.3); `hook::context_that_no_longer_holds_is_retracted_once` alone takes 55 s |
| All 329 unit tests together | ~12 s |
| cargo-nextest | **not installed** (`cargo nextest`: no such command) |
| Snapshots (insta) | 7 files (6 × `forge-cli/tests/snapshots/apply__<sample>.snap`, 3,922 lines in total; 1 in forge-packs) |
| Last 2 months | 958 commits. 301 touch some crate's `src/`. **186 touch `src/` and `tests/` of the same crate in the same commit (62 % of src-touching commits).** The 6 apply snapshots were rewritten in **59–73 commits each** |
| Hermeticity claim (spec §14: "no network, and no tool from the machine unless…") | **False in practice**: the default `cargo test` provisions uv, ty, ruff and bun into fresh `FORGE_HOME`s, runs `npm install @biomejs/biome`, starts `ty server`/`tsserver`/`typescript-language-server`, and runs `uvx`-pinned tools. CI installs uv and bun so that this happens |

---

## 1. Inventory

### 1.1 Per crate

Columns: unit = `#[test]` in `src/` (files with tests); integ = `#[test]` in `tests/`; bins = `tests/*.rs` files, each one a separate link; exec = sum of the "finished in" times of the crate's test binaries, in seconds; surface = what the tests drive.

| Crate | unit (files) | integ | bins | snaps | fixtures | shared helpers | exec s | Surface exercised |
|---|---|---|---|---|---|---|---|---|
| forge-capabilities | 17 (10) | 0 | 0 | 0 | `tests/fixtures/transcript.jsonl` (used by unit tests) | – | 1.5 | internal fns only |
| forge-check | 64 (25) | 85 | 9 | 0 | – | none; `git`/`put`/`rule` duplicated per file | 6.3 (+1.2 unit) | crate pub API, deep: `Checker`, `ActiveRule`, `Options`, `change::ChangeSet`, `adapters::locate/exe_version`, `astgrep::target_of`, `probe::audit_target`, `tool_settings::toml_file/json_object`, `output::person_text/accept_hint` |
| forge-cli | 13 (8) | 106 | 8 | 6 | `tests/fixtures/old-layout`, `fixtures/samples/*` (6 repos, 368 KB) | none; **6 different `Sandbox` structs** (apply, hook, spec_cli, e2e, check, forge_test) each with its own env hygiene | **231** | **the binary** (`CARGO_BIN_EXE_claude-forge`): argv, env, fs, exit code, stdout/JSON; `hook <event>` JSON on stdin/stdout |
| forge-core | 9 (5) | 0 | 0 | 0 | – | – | 0 | internal |
| forge-detect | 19 (6) | 37 | 2 | 0 | inline strings | – | 8.1 | pub API: `facts::workspace_dirs/workspace_places/read_project_facts/is_library`, `when_holds`, `roles` |
| forge-ecosystems | 22 (8) | 14 | 3 | 0 | – | – | 15.5 | pub API `types_code`, `forge_engine::{serve,socket_addr,types}`; **real ty/tsc servers via uvx/bun** (skip if missing) |
| forge-engine | 13 (6) | 0 | 0 | 0 | – | – | 2.1 | internal |
| forge-extensions | 42 (19) | 16 | 8 | 0 | `tests/fakes/` (12 fake tool scripts) | **3 near-duplicate common modules**: `code_common` (346 lines), `data_common` (540), `infra_common` (427); each has its own `git`, `write`, `repo`, `options`, `pack_cases` | 40.7 (+4.5 unit) | `forge_extensions::run`, `builtins`, `support::*`, plus forge_check internals. **`data_common` re-implements Forge's scope matching** (`expand`, `list_match`, `in_scope`, `when_changed` on top of `forge_packs::roles::default_patterns`) |
| forge-guard | 11 (5) | 18 | 4 | 0 | `common/corpus_data.rs` | `common/mod.rs` | 2.9 | `forge_guard::parse`, `examples::run` |
| forge-helpers | 19 (4) | 0 | 0 | 0 | – | – | 0 | internal (`keys/tests.rs`) |
| forge-home | 11 (1) | 0 | 0 | 0 | – | – | 0 | internal |
| forge-hooks | 11 (7) | 93 | 2 | 0 | inline | none (one 3,093-line file) | 12.4 | in-process `forge_hooks::run(&Runtime, event, stdin)` with a **hand-written `Fake` implementing the internal 7-method `Checker` trait**, a struct-literal `Env` and `Runtime`, `state::read_notes/record_notes`, `agents::install` |
| forge-launcher | 14 (5) | 8 | 3 | 0 | – | – | 0.8 | `parse_lock`, `hook`, the `exec` path |
| forge-packs | 44 (18) | 58 | 11 | 1 | inline YAML | none; `load(`/`write(` duplicated | 12.7 | 25 distinct paths: `load`, `model::*`, `loader`, `adapter::parse`, `yaml::parse_strict`, `provision::builtin_pins`, `model::synthesized_checks`, `keys`, `lint::render`, … |
| forge-render | 15 (6) | 13 | 3 | 0 | – | – | 1.5 | `context`, `rules`, `plan` |
| forge-tools | 5 (4) | 27 | 7 | 0 | – | `common/mod.rs` (local HTTP server) | 2.3 | `catalog`, `fsutil`, `forge_release::asset_name`, `archive::set_executable`, `append_path_export`; `install.sh` and the `npm/` wrapper as scripts |
| **Total** | **329 (137)** | **475** | **60** | **7** | | **~26,800 lines of test code under `tests/`** | **346** | |

Doc tests: 16 doc-test runs, 0 tests. Each still compiles a doctest harness per crate.

### 1.2 Surfaces, counted

| Surface | Tests | Where |
|---|---|---|
| CLI binary (argv/env/fs/exit/stdout) | ~99 | forge-cli `apply`, `spec_cli`, `check`, `e2e`, `forge_test`, `engine_typecheck`, `sandbox_testcontainers` |
| Hook JSON protocol via the binary (`claude-forge hook <event>`) | 7 (+1 ignored) | forge-cli `hook.rs` |
| Hook protocol in-process (internal `Runtime`/`Checker`) | 93 | forge-hooks |
| Scripts users run (`install.sh`, npm wrapper) | 4 | forge-tools `install_sh`, `npm_package` |
| Library APIs of internal crates | ~365 integration + 329 unit | everything else |

So **about 105 of 804 tests (13 %) use a stable surface**. The rest bind to Rust items that are internal by nature: there are no external users, and every crate is a private workspace member.

### 1.3 Gated, ignored and silently skipped tests

- `#[ignore]`: one, `forge-cli/tests/hook.rs::budgets` ("run with FORGE_BUDGETS=1 … in release"). So **§14.4 "each hook's budget has a test" never runs in CI.**
- Env-gated tests that **pass while printing `skipped:`** (green in CI with nothing run): `forge-check/tests/upstream.rs` (FORGE_TEST_UPSTREAM), `forge-cli/tests/sandbox_testcontainers.rs` (FORGE_TEST_SANDBOX), `forge-cli/tests/check.rs::engine_examples` (FORGE_TEST_ENGINE), `forge-cli/tests/forge_test.rs::capability_examples_against_the_real_engine` (FORGE_TEST_JEV), `forge-tools/tests/network.rs` ×2 (FORGE_TEST_NETWORK[_ALL]), `forge-extensions/tests/data_condor.rs` (FORGE_REAL_CONDOR), `code_project_tools.rs` (FORGE_TEST_PROJECT_TOOLS).
- Tests that pass silently when **a machine tool is missing**: `engine_typecheck.rs` (uvx), `engine_servers.rs` ×2 (uvx/uv, bun), `npm_package.rs` (node), `spec_audits.rs` (when VIRTUAL_ENV is set), the `*_examples` harnesses (uvx). A developer without uv/bun gets a green run that tested less.
- "Bless" switches that rewrite files under `spec/` or `schemas/`: `FORGE_BLESS` (spec_tables, spec_adapters, spec_pins, models_tsv), `UPDATE_SCHEMAS` (schemas.rs). These are doc-generation checks, not behaviour tests.
- The weekly `.github/workflows/upstream.yml` runs the opt-in ones (upstream, network, pack examples with `FORGE_TEST_INSTALL_TOOLS=1`, `engine_examples`, the capability engine with a secret).

### 1.4 Outside cargo

- `tests/e2e-cc/` (run.sh 97 lines, analyze.py 305 lines, Dockerfile, `in-container/{setup,session}.sh`, `prompts/{hooks,pip,internals,stopgate,realistic}.txt`, `fixture/`). This harness drives real `claude -p` in Docker and checks the stream-json. It is manual only (`.github/workflows/e2e-claude.yml`, `workflow_dispatch`, needs a token). This is the right shape for a top tier and should stay as it is.
- `fixtures/samples/*` (6 repos) are used by forge-cli `apply.rs`, `hook.rs` and `e2e.rs`.
- CI (`.github/workflows/ci.yml`): `lint` (fmt + clippy `--all-targets`), then `test` on ubuntu and macOS running **`cargo test --workspace --locked` with uv 0.13.6 and bun 1.4.2 installed** ("uvx and bun run the Forge-pinned tools the pack examples check with"). The job has a 40-minute timeout and uses the rust-cache shared-key `test`. It has no nextest, no partitioning and no test-time reporting.
- Pack examples: 1,414 YAML files under `packs/`; about 915 files hold `examples:`, with about 1,533 `match:`/`no_match:` keys. Six harnesses run them: `forge-check/tests/pack_examples.rs`, `forge-guard/tests/examples.rs`, `forge-packs/tests/permission_examples.rs`, `forge-extensions/tests/{code,data,infra,helper}_examples.rs` (re-implemented pipelines), and `forge-cli/tests/check.rs::check_examples` (the real `forge test --builtin --json`, 40 s).
- `tests/generator/__snapshots__/*.snap` (from the TypeScript era) still dominate the snap churn listing (86–131 commits each), but no Rust test reads them.

---

## 2. Coupling analysis

### 2.1 Change coupling, measured

- `git log --since=2.months`: 958 commits; 301 touch some `crates/X/src/`; **186 of those also touch `crates/X/tests/` of the same crate X**. Inline unit tests come on top of that, since they live in `src/` and are invisible to this count.
- Most-edited test files (commits in 2 months): `apply__fastapi-app.snap` 73, `apply__nextjs-prisma-app.snap` 68, `apply__docker-app.snap` 68, `apply__pnpm-workspace-app.snap` 64, `apply__astro-app.snap` 60, `apply__eslint-app.snap` 59; `forge-hooks/tests/spec_hooks.rs` 58; `forge-cli/tests/spec_cli.rs` 45; `hook.rs` 30; `check.rs` 29; `forge-hooks/tests/events.rs` 24; `e2e.rs` 20; `forge-packs/tests/loading.rs` 19; `forge-check/tests/spec_check.rs` 19; `spec_tables.rs` 18; `apply.rs` 18. A stray `apply__fastapi-app.snap.new` was committed 7 times.
- `SPECS.md` and every `spec/*.md` "Tests" list name test **files and test functions** (e.g. `spec_check.rs::facts_gate_a_rule_when_it_runs`). Renaming or moving a test is therefore also a spec edit. This is another source of churn.

### 2.2 Tests that reach into internals (would break on refactor)

1. **forge-hooks (93 tests)**: built around the internal `Checker` trait (`post_edit`, `post_edit_outside`, `stop`, `test_edit_rule`, `rules_context`, `test_blocks`, …), the `Runtime { home, env, checker, exe, launcher_notes, capabilities }` struct, `Env { … }` field literals (events.rs has 38 struct literals and 42 `::default()`s), and `forge_launcher::Note`. Any change to a hook's collaborators breaks the whole file. The `Fake::test_blocks` even re-implements a Python test-block parser. Meanwhile, the real protocol (`claude-forge hook <event>`, JSON in/out) is what Claude Code sees, and it is tested by only 7 tests.
2. **forge-check (85)**: constructs `ActiveRule`, `Options`, `ChangeSet`/`Mode` directly, and asserts on intermediate functions: `tool_settings::toml_file`, `json_object`, `astgrep::target_of`, `probe::audit_target`, `adapters::locate`, `output::accept_hint`, `output::person_text`. spec_check.rs has 15 multi-level field chains and 13 struct literals. The user-facing equivalent is `forge check --json` with local rules under `.forge/rules/*.yaml`, which is a public input format.
3. **forge-extensions (16 + 1,313 lines of common code)**: re-implements the checker's pipeline (scope expansion through roles, glob matching, gating, attribution) in test code to call builtins directly (`data_common::{expand,list_match,in_scope,when_changed}`, `infra_common::{gate,ctx,check}`, `code_common::{attribute,run_port}`). When the production scope logic changes, these tests keep testing the old logic. This is the worst coupling, because it can hide regressions as well as cause churn.
4. **forge-packs (58)**: 25 distinct internal paths (`model::*` field access, `loader`, `yaml::parse_strict`, `model::synthesized_checks`, `provision::builtin_pins`, `keys`, `lint::render`). The public equivalents are `forge packs lint`, `forge packs dump --json`, and the load errors that any command prints for a bad local pack.
5. **forge-detect (37)**: `facts::workspace_dirs` and similar intermediate fact readers. The public equivalent is `forge status --json` (packs active and why, roles).
6. **forge-render, forge-tools, forge-launcher, forge-ecosystems**: smaller, same pattern (`forge_render::plan`, `forge_tools::forge_release::asset_name`, `forge_launcher::parse_lock`, `forge_ecosystems::types_code`).
7. **329 inline unit tests in 137 files**: by definition bound to private functions (`forge-home/src/lib.rs` 11, `forge-helpers/src/keys/tests.rs` 10, `forge-packs/src/mcp.rs` 7, `forge-extensions/src/python/condor.rs` 7, `forge-detect/src/signals.rs` 7, `forge-check/src/{diagnostics,adapters}.rs` 7 each, …). Several are "registry completeness" assertions, e.g. `forge-cli/src/check.rs::every_builtin_the_packs_call_is_registered` and `forge-ecosystems/src/lib.rs::every_sandbox_value_has_its_code`. Those belong at load time, as a `forge packs lint` check or a build-script assertion, rather than in a unit test.

### 2.3 Assertions on incidental output

- **The 6 apply snapshots** (`forge-cli/tests/snapshots/apply__*.snap`, 597–772 lines each) hold the full text of every rules file (pack prose), the settings JSON, the MCP JSON and **every rule's content hash in the lock** (e.g. `"typescript/no-test-sleep" = "9fbf7539…"`). So any wording change in any active rule, and any rule hash change, rewrites up to 6 snapshots. That is 59–73 commits each in 2 months, roughly 1 commit in 14. These snapshots are mostly testing **pack content**, which the pack examples already cover, rather than Forge behaviour.
- Exact English sentences asserted with `contains` throughout forge-cli and forge-hooks, e.g. `"\nSwitched off by packs:\n  biome lint/style/useImportType (typescript/nestjs): a DTO imported with import type"` and `"This no longer applies: This project declares no dependencies yet:"`. Some of these are deliberate contracts, since the spec fixes certain strings (`forge: up to date`, the refusals in §3.2). But many quote pack prose, so a pack wording edit breaks a CLI test.
- Count thresholds: `assert!(rules_n > 250)`, `checked > 150`, `rules_n > 40`. These are harmless but arbitrary.
- `spec_tables.rs`, `spec_adapters.rs`, `spec_pins.rs`, `models_tsv.rs` and `schemas.rs` fail whenever generated docs drift. They are "is the generated file committed" checks. Fine as a CI check, but they are not behaviour tests and they churn with every pack edit (spec_tables: 18 commits).

---

## 3. Speed

### 3.1 Totals

| Phase | Time | Notes |
|---|---|---|
| Build: `cargo test --workspace --no-run`, deps warm, 16 workspace crates recompiled | 67 s wall / 160 s user / 21 s sys | Equivalent to any edit to forge-core/forge-packs. Linking 78 executables of ~50 MB each (2.1 GB) is a large share: each `tests/*.rs` links the full graph. `incremental = false` in `[profile.dev]` (deliberate, to save disk) makes every edit a full crate rebuild |
| Run: `cargo test --workspace --no-fail-fast`, already built | **351 s** wall (517 s user, 189 s sys) | Sequential across binaries; sum of the binaries' times 346 s |
| Edit-to-green loop, total | **~7 min** | |

Execution by crate: forge-cli 231 s · forge-extensions 41 s (+4.5 unit) · forge-ecosystems 15.5 s · forge-packs 12.7 s · forge-hooks 12.4 s · forge-detect 8.1 s · forge-check 6.3 s · forge-guard 2.9 s · forge-tools 2.3 s · forge-render 1.5 s · forge-launcher 0.8 s · all unit-test binaries ~12 s.

### 3.2 Slowest binaries (finished-in, s)

`hook` 75.0 · `spec_cli` 67.4 · `check` 48.2 · `apply` 32.2 · `spec_engine` 10.2 · `spec_hooks` 9.0 · `infra_examples` 9.0 · `data_examples` 8.7 · `spec_inputs` 7.7 · `helper_examples` 5.4 · `data_condor` 5.1 · `code_project_tools` 4.6 · forge-extensions unit 4.5 · `code_examples` 4.5 · `e2e` 4.0. Everything else is under 3.5 s.

### 3.3 Slowest individual tests (each run alone, serial, s)

| s | Test | Why |
|---|---|---|
| 55.6 | `forge-cli hook::context_that_no_longer_holds_is_retracted_once` | Process sampling shows `uv tool install … ty==0.0.86`, `uv tool install ruff==0.17.1`, `bun install` of typescript into a **fresh per-test FORGE_HOME**, then `ty server`, `tsserver` and `typescript-language-server` alive for the whole test (despite `FORGE_ENGINE=off`), `lint-imports`, and 10+ `forge check --turn --rules=…` subprocesses. hook.rs never sets `FORGE_NO_DOWNLOAD` (0 occurrences, against 7 in spec_cli.rs) |
| 54.4 | `hook::context_of_packs_activated_mid_session` | same |
| 42.7 / 41.7 (two runs) | `spec_cli::tool_off_is_written_by_init_and_listed_by_status` | `forge init --yes` runs ~24 s and runs `npm install @biomejs/biome@>=1.1.0` (a **network install**); each `forge status` takes ~4–8 s of CPU on a NestJS project in the debug binary |
| 40.2 | `check::check_examples` | `forge test --builtin --json` over every built-in example, with the caller's bun/uv/uvx on PATH, so real pinned tools run (and download on a cold uv cache) |
| 19.4 | `apply::a_second_apply_changes_nothing` | 6 samples × apply ×2 |
| 18.7 | `hook::the_guard_follows_a_package_manager_switched_mid_session` | apply + provisioning |
| 15.8 | `hook::a_script_outside_the_repository_is_checked_with_the_projects_tools` | |
| 14.2 | `apply::rules_files_name_no_internals`, `apply::samples_match_their_snapshots` | 6 samples each, applied again in each test |
| 10.4 | `forge-ecosystems spec_engine::the_daemon_exits_when_its_repository_disappears` | wall-clock wait for daemon exit |
| 9.2 / 8.0 / 8.0 | `hook::a_pyproject_edit_relocks_a_stale_uv_lock`, `hooks_on_an_applied_sample`, `capabilities_through_the_real_client` | apply + provisioning |
| 7.5 | `forge-detect spec_inputs::every_detect_kind` | |

The top 5 tests take ~210 s serial. The ~90 other forge-cli tests take 1–5 s each, because each spawns the debug CLI several times plus `git`. One debug CLI invocation costs 0.23 s (`status` on an empty repo) to 0.45 s (`packs dump --json`), and much more on a real project. Every test uses a fresh `FORGE_HOME`, so the parsed-pack cache (`builtin-packs.msgpack`) is rebuilt in every test.

### 3.4 Sleeps, network, real tools, heavy fs

- `sleep`/`thread::sleep` in tests: `check.rs` (fake tool `sleep 30` killed by timeout; 2 × 500 ms waits), `engine_typecheck.rs` (500 ms), `engine_daemon.rs` (**2,000 ms** fixed sleep, plus 20 ms polls), `spec_engine.rs` polls, `spec_hooks.rs`/`events.rs` (5–50 ms), `forge_fetch.rs`, `forge-tools/tests/common/mod.rs` (server delays), `spec_check.rs` (check commands `sleep 5` used to exercise timeouts).
- Network in the default run: hook.rs provisioning (uv/ty/ruff/bun/typescript), `npm install @biomejs/biome` in spec_cli, `check_examples` and the `*_examples` harnesses through uvx and bun (resolution against PyPI/npm on a cold cache), `engine_servers.rs` (uvx ty, `uv` SQLAlchemy, `bun` typescript).
- Real machine tools: `git` in 17 test files (each with its own `git` helper, 9 copies of `fn git(`), `uv`, `uvx`, `bun`, `node`, `npm`, `docker` (opt-in), `sh`.
- Heavy fs: every forge-cli test copies a sample repo into a tempdir, runs `git init`/`add`/`commit`, applies, and provisions into its own FORGE_HOME. `spec_audits.rs` deliberately leaks a tempdir (`tempfile::tempdir().unwrap().keep()`).
- The machine's TMPDIR holds 689 `.tmp*` dirs, 16 from the last hour (up to 20 MB each, containing `state/` and `builtin-packs.msgpack`). The suite or other agents' runs leave some of them behind.

### 3.5 Where the time goes

Of the roughly 7-minute loop: about 1 minute is compile and link (78 binaries), and about 5.8 minutes is execution. **About 4 minutes of the execution is spent provisioning real tools, installing packages, and starting language servers inside tests that assert on Forge's own logic.** The remaining forge-cli cost is many debug-binary spawns that each re-parse all packs.

---

## 4. Behaviour coverage map (stable-surface view)

✓ = covered through a stable surface (CLI, hook protocol, scripts); L = covered only through internal library APIs (would be lost by deleting the lib tests unless ported); ✗ = not covered; opt = opt-in or weekly only.

| # | User-observable behaviour (spec §) | Coverage | Where today |
|---|---|---|---|
| 1 | `forge init` on a new repo, refusal on an existing one, tool configs created (§3.2) | ✓ | spec_cli |
| 2 | `forge apply` writes rules files, settings, MCP files, lock; samples golden (§3.2, §7, §14.2) | ✓ | apply.rs (snapshots) |
| 3 | Idempotent second apply prints `forge: up to date` | ✓ | apply |
| 4 | Drift and conflicts refused without `--force`; `--dry-run` writes nothing | ✓ | apply |
| 5 | Offers (pytest/jest/vitest/dockerignore/cooldowns/biome dev-dep) | ✓ (with network) | spec_cli |
| 6 | `forge diff` exit codes and output | ✓ | spec_cli |
| 7 | `forge status [--json]` | ✓ | spec_cli |
| 8 | `forge explain <id>` | ✓ | apply/spec_cli |
| 9 | `forge remove` restores the repo; local record | ✓ | apply |
| 10 | Claude Code version gate (§2) | ✓ | apply |
| 11 | Migration from the TypeScript layout (§19) | ✓ | apply on `fixtures/old-layout` |
| 12 | User level (`~/.claude`) apply/remove | ✓ | spec_cli |
| 13 | Pack detection (deps, files, facts, roles) (§5) | L (+ indirectly ✓ via samples) | forge-detect, forge-packs roles |
| 14 | Local packs and local rules load, validation errors (§5, §6) | ✓ partly, mostly L | spec_cli (a few), forge-packs/loading (18 L) |
| 15 | `forge check` modes `--changed/--since/--all/--turn/--json`, exit codes 0/1/2/4 (§10.1) | ✓ partly | check.rs, e2e.rs; most semantics L in forge-check spec_check (33) |
| 16 | Tool adapters: reading findings, attribution, config ratchet, accept entries (§10.5, §16) | L mostly | forge-check spec_readers/spec_adapters, forge-extensions |
| 17 | Audits (§11) | L + 1 ✓ | spec_audits, check::the_audit_reports_everything |
| 18 | `forge test` on local rules and `--builtin` (§3.2) | ✓ | forge_test.rs, check::check_examples |
| 19 | Every built-in rule example holds (§14.1) | ✓ (real tools) + L duplicates | check_examples + 6 lib harnesses |
| 20 | `claude-forge use <name>` | ✓ (1 test) | spec_cli |
| 21 | `forge packs dump --json` | ✗ in cargo (only via the docs CI build) | – |
| 22 | `forge packs lint` | L | forge-packs/lints.rs |
| 23 | Hook SessionStart: context, env file, notes (§8.4) | L (+1 ✓) | forge-hooks events/spec_hooks |
| 24 | UserPromptSubmit (§8.5) | L (+ ✓ in hook.rs) | |
| 25 | PreToolUse guard: deny/ask with reason; corpus false positives (§9) | L (+ ✓ via hook.rs, 1 test) | forge-guard corpus (lib), forge-hooks |
| 26 | PostToolUse: post-edit check, mid-session context, retraction, relock (§8.6–8.7) | ✓ (slow, real tools) + L | hook.rs, spec_hooks |
| 27 | Stop gate drives fixes (§8.8) | L | spec_hooks |
| 28 | Hook budgets (§8.11) | **✗ (ignored)** | hook.rs::budgets |
| 29 | Agent text never names Forge internals (§1.6, §14.4) | ✓ + L | 16 call sites of `internals::find` |
| 30 | Capabilities: gates, delivery, digest, state (§20) | L mostly, ✓ partly | forge-packs/capabilities, spec_hooks, spec_cli, hook.rs |
| 31 | Types engine daemon, judge, resync (§15) | L, real servers, skipped if missing; resync ✗ | forge-ecosystems |
| 32 | `forge mcp serena` / `forge lsp` hub (§17.8) | ✗ via CLI; L unit | forge-engine units, forge-packs/mcp.rs units |
| 33 | `forge internal <builtin>` | ✗ directly (indirectly through check commands) | – |
| 34 | Launcher: version pin from `forge.lock`, exec of the cached version, loop marker (§3.4) | L | forge-launcher |
| 35 | Tool provisioning: pins, cache layout, downloads, PATH dirs (§17) | L (fake HTTP server) + opt (network) | forge-tools provision/network |
| 36 | Self-update fetch, install.sh, npm wrapper (§18) | ✓ scripts, L fetch | forge-tools |
| 37 | Commit-time check / hook managers (§7, §10.3) | ✓ partly + L | check.rs, forge-render units |
| 38 | Generated spec tables in sync (§14.5) | doc check | spec_tables/spec_adapters/spec_pins |
| 39 | Real Claude Code session (§14.6) | manual workflow | tests/e2e-cc |
| 40 | ESLint/tsc/ty audits against real tools; `format_stdin`; stream-json ancestor lookup; engine resync | ✗ (SPECS.md "Behaviours without a test") | – |

Summary: about 20 of 40 behaviours are covered through a stable surface today. About 14 are covered only through internal APIs (hooks, guard, checker semantics, adapters, launcher, provisioning, detection), and those must be ported before the lib tests are deleted. About 6 have no coverage at all.

---

## 5. Proposed test architecture

### 5.1 Principles

1. **Only stable surfaces.** For Forge these are: (a) the `claude-forge` binary (argv, env, cwd, files in and out, exit code, stdout/stderr, `--json`); (b) the hook protocol (`claude-forge hook <event>`, Claude Code's JSON on stdin and out); (c) the input formats a user writes (`forge.yaml`, local packs `.forge/packs/**`, local rules `.forge/rules/*.yaml` with their `examples`); (d) the files Forge writes (`.claude/**`, `forge.lock`, settings, the commit hook); (e) the scripts a user runs (`install.sh`, the npm wrapper). Nothing imports a `forge_*` crate. Tests never name a Rust type, so refactors never touch them.
2. **Forge's logic is tested on small fixture packs; built-in pack content is tested by its own examples.** That removes the coupling between pack wording and engine tests: local packs and rules are a public input format, so a test can declare exactly the 2 rules it needs.
3. **No real external tool and no network in the default tier.** Each tool is a fake executable that the fixture builder writes, reached through the same resolution Forge uses for real tools (project `node_modules/.bin`, `.venv/bin`, PATH, or a seeded `FORGE_HOME/tools/<name>/<ver>/`). Any attempt to download fails the test loudly.
4. **Few binaries.** One integration binary per surface family, with modules inside, so 3–4 links instead of 78.
5. **Tiers, declared rather than skipped silently.** `default` is hermetic and fast. `tools` uses real pinned tools and the network (pack examples with real ruff/squawk, real ty/tsc servers). `external` covers the upstream registries, the real capability engine, Docker/srt and real Claude Code. A gated test is `#[ignore]` with a reason, or filtered by nextest, and **never a pass that only prints `skipped:`**.

### 5.2 Layout

The tests live in a new crate `crates/forge-tests`, which is `publish = false`, has no `[lib]` used by production, and depends on `forge-cli` only to get `CARGO_BIN_EXE_claude-forge` via an artifact dependency. Alternatively, keep them in `crates/forge-cli/tests/`, which already has the binary env var:

```
crates/forge-cli/tests/
  forge/main.rs              # ONE binary: all hermetic behaviour tests
    support/                 #   the fixture layer (see 5.3), not a test module
    cli/{init,apply,diff,status,explain,remove,use_,packs,user_level,migration,gate}.rs
    check/{modes,exit_codes,findings,readers,ratchet,accept,audits,commit,related}.rs
    hooks/{session_start,prompt,pre_tool_use,post_tool_use,stop,typecheck,agents,budgets}.rs
    guard/{decisions,false_positives}.rs
    capabilities/{gates,delivery,use_}.rs
    launcher/{pin,exec}.rs
    provisioning/{pins,downloads,path}.rs   # against the local fake HTTP server
    distribution/{install_sh,npm_wrapper,self_update}.rs
    samples.rs               # the 6 fixtures/samples, structural assertions (5.5)
  cases/                     # data-driven case files (YAML/TOML), read by the harnesses
    guard/*.yaml             #   command -> expected decision/none (today's corpus_data.rs)
    hooks/*.yaml             #   repo files + event sequence -> expected JSON subset
    check/*.yaml             #   local rules + change -> expected findings/exit
  pack_examples/main.rs      # harness = false (libtest-mimic): one trial per built-in example
  external/main.rs           # harness = false or #[ignore]: upstream, network, real engines, srt
  docs_sync/main.rs          # spec tables, schemas, models.tsv, pins in sync (FORGE_BLESS)
```

That is 4 test binaries instead of 78 test executables. With `[lib] test = false` / `doctest = false` on all library crates (no unit tests, no doc tests), the per-crate unit-test and doc-test binaries disappear too.

### 5.3 The fixture and builder layer (`tests/forge/support/`)

```rust
let p = Project::new()                         // tempdir + private HOME, FORGE_HOME(state), shared pack cache
    .git()                                     // init + identity via env, no system config
    .file("pyproject.toml", PY_UV)             // or .sample("fastapi-app") copied from fixtures/samples
    .local_rule(Rule::grep("acme/no-print").forbid(r"print\(").python())   // writes .forge/rules/*.yaml
    .local_pack(Pack::new("acme").detect_files("app/**").context("…"))
    .tool(FakeTool::new("ruff", "0.17.1").on("check", |args| Out::json(findings)))
    .claude_code("2.1.312")                    // fake `claude --version` on PATH
    .capabilities(FakeEngine::scripted(..))    // local HTTP via FORGE_CAPABILITIES_URL
    .commit("first");
p.forge(["apply", "--yes"]).success().stdout_has("forge: to commit:");
let out = p.hook("pre-tool-use", json!({"tool_name":"Bash","tool_input":{"command":"pip install x"}}));
out.denies_with("uv add");
p.forge(["check", "--changed", "--json"]).exit(1).findings("acme/no-print").len(1);
```

- `Project` owns all env hygiene in one place: it clears `CLAUDECODE`, `CLAUDE_*`, `VIRTUAL_ENV`, `XDG_*` and `DATABASE_URL`, sets `GIT_CONFIG_NOSYSTEM`, and sets **`FORGE_OFFLINE=1`** (new seam: any download or package-manager install is an error, not a silent network call) and `FORGE_ENGINE=off`. This replaces the 6 divergent `Sandbox` structs and the 9 `fn git` copies.
- `FakeTool` writes a script that records its argv and stdin to a log and answers from a table. This generalises `forge-extensions/tests/fakes/*` and `check.rs::fake_tool`. Assertions on "what Forge ran" read that log.
- A **shared pre-warmed pack cache**, built once per process with `std::sync::OnceLock` and the existing `--cache-dir`/cache split, so each spawn does not re-parse 1,414 YAML files.
- Assertion helpers on `Output`: exit code, `--json` parsing, `findings(rule)`, `notes(rule)`, `denies_with`, `asks_with`, `additional_context()`. Also `no_internals()`, which runs the internals check over every agent-facing text automatically. That check is a **test-side** copy of the forbidden-term list, or an exposed `claude-forge internal internals-check` if the owner prefers one source.

### 5.4 Data-driven tests

- **Pack examples** (`pack_examples/main.rs`, libtest-mimic): run `claude-forge test --builtin --json` **once per pack**, which already streams one JSON line per example. Then publish **one trial per rule × example**, named `<rule-id>::match[3]`, so a failure names its example and `cargo nextest run -E 'test(python/ruff)'` works. Skips come from the run's structured notes and are reported as libtest "ignored", not "passed". This replaces `forge-check/tests/pack_examples.rs`, `forge-guard/tests/examples.rs`, `forge-packs/tests/permission_examples.rs`, `forge-extensions/tests/{code,data,infra,helper}_examples.rs`, and `forge-cli/tests/check.rs::check_examples`. It also deletes the ~1,300 lines of `*_common` re-implementation. In the default tier, examples whose tool is missing are ignored; the `tools` tier (`FORGE_TEST_INSTALL_TOOLS=1`, nextest profile `tools`) provisions them.
- **Guard corpus** (`cases/guard/*.yaml`): `{command, files?, expect: deny|ask|none, reason_contains?}`, run through `claude-forge hook pre-tool-use`. That is one process per case at ~0.25 s debug, run in parallel. If the corpus grows past a few hundred cases, add a hidden `claude-forge hook pre-tool-use --batch` that reads JSONL. This is a small seam, and still the same protocol per line.
- **Hook scenarios** (`cases/hooks/*.yaml`): repo files, then a sequence of `{event, input, expect: {json-subset}}`, with file edits between steps. This replaces most of `forge-hooks/tests/spec_hooks.rs` (72) and `events.rs` (21), which are scenario-shaped already.
- **Check scenarios** (`cases/check/*.yaml`): local rules, base files, then the change, `args`, and the expected exit code and findings. This replaces most of `forge-check/tests/spec_check.rs`, `spec_readers.rs` and `spec_rules.rs`.
- An alternative for pure argv-to-stdout cases (usage errors, `--help`, `use`, `explain` of a fixture rule) is `trycmd`/`snapbox` `.toml` cases under `cases/cli/`. This is cheap and readable.

### 5.5 Snapshot policy

- Snapshot **only what Forge decides**, on **fixture packs**: the list of written files, the settings JSON (hook entries, permissions), the lock's structure, and the commit hook. Full text only for fixture-pack rules files, whose text the test itself wrote.
- For the 6 built-in samples (`samples.rs`), assert **structure, not prose**: which packs are active, which rules files exist, the keys of settings and the lock, idempotence, no internals, and remove/restore. Snapshot the file list plus the settings JSON with rule hashes, versions, absolute paths and temp dirs **redacted** (insta `filters`/`redactions`: `[hash]`, `[version]`, `[tmp]`). This removes the top churn source (59–73 commits per snapshot) while keeping the "these samples still set up correctly" guarantee.
- Forbid committing `*.snap.new` with a `.gitignore` entry (it was committed 7 times). Use `INSTA_UPDATE=no` in CI, so a missing snapshot fails.
- `docs_sync` (spec tables, adapter tables, pins, JSON schemas, models.tsv) moves out of the behaviour suite into its own binary, run in CI as a "generated files are committed" job with `FORGE_BLESS=1` to rewrite. Better still, make it a `cargo xtask docs` that CI checks with `git diff --exit-code`.

### 5.6 Isolation from network and real tools: required production seams

Most seams exist already as env vars: `FORGE_HOME`, `FORGE_NO_DOWNLOAD`, `FORGE_TOOL_DOWNLOAD`, `FORGE_FETCH_BASE_URL`, `FORGE_CAPABILITIES_URL`, `FORGE_ENGINE`, `FORGE_SNAPSHOT_TIMEOUT`, `FORGE_STOP_BUDGET`, plain HTTP allowed for local servers (`forge-tools/src/http.rs`), and `forge_capabilities::Scripted`. Needed or to fix (per the memory rule "say before changing the engine", these are listed for the owner's go):

1. **`FORGE_OFFLINE=1` (or making `FORGE_NO_DOWNLOAD` total)**: every download, `uv tool install`, `bun install`, `npm install`/`bun add` offer action, and `uvx` resolution refuses with a note. Today `FORGE_NO_DOWNLOAD` exists, but the offers still run `npm install @biomejs/biome`, and hook.rs (which does not set it) provisions ty, ruff and typescript.
2. **`FORGE_ENGINE=off` must stop every language server.** hook.rs sets it, yet `ty server`, `tsserver` and `typescript-language-server` were observed running for the whole test. Either a second path (the LSP hub, Serena, or the typecheck hook) ignores the switch, or the switch does not cover it. That is a bug or a missing seam.
3. **A tool-override directory** (e.g. `FORGE_TOOLS_DIR` or pinning to `PATH`): the pinned tools resolve from a directory of fakes before the cache. Part of this exists already (PATH, project bins), but it needs one documented rule that the fixture layer targets.
4. **A shared read-only pack cache** separate from per-test state (`--cache-dir` exists for `packs`; extend it through `FORGE_HOME`'s cache/state split, e.g. `FORGE_CACHE_DIR`), so the fixture layer can pre-warm it once.
5. Optionally, **`claude-forge hook <event> --batch`** (JSONL) for the guard corpus. Also optionally move "registry completeness" assertions (`every_builtin_the_packs_call_is_registered`, `every_sandbox_value_has_its_code`) into `forge packs lint`, the build script, or load-time validation, so they survive the removal of unit tests.
6. Budgets (§8.11): give `FORGE_TIMINGS` (exists) a machine-readable output, so a release-mode budget test can run in its own CI job instead of staying `#[ignore]`d forever.
7. Speed of the debug binary: `forge status` on a NestJS fixture took 4–8 s of CPU and `init` ~24 s. Consider `[profile.dev.package.forge-packs] opt-level = 1/2`, or the same for the hot crates, or build the test binary with `--profile test-fast` (opt-level 1, `incremental=false`).

### 5.7 nextest and CI

`.config/nextest.toml`:

```toml
[profile.default]
slow-timeout = { period = "10s", terminate-after = 3 }   # a hung tool cannot stall CI
fail-fast = false
default-filter = "not (binary(external) | binary(docs_sync))"
[[profile.default.overrides]]
filter = "binary(pack_examples)"
test-group = "packs"                                     # bounded concurrency for heavy trials
[test-groups]
packs = { max-threads = 4 }
[profile.ci]
retries = 0
junit = { path = "junit.xml" }
[profile.tools]                                          # real pinned tools, network
default-filter = "binary(pack_examples) | test(/real_/)"
[profile.external]
default-filter = "binary(external)"
```

CI (`ci.yml`): one `build` step (`cargo nextest archive`, which builds once) shared by `test (ubuntu)` and `test (macos)`, running `cargo nextest run --profile ci` (default tier, **no uv/bun setup** in this job, since the hermetic tier must not need them), plus `docs-sync` (`git diff --exit-code` after bless). The weekly `upstream.yml` runs `--profile tools` and `--profile external`. `e2e-claude.yml` stays manual.

### 5.8 Target runtime

- Build: 4 test binaries plus the CLI, instead of 78 executables. Expect link time to fall by roughly an order of magnitude, from 2.1 GB to roughly 0.25 GB of test executables, and the edit-to-runnable build to drop from 67 s toward ~25–35 s (compile still dominates).
- Execution, default tier: with no provisioning, no language servers, a warm shared pack cache, and nextest running per-test processes in parallel, **under 30 s on a laptop and under 60 s on CI runners** for about 300–400 behaviour cases plus one pack-examples trial per example. Today the same ground takes 351 s, 4 minutes of it in real-tool setup.
- `tools` tier: minutes, weekly or on demand. `external`: as today.

### 5.9 Mapping: existing tests to the new suites

| Existing | Fate |
|---|---|
| forge-cli `apply.rs` (14) | → `forge/cli/{apply,remove,explain,gate,migration}.rs` + `samples.rs`; snapshots rewritten per 5.5 |
| forge-cli `spec_cli.rs` (47) | → `forge/cli/*` (init, diff, status, user level, offers, local packs); offers use FakeTool package managers, no network |
| forge-cli `check.rs` (23) | → `forge/check/*` and `cases/check/*.yaml`; `check_examples` → `pack_examples`; `engine_examples` → `tools` profile |
| forge-cli `e2e.rs` (5) | → `forge/samples.rs` (apply → violation → fix) |
| forge-cli `hook.rs` (8) | → `forge/hooks/*` with fake tools (no provisioning); `budgets` → release-mode CI job via `FORGE_TIMINGS` |
| forge-cli `forge_test.rs` (7) | → `forge/cli/test_cmd.rs`; the real capability engine test → `external` |
| forge-cli `engine_typecheck.rs`, `sandbox_testcontainers.rs` | → `external` (explicit `#[ignore = "…"]`, not silent pass) |
| forge-hooks `spec_hooks.rs` (72), `events.rs` (21) | → `cases/hooks/*.yaml` + `forge/hooks/*`, through `claude-forge hook`; the `Fake` Checker is **deleted** (the real checker runs fixture rules with fake tools) |
| forge-guard `corpus.rs` (11) + `common/corpus_data.rs` | → `cases/guard/*.yaml` through `hook pre-tool-use` |
| forge-guard `examples.rs`, `spec_parsing.rs`, `grammar.rs` | examples → `pack_examples`; parsing/grammar → guard cases (the quoted/heredoc properties become corpus rows) |
| forge-check `spec_check.rs` (33), `spec_readers.rs` (16), `spec_rules.rs` (3), `change_set.rs` (5), `spec_audits.rs` (9), `engine_config.rs` (1) | → `cases/check/*.yaml` + `forge/check/*` via `forge check --json` with local rules and adapters on fake tools |
| forge-check `spec_adapters.rs` (13) | table half → `docs_sync`; behaviour half → `forge/check/readers.rs` |
| forge-check `pack_examples.rs` (3) | → `pack_examples` (tool-snippet assertion → `forge packs lint` rule) |
| forge-check `upstream.rs` | → `external` |
| forge-extensions all 8 binaries + 3 `*_common` (1,313 lines) | → `pack_examples` (built-in readers on their rules' examples); edge cases (`infra_edges`, `data_tools`, `data_condor`) → `cases/check/*.yaml` with fakes; `*_common` **deleted** |
| forge-packs `loading.rs` (18), `adapters.rs` (14), `capabilities.rs` (6), `roles.rs` (6), `offers.rs` (3), `builtin_data.rs` (2), `lints.rs` (1), `permission_examples.rs` (1) | → `forge/cli/packs.rs` (`packs lint`, `packs dump --json` keys, load errors of bad local packs/adapters/capabilities); permission examples → `pack_examples` |
| forge-packs `spec_tables.rs`, `schemas.rs`, `models_tsv.rs`; forge-tools `spec_pins.rs` | → `docs_sync` |
| forge-detect `spec_inputs.rs` (14), `spec_roles.rs` (23) | → `forge/cli/status.rs` detection cases (`status --json`: active packs and why, file roles); data-driven `cases/detect/*.yaml` |
| forge-render `context.rs`, `builtin_context.rs`, `sandbox.rs` | → `forge/cli/apply.rs` on fixture packs (rules file text where `when` holds; sandbox entries) |
| forge-ecosystems `spec_engine.rs`, `engine_daemon.rs`, `engine_servers.rs` | engine protocol with fake servers → `forge/hooks/typecheck.rs`; the 2 s sleep replaced by polling with a deadline; real servers → `tools` |
| forge-launcher `exec.rs`, `hook_shells.rs`, `lock_differential.rs` | → `forge/launcher/*` (pinned version in `forge.lock` → exec of a fake cached version; hook shells) |
| forge-tools `provision.rs`, `env_file.rs`, `forge_fetch.rs` | → `forge/provisioning/*` through `apply` against the existing local HTTP server (`tests/common/mod.rs` moves to `support/`) |
| forge-tools `install_sh.rs`, `npm_package.rs` | → `forge/distribution/*` (unchanged in spirit; `npm_package` becomes `#[ignore]` with a reason when node is missing, instead of a silent pass) |
| forge-tools `network.rs` | → `external` |
| **329 inline unit tests** | **deleted**. Before deletion, the ones that encode user behaviour become case rows (keys targets, globs, accept matching, lock parsing, launcher policy, condor/pytest config edits via offers). Registry-completeness ones move to load-time/build-script validation (seam 5) |
| `tests/e2e-cc` | unchanged (manual top tier) |
| `tests/generator/__snapshots__` (TS era) | delete if nothing reads them |

Also update `SPECS.md` and each chapter's "Tests" list to name **suites and case files**, not test functions, so moving a test is no longer a spec edit.

### 5.10 Migration order (suggested)

1. Add nextest config and the `forge/` binary with `support/` (`Project`, `FakeTool`, env hygiene, offline guard). Land seams 1–4 first, after the owner's go.
2. Port hook.rs and the offers in spec_cli to fakes: this removes about 4 minutes immediately.
3. Build `pack_examples` (libtest-mimic over `forge test --builtin --json`); delete the 6 example harnesses and the `*_common` modules.
4. Port forge-hooks, then forge-guard, then forge-check into case files. Delete the lib tests per crate as each is covered.
5. Move docs-sync and external tests. Delete unit tests. Set `test = false`/`doctest = false` on all library crates.
6. Restructure CI as in 5.7.

---

## Appendix: commands used

- Counts: `grep -rc '#\[test\]' crates/*/src` and the same over `crates/*/tests`; `ls crates/*/tests/*.rs`; `find -name '*.snap'`.
- Churn: `git log --since=2.months --name-only --format= -- '*.snap' | sort | uniq -c | sort -rn`; a per-commit script counting commits that touch `crates/X/src/` and `crates/X/tests/` of the same X (958 / 301 / 186).
- Build: `CARGO_TARGET_DIR=…/target /usr/bin/time -p cargo test --workspace --no-run` → real 67.08 s, user 159.59 s, sys 21.13 s.
- Run: `/usr/bin/time -p cargo test --workspace --no-fail-fast` → real 351.06 s, user 517.36 s, sys 189.07 s; per-binary times from "finished in".
- Per test: each test of `hook`, `check`, `apply`, `spec_cli`, `spec_engine`, `spec_inputs` run alone with `--exact`, timed. Child processes sampled with `ps` once a second during the slow ones.
- CLI cost: `target/debug/claude-forge packs dump --json` 0.43–0.47 s; `status` in an empty git repo 0.23 s.
- Raw data in the scratchpad: `t6-test.log`, `t6-perbin.tsv`, `t6-pertest.tsv`, `t6-ps.txt`, `t6-ps3.txt`.
