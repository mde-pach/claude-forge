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
design/benchmark.md  the hooks' latency targets, measured by the benchmark
scripts/ci/        the architecture criteria and the qlty gate CI runs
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
| An ecosystem's code (a lock or manifest format), a pack extension | `crates/forge-ecosystems`, `crates/forge-extensions`, declared in the pack's `code:` |
| Finding, invoking, reading, configuring and downloading tools | `crates/forge-tools` |
| The type service, the LSP hub, MCP servers | `crates/forge-services` |
| Runs: triggers, the run policy, bases, rule runs, dispositions | `crates/forge-check` |
| Capability triggers, gates, the capability selector | `crates/forge-capabilities` |
| What `forge apply` writes, the record, drift, `forge remove` | `crates/forge-apply` |
| Hook events and the session | `crates/forge-app/src/hook`, Claude Code's side in `crates/forge-app/src/host` |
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

Forge's behaviour tests live in `crates/forge-tests`, drive the real `claude-forge` binary through its command line and
the hook protocol, and never import a `forge_*` crate. What the binary cannot show (load refusals, races in one
process, a pure function over the cases the spec lists) is tested on a crate's API in its `tests/` directory, its pack
files loaded with `crates/forge-test-packs`. Library crates have
`test = false` and `doctest = false`: no `#[test]` or `#[cfg(test)]` in their `src/` (ADR 0007).

```sh
cargo t                          # builds forge-cli, then runs every test (behaviours and pack cases)
cargo t -E 'test(/s09_/)'        # arguments go to nextest, on the behaviours: chapter 09 only
cargo t -E 'binary(packs)'       # the pack test cases only
NEXTEST_PROFILE=ci cargo t       # another nextest profile
```

`cargo t` is an alias (`.cargo/config.toml`) for the `forge-t` program, which builds the binary under test with
the optimised `forge-test` profile and then runs `cargo nextest run`. With no argument it runs the whole
workspace; with arguments it adds `--test forge` unless they select the pack cases. Test names are module paths,
so a filter never starts with `^`. Install
[cargo-nextest](https://nexte.st/) first. The profiles are in `.config/nextest.toml`.

- **Two test binaries.** `forge` (`tests/forge/`): one module per spec chapter (`s02_packs` … `s12_distribution`),
  one test per behaviour, named `sNN_M_<slug>` after behaviour `NN.M`. `packs` (`tests/packs/`): one trial per test
  case of every bundled rule, policy and catalogue, from `claude-forge pack test --json`.
- **Real tools, one shared cache.** No tool is faked and nothing is skipped or gated by an environment variable. A
  test that needs ruff gets the real pinned ruff. Tools are downloaded once into `<target>/forge-test-cache`, shared
  by every test and every run (`FORGE_TEST_CACHE` moves it, e.g. to a directory CI caches). Every test has its own
  temporary repository, `HOME` and state root.
- **The capability selector.** Tests never call the real selector and never need its key. A loopback selector in
  the test process answers what the test scripts and records each request.

How to write a test, and every fixture helper: [`crates/forge-tests/README.md`](crates/forge-tests/README.md).

## Packs

The bundled packs in `packs/` are source files: edit them directly. Check a pack change with:

```sh
claude-forge pack validate              # every load issue and warning; exit 1 if the packs do not load
claude-forge pack test <pack or item>…  # the named items' test cases (all when none)
```

Every rule and policy carries `tests` (`match` and `no_match`), with the exceptions of 04.82 and 04.125, and every
catalogue its cases (05.106); a capability has none (05.62). The writing-packs pages of the site teach the format; the schemas are
generated from the loader's types and committed in `schemas/`: after changing a wire type, run
`cargo test -p forge-packs --test schemas` (test `s02_50`), which fails while they differ and writes the generated
ones to commit.

## The spec

`spec/` is normative and written in the vocabulary of chapter 01's glossary. Each chapter has Definitions, numbered
behaviours `NN.M` (one observable fact each, one test each), then Formats. Rationale goes to `design/adr/`, never to
the spec.

When the spec is silent, ambiguous or contradicts itself, change the spec text in the same change as the code. A
decision that shapes Forge beyond one behaviour gets an ADR in `design/adr/` with the next number.

## The documentation site

```sh
cd docs && bun install && bun run dev      # or: bun run build
```

The teaching pages are `docs/src/content/docs/`. The reference is generated: `bun run data` (run by `dev` and
`build`) builds the binary and writes `docs/.data/` from `claude-forge pack dump` and every command's `--help`; the
schema pages read `schemas/` and the spec pages render `spec/`. `bun run build` fails when a rule, policy or
capability has no page, an internal link does not resolve, or an example that begins with `# packs/<file>` says what the
file does not (it may leave things out; a text may stop at `…`).
