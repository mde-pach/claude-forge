# forge-tests

Forge's behaviour tests. They run the real `claude-forge` binary through its command line and the hook protocol,
with real pinned tools. They never import a `forge_*` crate, so changing Forge's internals never changes a test
(ADR 0007).

## Running

```sh
cargo t                              # builds forge-cli, then: cargo nextest run --workspace
cargo t -E 'test(/s09_/)'            # extra arguments go to nextest: here, chapter 09 only
cargo t s09_47                       # a name filter: the behaviours whose name holds it
cargo t -E 'binary(packs)'           # the pack test cases only
cargo t -E 'binary(packs) and test(/python\/ruff/)'   # one pack's cases
NEXTEST_PROFILE=ci cargo t           # CI: also writes target/nextest/ci/junit.xml
```

`cargo t` is an alias (`.cargo/config.toml`) for the `forge-t` program in this crate. It builds the binary under
test with the optimised `forge-test` profile of `Cargo.toml`, then runs `cargo nextest run --workspace`. With no
argument every test runs, both test binaries included. Any argument selects the behaviours' binary: `forge-t` adds
`--test forge` and passes the arguments on as they are, so that a filter never starts the full `pack test`. When an
argument names the `packs` binary (`--test packs`, or `binary(packs)` in a filterset), the arguments alone select.
The profile is nextest's: `NEXTEST_PROFILE=ci`, or `--profile ci` (an argument, so behaviours only). The tests use
`<target>/forge-test/claude-forge`, or the binary that `FORGE_BIN` names. If the binary is missing, they fail and
say how to build it.

The tests of this crate are two binaries, and some crates have their own:

| Binary | What |
|---|---|
| `forge` (`tests/forge/`) | Behaviours. Each spec chapter has its own module (`s02_packs` … `s12_distribution`). A case with its own setup is its own test: a lettered test `sNN_M_<letter>_<slug>`, or an `rstest` case. Several commands checked against one setup stay one test. Items several chapters use live in `forge_tests::fixtures`; a chapter never imports another's support module. |
| crate tests | What needs no process, in the crate that owns it: `forge-core/tests/core.rs` (templates, key paths, globs, versions, numbers, the JSON(C), TOML, YAML and INI readers and editors, the line diff), `forge-model/tests/conditions.rs` (the condition evaluator) and `forge-guard/tests/guard.rs` (command lines and calls through the guard), as `rstest` tables and `proptest` properties; `forge-packs/tests/refusals.rs`, the load refusals of chapters 02–06: pack files built with the harness's `Pack`, loaded in memory by `forge_test_packs::Load`, as the guard's and the conditions' are: beside the bundled packs, with the code this Forge is built with; `forge-packs/tests/schemas.rs` (`schemas/` is what the types generate, 02.50) and `values.rs` (compiled values); `forge-project/tests/` (`pack_code.rs`, `snapshot.rs`) and `forge-services/tests/start.rs`, moments no command can be stopped at. A refusal test that also checks a command (exit code, message, a positive half) stays a behaviour. |
| `packs` (`tests/packs/`) | Each case that `claude-forge pack test --json` prints becomes a trial named `<item>::<expect>[<case>]`; one more trial fails when it prints a case without a trial. Listing names the cases from `pack dump` and starts `pack test` in the background, so it runs beside the behaviours; it runs once per build of the binary and of the harness, and each trial waits for its result, then reads its item's small file of it (`pack-test/<key>/`, the key hashing both executables; the bundled packs are inside the binary). Only an outcome `pass` passes. At most 4 trials run at once (nextest's `packs` test group). |

## No fakes, no skips

The tests run one way. No tool is faked, no test is gated by tiers or environment variables, nothing is `#[ignore]`d,
and no test passes just by printing "skipped". If a test needs ruff, it gets the real pinned ruff. If a case's tool
cannot be had, the case fails (spec 02.67).

## The capability selector

