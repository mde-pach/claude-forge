# Audit 7: external research for the Forge refactor

Scope: primary sources on (1) integration-test composition and speed in Rust, (2) workspace layering, (3) declarative content-pack design, (4) concept documentation. Each section ends with concrete recommendations for Forge (16 crates, about 90k LOC, about 800 tests, insta, many test binaries; it runs as a Claude Code hook over JSON stdin/stdout, spawns linters, and downloads tools).

Notes on the sources: everything below was fetched from the linked page unless marked *(general knowledge)*. Where a page did not cover a detail I asked about, I say so rather than guess.

---

## 1. Integration tests that are fast and survive refactors

### 1.1 Why the binary count dominates (matklad, "Delete Cargo Integration Tests")
Source: https://matklad.github.io/2021/02/27/delete-cargo-integration-tests.html

- Cargo links **every file in `tests/` as its own binary** against the library. Linking costs compile time and disk.
- In Cargo's own consolidation, test compile time fell about **3x** and on-disk artifacts shrank about **5x**.
- `cargo test` runs binaries **one after another**, with parallelism only inside each binary: "The critical path is the sum of longest tests in each binary." Consolidating one suite cut its run time from 20s to 13s.
- Recommended layout: **a single `tests/it/main.rs` crate with submodules**. Shared helpers then become plain modules, with no `mod common;` repeated in every file.
- **Doctests**: "Each doc test is linked as a separate binary." For internal libraries, set `[lib] doctest = false`.
- **Pernosco's trick**: `[lib] test = false` on the library crates, the APIs under test made public, and **one test crate for the whole workspace**. This stops each library being compiled twice (with and without `--test`).
- Corrode's build-time guide repeats the advice to consolidate and reports up to a 50% speedup. The trade-off is that editing any test module recompiles the whole test crate: https://corrode.dev/blog/tips-for-faster-rust-compile-times/

### 1.2 What to test (matklad, "How to Test"; rust-analyzer)
Sources: https://matklad.github.io/2021/05/31/how-to-test.html, https://rust-analyzer.github.io/book/contributing/architecture.html

- **Test features, not code.** The "neural network test": would the suite still work if the whole system were replaced by an opaque model? If yes, the tests are at the boundary and survive refactors.
- **The `check` idiom.** Every test calls one `check(input, expect)` function, so a signature change touches one place. This is the main defence against "Test Driven Design Ossification".
- **Data-driven tests and expect tests.** Inputs and expected outputs are data, often one markup string, and mismatches update the gold value in place. rust-analyzer: "tests are data driven and do not test the API." Its suite concentrates on **three boundaries** (LSP, `ide`, `hir`) and nothing else.
- **Reduce test friction.** "work hard on making adding new tests trivial." A new case should be a new fixture file, not new Rust.
- **Peek inside through the output.** When a test needs internal facts (a cache hit, which branch ran), make them part of the system's observable output, for example a debug or trace section in the output. Don't reach into internals. rust-analyzer uses `cov_mark` for this.
- **Fast means no I/O in the core.** "Let the caller do input and output, and let the callee do compute." Accept that a separate, smaller layer of tests that do real I/O will be slower.
- **Hermetic.** rust-analyzer's tests "do not depend on any kind of external resources, they are perfectly reproducible." The heavy LSP tests run only when an environment variable is set.
- **No background work that can't be awaited**, since it is the main source of flakiness.
- **Test everything**: put formatting, docs, license and generated-file freshness checks in the test suite too. rust-analyzer's `cargo test` regenerates committed code and fails if it changed.

### 1.3 Data-driven harnesses: datatest-stable and libtest-mimic
Source: https://docs.rs/datatest-stable/latest/datatest_stable/

- `[[test]] name = "..." harness = false`, then
  `datatest_stable::harness! { { test = run_case, root = "tests/cases", pattern = r"^.*/case\.toml$" } }`
  where the signature is `fn(&Utf8Path, String) -> datatest_stable::Result<()>` (`&Path`, `Vec<u8>` and path-only forms also exist). Multiple `{...}` blocks can share one binary.
- **Each fixture file becomes one named test case**, and the harness works with nextest (one process per case, in parallel). The optional `include-dir` feature embeds fixtures at compile time.
- libtest-mimic, which datatest-stable builds on, is the lower-level tool for generating `Trial`s from any source when you need custom discovery, such as one test per *directory* *(general knowledge)*.

