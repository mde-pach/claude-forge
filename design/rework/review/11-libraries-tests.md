# Library audit: Forge's test harness and test practice

Scope: `crates/forge-tests` (src/, tests/forge, tests/packs, src/bin/forge-t.rs), `.config/nextest.toml`,
`.cargo/config.toml`, and unit tests for the product crates. This was a read-only audit: no repository file was
edited and nothing was built. Measurements come from three places:
- the last full CI-profile run in `target/nextest/ci/junit.xml` (2026-12-06 14:08: 5,758 tests, 332 s wall);
- three timed runs of the existing `target/forge-test/claude-forge` binary in a scratch sandbox;
- the crates.io API, read on 2026-12-06.

It builds on review 8 (harness, s02–s05) and review 9 (s06–s12). Their findings are in `design/rework/SIMPLIFY.md`
as 8.x and 9.x, and D.13 and D.14 cover the release mirror and unit tests. This report does not repeat them. It
answers a narrower question: **what do we write by hand that a standard crate or nextest already does, and which
test-practice changes cut test code and run time?**

## Where the time goes (measured)

| | tests | summed test time | per test |
|---|---:|---:|---:|
| `forge` behaviours | 858 | 2,292 s | median 2.0 s |
| `packs` trials | 4,900 | 368 s | median 75 ms (result already cached) |
| whole run, wall | 5,758 | **332 s** | ≈ 8 tests at a time |

Ways the behaviour tests spend that time, sorted by a script that reads each test's body
(`/private/tmp/claude-503/s/451711510412/scratchpad/scripts/classify.py`):

| Kind | tests | lines in test bodies | summed time |
|---|---:|---:|---:|
| load-only: they only write packs and run `pack validate` (refusals) | 90 | 1,193 | 206 s |
| Bash lines through `hook pre-tool`, no check or apply | 52 | 654 | 136 s |
| everything else | 711 | 10,057 | 1,941 s |

Single runs of the binary, unloaded: `git init` takes 55 ms, `pack validate --json` 0.19–0.36 s, and
`hook pre-tool` (Bash, no policy) 0.16 s. A load refusal costs ≈ 2.3 s of slot time in the suite, because 8
tests run at once and some tests validate more than once. The same assertion in process takes microseconds.