Tests never call the real capability selector and never need its key. `Selector::start()` runs a loopback
selector in the test process: it speaks the protocol the shipped configuration names
(`crates/forge-capabilities/data/selector.yaml`), answers each statement the value the test scripts (`answers`,
`always`, `omits`; 0 otherwise; `status` and `body` for failures) and records every request (`calls`, `one_call`).
`configure(&p)` points the project's Forge at it through `<config>/selector.yaml` with a dummy key.

Capabilities have no pack cases (05.62): which prompts select one is the selector's judgement, a third-party answer.
The behaviour tests check what Forge sends the loopback selector and what it does with each kind of answer.

## The tool cache

Real tools are downloaded once and then reused:

- Every test runs Forge with `XDG_CACHE_HOME=<target>/forge-test-cache`. Forge's cache root (spec 12.42) is
  therefore `<target>/forge-test-cache/forge/`, and every test and every run shares it. A tool lands in
  `tools/<tool>/<version>/`, keyed by its pin. The first test that needs it downloads it, under Forge's own
  per-release lock (12.48), so tests running at the same time download it only once. After that, every test reuses
  it. The cache also holds the stored `pack test` result (`pack-test/`).
- `FORGE_TEST_CACHE=<dir>` moves the shared cache, for example to a directory that CI caches between runs (key it
  on the pins).
- `FORGE_TEST_TOOL_CACHE=<dir>` passes a read-only tool cache to Forge as `FORGE_TOOL_CACHE` (12.50). Forge looks
  tools up there first and never writes there.
- A test of the cache itself calls `p.private_cache()`. It then gets its own empty cache root, and the shared cache
  becomes its read-only `FORGE_TOOL_CACHE`.
- `forge pack test` installs each set of manifests its cases declare once, in `forge/test-projects/<hash>/`, and never
  removes one. A run of the pack cases (one per build of the binary) first removes those installed more than two days
  ago, unless a `forge pack test` of any run is going. One generation is about 170 projects.
- Deleting the cache costs only download time (12.48).

## The release mirror

Every project's Forge downloads through a release mirror (`<config>/downloads.yaml`, 12.54) that the harness serves on
loopback (`forge_tests::http::mirror_url`). The mirror answers `/<host>/<path>` from
`<shared cache>/mirror/<host>/<path>/` and fetches it from `https://<host>/<path>` only when it is absent (an index
page once per `Accept` header). uv's and
Bun's own downloads go through it too: the tests set `UV_PYTHON_INSTALL_MIRROR`, `UV_DEFAULT_INDEX` and
`BUN_CONFIG_REGISTRY` to it (Bun asks a registry at its root, so the npm registry has a loopback server of its own), and it serves index pages with their links pointing back at it. So a test with a cold
tool cache (`p.cold(…)`) installs its pins again, through Forge's real download path, without going to GitHub, PyPI
or npm: the internet is used once per shared cache, for a file no earlier run fetched. A test that needs a failing
download points the project at a dead mirror (`write_mirror_config(&p.config_root(), "http://127.0.0.1:9")`).

`HttpServer::serve(handler)` is the one loopback server: the mirror, the release directories of chapter 12
(`HttpServer::files`) and the capability selector are handlers of it. Each records every request.

Everything else belongs to one test. Each test gets its own temporary root in its run's directory,
`/tmp/ft/<first 8 characters of NEXTEST_RUN_ID>/`, kept short so that sockets fit (`FORGE_TEST_TMPDIR` replaces
`/tmp`). When its `Project` drops, the type services Forge started there are stopped and the root is deleted. A test
nextest kills leaves both behind: the first process of the next run clears every run no test process holds. The root
holds `repo/` (the project), `home/` (`HOME`, with the user level in `home/.claude/`), `state/` (`XDG_STATE_HOME`, so
the state root is `state/forge/`), `tmp/` (`TMPDIR`) and `bin/`.
`bin/` holds `claude-forge` and `forge`, which link to the binary under test, and a `claude` that only answers
`--version` with a new enough one (12.6); it comes first on `PATH`. Forge does
not inherit the test process's environment. It gets a clean one: the system `PATH` plus git's directory, or
`FORGE_TEST_PATH`. It also gets proxies and certificates, a fixed git identity and date (so commit hashes are the
same on every run), and `NO_COLOR=1`. Set `FORGE_TEST_KEEP=1` to keep each test's root, in
`/tmp/ft/kept/`, and print its path.