### 1.4 CLI snapshot tools: trycmd and snapbox, assert_cmd and assert_fs
Sources: https://docs.rs/trycmd/latest/trycmd/, https://docs.rs/snapbox/latest/snapbox/, https://docs.rs/assert_fs/latest/assert_fs/

- **trycmd** ("Treat your tests like cattle, instead of pets"): `TestCases::new().case("tests/cmd/*.toml")`. Each case is a `*.toml` (bin name, `args`, plus env, status, `fs.sandbox`) with **sibling files `*.stdin`, `*.stdout`, `*.stderr`, a `*.in/` directory used as the working tree, and a `*.out/` directory compared against the tree after the run**. `.md`/`.trycmd` literate cases (`$ cmd` and expected output) can double as documentation. `TRYCMD=overwrite` rewrites the expectations. Elisions: `...` (any lines), `[..]` (rest of a line), `[ROOT]`/`[CWD]`, and custom `insert_var` placeholders.
  For Forge this is close to an exact fit for "project tree in, hook JSON on stdin, JSON on stdout, project tree out".
- **snapbox** is the toolbox under trycmd. Use it for one-off cases: `cmd::Command`, `assert_data_eq!(actual, str![...])` or `file![...]`, `Redactions`, and directory comparison through `dir::DirRoot` and the `assert_subset_eq` and `assert_subset_matches` functions. Updates go through the `SNAPSHOTS` environment variable (`action_env("SNAPSHOTS")`; `SNAPSHOTS=overwrite` is the usual value, *general knowledge*).
- **assert_cmd** runs the binary built by Cargo and asserts on output. **assert_fs** provides `TempDir`, `ChildPath`, `copy_from(fixture_dir, &["**"])`, `write_str`, and predicate assertions. These are the building blocks for a fixture builder.

### 1.5 insta without churn
Sources: https://insta.rs/docs/redactions/, https://insta.rs/docs/filters/, https://insta.rs/docs/advanced/, https://insta.rs/docs/patterns/

- **Redactions** (`redactions` feature) apply to *serialized* snapshots (`assert_yaml_snapshot!` and `assert_json_snapshot!`). The selectors are `.key`, `[]`, `.*`, and `.**`. `dynamic_redaction` can check a value's format and then replace it, `sorted_redaction()` handles hash-ordered collections, and `rounded_redaction(n)` handles floats.
- **Filters** (`filters` feature) are regex replacements for *string* snapshots, set through `Settings::add_filter` or `with_settings!({filters => vec![(re, repl)]})`. Use them to normalize temp paths, versions, timings and hashes once, in a shared settings helper.
- **`glob!`** (`glob` feature) runs one closure per matching input file and suffixes each snapshot with the input name. This is insta's data-driven mode. `INSTA_GLOB_FILTER` and `--glob-filter` narrow the run.
- **Hygiene**: `cargo insta test --unreferenced=reject` (reliable only on a full run) catches orphaned `.snap` files. In CI, run with `INSTA_UPDATE=new` (or `no`) and upload the `*.snap.new` files as an artifact. Use `INSTA_FORCE_PASS` with `--review` to accept many snapshots at once.
- **What causes churn** (synthesis): snapshotting `Debug` output of internal structs. Renaming a field or type then breaks snapshots although behaviour didn't change. **Snapshot only boundary output** (CLI stdout, the hook JSON response, generated files), serialized as YAML or JSON, with filters for the volatile parts. Never use `assert_debug_snapshot!` on internal types.

### 1.6 Running tests: cargo-nextest
Sources: https://nexte.st/docs/design/how-it-works/, https://nexte.st/docs/benchmarks/, https://nexte.st/docs/features/slow-tests/, https://nexte.st/docs/ci-features/partitioning/, https://nexte.st/docs/configuration/

