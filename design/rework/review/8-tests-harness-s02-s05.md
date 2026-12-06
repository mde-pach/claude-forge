# Review 8: forge-tests harness, `packs` binary, behaviours s02–s05

Scope: `crates/forge-tests/src/**`, `tests/packs/main.rs`, `tests/forge/main.rs`, `tests/forge/s02_*`, `s03_*`, `s04_*`, `s05_*`.
Every file was read in full. Read-only; nothing was run.

## Coverage

| File | Lines | Verdict |
|---|---:|---|
| src/lib.rs | 58 | clean |
| src/bin/forge-t.rs | 159 | findings #3 |
| src/files.rs | 105 | findings #13 |
| src/gg.rs | 165 | findings #5 (dead `with_tests`), #6 (`grep_rule`/`shell_rule` names clash) |
| src/npm.rs | 137 | findings #12, #13 |
| src/pack_test.rs | 165 | findings #8, #9 |
| src/pack.rs | 167 | findings #5 (dead), #15 |
| src/paths.rs | 189 | clean |
| src/process.rs | 276 | findings #5 (dead `wait_for_output`), #13 |
| src/project.rs | 445 | findings #4, #15 |
| src/record.rs | 63 | clean (its line reader is deliberate: "as a person would") |
| src/release.rs | 211 | findings #4, #12, #14 |
| src/report.rs | 74 | findings #6 |
| src/run.rs | 399 | findings #4, #5 (dead), #8 |
| src/selector.rs | 292 | findings #14, #17 |
| src/serve.rs | 111 | findings #5 (dead), #13 |
| src/session.rs | 678 | findings #4, #5 (dead `as_main`), #18 |
| src/snapshot.rs | 63 | clean |
| src/state.rs | 191 | findings #5 (9 dead accessors), #6 |
| src/terminal.rs | 225 | findings #4, #5 (dead `end_input`), #13 |
| src/yaml.rs | 109 | findings #19 (unsure) |
| tests/packs/main.rs | 71 | findings #9 |
| tests/forge/main.rs | 146 | findings #20 (minor) |
| tests/forge/s02_packs.rs | 14 | clean |
| tests/forge/s02_packs/activation.rs | 325 | findings #1, #10 |
| tests/forge/s02_packs/items.rs | 382 | findings #1, #10, #11 |
| tests/forge/s02_packs/schemas.rs | 56 | findings #7 (own `tree` walker) |
| tests/forge/s02_packs/support.rs | 222 | findings #6, #5 (dead `listed`) |
| tests/forge/s02_packs/validation.rs | 405 | findings #1, #7, #16 |
| tests/forge/s03_conditions.rs | 15 | clean |
| tests/forge/s03_conditions/conditions.rs | 213 | findings #1, #6 (`checked_with`) |
| tests/forge/s03_conditions/ecosystem_data.rs | 219 | findings #1, #10, #11 |
| tests/forge/s03_conditions/facts.rs | 281 | findings #10, #11 (the `acmepin` graft written twice) |
| tests/forge/s03_conditions/files_units.rs | 174 | clean |
| tests/forge/s03_conditions/fixtures.rs | 83 | findings #10, #11 |
| tests/forge/s03_conditions/roles.rs | 289 | findings #1, #21 |
| tests/forge/s04_rules.rs | 7 | clean |
| tests/forge/s04_rules/policies.rs | 92 | findings #7, #8 |
| tests/forge/s04_rules/policies/behaviours.rs | 283 | findings #1, #7 |
| tests/forge/s04_rules/policies/file.rs | 200 | findings #7, #10 |
| tests/forge/s04_rules/policies/guards.rs | 426 | findings #2, #21 |
| tests/forge/s04_rules/policies/permissions.rs | 141 | findings #2, #21 |
| tests/forge/s04_rules/rules.rs | 80 | findings #7 |
| tests/forge/s04_rules/rules/file_scope.rs | 386 | findings #1, #21 |
| tests/forge/s04_rules/rules/files_run.rs | 591 | findings #1, #5 (`rule_state` written again by hand), #6, #21 |
| tests/forge/s04_rules/rules/fix_tests.rs | 190 | findings #1, #21 |
| tests/forge/s04_rules/rules/patterns.rs | 455 | findings #1, #10, #21 |
| tests/forge/s04_rules/rules/tool_keys.rs | 340 | findings #1, #10 |
| tests/forge/s05_norms_capabilities_setups.rs | 45 | findings #7 |
| tests/forge/s05_norms_capabilities_setups/capabilities.rs | 486 | findings #7, #17 |
| tests/forge/s05_norms_capabilities_setups/norms.rs | 266 | findings #6 (`contexts` clash), #21 |
| tests/forge/s05_norms_capabilities_setups/selection.rs | 703 | findings #7, #10 |
| tests/forge/s05_norms_capabilities_setups/setups.rs | 513 | findings #6, #7, #12, #22 |

