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

Before nextest, `forge-t` removes what earlier runs left: their temporary roots (below) when no test process of
theirs is alive, and the shared cache's test projects (`forge/test-projects/`, the projects `pack test` installs)
older than two days, unless a `pack test` run is going.

There are two test binaries:

| Binary | What |
|---|---|
| `forge` (`tests/forge/`) | Behaviours. Each spec chapter has its own module (`s02_packs` … `s12_distribution`). A case with its own setup is its own test: a lettered test `sNN_M_<letter>_<slug>`, or an `rstest` case. Several commands checked against one setup stay one test. Items several chapters use live in `forge_tests::fixtures`; a chapter never imports another's support module. |
| unit tests | The pure cores, in the crate that owns them: `forge-core/tests/core.rs` (templates, key paths, globs, versions, numbers, the JSON(C), TOML, YAML and INI readers and editors, the line diff) `forge-model/tests/conditions.rs` (the condition evaluator), as `rstest` tables and `proptest` properties; and `forge-packs/tests/refusals.rs`, the load refusals of chapters 02–06: pack files built with the harness's `Pack`, loaded in memory beside the bundled packs with the code this Forge is built with. A refusal test that also checks a command (exit code, message, a positive half) stays a behaviour. |
| `packs` (`tests/packs/`) | Each case that `claude-forge pack test --json` prints becomes a trial named `<item>::<expect>[<case>]`. Listing names the cases from `pack dump` and starts `pack test` in the background, so it runs beside the behaviours; it runs once per build of the binary and of the harness, and each trial waits for its result, then reads its item's small file of it (`pack-test/<key>/`, the key hashing both executables; the bundled packs are inside the binary). Only an outcome `pass` passes. At most 4 trials run at once (nextest's `packs` test group). |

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
- Deleting the cache costs only download time (12.51).

## The release mirror

Every project's Forge downloads through a release mirror (`<config>/downloads.yaml`, 12.54) that the harness serves on
loopback (`forge_tests::http::mirror_url`). The mirror answers `/<host>/<path>` from
`<shared cache>/mirror/<host>/<path>/body` and fetches it from `https://<host>/<path>` only when it is absent. uv's and
Bun's own downloads go through it too: the tests set `UV_PYTHON_INSTALL_MIRROR`, `UV_DEFAULT_INDEX` and
`BUN_CONFIG_REGISTRY` to it (Bun asks a registry at its root, so the npm registry has a loopback server of its own), and it serves index pages with their links pointing back at it. So a test with a cold
tool cache (`p.cold(…)`) installs its pins again, through Forge's real download path, without going to GitHub, PyPI
or npm: the internet is used once per shared cache, for a file no earlier run fetched. A test that needs a failing
download points the project at a dead mirror (`write_mirror_config(&p.config_root(), "http://127.0.0.1:9")`).

`HttpServer::serve(handler)` is the one loopback server: the mirror, the release directories of chapter 12
(`HttpServer::files`) and the capability selector are handlers of it. Each records every request.

