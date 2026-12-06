# Contributing to Forge

Forge is one Rust binary built from the Cargo workspace in `crates/`. The bundled packs are YAML in `packs/`,
embedded in the binary at build time. The reference for what Forge does is the specification in [`spec/`](spec/): a
change of behaviour changes the spec and its behaviour tests together. [`ARCHITECTURE.md`](ARCHITECTURE.md) is the
map of the code: the pipeline, the crates by layer and the invariants each one keeps.

## Before you push

```sh
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo t
```

`rust-toolchain.toml` pins the toolchain; `rustfmt.toml` sets the format (width 120).

## Workspace layout

```
crates/            the workspace: one crate per boundary, by layer (ARCHITECTURE.md)
packs/             the bundled packs, embedded in the binary by crates/forge-packs/build.rs
spec/              the specification: chapters 01–12, numbered behaviours NN.M
docs/              the documentation site (Astro, Bun)
design/adr/        why Forge is built the way it is
design/rework/     the rework plan, its log, the resolutions log and the pack migration
install.sh, npm/, python/   the install routes (spec 12)
```

Where a change goes:

| You want to change | Where |
|---|---|
| A rule, policy, capability, setup, tool, command model, role, norm | the pack's YAML under `packs/<pack>/` (layout in spec [02](spec/02-packs.md)); no Rust |
| The format of a pack file, the loader, validation, the schemas | `crates/forge-packs` (wire types are private to it) |
| Project facts, the `when:` condition, activation, decisions, the plan | `crates/forge-model` |
| Bash parsing, command models, policy deciders, behaviour counting | `crates/forge-guard` |
| The contract pack code is written against | `crates/forge-sdk` |
| An ecosystem's code (a lock or manifest format), a pack extension | `crates/forge-ecosystems`, `crates/forge-extensions`, declared in the pack's `code:` list |
| Finding, invoking, reading, configuring and downloading tools | `crates/forge-tools` |
| The type service, the LSP hub, MCP servers | `crates/forge-services` |
| Runs: triggers, the run policy, bases, rule runs, dispositions | `crates/forge-check` |
| Capability triggers, gates, the capability selector port | `crates/forge-capabilities` |
| What `forge apply` writes, the record, drift, `forge remove` | `crates/forge-apply` |
| Hook events and the session | `crates/forge-hooks` |
| A command's use case (apply, status/explain/diff, remove, pack validate/test/dump, use) | `crates/forge-app` |
| A command's flags, the composition root | `crates/forge-cli` |
| The version launcher | `crates/forge-launcher` |
| A behaviour test | `crates/forge-tests` |

Forge is the engine: no pack, tool, language or role name appears in an engine crate. A new case is pack data, a
table cell or a variant. When a pack needs something the engine cannot express, say what is missing before changing
the engine.

### The World ports

The outside world enters only through `forge-core`'s ports (`crates/forge-core/src/world/`): `Env` (the environment,
read once), `Home` (the cache and state roots), `Proc` (processes), `Git`, `Http` and `Clock`. `forge-cli` builds
one `World` and passes down the parts each use case needs. Library crates never call `std::env::var`,
`std::process::Command::new`, `SystemTime::now` or `std::env::current_dir`: `clippy.toml` disallows them, and the
one port implementation that needs each carries an `#[expect(clippy::disallowed_methods)]`.

## Tests

Forge has behaviour tests only. They live in `crates/forge-tests`, drive the real `claude-forge` binary through its
command line and the hook protocol, and never import a `forge_*` crate. Library crates have `test = false` and
`doctest = false`; do not add `#[test]` or `#[cfg(test)]` to them.

```sh
cargo t                          # builds forge-cli, then runs cargo nextest on forge-tests
cargo t -E 'test(/^s09_/)'       # extra arguments go to nextest: chapter 09 only
cargo t -E 'binary(packs)'       # the pack test cases only
```

`cargo t` is an alias (`.cargo/config.toml`) for the `forge-t` program, which runs
`cargo build -p forge-cli` and then `cargo nextest run -p forge-tests`. Install
[cargo-nextest](https://nexte.st/) first. The profiles are in `.config/nextest.toml`.

- **Two test binaries.** `forge` (`tests/forge/`): one module per spec chapter (`s02_packs` … `s12_distribution`),
  one test per behaviour, named `sNN_M_<slug>` after behaviour `NN.M`. `packs` (`tests/packs/`): one trial per test
  case of every bundled rule, policy and capability, from `claude-forge pack test --json`.
- **Real tools, one shared cache.** No tool is faked and nothing is skipped or gated by an environment variable. A
  test that needs ruff gets the real pinned ruff. Tools are downloaded once into `<target>/forge-test-cache`, shared
  by every test and every run (`FORGE_TEST_CACHE` moves it, e.g. to a directory CI caches). Every test has its own
  temporary repository, `HOME` and state root.
- **The capability selector.** Tests never call the real selector and never need its key. A loopback selector in
  the test process answers what the test scripts and records each request. `forge pack test` replays each
  capability's recorded answers (`capabilities/<name>.answers.json`). Recording them,
  `forge pack test --record <id>…`, calls the real selector with the key: a person runs it by hand when a
  capability's cases change, and commits the recordings. No test suite runs it.

How to write a test, and every fixture helper: [`crates/forge-tests/README.md`](crates/forge-tests/README.md).

## Packs

The bundled packs in `packs/` are currently **generated**: `design/rework/migration/migrate.py` rebuilds `packs/`
from the old layout in `old/packs/` (a mechanical pass, model-change tables, then hand-written files from
`design/rework/migration/manual/`). Until `old/` is deleted, change a bundled pack through the migration (its tables
or `manual/`) and re-run it with `python3 -I design/rework/migration/migrate.py`; an edit made directly in `packs/`
is overwritten by the next run.

When `old/` is deleted, `migrate.py` and `design/rework/migration/` are deleted with it. From then on, packs are
edited directly in `packs/`, like any other source file.

Either way, check a pack change with:

```sh
claude-forge pack validate              # every load issue and warning; exit 1 if the packs do not load
claude-forge pack test <pack or item>…  # the named items' test cases (all when none)
```

Every rule and policy carries `tests` (`match` and `no_match`); every capability carries `tests` (`selected` and
`not_selected`) and its recorded answers. The writing-packs pages of the site teach the format; the schemas are
generated from the loader's types and committed in `schemas/`: after changing a wire type, run
`cargo run -p forge-packs --example schemas -- schemas` (behaviour test `s02_50` fails while they differ).

## The spec and the resolutions log

`spec/` is normative and written in the vocabulary of chapter 01's glossary. Each chapter has Definitions, numbered
behaviours `NN.M` (one observable fact each, one test each), then Formats. Rationale goes to `design/adr/`, never to
the spec.

When the spec is silent, ambiguous or contradicts itself, the answer is recorded in the resolutions log,
[`design/rework/R0-resolutions.md`](design/rework/R0-resolutions.md): one numbered line (`R<n>`) per decision, then the
spec text is changed to match. Progress of the rework is in [`design/rework/LOG.md`](design/rework/LOG.md).

## The documentation site

```sh
cd docs && bun install && bun run dev      # or: bun run build
```

The teaching pages are `docs/src/content/docs/`. The reference is generated: `bun run data` (run by `dev` and
`build`) builds the binary and writes `docs/.data/` from `claude-forge pack dump` and every command's `--help`; the
schema pages read `schemas/` and the spec pages render `spec/`. `bun run build` fails when a rule, policy or
capability has no page or an internal link does not resolve.