That is 55 files and 12,381 lines.

## Findings (most valuable first)

### 1. Load refusals run one sandbox per refusal through the whole binary (≈123 calls)
- What: `assert_rejected`/`assert_rejected_saying` are called 123 times across s02–s04 (counted with grep). Each call is a fresh `Project` (temp dir and `git init`) plus a `claude-forge pack validate --json` process, used to check a pure schema check. 32 of them repeat the same 4-line recipe: `let mut rule = marker_rule(); rule[F] = json!(V); p.pack(&Pack::new("acme").rule("marker", rule)); assert_rejected(&p, "...marker.yaml", "/F")` (for example s02_49, s04_1, s04_2, s04_3, s04_13, s04_19, s04_20, s04_82, s04_41, s04_42).
- Why it costs: it is the largest group of tests in these chapters and the slowest per assertion. The repeated recipe hides which field is the subject of each test.
- General design: 02.51 already promises that every load issue is collected. So a harness helper `p.refuses(&[(Pack, file, pointer)])` can write all the bad items of one behaviour (or one module) into separate packs of **one** project, run `pack validate` once, and check that each `(file, pointer)` issue is present. Keyed by file, one refusal cannot hide another. Add a `marker_with(json!({field: value}))` merge helper for the rule recipe.
- Saving: ≈150 lines, and roughly 100 fewer sandboxes and processes per suite run.

### 2. The shell/command parser is tested one hook process per command line
- What: in `guards.rs`, s04_98 (6 lines), s04_99 (19), s04_101 (8), s04_106 (7), s04_108 (5), s04_110, s04_112 (9), s04_113 (9) and s04_103/104/107 each spawn `claude-forge hook pre-tool` once per command string, after `apply`. `permissions.rs` s04_96 does the same for path rules (10 calls). All of this is pure parsing and matching logic.
- Why it costs: about 80 processes to test a parser. The product already has a table vehicle for exactly this: a policy's `tests: {match: [...], no_match: [...]}`, judged in **one** `forge pack test` process. Cases can carry `files` (`{"command": ..., "files": {...}}`, used in s04_126) and sequences, which the `cd` and `ephemeral-exec` tests need. s04_126 and s04_94 already use it this way.
- General design: put each test's line lists in its policy's `tests` and assert them with one `pack test` run (`assert_cases_pass`). Keep a single `pre_tool` call per behaviour to show the hook wiring. This is the normal path the product offers pack authors, so the tests also exercise it.
- Saving: ≈60 lines and about 70 processes. Unsure: check that `pack test` judges a guard with the same command reading as `pre-tool`. 04.126 says each kind is judged "its way", which suggests it does.

### 3. `cargo t` re-implements nextest's CLI parsing, and its `packs` test is a substring match that misfires
- What: `src/bin/forge-t.rs:18-75` lists 57 nextest options that take a value, so that `nextest_args` (lines 83-123) can rewrite every filterset as `binary(forge) and (...)`. Line 84 passes the arguments through untouched when **any** argument contains `"packs"`. So `cargo t s02_packs` or `cargo t -E 'test(/s02_packs/)'` is not narrowed, and it runs the `packs` binary and the full pack test, which is the thing the code means to avoid.
- Why it costs: about 100 lines that copy another tool's CLI, which goes stale when nextest adds an option, plus a real bug.
- General design: nextest takes cargo's target selectors. With filters given and none naming the packs binary, run `nextest run -p forge-tests --test forge <args…>` and leave the arguments alone. Recognise the packs binary by an exact token (`--test packs`, or `binary(packs)` inside an `-E`), not by a substring.
- Saving: ≈90 lines.