## Writing a test

Each spec behaviour `NN.M` becomes one test named `sNN_M_<slug>`, placed in its chapter's module:

```rust
// tests/forge/s08_runs.rs
use forge_tests::{Pack, Project, json};

#[test]
fn s08_12_a_blocking_finding_fails_the_commit_check() {
    let p = Project::new();
    p.pack(&Pack::new("acme").rule("no-todo", json!({
        "description": "No TODO left in code.",
        "enforce": [ /* chapter 04 */ ],
    })));
    p.file("app.py", "x = 1\n").commit("init");
    p.file("app.py", "x = 1  # TODO\n").stage(&["app.py"]);

    p.forge(["check", "--changed", "--json"])
        .exit(1)
        .has_finding_at("acme/no-todo", "app.py");
}

#[test]
fn s09_47_running_forge_by_hand_is_denied() {
    let p = Project::new();
    p.apply();
    let s = p.session();
    s.pre_tool(&s.bash("forge check")).denies("they are not run by hand");
}
```

The fixture layer (`src/`); each type's methods are in its rustdoc (`cargo doc -p forge-tests --open`):

| Item | What |
|---|---|
| `Project` | One test's repository and sandbox: its files, configuration, project items, git, environment, and runs of Forge (`forge(args)`, `apply`, `check`, `status_json`). |
| `Pack` | A pack tree, written into `.forge/packs/` with `Project::pack`. Item contents are YAML text or `json!(…)`. |
| `Forge` | One command to configure (`p.forge_cmd()`, or `p.program(path)` for any other program): arguments, environment, stdin, directory; then `run()`, `spawn()`, `terminal()`, `lsp()` or `mcp()`. |
| `Run` | What a command did: exit code, stdout, stderr, the `--json` report, and assertions that show the whole run when they fail. |
| `Session` | `p.session()`: `claude-forge hook <event>`, one process per call, as Claude Code runs it: single events, whole tool calls (`write_through`, `write_all`, `bash_through`), a line of the agent's shell (`agent_bash`) and Claude Code's dispatch over the applied settings (`dispatch`). |
| `HookResponse` | What a hook answered, with assertions (`denies`, `has_context`, `blocks`, …). |
| `Terminal` | The binary under a pseudo-terminal: `expect` a text, `send` text or `press` keys, `finish`. |
| `Running` | A command in the background: wait for a condition, send a signal, `finish` or `stop`. Dropping it ends the process. |
| `Sleeper` | `p.sleeper()`: a command that sleeps (`action`) and marks its start (`started`), to show that what a stopped run started is stopped too (`assert_stopped`). |
| `DebugLog` | `p.debug_log()`: `FORGE_DEBUG` set for every later run; `take()` gives the lines written since, `take_runs(&["ls-files"])` the processes whose command line holds those words. |
| `Served` | `p.serve(["types"])`: `forge serve <…>` in the background, and its socket; `loaded()` has the project's units loaded too. `serve::ask_socket` sends JSON lines to a socket. |
| `Selector` | The loopback capability selector (above). |
| `HttpServer` | A loopback HTTP server: `serve(handler)`, or `files(root)` for a directory. It records each request. |

The modules `state` (where Forge keeps a project's state, `forge pack validate` and `forge status`), `report` (notes,
findings and sections of a `--json` report), `record` (the lock and the machine record, as TOML tables), `files` (hashes, snapshots,
searches), `release` (local releases, launcher stubs), `gg` (git as a test tool, and rules that call it), `fixtures`
(items and projects several chapters share), `issues` (`LoadIssues`: what a load refused, asserted alike of the binary
and of an in-memory load), `pinned`, `npm` and `uv` (real tools the harness runs) hold functions.
