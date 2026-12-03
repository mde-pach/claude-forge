# Contributing to Forge

Forge is one Rust binary built from the Cargo workspace in `crates/`; the built-in packs are YAML in `packs/`, embedded in it. This page says where each kind of change goes. The specification is [`SPECS.md`](SPECS.md), an index of [`spec/`](spec/); a change to behaviour changes the spec and its tests together.

## Before you push

```sh
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

`rust-toolchain.toml` pins the toolchain. What `forge apply` writes for the sample repositories in `fixtures/samples/` is pinned by `insta` snapshots (`crates/forge-cli/tests/snapshots/`): after a change that alters the output, review them with `cargo insta review` (from `cargo install cargo-insta`) and read the diff; it should show only what you meant to change.

Generated files have a test that rewrites them:

- `schemas/*.json` come from the loader's types: `UPDATE_SCHEMAS=1 cargo test -p forge-packs --test schemas`.
- The model ids in the ai-models rules come from `packs/ai-models/models.tsv`: `FORGE_BLESS=1 cargo test -p forge-packs --test models_tsv`.

Tests that need the network or real tools are opt-in and run weekly in `.github/workflows/upstream.yml`: `FORGE_TEST_UPSTREAM=1` (newest npm/PyPI releases against the adapters), `FORGE_TEST_NETWORK=1` (real uv and pinned-tool downloads), `FORGE_TEST_INSTALL_TOOLS=1` with `FORGE_TEST_TOOLS=download` (pack examples with the real pinned tools: `cargo test -p forge-extensions --test code_examples --test data_examples --test infra_examples`). `FORGE_TEST_SANDBOX=1 cargo test -p forge-cli --test sandbox_testcontainers -- --nocapture` runs Testcontainers tests in Python and Node under Claude Code's sandbox runtime (`srt`) with the sandbox entries `forge apply` writes on this machine (needs Docker, `srt`, `uv`, `npm`; not in CI, which has no sandbox). Hook budgets: `FORGE_BUDGETS=1 cargo test --release -p forge-cli --test hook -- --ignored budgets`, on a quiet machine.

The docs site (`docs/`, Astro) is built with Bun: `cd docs && bun install && bun run dev`. It reads `claude-forge packs dump --json`, the commands' `--help` and `schemas/`.

## Where things live

| You want to change | Where |
|---|---|
| A rule, or a new one | `packs/<pack>/rules/<name>.yaml` (YAML only) |
| A pack, or a new one | `packs/<path>/pack.yaml` (`detect`, `context`, `requires`, `tool_off`), `rules/`, `init/`; a sub-pack is a sub-directory with its own `pack.yaml` |
| A capability (§20), or the capability file format | `packs/<pack>/capabilities/<name>.yaml`; the format and lints in `crates/forge-packs`, the gates and the capability engine in `crates/forge-capabilities` |
| The pack format, its schema, the content lints | `crates/forge-packs` (`model.rs`, `adapter.rs`, `offer.rs`, `lint.rs`, …); `schemas/*.json` are generated from its types |
| A file role (`@python-tests`) | `packs/<pack>/roles/<name>.yaml` (and §15.4) |
| How a release of a tool is invoked, where the project configures it, how its output becomes findings | `packs/<pack>/adapters/<tool>.yaml`, in the pack that owns the tool (§16, §16.5 `findings` and `diagnostics`) |
| A pinned tool, its version and its downloads | the adapter's `provision:` (§17.2); `crates/forge-tools` is the generic downloader and verifier, and names no tool |
| What the guard knows of a command (its options, what its subcommands install or run) | the adapter's `commands:` (§9.7); the parser and matcher in `crates/forge-guard` (`checks/`, and `GuardCheck` in `forge-packs/src/model.rs`) |
| An MCP server every session gets (Serena) | the adapter's `mcp:` (§17.8), `packs/code/adapters/serena.yaml`; the engine in `crates/forge-packs/src/mcp.rs` |
| A language: its files, grammar, module rule, types engine | `packs/<pack>/languages/<name>.yaml` (§6.1); a new grammar is linked into the binary (`GRAMMARS` in `forge-packs/src/language.rs`, the `ast-grep-language` features in `crates/forge-check`) |
| An ecosystem: its facts and signals, manifests, locks, environment, launchers | `packs/<pack>/ecosystem.yaml` (§5.3, §5.4); a format that needs real parsing (a lock, a manifest's entries, a version form) is `crates/forge-ecosystems/src/<pack>/`, declared by name in the ecosystem's `code` |
| The types engine | `crates/forge-engine` (the daemon, LSP, the hub); the servers are adapters' `types_engine` (ty's, tsc's; §15.2), their code `crates/forge-ecosystems/src/<pack>/types.rs`, declared as the ecosystem's `code.types` |
| Lists and tables a builtin or reader reads (lock files, a tool's config, the comment prefixes) | `packs/<pack>/builtins/<name>.yaml` (§6.4); a project replaces a key in `.forge/builtins/` |
| A pack's extension (`forge_condor`, `forge_tflint`, …) | declared in its `pack.yaml` `extensions:`, its code a module of `crates/forge-extensions/src/<pack path>/` (§6.4) |
| A setup offer `forge apply` makes | `packs/<pack>/offers/<name>.yaml` (§3.5); an action the generic forms cannot say is pack code, declared in `pack.yaml` `offer_code:`, in `crates/forge-extensions` (`offer.rs`, the pack's module) |
| A pack's section of forge.yaml (`python:`, `docker:`) | the pack's `pack.yaml` `settings:`, merged into `schemas/forge.schema.json` |
| The engine's builtins (`forge_do`, `forge_keys`, `forge_role`, …) | `crates/forge-check/src/builtins/` (the machinery, `forge_packs::extension::MACHINERY`) |
| Config readers, key assertions, config edits shared by the engine | `crates/forge-helpers` |
| Project facts, activation, placement | `crates/forge-detect` |
| What gets written (rules files, settings, the lock, pre-commit) | `crates/forge-render` |
| The checker: change sets, ast-grep and grep targets, stages, ratchets, `forge_do`, the readers | `crates/forge-check` |
| Hook behaviour (`claude-forge hook <event>`) | `crates/forge-hooks` |
| A command or its output | `crates/forge-cli` |
| The cache and state layout; the launcher | `crates/forge-home`; `crates/forge-launcher` |

### Data or extension?

Forge is the engine: no tool, framework or rule is named in its Rust. When a pack needs something new:

- **Logic several tools share is data**, a section of a schema the engine reads: a reader of line or JSON output (`findings`), config places (`config.places`), a fix summary (`diagnostics.fixes`). Add a field only when a second tool needs it, or when the one that does cannot do without it: a new field used by one file needs a reason in its doc comment and the spec.
- **One tool's quirk, or real parsing, is code** the pack declares: an extension (`pack.yaml` `extensions:`, `crates/forge-extensions`) for a format or protocol no target expresses (Alembic's revision graph, a registry's API), an offer action (`offer_code:`) for a config that is code, or the ecosystem's `code` (`crates/forge-ecosystems`) for a lock or manifest format.

## Recipes

### A new rule

Add `packs/<pack>/rules/<name>.yaml` with `id: <pack>/<name>`, a one-sentence `description`, `scope`, `enforce` and `examples` (`match` and `no_match`, near misses included). Prefer, in order: a `tool` target (the project's linter already has the diagnostic) with an `ast-grep` stand-in, an `ast-grep` target, a `grep` target for text ast-grep cannot parse, a `check`, a `permission`, a `guard`. A guard matches the parsed command (`command: {name: git, sub: [push], flags_any: [--force]}`), never its raw text. The examples are its tests: `cargo test --workspace` runs them through the code that enforces each target. Agent-facing text (descriptions, context, findings) never names Forge's internals; the content lints fail if it does.

### A new pack

Add a directory with a `pack.yaml` (`id` equal to its path, `level`, `detect`, optionally `requires`, `context` and `tool_off`). A child pack is a sub-directory with its own `pack.yaml`; it is active only under an active parent. Context is a list of items, each with an optional `when` (`deps`, `files`, `facts`, `packs`), and true for every machine: it depends only on repository content. Add a sample under `fixtures/samples/` when the pack changes what a typical project gets.

### A new extension

Declare it in its pack's `pack.yaml` under `extensions:` (`name`, `description`, the builtin `data`, `roles` and `tools` it reads, the `rules` that call it) and write its function in the module of `crates/forge-extensions` named after the pack (`packs/python/sqlalchemy/alembic` → `src/python/sqlalchemy/alembic/`). The build generates the registry from the declarations: a declaration without its function does not compile. A rule's check calls it as `forge_<name>`. Its findings are for the agent (`path:line description`); anything for the person (a tool that could not run, a skip) is a note, which never blocks. A local pack cannot declare one: its code ships with Forge.

### A tool adapter, or a new release of a tool

A check asks a tool for an operation (`forge_do <tool> <operation> {files}`), never with a command line of its own. The adapter, `packs/<pack>/adapters/<tool>.yaml` in the pack that owns the tool, lists version ranges, each citing the changelog entry that makes it a range, with the arguments of each operation there (`null`: that range cannot), and `verified`, the newest release it was proven on. When the weekly upstream job reports a newer release, read its changelog, add a range if something changed, and raise `verified`; for an npm or PyPI tool, add it to `REGISTRY` in `crates/forge-check/tests/upstream.rs`.

## Writing specification tests

Behaviour in `spec/` is proven by Rust tests next to the code:

- Unit behaviour goes in the crate's `#[cfg(test)]` module; behaviour across crates in its `tests/*.rs` integration tests; end-to-end behaviour of the commands in `crates/forge-cli/tests/` (`apply.rs`, `hook.rs`, `check.rs`, `e2e.rs`), which run the built binary on a copy of a sample.
- A test's name is the requirement, in the present tense (`second_apply_is_up_to_date`); a `//` comment above it explains.
- Output that is long or easy to get subtly wrong is an `insta` snapshot; review changes with `cargo insta review`.
- A test that needs a tool which may be missing says so and does not count as passed: it prints why it skipped, or uses a stand-in on PATH that can log its arguments for the test to assert. A test that needs the network or a real tool is opt-in through a `FORGE_TEST_*` variable, and runs in the weekly upstream job.
- Tests do not depend on each other or on the machine: each works in its own temporary directory, with `FORGE_HOME` pointing into it.
- Timing tests are `#[ignore]` and opt-in (`FORGE_BUDGETS=1`), run in release on a quiet machine.