### 4. The sandboxed command is built 7 times in the harness
- What: each of these does `env_clear()`, then `for (k, v) in base_env()`, then overrides:
  - `Forge::command` (run.rs:135)
  - `Forge::terminal` (run.rs:114, a second copy of the override merge)
  - `Project::git` (project.rs:336)
  - `Project::install_npm_tools` (npm.rs:128)
  - `release::run_program` (release.rs:195)
  - `Session::hook_command` (session.rs:378, a full copy of `Forge::command` plus `CLAUDE_PROJECT_DIR`, `CLAUDE_ENV_FILE`, `CLAUDE_CODE_ENTRYPOINT` and the same `Option` override loop)
  - `Session::bash_through` (session.rs:423)
- General design: one builder, `Project::command(program) -> Cmd` (args, cwd, env and env_remove, stdin), with `run`/`spawn`/`terminal` on it. Then `forge_cmd()` is `command(bin/claude-forge)`, a hook is `forge_cmd().args(["hook", ...]).env(...)`, and `git`, `bun`, `sh` and `run_program` all use the same path.
- Saving: ≈50 lines.

### 5. Dead harness API (no use anywhere under `tests/`, whole suite checked)
- `Project`: `status_section`, `pack_issues`, `state_files`, `facts_dir`, `install_marker`, `notes_dir`, `user_session_store`, `verdicts_log`, `rule_state` (state.rs). `rule_state` is unused while s04_131 (files_run.rs:583-589) scans `state_root()` by hand for `rules/acme/count/runs`.
- `Run::section`, `Run::has_note` (run.rs)
- `Session::as_main`
- `Terminal::end_input`
- `Running::wait_for_output`
- `serve::socket_answers`, `Served::socket_at`
- `Pack::manifest` (and its `raw_manifest` field), `Pack::description`
- `gg::with_tests` (only doc comments point to it)
- `support::listed`
- Delete them, and make s04_131 use `p.rule_state("acme/count")`.
- Saving: ≈140 lines.

### 6. Two assertion vocabularies: the harness, and a second harness in `s02_packs/support.rs` (plus overlaps)
- What: `support.rs` is marked "shared by chapters 02–05" with `#![allow(dead_code)]`, and s03 and s04 import it by `crate::s02_packs::support`. s05 `setups.rs` also imports `crate::s06_tools::support`. Most of it repeats the harness:
  - `validate` is `Project::pack_validate`; `status` is `Project::status_json`; `text_of(v)` is `v.to_string()`.
  - `load_issues` (severity `== "error"`) and `Project::load_errors` (severity `!= "warning"`) are two definitions of a load issue.
  - `assert_rejected_saying` is close to `Project::assert_refused`.
  - `entry` is close to `report::find_id`, and both are used.
  - `finding_paths`/`finding_messages` and `report::finding_tuples` do the same job.
  - `check`'s private `checked` exists again as `conditions.rs::checked_with`.
  - Note helpers exist in four places: `Run::has_note*`, `report::note_texts`/`assert_note_starts`, `Project::assert_note`/`take_note*`, and `rules.rs::notes_text`.
- Names clash with different meanings:
  - `gg::grep_rule(pattern)` vs `support::grep_rule(desc, pattern, files, sample)`
  - `gg::shell_rule(phase, shell)` vs `files_run.rs::shell_rule(shell)`
  - `session::contexts(&[HookResponse])` vs `norms.rs::contexts(&Cycle)`
- General design: one vocabulary, as methods on `Run`, `Project` and `Cycle`, in the harness. Move the pack builders that several chapters share (`marker_rule`, `units_pack`, `deny_policy`, `capability`, `ignore_setup`) into `forge_tests::gg` or a `fixtures` module, and delete `support.rs`'s copies.
- Saving: ≈120 lines.

