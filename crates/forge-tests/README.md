# forge-tests

Forge's behaviour tests. They run the real `claude-forge` binary through its command line and the hook protocol,
with real pinned tools. They never import a `forge_*` crate, so changing Forge's internals never changes a test
(ADR 0007, PLAN §7).

## Running

```sh
cargo t                              # builds forge-cli, then: cargo nextest run -p forge-tests
cargo t -E 'test(/^s09_/)'           # extra arguments go to nextest: here, chapter 09 only
cargo t -E 'binary(packs)'           # the pack test cases only
cargo t --profile ci                 # CI: also writes target/nextest/ci/junit.xml
```

`cargo t` is an alias (`.cargo/config.toml`) for the `forge-t` program in this crate. It runs
`cargo build -p forge-cli` and then `cargo nextest run -p forge-tests <your arguments>`. You can also run the two
steps yourself. The tests use `<target>/debug/claude-forge`, or the binary that `FORGE_BIN` names. If the binary is
missing, they fail and say how to build it.

There are two test binaries:

| Binary | What |
|---|---|
| `forge` (`tests/forge/`) | Behaviours. Each spec chapter has its own module (`s02_packs` … `s12_distribution`). |
| `packs` (`tests/packs/`) | Each case that `claude-forge pack test --json` prints becomes a trial named `<item>::<expect>[<case>]`. `pack test` runs once per build of the binary, and the other nextest processes reuse its result. |

## No fakes, no skips

The tests run one way. No tool is faked, no test is gated by tiers or environment variables, nothing is `#[ignore]`d,
and no test passes just by printing "skipped". If a test needs ruff, it gets the real pinned ruff. If a case's tool
cannot be had, the case fails (spec 02.67).

## The tool cache

Real tools are downloaded once and then reused:

- Every test runs Forge with `XDG_CACHE_HOME=<target>/forge-test-cache`. Forge's cache root (spec 12.42) is
  therefore `<target>/forge-test-cache/forge/`, and every test and every run shares it. A tool lands in
  `tools/<tool>/<version>/`, keyed by its pin. The first test that needs it downloads it, under Forge's own
  per-release lock (12.48), so tests running at the same time download it only once. After that, every test reuses
  it. The cache also holds the parsed-pack cache and the stored `pack test` result (`pack-test/`).
- `FORGE_TEST_CACHE=<dir>` moves the shared cache, for example to a directory that CI caches between runs (key it
  on the pins).
- `FORGE_TEST_TOOL_CACHE=<dir>` passes a read-only tool cache to Forge as `FORGE_TOOL_CACHE` (12.50). Forge looks
  tools up there first and never writes there.
- A test of the cache itself calls `p.private_cache()`. It then gets its own empty cache root, and the shared cache
  becomes its read-only `FORGE_TOOL_CACHE`.
- Deleting the cache costs only download time (12.51).

Everything else belongs to one test. Each test gets its own temporary root under `/tmp`, kept short so that sockets
fit, or under `FORGE_TEST_TMPDIR`. That root holds `repo/` (the project), `home/` (`HOME`, with the user level in
`home/.claude/`), `state/` (`XDG_STATE_HOME`, so the state root is `state/forge/`), `tmp/` (`TMPDIR`) and `bin/`.
`bin/` holds `claude-forge` and `forge`, which link to the binary under test and come first on `PATH`. Forge does
not inherit the test process's environment. It gets a clean one: the system `PATH` plus git's directory, or
`FORGE_TEST_PATH`. It also gets proxies and certificates, a fixed git identity and date (so commit hashes are the
same on every run), and `NO_COLOR=1`. Set `FORGE_TEST_KEEP=1` to keep each test's root and print its path.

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
    p.forge(["apply", "--yes"]).success();
    let s = p.session();
    s.pre_tool(&s.bash("forge check")).denies("they are not run by hand");
}
```

The fixture layer (`src/`):

- **`Project`**: `new()` creates a git repository. `without_git()` creates a plain directory. Files: `file`, `yaml`,
  `remove`, `read`, `exists`. Configuration: `forge_yaml`, `personal_yaml`, `pack` (into `.forge/packs/`), `pack_in`,
  and `rule`/`policy`/`capability`/`setup`/`role`/`command`/`data` (the project layer). Git: `git`, `stage`,
  `stage_all`, `commit`, `commit_staged`, `branch`, `head`. Runs: `forge(args)`, `forge_cmd()`, `session()`,
  `status_json()`, `take_notes()`, `assert_note(kind)`. File assertions: `assert_file_has`, `assert_file_lacks`,
  `assert_file_eq`, `assert_exists`, `assert_absent`. Environment: `env`, `private_cache`. Paths: `root`, `path`,
  `home`, `user_claude_dir`, `state_root`, `cache_root`, `env_file`.
- **`Pack`**: `Pack::new(id)` with `description`, `user_level`, `when`, `norm`, `field` and `manifest` for
  `pack.yaml`, plus the item files `rule`, `policy`, `capability`, `role`, `tool`, `command`, `setup`, `data`,
  `ecosystem` and `file`, and `child(Pack)`. Item contents are YAML text or `json!(…)`, which is written out as YAML.
- **`Forge`** (`p.forge_cmd()`): `arg`, `args`, `env`, `env_remove`, `from_agent` (`CLAUDECODE=1`), `stdin`, `cwd`,
  `in_dir`, `as_forge` (invoke the binary as `forge`), and `run()`, which returns a **`Run`** (`code`, `stdout`,
  `stderr`). `Run` has `success`, `exit(n)`, `stdout_has`/`_lacks`/`_empty`, `stderr_has`/`_lacks`/`_empty`,
  `stderr_lines_prefixed`, `json`, `json_lines`, `findings`, `findings_of`, `has_finding`, `has_finding_at`,
  `no_finding`, `notes`, `has_note`, `has_note_with` and `ran`.
- **`Session`** (`p.session()`): drives `claude-forge hook <event>`, one process per call, as Claude Code does.
  - Setup: `unattended`, `user_level`, `permission_mode`, `env`, `as_subagent(id, type)` and `as_main`.
  - Tool calls: `call`, `call_without_id`, `bash`, `write`, `edit` and `read`.
  - Events: `session_start`, `prompt`, `pre_tool`, `post_tool`, `post_tool_failure`, `post_tool_types`,
    `batch_end`, `stop`, `stop_again`, `permission`, `subagent_start`, `subagent_stop`, `notification`,
    `session_end`, `trigger`, `hook` (any event) and `hook_raw` (any bytes on stdin).
  - Whole calls: `write_through` and `bash_through`. Each runs pre → the actual change → post → batch end, and
    returns a `Cycle`.
  - Each event returns a **`HookResponse`**. Accessors: `decision`, `reason`, `context`, `updated_input`,
    `system_message`, `block_reason`, `verdict` and `terminal_sequence`. Assertions: `no_opinion`, `denies`, `asks`,
    `allows`, `not_refused`, `has_context`, `context_lacks`, `blocks`, `blocks_subagent`, `has_message` and
    `wakes`.
- **Snapshots**: `forge_tests::snap!(p, text)` and `forge_tests::snap_json!(p, value)` wrap insta's assertions in
  shared redactions. These replace the sandbox's paths (`[project]`, `[home]`, `[state]`, `[cache]`, `[sandbox]`),
  session ids, hex hashes (`[hash]`), versions (`[version]`), durations and `timings_ms`. Snapshot only what Forge
  decides, and only on small test packs. Review new snapshots with `cargo insta review`. `*.snap.new` is never
  committed.