- **One process per test.** Every test gets its own status and timing, binaries don't serialize behind each other, and a hang or crash is isolated. Published benchmarks show **2x to 3.4x** speedups over `cargo test` (tokio 24.3s to 11.6s; crucible 5.1s to 1.5s), excluding build time.
- **Process-per-test makes environment changes safe**: `std::env::set_var` and `set_current_dir` can't race with another test in the same process, which matters for PATH-based fakes.
- **Slow-test detection**: `slow-timeout = { period = "5s", terminate-after = 3 }` per profile. Per-test overrides go in `[[profile.default.overrides]] filter = 'test(/e2e/)'`, and `global-timeout` caps the whole run.
- **Profiles** in `.config/nextest.toml`, for example a `ci` profile with `fail-fast = false` and `retries`. Since 0.9.115 profiles can inherit (`inherits`), and timeouts can be set to pass (`on-timeout = "pass"`).
- **Partitioning**: `--partition slice:m/n` (0.9.127+) is the most even split, while `hash:m/n` keeps assignments stable as tests change. `count:` is deprecated. Combine it with `cargo nextest archive` so CI builds once and runs N shards.
- Setup scripts and test groups (to serialize tests that share a resource) are documented under configuration: https://nexte.st/docs/configuration/setup-scripts/

### 1.7 Faking processes, the filesystem and the network

From the sources together:

- **Fake binaries on PATH**: create a temp directory of stub executables (shell scripts on Unix, `.cmd` on Windows) and put it **first on the PATH of the spawned command** (`Command::env("PATH", …)`), never the test process's own PATH. Cargo's own test suite builds wrapper tools this way (https://rust.googlesource.com/cargo/+/HEAD/tests/testsuite/utils/tools.rs), and so do pathlint's CLI tests (https://docs.rs/crate/pathlint/0.0.3/source/tests/check.rs). anodizer-core changes the process-global PATH and so needs a mutex or `#[serial]` (https://docs.rs/crate/anodizer-core/0.12.0/source/src/test_helpers/fake_tool.rs). That is avoidable by passing the environment to the child, or made safe by nextest's process-per-test model.
- **Mock tools written in Rust**: the `test-binary` crate builds small Rust mock binaries through Cargo for use in tests (https://docs.rs/test-binary/latest). An alternative that adds no extra build: **the test binary itself acts as the fake tool**. Re-exec `std::env::current_exe()` with an environment variable that selects a "fake ruff" mode and plays back a recorded output file *(general knowledge pattern)*.
- **Recorded outputs**: store each tool's real stdout, stderr and exit code as fixtures (`ruff-check.stdout`, `exit = 1`). The fake replays them. Adapter parsing is then tested against **real tool output** without the tool installed, and a separate `#[ignore]`/env-gated suite re-records them against the real tools (the same pattern as rust-analyzer's env-gated heavy tests).
- **Network**: make the download source a configuration value, such as a base URL or a mirror directory, so tests point it at `file://` fixtures or a pre-seeded cache directory. Spawning a localhost HTTP server per test is slower and flakier *(synthesis)*.
- **Trait seams vs. fake binaries**: hexagonal design (section 2.2) puts `ProcessRunner`, `Fs`, `Clock` and `Http` behind traits. Because the owner wants **integration tests only**, the simplest robust choice is to test the **real binary or the top-level `run()` entry** with *real* filesystem temp dirs and *fake executables on PATH*. Trait seams are then mainly for architecture and for a possible in-process fast path, not for mocking in unit tests.

### 1.8 Build-time settings
Source: https://corrode.dev/blog/tips-for-faster-rust-compile-times/

- Since **Rust 1.90 the x86_64 Linux target links with LLD by default**. `mold` (via `clang -fuse-ld=mold`) or `wild` is faster still. On **macOS**, keep the Xcode command-line tools current (Apple's new linker); `zld` is unmaintained. Also run `sudo spctl developer-mode enable-terminal` so Gatekeeper doesn't scan every freshly linked test binary, which matters with many binaries.
- `[profile.dev] debug = "line-tables-only"` (or `debug = 0` in CI via `CARGO_PROFILE_DEV_DEBUG=0`) shrinks link time and keeps backtraces. `split-debuginfo = "unpacked"` is already the macOS default.
- `[profile.dev.build-override] opt-level = 3` speeds up serde and other proc macros.
- `CARGO_INCREMENTAL=0` in CI. Use **sccache only for shared CI caches**: it can't cache incremental builds or linking, and the article found the benefit negligible on a laptop.
- `cargo-hakari` workspace-hack crate to unify feature sets across workspace crates. `cargo machete`, `cargo shear` and `cargo udeps` for unused dependencies. `cargo tree --duplicate` to find duplicate versions.
- Cranelift (nightly) speeds up codegen only, not `check`.

### 1.9 Recommendations for Forge's tests

1. **One test crate for the workspace**, `crates/forge-tests` (`publish = false`), holding **at most two binaries**:
   - `it` (libtest): `tests/it/main.rs` with modules per feature area (hook, generate, check, tools, packs).
   - `scenarios` (`harness = false`, datatest-stable or trycmd): one directory per scenario.
2. **Remove all other test targets.** Set `[lib] test = false` and `doctest = false` on all 16 library crates. Delete the `#[cfg(test)]` modules and move whatever behaviour they protected into scenarios. This removes about 16 unit-test binaries and every doctest binary.
3. **One test API, the `check` idiom.** Expose a single top-level entry, for example `forge_cli::run(Invocation { args, stdin, env, cwd }) -> Outcome { status, stdout, stderr }`. Most tests call it in-process, which is fast. A handful of smoke tests run the real binary through assert_cmd or snapbox. Tests never import any other crate's internals. Add a CI check that `forge-tests` depends only on `forge-cli` (the bin crate), which makes the boundary structural.
4. **Scenario-as-directory format**, close to trycmd's layout:
   ```
   tests/scenarios/hook/pre-tool-use/blocks-edit-of-generated-file/
     scenario.toml   # args, env, exit status, which fake tools to use
     project.in/     # starting project tree (and .forge/ config)
     stdin.json      # hook payload
     stdout.json     # expected response (redacted)
     project.out/    # optional: expected tree after the run (subset match)
     tools/ruff/     # optional: recorded stdout/stderr/exit for the fake tool
   ```
   Adding a test means adding a directory. Rust code changes only when the format grows.
5. **Snapshots only at the boundary**: JSON and YAML stdout, generated files. Use one shared settings helper with filters for temp dirs, versions and durations. Run `cargo insta test --unreferenced=reject` in CI. Ban `assert_debug_snapshot!` in tests, for example with a grep in xtask.
6. **Hermetic external world**: fake linters as recorded-output stubs on the child PATH. Downloads come from a `file://` mirror fixture through a configurable base URL or cache directory. Set HOME and the XDG and cache directories per test to a temp dir. Add an env-gated `FORGE_TEST_REAL_TOOLS=1` suite that re-records the fixtures.
7. **nextest everywhere**, with `.config/nextest.toml` setting `slow-timeout = { period = "2s", terminate-after = 5 }` by default, a `ci` profile, and `--partition slice:` plus `archive` if CI ever needs sharding. Keep the default suite under a target such as 30s and treat a SLOW test as a bug.
8. **Build settings**: `debug = "line-tables-only"` in dev and test, `build-override opt-level = 3`, enable macOS developer mode for the terminal, `CARGO_INCREMENTAL=0` and `CARGO_PROFILE_DEV_DEBUG=0` in CI, and a single `CARGO_TARGET_DIR` (already the owner's practice for parallel agents).

---

## 2. Workspace architecture and boundaries

### 2.1 Workspace layout (matklad, "Large Rust Workspaces")
Source: https://matklad.github.io/2021/08/22/large-rust-workspaces.html

- **A flat `crates/*`** layout for 10k to 1M lines. "tree structure tends to deteriorate over time, while flat structure doesn't need maintenance."
- **The root is a virtual manifest.** No main crate at the root.
- **Each crate's name equals its folder name**, prefix included.
- Internal crates get `version = "0.0.0"` and `publish = false`.
- **All automation lives in Rust in an `xtask` crate**, not in Makefiles or shell scripts.
- Keep `src/lib.rs` even for one-file crates.

### 2.2 Layering, hexagonal design and functional core
Sources: https://rust-analyzer.github.io/book/contributing/architecture.html, https://www.howtocodeit.com/articles/master-hexagonal-architecture-rust, https://www.firezone.dev/blog/sans-io

- **rust-analyzer's model** is the best Rust template. Each crate in its code map has a one-paragraph purpose, and some carry an **"Architecture Invariant"** or an **"API Boundary"** marker:
  - `syntax` is "completely independent from the rest of rust-analyzer".
  - `base-db` knows nothing about Cargo or the filesystem; files are opaque IDs.
  - **Only the top `rust-analyzer` crate knows LSP and JSON.** "`ide` crate's API is build out of POD types with public fields." The core does no I/O.
  - Core types are deliberately **not serializable**. Serialization belongs to the edge.
  - Inner crates "are not, and will never be, an api boundary". Tests target only the boundary crates.
  - For Forge, the analogues are: Claude Code hook JSON, settings.json, and the YAML/TOML pack formats are **edge concerns**. The core engine works on typed, validated domain values.
- **Hexagonal in Rust** (howtocodeit): `domain` (models, ports as traits, services), `inbound` (CLI and hook entry points), `outbound` (adapters such as filesystem, process, HTTP). Further points:
  - Use newtypes with validating constructors.
  - **Keep serde off domain models**, because deserializing would bypass validation. Parse into DTOs at the edge, then convert.
  - Give each port its own error enum, with an `Unknown(anyhow::Error)` variant for unexpected failures.
  - `main` wires adapters into services.
- **Functional core and sans-IO** (Firezone): the core is pure state machines. "every function that needs to know the current time receives an `Instant` parameter". It returns *intents* (a transmit, or for Forge "run tool X with args", "write file Y"), and a thin shell performs them. It is easier to test and runtime-agnostic. The cost: multi-step flows become explicit state machines.
  - For Forge: plan, then execute. `plan(project_facts, packs, config) -> Vec<Action>` is pure. The shell gathers facts (reads files, runs tool version probes), runs the actions, and formats hook JSON. A `--dry-run`/plan output then also serves as the observable "peek inside" output for tests.

### 2.3 Enforcing boundaries
- **The crate graph is the enforcement mechanism.** A crate can't use what it doesn't depend on, so put each layer in its own crate(s).
- **cargo-deny `[bans] deny = [{ crate = "x", wrappers = ["y"] }]`** lets only `y` depend on `x` directly (https://embarkstudios.github.io/cargo-deny/checks/bans/cfg.html). Use it to keep `reqwest`, `serde_json`, `which` and the like inside their adapter crates. The docs don't say clearly whether workspace path crates are covered, so for internal edges prefer an xtask check.
- **An xtask "arch" check** (most robust; this is what rust-analyzer-style projects do *(synthesis)*): run `cargo metadata`, then assert an allow-list of workspace dependency edges per crate (layer N may depend only on layers below N). It can also grep `use` paths and fail. It runs as part of the test suite, following matklad's "Test everything".
- **Module-level rules**: cargo-pup (Datadog, early stage), an ArchUnit-style rustc lint configured in `pup.ron` or a Rust builder (https://github.com/datadog/cargo-pup, HN: https://news.ycombinator.com/item?id=44643867). `mille` is a TOML layer checker (https://docs.rs/crate/mille/latest). Both are immature; prefer crate-level boundaries plus xtask.
- **cargo-modules** (`cargo modules dependencies`) visualizes module graphs for audits; it isn't a gate *(general knowledge)*.

### 2.4 Errors
Source: https://github.com/dtolnay/thiserror

- "Use thiserror if you care about designing your own dedicated error type(s) … so that the caller receives exactly the information that you choose in the event of failure. This most often applies to library-like code. Use Anyhow if you don't care what error type your functions return … This is common in application-like code."
- For Forge, use a **thiserror enum per domain or port crate**, for example `PackLoadError { file, kind, path, reason }` and `ToolRunError`. Use **anyhow only in the bin crate and xtask**. Errors users can act on (bad pack YAML, unknown kind) should carry file and line. Load-time validation errors are a feature and belong in scenario snapshots.

### 2.5 xtask
Source: https://github.com/matklad/cargo-xtask

- `.cargo/config.toml`: `[alias] xtask = "run --package xtask --"`. One binary with subcommands, few dependencies (xshell for shell-like code), and it calls cargo through `$CARGO`.
- Forge tasks to put there: `arch` (layer check), `schema` (regenerate JSON Schemas for pack kinds and fail if stale), `docs` (glossary and kind reference generated from schemas), `lint-tests` (no `#[cfg(test)]`, no `assert_debug_snapshot!`), `ci` (the whole gate).

### 2.6 Proposed Forge layering, as a strawman to check against the code
```
L0  forge-model     domain types, newtypes, ids. No I/O, no serde on core types (or serde only on DTO mirrors)
L1  forge-packs     pack loading: files to DTOs to validated model (serde, schemars). Pure given bytes
L1  forge-engine    pure planning: facts + packs + config -> plan (actions, diagnostics)
L2  forge-ports     traits: Fs, ProcessRunner, Http/Downloader, Clock, Env
L3  forge-adapters  std fs, std::process, HTTP client, tool download/cache
L4  forge-cli       clap commands, Claude Code hook protocol (JSON stdin/stdout), wiring = the only "edge"
--  forge-tests     one integration binary + scenarios; depends on forge-cli only
--  xtask
```
Not every current crate needs to survive. The rule is that **each crate states one purpose, one invariant and whether it is an API boundary** in ARCHITECTURE.md, and the xtask enforces the dependency arrows.

---

## 3. Declarative content packs: how mature tools do it

### 3.1 Case studies

| Tool | Unit of extension | Schema and validation | Composition and override | Versioning |
|---|---|---|---|---|
| **pre-commit** (https://pre-commit.com/) | A repo with `.pre-commit-hooks.yaml` listing hooks: `id, name, entry, language, files, types, args, pass_filenames, minimum_pre_commit_version` | Fixed manifest schema. `meta` hooks `check-hooks-apply` and `check-useless-excludes` validate the *user config against reality* | The user's `.pre-commit-config.yaml` picks hooks by `id` and **overrides named fields** (`args, files, exclude, types, stages, additional_dependencies`); unset keys inherit. `repo: local` defines hooks inline | `rev` must be an **immutable** tag or SHA. `autoupdate` and `--freeze`. `minimum_pre_commit_version` per hook |
| **pre-commit `language`** | The engine owns *environment managers* per language (pip, npm, downloading node…). Hooks only *name* one | n/a | n/a | n/a |
| **MegaLinter** (https://megalinter.io/latest/contributing/) | One YAML **descriptor per language** defining its linters | JSON Schema for descriptors. Each linter **must ship success and failure test fixtures** | n/a | Generated artifacts: **docs, Dockerfiles, flavors, test classes and the config schema are all generated from descriptors** |
| **Trunk** (https://docs.trunk.io/code-quality/linters/custom-linters) | `lint.definitions[]`: `name, files, commands[{name, run, output, success_codes, read_output_from, parse_regex, parser}]` | A closed set of **output kinds** (`pass_fail`, `regex` with named groups `path,line,col,severity,message,code`; SARIF and others in the full reference) | `lint.enabled` by name; plugin repos | Pinned plugin refs (reference page not publicly fetchable) |
| **ESLint flat config** (https://eslint.org/docs/latest/extend/plugins) | Plugin object `{meta{name,version,namespace}, rules, processors, configs}` | Rule `meta.schema` validates options *(general knowledge; not on the fetched page)* | Config is an **array**; `files` globs scope objects; `extends: ["ns/recommended"]`. "Plugins cannot force a specific configuration to be used." | The plugin's `meta.version` |
| **Vale** (https://docs.vale.sh/keys/packages) | Packages = `styles/` (YAML rules) + `config/` (vocabularies) + optional `.vale.ini` | `meta.json` declares the required Vale version; rules that don't compile are **skipped with a warning** | Package inis are read **in listed order, then the project's own**. **List keys accumulate; scalar keys: last wins.** `vale sync` materializes them; installed content is git-ignored | URL pin + optional SHA-256 |
| **Semgrep** (https://docs.semgrep.dev/writing-rules/rule-syntax, https://docs.semgrep.dev/writing-rules/testing-rules) | `rules:` list. Required: `id, message, severity, languages, pattern*`. Optional: `metadata, fix, paths, options, min-version/max-version` | A formal JSON Schema (`rule_schema_v1.yaml`), `--validate`. **Tests live next to rules** (`rule.yaml` + `rule.py` with `# ruleid:` / `# ok:` annotations; `.fixed` files for autofix); `semgrep --test` | Registry rulesets | `min-version`/`max-version` per rule |
| **Renovate presets** (https://docs.renovatebot.com/config-presets/, https://docs.renovatebot.com/key-concepts/presets/) | JSON presets in repos: `extends: ["github>org/repo:name#tag"]` | `renovate-config-validator` in CI | "the *last* preset in the `extends` array wins"; presets can extend presets; **parameterized** `{{arg0}}`; `ignorePresets` | Git tag pins |
| **Kubernetes** (https://kubernetes.io/docs/reference/using-api/#api-versioning) | Objects identified by `apiVersion` (group/version) + `kind` | One schema per (group, version, kind) | n/a | `v1alpha1` → `v1beta1` → `v1`, with explicit deprecation windows |
| **Nix flakes** (https://nix.dev/manual/nix/2.24/command-ref/new-cli/nix3-flake-check) | A fixed set of output *kinds* (`packages.<system>.<name>`, `checks`, `apps`, `devShells`, `overlays`, `nixosModules`…) | `nix flake check` type-checks every known output kind and builds `checks` | Inputs pinned in a lock file | Lock file |

### 3.2 What these have in common: properties of a clean content format
1. **Few kinds, each with one schema.** Kubernetes `kind` and Nix output types are closed sets the engine knows. Packs add *instances* of kinds, never new kinds. pre-commit has essentially one kind (hook), Semgrep one (rule), Trunk two (linter, tool).
2. **The engine owns mechanisms; content owns data.** pre-commit's `language` and Trunk's `output` parsers are **closed enums of engine-provided mechanisms** that content selects by name. The engine never needs to know about "ruff". It only knows the "sarif" or "regex" output kind and the "uv"/"npm" environment kind. This fits the owner's "Forge is the engine" rule exactly.
3. **Stable IDs and namespacing.** ESLint `namespace/rule-id`, pre-commit `id`, Semgrep `id`. Overrides and references go through the ID, never the file path.
4. **Explicit, documented merge semantics.** Vale: list keys accumulate, scalars are last-wins, the project file is read last. Renovate: the last `extends` wins. pre-commit: per-field override by id. Choose **one** rule set and write it down. Ambiguous merging is the most common source of "concept blur".
5. **Validation at load time, with locations.** JSON Schema for every kind (MegaLinter, Semgrep), a `validate` command (Renovate, Semgrep), and "config vs. reality" checks such as pre-commit's `check-hooks-apply` and `check-useless-excludes`. Errors name the file and path.
6. **Versioning**: a format version (`apiVersion`, or `minimum_pre_commit_version`, `min-version`, Vale `meta.json`), plus immutable content pins (rev/tag/SHA). Since Forge has no users yet (no backward compatibility), one `forge: 1` field per file is enough to keep the option open.
7. **Tests travel with content.** Semgrep's `ruleid:`/`ok:` annotated targets and MegaLinter's mandatory good and bad fixtures. The engine provides **a generic harness that runs every pack's fixtures**, which ties back to section 1: pack scenario tests become datatest cases discovered from the pack directories.
8. **Generate docs and schema from the definitions** (MegaLinter generates docs, Dockerfiles and the schema). One source of truth.

### 3.3 Recommendations for Forge's packs
- **Write the closed list of kinds** (for example rule, tool adapter, capability, role, plus the newer examples and catalogues) on one page. For each kind give the definition, its identity (ID format), **which engine mechanism consumes it**, and its merge rule. If two kinds can't be told apart in one sentence, merge them.
- **Define each kind as a Rust DTO type deriving `serde::Deserialize` + `schemars::JsonSchema`.** Generate `schemas/<kind>.schema.json` from those types with an xtask and point the YAML language server at them (editor validation for pack authors). At load time, run deserialization with `deny_unknown_fields` and then *semantic* validation (dangling references, duplicate IDs). Report errors with `file:line` (for example via `serde_path_to_error` or a span-aware YAML parser) *(general knowledge)*.
- **Separate engine mechanisms from content**: output parsers (sarif, json-lines, regex), installers (uv, npm, binary download) and config writers are engine enums. Packs choose among them by name, as pre-commit's `language` and Trunk's `output` do.
- **One documented merge model**, for example built-in packs, then user packs, then project `.forge/`, then local `.forge/local`. Maps merge by ID, lists accumulate, scalars are last-wins, and an explicit `disable: [id]` (like Renovate's `ignorePresets`) is the only way to remove an item.
- **`forge pack validate` and `forge pack test`**: validate schemas and references, and run each pack's own fixtures (good and bad cases next to each rule, Semgrep style). Use the same harness in Forge's own suite.

---

## 4. Documenting concepts

### 4.1 Diátaxis
Sources: https://diataxis.fr/, https://diataxis.fr/compass/

- There are four kinds of document, chosen by two questions: **action or cognition?** and **acquisition or application?**
  - Tutorial: action, acquisition (learning a skill).
  - How-to guide: action, application (using a skill at work).
  - Reference: cognition, application.
  - Explanation: cognition, acquisition.
- Don't mix kinds within one page. Use the compass whenever a page "feels hard to write".
- For Forge:
  - **Reference**: the kind schemas, the CLI and the hook events, mostly generated.
  - **Explanation**: concepts, the merge model, why rules are structural.
  - **How-to**: write a tool adapter, add a rule, debug a hook.
  - **Tutorial**: your first pack.

### 4.2 Glossary and ubiquitous language (DDD)
Source: https://martinfowler.com/bliki/UbiquitousLanguage.html

- The language must be "rigorous" because software doesn't handle ambiguity well. "developers should watch for ambiguity or inconsistency that will trip up design." The language changes as understanding improves.
- For Forge, a **`docs/glossary.md`** in which every term has a one-sentence definition, **the Rust type that implements it**, **the YAML key or kind that expresses it**, and "not to be confused with". Enforce it: an xtask check that every pack kind and every public domain type appears in the glossary. Renaming code without renaming the glossary entry, or the reverse, is a review failure.

### 4.3 ARCHITECTURE.md
Sources: https://matklad.github.io/2021/02/06/ARCHITECTURE.md.html, https://rust-analyzer.github.io/book/contributing/architecture.html

- Keep it **short**. Include only "things that are unlikely to frequently change", and revisit it a couple of times a year.
- Sections:
  - Bird's eye view.
  - **Code map**: "where's the thing that does X?". It is "a map of a country, not an atlas of maps of its states".
  - **Architecture invariants**, especially the *absences*, such as "nothing in the model layer depends on the views".
  - **Layer boundaries**.
  - **Cross-cutting concerns**: testing, errors, observability.
- **Name files and types but don't link them**, so readers use symbol search and nothing goes stale.
- Follow rust-analyzer's per-crate "Architecture Invariant:" and "API Boundary:" markers.

### 4.4 Decision records (ADRs)
Source: https://cognitect.com/blog/2011/11/15/documenting-architecture-decisions

- Nygard's format: Title (a short noun phrase), Context ("forces at play"), Decision (full sentences, active voice), Status (proposed, accepted, deprecated, superseded), and Consequences (all of them, not only the positive ones).
- Numbered sequentially, "Numbers will not be reused". One or two pages. A reversed decision is kept and marked superseded.
- For Forge, the owner's settled decisions (in the memory file: "rules are structural", "Forge is the engine", "one rule per tool config", "no backward compat") are ADRs already. Move them to `docs/adr/NNNN-*.md` so they live with the code and the agents read them.

### 4.5 Bevy
Sources: https://bevy.org/learn/contribute/helping-out/writing-docs/, https://bevy.org/learn/contribute/helping-out/creating-examples/

- Bevy prefers **module-level docs and doc tests over standalone examples**, since they are "easier to keep up to date" and "the compiler will tell us when it breaks". Each example has a single learning goal.
- Forge disables doctests (section 1.9), so it gets the same "docs can't rot" property from **literate trycmd `.md` scenarios**: a how-to page whose `$ forge …` blocks run as tests.

### 4.6 Proposed docs layout
```
ARCHITECTURE.md                 bird's eye view, code map, invariants, boundaries, cross-cutting (short)
docs/glossary.md                ubiquitous language: term -> definition -> Rust type -> YAML kind/key
docs/explanation/               concepts: packs & kinds, merge model, hooks lifecycle, structural rules
docs/reference/kinds/*.md       generated from schemas (xtask docs)
docs/reference/cli.md, hooks.md generated / literate-tested
docs/how-to/*.md                write an adapter, add a rule, debug a hook (trycmd-tested where possible)
docs/tutorial/first-pack.md
docs/adr/0001-*.md ...          Nygard-format decisions
```

---

## 5. Ordered plan (synthesis)
1. **Write the concept documents before moving code**: the glossary plus the closed list of kinds with their merge model, and ARCHITECTURE.md. Agreeing on concepts is what gets rid of the blur; a code move without it only relocates it.
2. **Build the scenario test harness** (`crates/forge-tests`, scenario directories, fake tools on PATH, `file://` download mirror, boundary-only snapshots, nextest config) while the current tests still exist. Port behaviour into scenarios until coverage of user-visible features is comparable, *then* delete the unit tests and set `test = false` and `doctest = false`.
3. **Re-layer the crates** behind the now-stable scenario suite. Tests don't change, because they only see `forge-cli`. Add `xtask arch` so the arrows stay.
4. **Pack formats**: DTOs with schemars, generated schemas and reference docs, `forge pack validate` and `forge pack test`, one merge model.
5. **Build-time settings and CI**: dev profile, nextest `ci` profile, `--unreferenced=reject`, xtask gate.