### 7. Helpers redefined across test modules
- `forge apply --yes` + `success()`: `s05::apply`, `rules.rs::applied`, `policies.rs::applied` (and `s09_session/support.rs::apply`), 4 copies. Make it `Project::apply()`.
- `forge pack test … --json`: `validation.rs` (returns `(Run, Vec)`), `rules.rs` (one id), `policies.rs` (ids), `selection.rs` (`--record`), 4 signatures. Make it `Project::pack_test(&[ids])`.
- stdout+stderr joined: `setups.rs::output` plus 13 inline `format!("{}{}", run.stdout, run.stderr)` (capabilities.rs ×6, s02_52, s05_63/62/64). Make it `Run::output()` / `output_has`.
- The `here`/`other` OS pair is computed twice (behaviours.rs:30, file.rs:178).
- Merging JSON objects is written 4 times: `deps_ecosystem`, `roles.rs::role`, `patterns.rs::print_rule`, `s02_19` by hand. Make it one `merge(a, b)`.
- `schemas.rs::tree` is a third file walker beside `files::tree` and `files::files_below`.
- `capabilities.rs::KEY_VAR` copies `selector::KEY_VARIABLE`. `apply_user(p, true, key)` repeats `Selector::consent`.
- Saving: ≈70 lines.

### 8. The harness accepts outcomes the product never prints
- `pack_test.rs:101` and `policies.rs:82` accept `"pass" | "passed" | "ok"`. `forge-app/src/pack.rs:161` prints only `"pass"`/`"fail"`, and s02_63 and s04_83 assert `== "pass"`. Keep `"pass"` only.
- `pack_test::case` defaults a missing `case` to `"?"` and a missing `expect` to `"case"`. That hides a malformed line. Fail on it instead.
- `run.rs::parse_json_lines` also accepts "one JSON array" (line 390). Unsure whether any command prints an array: `pack validate` and `pack test` print lines. If none does, drop the branch.
- Saving: ≈15 lines, and one fewer path to read.

### 9. `packs` binary: a duplicate smoke test and the special case it needs; two sources for trial names
- `tests/packs/main.rs:67` repeats `smoke_version` from `tests/forge/main.rs:23`. Line 42 then needs `*a != "smoke_version"` so the exact-filter fallback does not add it again. Delete the packs copy and the exception goes with it.
- Trial names are derived twice: from `pack dump` at listing (`pack_test::names`, which hardcodes `CASE_KEYS` and the kinds `rules/policies/capabilities`), and from `pack test` lines at run time (`case()`). "printed no line for …" exists to reconcile them. If the dump format or case keys change, they disagree silently until a run. At least derive both from one function of `(item, expect, index)`, and read the kinds from the dump rather than a list.
- `cached_run` sets tool-specific variables in the harness: `UV_PYTHON_INSTALL_DIR` and `DOCKER_CONFIG` (lines 130-136). That is domain knowledge in the harness. Acceptable as test plumbing, but each new tool will add one more line here.

### 10. Engine tests coupled to bundled pack content, and the setups that work around it
- Asserting on bundled content:
  - s02_1: `code/no-debug-tags-left`
  - s02_7/8: `gitlab-ci`
  - s02_13: `typescript/react`/`astro` activation. That is a **pack** behaviour, so it belongs in that pack's cases.
  - s02_18 and s04_89: `safety`'s chmod-777
  - s02_43: `docker-nonroot`, `toml-packages`
  - s03_35: python/uv's rank-10 signal
  - s03_63: python/pytest plus `code/no-test-edits`
  - s05_7: "`aa` sorts before every bundled pack's norms file"
  - s05_87–90: `python/tools/ruff` include
  - ruff in s04_45–48 and s04_70
- Workarounds:
  - `rules.rs::without_python` (10 uses) removes the python pack so its tools do not run.
  - `selection.rs::ours()` filters out bundled capabilities' decisions.
  - Fixtures are written **into bundled pack directories** (`fixtures.rs::deps_ecosystem` → `.forge/packs/python`; the identical `acmepin` block in s03_29 and s03_36 → `.forge/packs/typescript`) to borrow those packs' code names.
