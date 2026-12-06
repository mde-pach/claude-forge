# forge-tests

Forge's behaviour tests. They run the real `claude-forge` binary through its command line and the hook protocol,
with real pinned tools. They never import a `forge_*` crate, so changing Forge's internals never changes a test
(ADR 0007, PLAN §7).

## Running

```sh
cargo t                              # builds forge-cli, then: cargo nextest run -p forge-tests
cargo t -E 'test(/^s09_/)'           # extra arguments go to nextest: here, chapter 09 only
cargo t s09_47                       # a name filter: the behaviours whose name holds it
cargo t -E 'binary(packs)'           # the pack test cases only
cargo t -E 'binary(packs) and test(/python\/ruff/)'   # one pack's cases
cargo t --profile ci                 # CI: also writes target/nextest/ci/junit.xml
```

`cargo t` is an alias (`.cargo/config.toml`) for the `forge-t` program in this crate. It builds the binary under
test and the schema generator with the optimised `forge-test` profile of `Cargo.toml`, then runs
`cargo nextest run -p forge-tests <your arguments>`. With no filter both test binaries run. A filter (`-E`, or a
test name) selects behaviours only: `forge-t` narrows it to `binary(forge)`, so that it never starts the full
`pack test`. Arguments that name `packs` (`binary(packs)`, `--test packs`) are passed on as they are. The tests use
`<target>/forge-test/claude-forge`, or the binary that `FORGE_BIN` names. If the binary is missing, they fail and
say how to build it.

There are two test binaries:

| Binary | What |
|---|---|
| `forge` (`tests/forge/`) | Behaviours. Each spec chapter has its own module (`s02_packs` … `s12_distribution`). |
| `packs` (`tests/packs/`) | Each case that `claude-forge pack test --json` prints becomes a trial named `<item>::<expect>[<case>]`. Listing names the cases from `pack dump` and starts `pack test` in the background, so it runs beside the behaviours; it runs once per build of the binary, and each trial waits for its result. |

## No fakes, no skips

The tests run one way. No tool is faked, no test is gated by tiers or environment variables, nothing is `#[ignore]`d,
and no test passes just by printing "skipped". If a test needs ruff, it gets the real pinned ruff. If a case's tool
cannot be had, the case fails (spec 02.67).

## The capability selector

Tests never call the real capability selector and never need its key (R0 164). `Selector::start()` runs a loopback
selector in the test process: it speaks the protocol the shipped configuration names
(`crates/forge-capabilities/data/selector.yaml`), answers each statement the value the test scripts (`answers`,
`always`, `omits`; 0 otherwise; `status` and `body` for failures) and records every request (`calls`, `one_call`).
`configure(&p)` points the project's Forge at it through `<config>/selector.yaml` with a dummy key.

`forge pack test` replays each capability's recorded answers (`capabilities/<name>.answers.json`, R0 165); a missing
or stale recording fails the case with "record again: forge pack test --record <id>". Only `--record` calls the real
selector, run by a person with the key, never by the suite.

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
  `selector_dir`, `install_marker`, `config_root` and `types_socket`. The pack checks are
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
  `some_file_has`, `age` and `wait_until`.
- **Snapshots**: `forge_tests::snap!(p, text)` and `forge_tests::snap_json!(p, value)` wrap insta's assertions in
  shared redactions. These replace the sandbox's paths (`[project]`, `[home]`, `[state]`, `[cache]`, `[sandbox]`),
  session ids, hex hashes (`[hash]`), versions (`[version]`), durations and `timings_ms`. Snapshot only what Forge
  decides, and only on small test packs. Review new snapshots with `cargo insta review`. `*.snap.new` is never
  committed.