The slowest 50 tests account for 523 s of the 2,292 s. Most of them are provisioning tests: s06_91, s06_86, s06_96_d,
s06_89, s06_100, s06_88, s06_85 and s06_94_c, at 10–22 s each, download real releases (review 9 #5, D.13). Next
come tests that run real ruff, ty or uv.

---

## Findings, ranked by lines removed and time saved

### 1. Pure logic tested through the binary: bring unit tests back, as tables (rstest)

**What is hand-written.** About 200 of the 854 behaviour tests check a pure function. To do it they build a
sandbox (temp dir, `git init`), often run `apply`, then start one `claude-forge` process per assertion:

- **The ≈127 load refusals.** `assert_rejected` and `assert_rejected_saying` are in
  `s02_packs/support.rs:137-160`, and `Project::assert_refused` and `load_errors` in `src/state.rs:114-147`.
  - The product already has a pure entry point: `forge_packs::Catalog::load(&Inputs, &dyn Inventory)`
    (`forge-packs/src/catalog.rs:35`), fed by `FileTree::project_from_files(...)` (`source.rs:118`). It takes
    files in memory and returns `Issues`.
- **The command-line parser and the guard.** `s04_rules/policies/guards.rs` s04_98–s04_114 and `permissions.rs`
  s04_96 make **165** `pre_tool(&s.bash(..))` calls in total, one hook process per line. For example, s04_99
  starts 19 processes to check 19 lines.
  - `forge-guard` describes itself as "Pure: no file system, process, environment or clock" (`lib.rs:12`). It
    exposes `Guard::new`, `Guard::parse` and `Guard::decide`, plus `Line::parse`, `PermissionRule` and
    `CommandMatcher`.
- **Other pure logic:**
  - globs (s03_15–18 → `forge-core::glob`);
  - condition truth tables (s03_1, s03_2, s03_4, s03_8 → `forge-packs::model::condition`, `forge-model::eval`);
  - version ranges and templates (s06_33–41, s06_144 → `forge-tools::spec`);
  - output reading (s06_46, s06_75–80 → `forge-tools::read`);
  - config dialects (s06_145–147, s06_63 → `forge-tools::config::dialect`);
  - `forge.yaml` parsing (s07_2, s07_3_a, s07_8, s07_9, s07_19_b, s07_29, s07_34_c, s07_35, s07_36_a);
  - accept-entry matching (s07_30–33);
  - behaviour counting (s04_118–124 → `forge-guard::behaviour`);
  - deny over ask (s04_90 → `forge_guard::precedence`);
  - entry merging and the hook wrapper text (s10_15, s10_27, s10_29 → `forge-apply`);
  - truncation and sanitising (s09_38, s09_101, s09_105).

**Pure logic in disguise, per chapter** (an estimate from the test names and bodies; one behaviour test per concept
stays, to show the wiring):

| Chapter | tests | pure logic in disguise | where the unit tests would live |
|---|---:|---:|---|
| s02 packs | 63 | ≈30 (ids, naming, references, schema refusals, `settings` shape) | `forge-packs` (Catalog::load on an in-memory FileTree) |
| s03 conditions | 61 | ≈25 (12 load refusals, Kleene truth, globs, version pick, name normalising, regex) | `forge-packs`, `forge-core::glob`, `forge-model` (eval, facts) |
| s04 rules & policies | 130 | ≈60 (32 load refusals, ≈15 guard/parser, s04_96 permission reading, behaviour counts, precedence, table rendering s04_33–39) | `forge-packs`, `forge-guard`, `forge-check::exec::pattern` |
| s05 norms/capabilities/setups | 88 | ≈9 (digest building s05_29–31, the 8,000-character budget s05_55–56, norms text s05_4–7) | `forge-capabilities`, `forge-model` |
| s06 tools | 131 | ≈33 (10 load refusals, ranges/templates, readers, escapes, path relativising, dialects) | `forge-tools` |
| s07 decisions | 55 | ≈15 (`forge.yaml` refusals, accept matching) | `forge-packs` (ProjectConfig), `forge-check` |
| s08 runs | 66 | ≈8 (disposition, caps, run status from candidates s08_6_*, s08_49–53, s08_62) | `forge-check` |
| s09 session | 106 | ≈8 (input parsing s09_4/5, lexical internal paths s09_45, text cuts and sanitising) | `forge-hooks` |
| s10 apply | 72 | ≈7 (JSON entry edit, block markers, wrapper string, record parse s10_56) | `forge-apply` |
| s11 outputs/CLI | 38 | ≈3 (location/message/advice text forms) | `forge-app` report |
| s12 distribution | 41 | ≈3 (lock's first key, relative roots ignored, path components) | `forge-launcher`, `forge-core` |
| **total** | **854** | **≈200 (≈24 %)** | |

**What the crate offers.** `rstest` gives `#[rstest] #[case("true && deploy prod")] #[case(..)] fn denies(#[case]
line: &str)`. Each case is its own test, so it runs in parallel under nextest and is named in a failure, which
also settles review 9 #9 ("a failure names only the first failing case"). Its `#[fixture]` builds the bundled
`CommandModels` or Catalog once per test. `test-case` does the same with less (no fixtures).

**Crate health.**
- rstest 0.29.1: released 2026-11-29, 163 M downloads (45.7 M recent).
- test-case 3.4.1: released 2026-11-01, 77 M downloads.

**Fit, and what would be lost.**
- **Engine independence.** PLAN §7 and ADR 0007 say tests never import a `forge_*` crate, so internals can change
  freely. Unit tests give that up for the pure cores only, and the owner has accepted this (D.14).
- **Entry points.** Test only through each crate's public entry points (`Catalog::load`, `Guard::decide`,
  `glob::*`, `spec::*`), never private helpers. Then refactoring inside a crate does not break tests.
- **CLI coverage stays.** Keep one CLI-level test per path: one refusal through `pack validate` (exit 1, the JSON
  shape, s02_52/58/61) and one guard decision through `hook pre-tool`.
- **Review 8 #2's idea.** Moving guard lines into the policy's `tests:` is not needed once the guard is
  unit-tested. Bundled pack cases still test bundled policies.

**Lines removed.**
- Load-only test bodies: 1,193 lines → ≈ 400 lines of `#[case]` tables.
- Guard lines: ≈ 300 → ≈ 120.
- Harness refusal helpers: `support.rs` validate/assert_rejected*, `state.rs` load_errors/assert_refused,
  ≈ 60 lines.
- The other pure tests: about −30 % each.
- **Net ≈ −1,100 lines** of test code. This also absorbs review 8 #1, #2 and #7's refusal recipes, and review 9
  #10.

**Run time.** About 206 s (refusals) + ≈ 100 s (Bash-line hooks) + ≈ 100 s (the others) ≈ **400 s of slot time
saved, ≈ 50 s of wall time** at 8 at a time. Unit tests of the whole workspace run in under 2 s. They also run
without `cargo t` and without the binary (`cargo nextest run -p forge-guard`), so the edit-and-test loop for these
cores drops from tens of seconds to a couple of seconds.

**Risk.** Low.
- Tests now sit beside code that moves. Testing public entry points only limits the churn.
- Clippy's `unwrap_used = "deny"` needs `allow-unwrap-in-tests = true` in `clippy.toml` (or `expect` in tests).

**Must change at the same time.**
- `tests/forge/main.rs:27-80`, `library_crates_hold_no_unit_tests`, forbids all of this.
- **It fails already at HEAD**, by reading (not run): commit 2da9b65c (14:56) added `crates/forge-packs/tests/`,
  and `forge-packs/Cargo.toml` has no `test = false`. The last junit (14:08) predates it.
- Delete the guard, or invert it ("only pure crates may hold `#[cfg(test)]`"). Drop `test = false` from the crates
  that get tests.

**Verdict.** **Adopt** (rstest). This is the biggest win in lines and time, and it is D.14.

### 2. The `packs` binary: 4,900 processes each lock and re-parse a 1.25 MB result

**What is hand-written.** `src/pack_test.rs:41-165` (125 lines) and `tests/packs/main.rs` (71 lines) implement a
cross-process "run once, then read many" cache:
- the cache is keyed by a `DefaultHasher` of the binary's path, size and mtime (`cache_file`, lines 155-165);
- the listing starts a detached background run (`start`, lines 78-90);
- every trial runs `cached_run`, which takes an **exclusive** file lock (`lock.lock()`, line 117), reads the whole
  result and parses it: `pack-test/<key>.json` is 1,254,358 bytes, 4,899 JSON lines.

nextest runs each of the 4,900 trials in its own process. So every trial spawns, waits its turn on the exclusive
lock, parses 1.25 MB twice (the outer JSON, then `parse_json_lines`), builds a `HashMap` of all 4,899 cases, and
uses one. The junit shows a median of 75 ms per trial and 368 s of summed slot time. The pack run itself was
already cached, so all of that time is overhead.

**What nextest and crates offer.** Nothing replaces "one external run, many trials". `libtest-mimic` (0.8.2,
2026-03, 38 M downloads) is the right tool for the trials, and `datatest-stable` (one test per data **file**)
cannot name a case inside a file. What exists:
- **std:** a shared lock (`File::lock_shared`) for readers, or check-then-lock, so trials stop queuing;
- **std:** write one small file per case, or an index, at the end of the run, so a trial reads ≈ 300 bytes, not
  1.25 MB;
- **nextest test groups:** `[test-groups.packs] max-threads = N` and `[[profile.default.overrides]] filter =
  'binary(packs)' test-group = 'packs'` keep 4,900 waiting trials from filling every slot while the background
  run is going.

**Lines.** About ±0, maybe −10: the 9-line read path in `cached_run` becomes a 3-line read of the case file.

**Run time.** Trials would cost ≈ 5–10 ms (spawn and a small read). That saves ≈ 300 s of slot time,
**≈ 35–40 s wall**.

**Risk.** Low.

**Verdict.** **Keep ours** (libtest-mimic and the background run are right), but fix the reading: a shared lock
or no lock on a hit, and a per-case file.

### 3. `cargo t` (forge-t) re-parses nextest's CLI

**What is hand-written.**
- `src/bin/forge-t.rs:18-123`, ≈ 105 lines: the 57-option `VALUED` table, filterset rewriting, and a substring
  `contains("packs")` that misfires (review 8 #3).
- The rest (build forge-cli with the `forge-test` profile, then `nextest run --workspace`) is ≈ 20 lines that a
  cargo alias cannot do, because an alias cannot chain two commands.

**Options considered.**
- **nextest `default-filter`.** It is always intersected with command-line filters, so it cannot express "both
  binaries only when unfiltered". It does not fit.
- **nextest setup scripts.** They could do the build. They are still `experimental = ["setup-scripts"]` (nextest
  docs, issue #978), and they run after listing, while the `packs` listing needs the binary (`pack dump`). It
  does not fit today.
- **`escargot`, or building the binary from a test.** nextest runs each test in its own process, so 854 cargo
  invocations would fight over cargo's lock. It does not fit.
- **`CARGO_BIN_EXE_claude-forge`** (move the suite into forge-cli's `tests/`). Cargo would then build the binary
  with the *test* profile: unoptimised, or everything optimised. R226 chose an optimised binary for speed. It does
  not fit unless that choice is revisited.

**What does remove the CLI copy.** Use nextest's own target selectors and environment, and do not parse arguments
at all:
- no arguments → `nextest run --workspace`;
- any argument → `nextest run --workspace --test forge <args>`, unless one argument is exactly `--test packs` or
  holds `binary(packs)`;
- the profile comes from `NEXTEST_PROFILE=ci`, which nextest reads, not from `--profile`. CI's two lines become
  `NEXTEST_PROFILE=ci cargo t` and `NEXTEST_PROFILE=ci cargo t --test forge`.

Then `VALUED` and `nextest_args` go.

**Lines removed.** ≈ 90.

**Run time.** None, except that the misfire no longer starts a 2.5-minute pack run on `cargo t s02_packs`.

**Risk.** Low. Update README lines 8-24, which also still say `-p forge-tests` while forge-t runs `--workspace`.

**Verdict.** **Keep ours, much smaller.** No crate does this.

### 4. insta is a dependency, with a snapshot module, and **no test uses it**

**What is hand-written.**
- `src/snapshot.rs` (63 lines: 13 redaction filters, the `snap!` and `snap_json!` macros), plus
  `Project::snapshot_settings` (`project.rs:431`) and `pub use insta` (`lib.rs:46`).
- grep finds 0 uses of `snap!`, `snap_json!` or `assert_*snapshot` under `tests/`, and 0 `.snap` files.
- Instead the tests make **423** fragment assertions (`stdout_has`, `stderr_has`, `*_lacks`, `contains(`). s11 has
  37 of them, and its behaviours are "status/explain/diff render one report" (s11_17–19), "check prints blocking
  findings, advice, then notes" (s11_25), "the full report" (s11_28) and diffs (s11_23).

**What the crate offers.** insta 1.49 (2026-10, 143 M downloads) works with `cargo insta review`. It can check a
whole rendering against a file with redactions; the filters are already written. Alternatives:
- `snapbox`/`trycmd` (1.2.x, 2026-05/07, 16 M/9 M downloads) do the same with `[..]` wildcards.
- trycmd's case files cannot set `HOME`/`XDG_*` to the per-case sandbox path: its `env.add` values are static. So
  they cannot hold Forge's isolation. trycmd does not fit the behaviour suite.

**Fit.**
- **Report renderings.** For s11's ≈ 10 rendering tests, and the diff and dry-run outputs (s10_58/59, s11_23), one
  snapshot is more trustworthy than 3–6 fragments: it catches extra lines, order and stray internals, which a
  `contains` misses.
- **Behaviour facts.** These ("deny wins", "the rule ran") should stay targeted assertions. A snapshot of them is
  rubber-stamped on every change.

**Lines.**
- Adopt for renderings: ≈ −60 lines of fragment assertions in s10/s11, and ≈ 15 `.snap` files added.
- Delete instead: −70 lines and one dependency.

**Run time.** None.

**Risk.** Low. Snapshots of text that holds versions, paths or hashes are already redacted.

**Verdict.** **Adopt partly**, for report renderings only. Otherwise **delete** the module and the dependency. Do
not keep an unused fixture.

### 5. Two hand-written HTTP servers and a hand-written request parser

**What is hand-written.**
- `src/release.rs:20-125`: `Request`, `HttpServer::serve` with its accept loop, and `read_request`, which parses
  the request line, headers and body by hand (≈ 100 lines).
- `src/selector.rs:116-153`: a second accept loop and response writer (≈ 40 lines). Review 8 #14 also notes this
  duplication.

**What crates offer.**

| Crate | Health | Fit |
|---|---|---|
| `httpmock` 0.9.0 | 2026-10, 36 M downloads | Sync API. Mocks are matched by method, path, header and body. It records requests (`mock.hits()`, request inspection in 0.8+). Serving a directory takes one mock per file, or a custom responder. Extra dependencies: its own runtime (tokio, hyper). |
| `wiremock` 0.6.5 | 2025-08 (no release in 15 months), 117 M downloads | Async: needs a tokio runtime in sync tests. It has a `Respond` trait for scripted answers and `received_requests()`. |
| `mockito` 1.7.2 | 2026-02, 66 M downloads | Sync. `with_body_from_request` gives dynamic answers. It has no list of received requests, only per-mock `hits` and matchers, but s12_35 needs the user agent and s05 the posted body. |
| `tiny_http` 0.12.0 | **last release 2022-10**, 84 M downloads | Minimal sync server. It replaces `read_request` and the response writing, and keeps our dispatch. Unmaintained. |

**Fit.**
- **The selector.** The loopback selector is a scripted responder (`Script::reply`: needle, statement, value)
  plus a request log. `httpmock` or `wiremock` would replace the socket code (≈ 60 lines) but not the script
  logic, the `noul` answer building, which is the substance.
- **Releases.** The release server serves a directory of built archives. A mock-per-file setup works but is no
  shorter.
- **Dependencies.** All of them bring hyper and tokio into the test build (several hundred crates for httpmock and
  wiremock).

**Lines removed.** With one in-house `serve(handler)` (review 8 #14): ≈ −30. With httpmock: ≈ −80, at the cost of
an async stack in the test build.

**Run time.** None.

**Risk.** Medium for httpmock and wiremock (build time and an async runtime in sync tests). Low for the in-house
merge.

**Verdict.** **Keep ours, merged into one `serve(handler)`.** Only 7 tests start a server (4 `Selector::start`, 3
`HttpServer::serve`), and the hand-written part that remains is ≈ 70 lines. Revisit `httpmock` only if D.13 (a
loopback mirror for tool releases) needs real HTTP features: ranges, chunked transfer, redirects, slow
responses.

### 6. Process running, polling and the pseudo-terminal

**What is hand-written.**
- `src/run.rs` (384 lines): the `Forge` builder, `run_command`, and `Run` with 20 assertion methods.
- `src/process.rs` (267 lines): `Running`, a reader thread, `kill -s` through `/bin/kill`, poll loops.
- `src/terminal.rs` (219 lines): PTY over `portable-pty`, `expect`/`answer`/`answer_each`, and an ANSI-stripping
  regex.

**What crates offer.**
- **`assert_cmd` + `predicates`** (2.2.2, 2026-05, 105 M; 3.1.4, 273 M):
  - `Command::cargo_bin`, `.write_stdin`, `.timeout`, `.assert().success().stdout(contains(..))`.
  - It does not know our sandbox (`env_clear` + `base_env`, the `bin/` symlinks, the `forge` alias), the hook
    protocol, or JSON views (`findings_of`, `ran`, notes).
  - It would replace `run_command` (≈ 20 lines) and the 8 `*_has`/`*_lacks`/`empty` methods (≈ 60 lines). But
    every one of the 423 call sites would grow (`.stdout_has("x")` becomes
    `.stdout(predicate::str::contains("x"))`).
- **`expectrl` / `rexpect`:**
  - expectrl 0.9.0: 2026-05, 1.2 M downloads, a small community.
  - rexpect 0.7.2: 2026-11, 2.4 M downloads, Unix only.
  - Both give `spawn(Command)`, `expect(needle)`, `send_line`, timeouts and EOF. With `strip-ansi-escapes` (0.2.1,
    67 M, last release 2025-01) they would replace ≈ 150 of terminal.rs's 219 lines and the `portable-pty`
    dependency.
  - The terminal is used by **3 tests** (s07_25_a, s07_25_b, s10_8).
- **Signals:** `nix::sys::signal::kill` or `libc::kill` (libc is already a workspace dependency) replaces
  spawning `/bin/kill` for each signal and each `kill -0` (≈ 20 lines, and one process per poll).

**Lines removed.**
- assert_cmd: ≈ 80 in the harness, but more lines at call sites. Net negative.
- expectrl: ≈ −150.
- libc kill: ≈ −15.
- The poll-loop consolidation in review 8 #13 (one `poll(secs, f)`): ≈ −40, with no crate.

**Run time.** Negligible. `kill -0` polling spawns a process every 50 ms in the `Running` waits.

**Risk.** expectrl and rexpect: a medium change for 3 tests, and a smaller and newer crate than portable-pty
(wezterm's). Low for the rest.

**Verdict.**
- assert_cmd: **keep ours**. `Run`'s vocabulary is the domain's, and the generic crate makes call sites longer.
- expectrl: **optional**. It saves ≈ 150 lines but swaps one dependency for a less used one, for 3 tests. Do it
  only if the terminal code needs changes.
- `libc::kill`: **adopt**. It is a trivial change.

### 7. Temporary roots leak: 314 `ft.*` directories in `/tmp` now

**What is hand-written.** `Project::without_git` (`project.rs:65-95`) uses `tempfile::Builder::prefix("ft.")`.
`TempDir` removes the directory on `Drop`. When nextest kills a test (the `slow-timeout` `terminate-after = 20`)
or the run is interrupted, `Drop` never runs. `ls /tmp | grep -c '^ft\.'` gives **314**, the oldest from 11:23
today. This is part of B.14. (The audit's one interrupted trial left one more, which was removed.)

**What exists.**
- `tempfile` (3.27, 1.09 B downloads) cannot clean up after SIGKILL. No crate can.
- nextest gives every test `NEXTEST_RUN_ID`.

**The fix.**
- Make roots under `/tmp/ft/<first 8 characters of NEXTEST_RUN_ID>/<random>`. Short enough for sockets.
- forge-t, which runs before nextest, deletes `/tmp/ft/*` from earlier runs that are no longer running (lock a
  file per run; delete the folders whose lock it can take).
- `tempfile` stays for the per-test folder.

**Lines.** +15.

**Run time.** None, but it stops disk growth (review B.14: 688 `.tmp*`, 4.3 GB).

**Risk.** Low.

**Verdict.** **Keep tempfile, add the run-scoped root.**

### 8. Snapshot-free JSON assertions, hand-written YAML and file walking

- **`src/yaml.rs`'s YAML emitter** (`to_yaml`, 60 lines): saphyr 0.3, already a workspace dependency, has an
  emitter. Emitting JSON (valid YAML) is shorter still (review 8 #19). ≈ −55 lines. **Adopt** either.
- **`src/files.rs` walkers** (`files_below`, `tree`, `walk`, 50 lines), plus a third in `schemas.rs` and a fourth
  in `forge-packs/tests/schemas.rs`: `walkdir` would replace them. They are also a 15-line std function. **Keep
  ours, as one function** (review 8 #7).
- **`assert_fs`** (1.1.4, 24 M downloads): `Project::file/read/exists/assert_file_*` are ≈ 60 lines and tied to
  the sandbox layout. assert_fs's `TempDir::child().assert(predicate)` would make them no shorter. **Keep ours.**
- **`pretty_assertions` / `similar-asserts`:** they help when a long expected text is compared to an actual one.
  insta (#4) covers that case. **Do not add.**

### 9. Network in tests (third-party services)

Tests that reach third-party services today:
- ≈ 10 `.cold()` provisioning tests download from GitHub and PyPI (23 uses of `.cold(`);
- `npm.rs::download` fetches Bun with `curl` from GitHub (`src/npm.rs:81-95`);
- s05_82 and s05_83 run real `uv add` against PyPI;
- s10_13 runs `bun install` against the npm registry.

None of the HTTP-mock crates helps: these downloads happen inside Forge (or inside uv or bun), not in the test
process. The general path is D.13: a release mirror (a download base) that Forge reads from config, served by the
harness's loopback server from the shared cache's archives. For uv and bun, use their own offline and cache
settings (`UV_OFFLINE=1` with a seeded cache, a local index directory, a bun cache). Mocking is right for the
selector. For package registries, an offline cache seeded once (the first `cargo t`) is the honest version of "real
local tools". **No crate to adopt.** These are also 7 of the 20 slowest tests (10–22 s each, ≈ 130 s of slot
time).

### 10. Coverage: `cargo-llvm-cov` to find redundant behaviour tests

cargo-llvm-cov 0.9.4 (released today, 2026-12-06, 9.8 M downloads) is already installed in `~/.cargo/bin`.

**How it applies.**
- The behaviour tests run a separately built binary, so `cargo llvm-cov nextest` alone measures nothing.
- The supported route for spawned binaries is `cargo llvm-cov show-env`. It sets the instrumentation `RUSTFLAGS`
  and `LLVM_PROFILE_FILE` and moves the target directory. With that environment, `cargo t` builds an instrumented
  `claude-forge`; every process writes `.profraw`; then `cargo llvm-cov report --html` (with
  `--cargo-profile forge-test`) merges them.
- `paths::target_dir()` already honours `CARGO_TARGET_DIR`. Unsure: I did not run this. The custom `forge-test`
  profile may need the report's profile flag.

**What it buys.**
- **For "fewer, more trustworthy tests":** list, per behaviour test, the lines only it covers (per-test coverage
  with `--no-report` and one run per chapter). Tests that cover nothing unique are candidates to merge.
- **For #1:** confirm the new unit tests cover what the deleted behaviour tests did.

**Cost.** An instrumented binary is ≈ 2× slower, so run it by hand or weekly, not in every CI run. No code.

**Verdict.** **Adopt as a manual tool.** No CI gate.

### 11. Property tests for the parsers (proptest)

proptest 1.12.0: 2026-10, 275 M downloads. (quickcheck 1.1.0: 2026-02. bolero and arbitrary: fuzzing.)

**Good targets, where an example table cannot reach:**

| Target | Property |
|---|---|
| `forge_guard::Line::parse` | Documented as "Never fails": no panic on any string. Quoting round-trips: a word quoted with `forge_core::shell` parses back as one word. |
| `forge_core::glob` | An anchored literal matches only itself; wildcards never cross hidden or vendored segments (03.15). |
| `forge_core::version` / range code | Comparison is a total order; a version is inside its own `=` range. |
| `forge_core::jsonc`, `ini`, `toml_doc`, `forge_apply::edit::block` | "An edit keeps the rest of the file byte for byte" (05.81, 10.42). |

Test code: ≈ +80 lines for 6–8 properties. Run time: ≈ 1–3 s at the default 256 cases. Risk: low; a found failure
prints a minimal shrunk input.

**Verdict.** **Adopt for these 4–5 parsers only.** This adds trust rather than removing code.

### 12. nextest configuration not used

`.config/nextest.toml` has two near-identical profiles. Unused features that fit:
- **Test groups** (#2): `max-threads` for `binary(packs)`, and a `serial` group for tests that cannot share the
  machine. Example: s06_86, concurrent installs, is sensitive to load.
- **Per-test overrides:** a longer `slow-timeout` only for `test(/s06_(8[4-9]|9[0-9]|100)/)`, the provisioning
  tests, instead of 10 minutes for everything. A hung test then fails at 2 minutes, not 10. Also
  `threads-required = 2` for tests that start several hooks at once (`hooks_at_once`, s09_107).
- **Profile inheritance:** `[profile.ci]` repeats `retries`, `fail-fast`, `slow-timeout` and `leak-timeout` from
  `default`. nextest profiles inherit from `default`, so `ci` needs only `failure-output` and `junit`. −4 lines.
- **`archive`** (`cargo nextest archive`) does not fit: the tests need the source tree, the bundled packs and the
  separately built binary.
- **`serial_test`** is not needed: nextest runs each test in its own process, and no test shares in-process
  state. grep finds no `static Mutex` in `tests/`.

**Verdict.** **Adopt** test groups and overrides. Config only.

---

## Summary table

| # | Item | Hand-written now | Crate / feature | Health (crates.io) | Lines | Run time | Risk | Verdict |
|---|---|---|---|---|---:|---|---|---|
| 1 | Pure logic through the binary (≈200 tests: refusals, guard lines, globs, ranges, readers, …) | sandbox + process per assertion | **rstest** tables in product crates (D.14) | 0.29.1, 2026-11, 163 M | **≈ −1,100** | **≈ −400 s slot, ≈ −50 s wall**; edit loop in seconds | low; the no-unit-tests guard must go (it fails at HEAD already) | **adopt** |
| 2 | packs trials re-parse 1.25 MB under an exclusive lock, 4,900× | pack_test.rs:110-153 | std shared lock + per-case file; nextest test group | — | ≈ 0 | **≈ −300 s slot, ≈ −35 s wall** | low | keep ours, fix |
| 3 | forge-t's copy of nextest's CLI | forge-t.rs:18-123 | `--test forge`, `NEXTEST_PROFILE` | nextest 0.9.152 | ≈ −90 | stops accidental full pack runs | low | keep ours, smaller |
| 4 | insta wired up, never used | snapshot.rs (63), 423 fragment assertions | insta (have it) | 1.49, 2026-10, 143 M | −60 (adopt) or −70 (delete) | 0 | low | adopt for renderings, else delete |
| 5 | 2 HTTP servers + request parser | release.rs:20-125, selector.rs:116-153 | httpmock / wiremock / mockito / tiny_http | 0.9 / 0.6.5 (2025-08) / 1.7.2 / 0.12 (2022) | −30 (merge) / −80 (httpmock) | 0 | med for async stacks | keep ours, one `serve(handler)` |
| 6a | Run/assertions | run.rs | assert_cmd + predicates | 2.2.2 / 3.1.4, healthy | −80 harness, + at call sites | 0 | low | keep ours |
| 6b | PTY terminal (3 tests) | terminal.rs (219) | expectrl / rexpect + strip-ansi-escapes | 0.9 (1.2 M) / 0.7.2 (2.4 M) | −150 | 0 | medium | optional |
| 6c | `/bin/kill` per signal and per poll | process.rs:43-62 | libc::kill (have it) | — | −15 | small | low | adopt |
| 7 | Temp roots leak on kill (314 in /tmp) | project.rs:65-95 | tempfile (keep) + run-scoped root by NEXTEST_RUN_ID | 3.27 | +15 | disk, not time | low | adopt (fix) |
| 8 | YAML emitter, file walkers, file assertions | yaml.rs, files.rs, project.rs | saphyr emitter or JSON; walkdir; assert_fs | — | −55 (yaml) | 0 | low | yaml: adopt; others: keep ours |
| 9 | Downloads from GitHub/PyPI/npm in ≈ 13 tests | npm.rs:81-95, `.cold()` ×23 | none (Forge downloads, not the test); D.13 mirror + uv/bun offline caches | — | −20 | ≈ −130 s slot | owner's decision | no crate |
| 10 | Not knowing what is covered | — | cargo-llvm-cov (installed) via `show-env` | 0.9.4, 2026-12-06 | 0 | manual job | low | adopt, manual |
| 11 | Parser edge cases | — | proptest | 1.12, 2026-10, 275 M | +80 | +2 s | low | adopt, 4–5 parsers |
| 12 | nextest features unused | nextest.toml | test groups, overrides, profile inheritance | — | −4 | hung tests fail sooner | low | adopt |
| — | trycmd / snapbox case files for behaviours | — | trycmd | 1.2.1, 2026-07 | — | — | cannot set per-sandbox HOME/XDG | **no** |
| — | datatest-stable for pack cases | — | datatest-stable | 0.3.3 | — | — | one test per file, not per case | **no** (libtest-mimic fits) |
| — | serial_test / test-case / quickcheck | — | — | healthy | — | — | redundant with nextest / rstest / proptest | **no** |

**Overall:**
- **#1 + #2 + #3:** ≈ −1,200 lines, and ≈ 700 s of slot time (≈ 85 s wall) off the 332 s run.
- **What remains** of the wall time is mostly provisioning downloads and real tool runs. #9 (D.13) is the next
  lever.

**Corrections to the record found on the way:**
- `library_crates_hold_no_unit_tests` (`tests/forge/main.rs:27`) fails at HEAD, by reading (not run), because of
  `crates/forge-packs/tests/` and the missing `test = false`.
- The README still says `cargo nextest run -p forge-tests`; forge-t runs `--workspace`.