- Why it costs: editing a bundled pack breaks engine tests, and each test needs its own exception to keep bundled packs out.
- General design: engine tests start from a project whose `forge.yaml` removes the bundled packs (a harness default, `Project::new()`), and tests that need one opt in by name. Tests about what a bundled pack does become cases of that pack.
- Saving: ≈40 lines of workarounds, and the bundled-pack churn no longer reaches these tests.

### 11. (Engine, seen through the tests; unsure) code references are scoped two different ways
- s02_44 (items.rs:353): "the composition limit binds bundled packs only: a project pack's item may name any bundled code entry". But `ecosystem.yaml` code names (`pep503`, `requirements`, `toml-packages`, `pin`) are only reachable from inside the declaring pack's subtree, so fixtures.rs:37 and facts.rs:99/229 graft test packs into `.forge/packs/python|typescript`.
- That is two scoping rules for one concept. A single rule (a project pack may name any bundled code, everywhere) removes the grafts.
- Check against 02.44 and 03.54 before changing anything.

### 12. Tests and harness depend on external services
- `npm.rs::download` fetches Bun with `curl` from its GitHub release URL.
- s05_82/83 (`setups.rs`) run real `uv add`, which resolves against PyPI.
- Cold-cache tool installs (ruff, uv) download from release hosts.
- The owner allows real local tools, but registries and download hosts are third-party services. The harness already has a loopback `HttpServer` for Forge's own releases. Two options: pre-seed (as `installed_pin` does), or name this the deliberate exception in the crate docs. This is the owner's call.
- Related: the pin of one tool file is parsed twice with different regexes, `npm::pin` (bun.yaml) and `s06_tools/support.rs::bundled_pin`, and the OS/arch naming twice (`npm::asset_key`, `release::triple`). `npm::pinned_bun` and `s06::installed_pin` are the same concept ("the pinned tool from the shared cache, else install it") implemented twice, one downloading itself and one letting Forge install. Merge them into one `paths::pinned_tool(rel)`.

### 13. Polling and reading code repeated across process, terminal, serve and files
- Poll loops: `files::wait_until`, `serve::socket_answers` (dead), `Running::wait_for`, `Running::exited_within`, `Terminal::expect`/`answer_each`/`finish`, and two drain loops (`process::drain`, `terminal.rs:196-202`).
- The reader thread is written twice (`process::pump`, `terminal.rs:71-79`).
- `FINISH_SECS` is defined twice (process.rs:15, terminal.rs:20).
- General design: one `poll(secs, step, f)` and one `pump`.
- Saving: ≈40 lines.

### 14. Two loopback HTTP servers
- `HttpServer::serve` (release.rs:46) and `Selector::start` (selector.rs:120) each have their own accept loop, recording and response writer. Their only difference is how a request is answered.
- General design: `HttpServer::with(handler)`, with `serve(root)` as the file handler and `Selector` as a script handler.
- Saving: ≈30 lines.

### 15. The per-kind file layout is written twice
- `Pack::{rule, policy, capability, role, tool, command, setup, data}` (pack.rs:91-128) and `Project::{rule, policy, capability, setup, role, command, data}` (project.rs:252-284) both map kinds to `<kind-dir>/<name>.yaml`. The project's `.forge/` is the same layout.
- General design: one kind→path function (or `Project::items(Pack)` writing a nameless pack at `.forge/`).
- Saving: ≈30 lines, and a new kind is added in one place.

### 16. Special setup in s02_65 re-implements `Project::cold`
- validation.rs:338-361 calls `private_cache()`, writes `../empty-tool-cache/.keep` outside the repository, sets `FORGE_TOOL_CACHE` to it and sets `FORGE_NO_DOWNLOAD`.
- `Project::cold(args)` already gives "an empty cache of its own and no read-only tool cache". Use `p.cold([...]).env("FORGE_NO_DOWNLOAD", "1")`.
- Saving: ≈5 lines, and no file written outside the repository.