Everything else belongs to one test. Each test gets its own temporary root in its run's directory,
`/tmp/ft/<first 8 characters of NEXTEST_RUN_ID>/`, kept short so that sockets fit (`FORGE_TEST_TMPDIR` replaces
`/tmp`). A test nextest kills leaves its root behind; the next `cargo t` removes the run. That root holds `repo/` (the project), `home/` (`HOME`, with the user level in
`home/.claude/`), `state/` (`XDG_STATE_HOME`, so the state root is `state/forge/`), `tmp/` (`TMPDIR`) and `bin/`.
`bin/` holds `claude-forge` and `forge`, which link to the binary under test, and a `claude` that only answers
`--version` with a new enough one (12.6); it comes first on `PATH`. Forge does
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
  and `rule`/`policy`/`capability`/`setup`/`role`/`command`/`data` (the project layer, `.forge/`, which has a
  pack's layout: `Pack` places the files of both). Git: `git`, `stage`,
  `stage_all`, `commit`, `commit_staged`, `branch`, `head`. Runs: `forge(args)`, `forge_cmd()`, `session()`,
  `status_json()`, `take_notes()`, `assert_note(kind)`. File assertions: `assert_file_has`, `assert_file_lacks`,
  `assert_file_eq`, `assert_exists`, `assert_absent`. Environment: `env`, `private_cache`. Paths: `root`, `path`,
  `home`, `user_claude_dir`, `state_root`, `cache_root`, `env_file`.
- **`Pack`**: `Pack::new(id)` with `description`, `user_level`, `when`, `norm`, `field` and `manifest` for
  `pack.yaml`, plus the item files `rule`, `policy`, `capability`, `role`, `tool`, `command`, `setup`, `data`,
  `ecosystem` and `file`, and `child(Pack)`. Item contents are YAML text or `json!(…)`, which is written out as YAML.
- **`Forge`** (`p.forge_cmd()`, or `p.program(path)` for any other program, with the same sandboxed environment):
  `arg`, `args`, `env`, `env_remove`, `from_agent` (`CLAUDECODE=1`), `stdin`, `cwd`, `in_dir`, `as_forge` (invoke
  the binary as `forge`), `spawn()`, `terminal()`, and `run()`, which returns a **`Run`** (`code`, `stdout`,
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
  - Claude Code's dispatch: `dispatch(event, fields)` and `dispatch_call` run every Forge entry of the applied
    settings that matches the event and tool. `contexts(&responses)` joins their added context. `hooks_at_once` and
    `post_tools_at_once` start several hooks at the same moment. `input`, `transcript_path` and `write_transcript`
    are also available.
- **`Terminal`** (`p.forge_cmd().arg("apply").terminal()`): runs the binary under a pseudo-terminal. It has
  `expect(text)`, `send`, `send_line`, `answer(prompt, reply)`, `answer_each(prompt, reply)`, `interrupt` (Ctrl-C),
  `output()` and `finish()`. `finish()` returns a `Run` whose `stdout` is the whole transcript.
- **`Running`** (`p.forge_cmd().args(…).spawn()`): runs a command in the background and captures its output. It has
  `wait_for_output`, `wait_for_file`, `wait_for`, `signal(Signal::Int|Term|Hup|Kill)`, `interrupt`, `terminate`,
  `finish`, `finish_within` and `kill`. Dropping it kills the process. `process::process_alive(pid)` is also
  available.
- **`Served`** (`p.serve(["types"])`): runs `forge serve <…>` in the background, and it always stops when the test
  ends. It has `types_socket()` (waits for 06.124's socket), `socket_at(path)`, `running()` and `stop()`.
  `serve::ask_socket(sock, lines)` sends JSON lines and reads one answer line per request.
- **State accessors** (`state`, spec 12) on `Project`: `repo_id`, `repo_state`, `notes_dir`, `machine_record`,
  `session_store`, `user_session_store`, `rule_state`, `capability_log`, `verdicts_log`, `facts_dir`,
  `selector_dir`, `config_root` and `types_socket`. The pack checks are
  `cold(args)` (an empty cache of the test's own with no read-only tool cache), `pack_issues`, `load_errors`,
  `assert_refused` and `assert_loads`. Status reads are `status_section(key)`, `take_notes_of(kind)` and
  `take_note_texts`. On `Run`, `section(key)` reads a section of any `--json` report.
- **`Selector`**: `Selector::start()`, the script (`answers`, `always`, `omits`, `status`, `body`), `calls()`,
  `one_call()`, `configure(&p)`, `consent(&p)` and `project(&packs)`. The module also holds
  `write_selector_config` and `decisions(log)`, which parses the capability log's decision lines.
- **Releases** (`release`): `HttpServer::serve(dir)` is a loopback HTTP server of a directory that records each
  request (method, path, user agent, headers, body). The module also holds `release_dir`, `triple`,
  `running_version`, `cached_release`, `write_launcher_stub`, `launched` and `run_program`.
- **Test tools and readers**: `gg` is the `gg` tool (git), with `gg_out`, the readers, `run_rule`, `grep_rule`,
  `shell_rule` and `gg_project`. `report` has `note_texts`, `assert_one_note`, `assert_note_starts`,
  `finding_tuples`, `section_has`, `section_lacks` and `find_id`. `record` has `record_entries`, `record_table`,
  `recorded_files` and `pin_version`. `files` has `sha256_hex`, `file_sha256`, `tree`, `mtimes`, `files_below`,
  `some_file_has`, `age` and `wait_until` (`process::poll`, the harness's one wait).
