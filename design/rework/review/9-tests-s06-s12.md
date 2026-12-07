# Review 9: behaviour tests s06–s12 (crates/forge-tests/tests/forge)

Scope: every file under `s06_*` … `s12_*`. 41 files, 9,616 lines, each read in full. To judge whether helpers were
redefined, I also read the fixture crate's public API (`crates/forge-tests/src/*.rs`) and `main.rs`.

## Coverage

| File | Lines | Verdict |
|---|---:|---|
| s06_tools.rs | 35 | clean |
| s06_tools/support.rs | 149 | findings #1, #2, #4 |
| s06_tools/audit.rs | 176 | findings #3, #4 |
| s06_tools/config.rs | 337 | findings #2, #3, #4 |
| s06_tools/files.rs | 150 | findings #2, #3, #9 |
| s06_tools/invocation.rs | 202 | findings #3, #4 |
| s06_tools/provisioning.rs | 406 | findings #5, #2, #3 |
| s06_tools/reading.rs | 290 | findings #2, #3 |
| s06_tools/resolution.rs | 296 | findings #3, #4, #5 |
| s06_tools/servers.rs | 110 | findings #6, #3 |
| s06_tools/versions.rs | 275 | findings #2, #3 |
| s07_decisions.rs | 49 | finding #2 |
| s07_decisions/file_and_decisions.rs | 450 | findings #8, #3, #9 |
| s07_decisions/personal_accept_settings.rs | 386 | findings #8, #4, #2 |
| s08_runs.rs | 90 | finding #2 |
| s08_runs/change.rs | 494 | findings #8, #3, #2 |
| s08_runs/steps.rs | 565 | findings #8, #3, #4, #2 |
| s09_session.rs | 23 | clean |
| s09_session/support.rs | 337 | findings #1, #8 |
| s09_session/entries.rs | 321 | finding #4 (s09_3); otherwise clean |
| s09_session/plan.rs | 79 | findings #4, #6 |
| s09_session/post_tool.rs | 309 | findings #3, #6 |
| s09_session/pre_tool.rs | 247 | findings #3, #2, #4 |
| s09_session/review.rs | 292 | clean (bundles several projects per test, #9) |
| s09_session/start.rs | 189 | findings #2, #3, #6 |
| s09_session/state.rs | 157 | findings #2, #10 |
| s09_session/stop.rs | 186 | finding #2 |
| s09_session/triggers.rs | 63 | finding #3 |
| s09_session/turn.rs | 85 | finding #2 |
| s10_apply.rs | 83 | findings #2, #3 |
| s10_apply/apply.rs | 245 | findings #4, #6, #3 |
| s10_apply/drift.rs | 135 | finding #3 |
| s10_apply/entries.rs | 326 | findings #3, #6, #10 |
| s10_apply/record.rs | 112 | finding #10 |
| s10_apply/remove.rs | 218 | findings #2, #3 |
| s10_apply/tools.rs | 276 | findings #4, #2 |
| s11_outputs_cli.rs | 693 | findings #2, #3, #7 |
| s12_distribution.rs | 51 | findings #8, #2 |
| s12_distribution/install.rs | 199 | finding #2 |
| s12_distribution/launcher.rs | 248 | finding #2 |
| s12_distribution/roots.rs | 152 | clean |
| s12_distribution/update.rs | 130 | finding #6 |

## Findings (most valuable first)

### #1 Two test vocabularies for one concept, shared by importing one chapter's `support` into another
- Chapters 06–08 build pack `t` from JSON: `gg`, `grep_rule("TODO")`, `RULE = "t/no-todo"`, `check_all`, `out`. These
  live in `s06_tools/support.rs`.
- Chapters 09–12 build pack `acme` from YAML text: `TODO_RULE`, `todo_pack()`, `ready()`, `apply()`. These live in
  `s09_session/support.rs`.
- Both describe the same thing: a rule that finds TODO, in a test project.
- Other chapters reach into these two modules to get the helpers:
  - s05 (`setups.rs:13`), s07 (`s07_decisions.rs:10` plus both submodules) and s08 (`s08_runs.rs:20` plus both
    submodules) import `crate::s06_tools::support`.
  - s10 (`s10_apply.rs:18`), s11 (`:11`) and s12 (`s12_distribution.rs:27`) import `crate::s09_session::support`.
  - `s09_session/support.rs:1` admits it: "Helpers the chapter 09–12 modules share".
- Why it costs:
  - Each chapter's helpers are really the suite's helpers, but they sit in two chapter modules, in two styles.
  - A new test has to pick a family. A shared fix lands in one family only (see #2, where `said`/`out` exists 4
    times).
  - The fixture crate (`forge_tests::gg`, `report`, `record`) already holds part of this. The chapter `support`
    modules only re-export it and add more.
- General design:
  - Move the cross-chapter helpers into the fixture crate as one vocabulary: one TODO rule, one "applied project"
    builder, the spec texts (`INTERNALS`, `BY_HAND`, …), and `check_all`/`check_changed`.
  - Chapter modules keep only setup used by that chapter.
  - Pick one style for rules: JSON `Value`s are editable by pointer, which the 06–08 tests need, so JSON wins.
- Rough saving: about 150 lines; both chapter `support` modules shrink to chapter-only code.

### #2 Helpers redefined across modules, often while the fixture crate already has them
Each item is verified in the code.

**Fixture equivalent already exists**
- **stdout+stderr** is defined 4 times: `s06_tools/support.rs:32 out`, `s10_apply.rs:44 said`,
  `s11_outputs_cli.rs:691 said`, `s12_distribution.rs:49 said`.
  - Fix: add one `Run::output()` in `forge_tests::run`.
- **`ran` / `assert_ran` / `assert_not_ran`** are defined twice, identically: `s07_decisions.rs:13-31` and
  `s08_runs.rs:23-36`.
  - `Run::ran(rule)` already exists (`src/run.rs:374`); only the negative is missing.
  - Fix: add `Run::not_ran`; delete both copies (about 35 lines).
- **Type service socket lookup** is redone twice:
  - `s09_session/start.rs:138-151` (`socket_exists`) reimplements `Project::types_socket()` (`src/state.rs:98`).
  - `s09_session/post_tool.rs:262-265` (s09_67) looks only in `<cache>/types`, so it skips the `$TMPDIR` fallback.
    s09_29's own comment says that fallback is taken "under a deep shared test cache".
  - Consequence: s09_67 ("never starts the service") passes vacuously in exactly that environment. This is a real
    gap in the test.
  - Fix: use `p.types_socket().is_none()` in both.
- **Notes of one kind** are filtered by hand twice: `p.take_notes().into_iter().filter(|n| n["kind"] == …)` at
  `s09_session/pre_tool.rs:223` and `s11_outputs_cli.rs:220`. `take_notes_of(kind)` already exists
  (`src/state.rs:182`).
- **`install.sh` runner**: `s12_distribution/install.rs:28-45 install()` hand-builds a `Command` and a `Run`.
  `release::run_program` (`src/release.rs:195`) already does this. The fix is
  `run_program(p, "/bin/sh", &[script], envs+PATH, sandbox)`, saving about 15 lines.
- **Load issue at a file/pointer**:
  - Written out inline 6 times: `s06_tools/files.rs:18,146`, `config.rs:237,247`, `versions.rs:42,194`, each as
    `issues.iter().any(|i| i["file"].as_str().is_some_and(|f| f.ends_with(..)) && i["pointer"] == ..)`.
  - `assert_refused(file, message)` exists but needs a message.
  - Fix: add `assert_refused_at(file, pointer)` (or make the message optional).
- **Redundant `Doc::from`**: `forge_tests::Doc::from(json!(..))` passed to `forge_yaml` 3 times
  (`personal_accept_settings.rs:199,244,257`). `forge_yaml` already takes `impl Into<Doc>`.

**Missing from the fixture crate, so each module writes its own**
- **Finding projections**:
  - `finding_tuples(..).map(|f| f.2)` appears 5 times and `.map(|f| f.0)` 6 times.
  - `run.findings_of(RULE)[0]["message"].as_str().unwrap_or_default().to_string()` appears 5 times, all in
    `s08_runs/steps.rs`.
  - `personal_accept_settings.rs:204 messages()` is a local copy.
  - Fix: add `Run::finding_messages(rule)`, `finding_paths(rule)` and `first_message(rule)`.
- **Write a file outside the repository**: `s08_runs/change.rs:182-189` and `:202-208` hand-roll
  pre_tool / `fs::write` / post_tool / batch_end.
  - `Session::write_through` already accepts an absolute path: `abs()` keeps it, and `Project::file` joins it onto
    the root, which yields the absolute path itself.
  - s09_60 and s09_78 already call it this way.
  - Fix: `s.write_through(&outside, "TODO\n")` saves about 12 lines.
- **Corrupt `.git/index`, act, restore**: copied 6 times (`s09_session/turn.rs:44`, `stop.rs:133`, `state.rs:115`,
  `state.rs:130`, `s11_outputs_cli.rs:198`, `s11_outputs_cli.rs:213`).
  - Fix: `Project::with_broken_index(|| …)`, which restores even when the closure panics. Saves about 20 lines.
- **Pin the user lock**: `s10_apply/remove.rs:210-215` and `s12_distribution/launcher.rs:154-158` rewrite
  `forge = …` in the user lock by hand. `record::pin_version` hardcodes `forge.lock`.
  - Fix: `pin_version_at(path, version)`.
- **Cold session**: `p.private_cache(); p.session().env_remove("FORGE_TOOL_CACHE")` appears 3 times
  (`provisioning.rs:268-269`, `:283-284`, `:298-299`). `Project::cold` exists for commands but not sessions.
  - Fix: `Session::cold()`.
- **Object merge**: `config.rs:10-14` (`ruff_rule`) and `reading.rs:17-25` (`reader`) merge one JSON object into
  another by hand.
  - Fix: one `merge(base, fields)` in the fixture crate.
- **Shared plus local settings text**: built twice (`s10_apply/entries.rs:161-165`, `:205-209`).
- Rough saving for all of #2: about 200 lines.

### #3 The same fixture data defined several times
- **Severity reader** (`"severity": {"field": "level", "error": ["error"], "advice": ["warning"]}` plus its line
  pattern), 4 times: `s06_tools/reading.rs:216-222`, `s08_runs/change.rs:216-223`, `:247-254`,
  `s08_runs/steps.rs:27-34`.
  - Fix: `gg::severity_reader()`.
- **gg made unavailable** (`tool["source"] = json!(["project"])`), 6 times: `resolution.rs:19,201,276,289`,
  `steps.rs:164,213`.
  - s06_19 (`resolution.rs:68-72`) repeats it under the name `git`.
  - Fix: `gg::unavailable()`.
- **A `t` rule switching on ruff codes on `**/*.py`**, 3 times:
  - `audit.rs:8 eval_rule`, `config.rs:8 ruff_rule`, `invocation.rs:141 ruff_project`.
  - Each repeats the same comment, "Scoped to Python: unscoped, ruff would count as the formatter of every file
    apply writes (10.13)". See also #7.
- **ty typecheck rule**, twice: `provisioning.rs:29-40`, `steps.rs:419-430`.
- **No-increase grep rule**: twice in s08 (`change.rs:268-276`, `:382-390`). The YAML `NO_MORE_HACKS` is also
  defined twice (`s09_session/post_tool.rs:19`, `s11_outputs_cli.rs:45`).
- **Policies and capabilities**:
  - `READ_SECRETS`: `s09_session/pre_tool.rs:20`, `s10_apply/entries.rs:18`.
  - web-check `CAPABILITY`: `s10_apply/entries.rs:27`, `s11_outputs_cli.rs:65`.
  - Bread capability and text: `s09_session/triggers.rs:9-25`, `s11_outputs_cli.rs:231-241`.
  - no-rm deny policy: `s06_tools/files.rs:106`, `s07_decisions/file_and_decisions.rs:223-229`.
- **"gg tool + rule `t/no-todo` + `app.txt`" factories**, 4 near-identical versions:
  - `invocation.rs:9 out_project` and `reading.rs:8 out_project`: same name, different files.
  - `resolution.rs:8 with_tool` and `versions.rs:8 with`.
  - `gg::gg_project` in the fixture crate does the same, and s06_19, s08_29 and s08_32 inline it.
  - Fix: one `gg_project_with(tool, rule)`.
- **Python projects**:
  - `typed_project` names two different fixtures: `s06_tools/servers.rs:12` and `s09_session/post_tool.rs:215`.
  - Further variants: `s09_session/start.rs:10 python_project`, `s10_apply.rs:75 served`,
    `s10_apply/tools.rs:11 python()`, `pre_tool.rs:157 pytest_project`.
  - Inline `name = "shop"` / `name = "app"` pyproject literals appear 18 times.
  - Fix: one `python_project(extra)` in the fixture crate.
- **Unmarking the pre-commit block**: done 3 times with two different filters. `s10_apply/apply.rs:110` matches
  `"forge:"`; `drift.rs:77` and `remove.rs:94` match `"# forge:"`. The difference is accidental.
  - Fix: one `unmarked(text)`.
- Rough saving for all of #3: about 200 lines.

### #4 Tests coupled to which bundled packs exist and what they contain (special-case setup)
- **Hardcoded list of bundled packs an empty repository activates**, kept in two places that already disagree:
  - `s07_decisions/personal_accept_settings.rs:73`:
    `BUNDLED_DECIDED = "decisions: code, git, secrets"`.
  - `s10_apply/apply.rs:130`: `"acme, code, docs, git, secrets"`.
  - Adding a bundled pack whose `when` matches a README, or a git repository, breaks both, for reasons unrelated
    to the behaviours they test.
- **Comments working around bundled packs being active**:
  - `config.rs:66`, `resolution.rs:91`: "the bundled python pack is active too, its type check fails".
  - `steps.rs:224`: "the bundled packs active here run too".
  - `steps.rs:433`: "`requests` is used, so the bundled python pack's lint (F401) passes".
- **Engine-chapter tests that assert bundled-pack content** rather than an engine mechanism:
  - s09_19: python pack's poetry/uv guards.
  - s09_3, s09_49, s09_90: Serena tool names and facet reasons.
  - s09_44: ruff's PATH directory.
  - s10_30: `RUF063` in ruff's layer.
  - s10_23: safety pack's `sandbox.enabled`.
  - s11_22, s11_38: `python/ruff`.
  - These belong as pack test cases under `packs/`, which `pack test` already runs (`tests/packs`).
- **Bundled YAML edited as text**:
  - `support.rs:43-58` (`bundled_without_provision`) scans lines; `support.rs:61-65` (`bundled_pin`) uses a regex.
  - `audit.rs:88` and `invocation.rs:161,173` call `.replace("  S307: {since: 0.1.4}", …)`.
  - `audit.rs:159-161` slices between `"    op: settings"` and `"    at:"`.
  - `src/npm.rs:46-60` parses bun's pin with its own regex.
  - Every one of these breaks on a reformat of the pack file.
- General design:
  - Read a bundled tool once as JSON from `forge pack dump` (11.38), in a `OnceLock`. Edit it by pointer
    (`tool["provision"].take()`, `tool["codes"]["S307"]["since"] = …`) and write it back with
    `Doc::from(Value)`. Unsure: I did not check that the dump keeps each item's raw fields.
  - Give tests an isolated start that removes every active bundled pack (`packs: remove: [...]`, computed from
    `forge status --json`'s packs section, not hardcoded). Tests that do want a bundled pack opt in.
  - Both use existing product features; no test hook.
- Rough saving: about 80 lines, and the fragility goes away.

### #5 Network dependence: tool downloads from third-party hosts on every run
- `.cold(` appears 23 times. `cold()` (`src/state.rs:122`) removes `FORGE_TOOL_CACHE` on purpose ("every tool is
  downloaded again").
- About 10 tests therefore download real releases from GitHub/PyPI on every run:
  - s06_24_a, s06_85.
  - s06_86 (fresh cache dir, two concurrent downloads).
  - s06_88, s06_89 (uv + hadolint), s06_91, s06_94_c.
  - s06_96_d (Stop hook downloads), s06_99, s06_100 (ty + uv).
- s10_13 runs `bun install` against the npm registry (`install_npm_tools`); Bun's cache softens this.
- Chapter 12 already shows the general path: releases built locally and served over loopback (`HttpServer`,
  `release_dir`, `FORGE_DOWNLOAD_URL`).
- General design: let the tool-download behaviours (layout, lock, concurrency, archive removal, failure memory,
  PATH dir) run against a loopback mirror of the shared cache's archives.
- This needs Forge to honour a download base for tool releases, as it does for its own releases. That is an engine
  change, and the owner's "no test hooks in product" rule applies; a mirror setting is defensible as a user feature.
  Owner decision; per the memory, say it before touching Rust.
- Until then, tests that only need "the pin is installed" can use the shared cache instead of `cold()`.

### #6 Tests that branch on the environment or on time
- `s06_tools/servers.rs:74-82` (s06_124) asserts one of two branches depending on whether the cache path fits in
  103 bytes. In any one environment, only one of 06.124's two cases is ever tested.
  - Fix: arrange both cases, a short `XDG_CACHE_HOME` and a long one, as two tests without branches.
- `s09_session/post_tool.rs:262` (s09_67) has the vacuous socket check from #2.
- Tests that accept two outcomes:
  - `s10_apply/apply.rs:75` `if a.exists(".mcp.json")` (s10_4).
  - `apply.rs:194` `if p.exists("forge.lock") || p.machine_record().exists()` (s10_12).
  - `update.rs:86` `if method == Some("pypi")` (s12_38).
- `s10_apply/entries.rs:302-313` `which()` scans hardcoded `/bin`, `/usr/bin`, `/usr/local/bin`,
  `/opt/homebrew/bin`.
- Fixed sleeps:
  - `s09_session/plan.rs:46`: 1.1 s, for mtime resolution.
  - `post_tool.rs:261`: 2 s.
  - `start.rs:155`: 3 s, to prove something did not start.
  - Better: compare plan content hashes instead of mtimes; for "never started", check after the hook has exited
    and the socket lookup finds nothing.

### #7 Special cases in the product, made visible by these tests (outside my scope; for the other reviewers)
- **`capabilities` is the one status section that may be absent**: `crates/forge-app/src/report/mod.rs:451 holds()`,
  spec 11.19.
  - This forces `s11_outputs_cli.rs:387` to filter: `filter(|k| *k != "capabilities" || keys.contains(k))`.
  - Normal path: always present, like the others ("Capabilities: none"); one line in the product and the spec,
    and the test filter goes.
- **Terminal knowledge in Rust**: `crates/forge-hooks/src/lib.rs:53 OSC9_TERMINALS = ["iTerm.app", "WezTerm"]`
  (s09_101 tests it).
- **Unscoped formatter rules**: three copies of the comment "unscoped, ruff would count as the formatter of every
  file apply writes (10.13)" suggest an unscoped tool rule makes its tool format every written file. Unsure whether
  intended; worth a look by the 10.13 reviewer.

### #8 Leftovers from splitting modules, dead helpers and a rename layer
- `#[allow(unused_imports)]` appears 3 times in each of 4 submodules (`s07_decisions/*.rs`, `s08_runs/*.rs`).
  - Each one re-imports `super::*`, `crate::s06_tools::support::*` and forge_tests items, which `super` already
    brings.
  - Their docs are placeholders ("//! s07_decisions: file_and_decisions.").
  - Fix: one `use super::*;` each.
- `s09_session/support.rs:4` `#![allow(dead_code)]` hides two dead helpers: `hook_groups` (`:165`) and
  `lines_about` (`:335`). Nothing uses either.
- `s12_distribution.rs:21-32` re-exports fixture items under other names (`HttpServer as Server`,
  `cached_release as cached`, `run_program as run_bin`, `write_launcher_stub as write_stub`) and wraps
  `require_forge_bin` as `forge_bin()`. Readers must map the names back; use the fixture names directly.
- `s08_runs/change.rs:439` `const PAIR = "t/no-todo"` is `RULE` under a second name.
- Rough saving: about 30 lines.

### #9 Two conventions for multi-case behaviours
- Chapters 06–08 state "one test per case, `sNN_M_<letter>`" (`s06_tools.rs:3`, `s07_decisions.rs:3`,
  `s08_runs.rs:3`). Even so, several loop over cases inside one test:
  - s06_1, s06_4, s06_7 (`files.rs`).
  - s07_2, s07_3_a, s07_13_a.
  - s08_38: three signals, about 30 s each in the worst case.
- Chapters 09–12 routinely build 2–4 projects in one test. Examples: s09_41, s09_82, s09_88, s10_6, s10_16, s10_25,
  s10_31, s10_37, s10_40, s10_43, s10_64, s10_68, s12_8, s12_12, s12_13, s12_38.
- Cost: a failure names only the first failing case, and the two halves of the suite read differently.
- Fix: pick one convention. Per-case tests also run in parallel under nextest.

### #10 Pure logic driven through a full project and binary
- Examples:
  - s06_46: escape stripping.
  - s06_111_c: cut at 57 characters.
  - s06_144: two-part version.
  - s06_77: path relativisation.
  - s09_101: notification truncation to 200 characters, control characters.
  - s09_105: id sanitising.
  - s10_27: re-derives the exact wrapper string, including its escaping.
- The owner's rule forbids unit tests (`main.rs:30`), so these stay as behaviours.
- The avoidable cost: `s10_apply/record.rs:56-78` (s10_56) runs `fresh()` + `apply` 6 times to check how the lock
  is parsed. One apply and six lock rewrites (restoring between them) prove the same; that saves 5 applies per run.

## Themes
- The suite has two helper families: pack `t` + JSON (06–08) and pack `acme` + YAML (09–12). They are shared by
  importing one chapter's `support` into another. The fixture crate is the right home, and many helpers duplicate
  what it already has (`Run::ran`, `take_notes_of`, `types_socket`, `run_program`).
- The same fixture data (severity reader, unavailable gg, ruff rule, policies, capabilities, Python projects) is
  copied 2–6 times. A small `fixtures` module of named items would remove about 400 lines.
- Tests depend on which bundled packs exist and how their YAML is laid out (hardcoded pack lists, `.replace` on pack
  text, pack-content assertions in engine chapters). An isolated-start fixture and `pack dump` JSON make the bundled
  set a choice, not a hidden input.
- About 10 provisioning tests download from GitHub/PyPI on every run. Chapter 12's loopback-release pattern is the
  general path, but it needs an owner decision on a tool-download base.
- A few tests branch on the environment (socket path length) or check vacuously (s09_67). These are the only places
  where a passing test may test nothing.