### 17. Selector tests hardcode what the harness can read
- s05_47 asserts `!out.contains("api.typesafe.ai")`. `selector::shipped("endpoint")` reads the shipped value, so the test would not break when the endpoint moves.
- capabilities.rs keeps its own key variable, `selector_config` and `apply_user` beside `Selector::configure`/`consent` (also listed in #7).

### 18. `session.rs::matcher_matches` tolerates an invalid matcher
- Lines 447-455: when a settings matcher does not compile as a regex, it falls back to splitting on `|`. Forge writes those matchers, so an invalid one is a Forge bug the test should surface, not absorb. Panic instead.
- Saving: 1 branch.

### 19. (Unsure) `yaml.rs`'s emitter
- `to_yaml` (60 lines) hand-emits block YAML. JSON is valid YAML 1.2 core, so `serde_json::to_string_pretty` would load the same.
- Check first: do snapshots or tests depend on block layout or on line numbers in written fixtures? If not, the emitter goes away.

### 20. (Minor) architecture lints in the behaviour binary
- `tests/forge/main.rs` holds `library_crates_hold_no_unit_tests` (a text scan with a `forge-tests` exception) and `crates_depend_down_the_layers_only` (runs `cargo metadata`, with `MAP`/`ONLY` tables). They are workspace lints rather than behaviours.
- They are fine where they are. Moving them to a small `xtask`/CI script would keep the suite to Forge's own behaviour. No action needed.

### 21. Engine special cases the tests pin down (out of scope; for the engine reviewers)
Each needs its own test because it is an exception:
- "tests are required" has two exceptions: tool-only rules (04.82) and sandbox-only policies (04.125).
- `review` is allowed only with `function: test-edits` (04.20, file_scope.rs:368).
- The `accept_hint: true` boolean switches to an engine-authored hint text and excludes `hint` (04.19).
- Deciders are a closed set, and `fact` is allowed for `package-manager` only (04.111/114; `forge-packs/src/model/items.rs:640`).
- grep has a one-off `installs` mode with npm knowledge (04.40) and a `stand_in` switch (04.42).
- 04.75 scans shell strings for driven tool names.
- Role markers are a closed list of 9 booleans (03.51). `packaging` alone triggers a session re-plan, which is why the norms tests need `packaging_role`.
- MCP path keys are hardcoded (`forge-hooks/src/wire.rs:91`, `relative_path` for serena; 04.97).
- Ranks are unique "except a project pack replaces a bundled rank" (03.35).

### 22. Stale "not tested" note
- setups.rs:5-6: "05.70 (the proposal and its `[y/N]` question need a terminal, which the fixture layer cannot give); 05.77's first half". The harness now has `Terminal` (portable-pty, `Forge::terminal`, `answer`/`answer_each`, lib.rs:12), used for `forge apply`'s questions.
- 05.70 and 05.77's typed reason can now be tested, and the comment is wrong.

## Themes
- A second harness grew in the test tree (`s02_packs/support.rs`, `s06_tools/support.rs`, local `applied`/`pack_test`/`output`/`contexts`). It repeats and contradicts the crate's own helpers: two definitions of a load issue, same-named helpers with different signatures. One vocabulary, as methods in `forge_tests`, is the normal path.
- Pure logic (schema refusals, shell parsing, path matching) is tested one sandbox and one process per assertion. The product already offers the table vehicles, collected load issues (02.51) and policy/rule `tests` judged by one `pack test`, and using them is both faster and the path pack authors use.
- Engine tests run on top of every bundled pack, so they need exceptions (`without_python`, `ours()`, grafting into bundled pack directories, sort-order tricks). Starting bare and opting in removes them, and pack-specific tests move to pack cases.
- The harness repeats its own low-level pieces (7 command builders, 2 HTTP servers, 6 poll loops, 2 tool-pin parsers, 2 kind→path tables) and keeps about 20 unused helpers. `cargo t` re-parses nextest's CLI and gets the `packs` check wrong.
