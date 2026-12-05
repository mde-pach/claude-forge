# Audit 5: code quality of the non-check crates

Scope: forge-cli, forge-hooks, forge-ecosystems, forge-render, forge-guard, forge-detect, forge-engine, forge-helpers, forge-capabilities, forge-tools, forge-launcher, forge-core, forge-home, plus python/, npm/, install.sh.
Excluded: forge-check, forge-packs, forge-extensions (another agent covers them).
Method: read-only. Scripted metrics (scripts in `/private/tmp/claude-503/s/451711510412/scratchpad/tools/`), `git log --since=2.months`, and `cargo clippy -p <c> --all-targets -- -W clippy::pedantic` per crate, counting only warnings in the crate's own files. Every finding below was checked by reading the code.

How the metrics were measured:
- **Function length and depth** count the whole function, brace to brace. Depth is brace nesting *inside* the function.
- **Parameters** are counted at top-level commas only, so commas inside tuple types are ignored, and `self` is not counted.
- **unwrap/expect** counts only non-test code: everything before the first `#[cfg(test)]` or `#[cfg(all(test,…))]`.

---

## 0. Executive summary

The non-check crates are not uniformly messy. The mess is concentrated in four places:

1. **forge-cli is not a thin frontend.** About 5.5k of its 7.5k non-test LOC is business logic:
   - an offer interpreter;
   - a config-file editing engine;
   - an MCP proxy supervisor;
   - rule selection and caching;
   - an examples test runner;
   - the apply/remove/status orchestration, which also writes settings files outside forge-render's change model.
2. **Cross-crate duplication of infrastructure.** No shared home exists for these, so every crate reimplements them:
   - git invocation;
   - atomic writes;
   - `$HOME` handling;
   - sha256-hex-prefix;
   - Claude Code's hook event names and tool names;
   - INI parsing;
   - JSON text edits.
3. **Legacy migration code** for "forge 0.5 / the TypeScript Forge layout" is still live in forge-render and forge-cli. This contradicts the owner's no-backward-compat rule.
4. **Long handlers that both decide and act.** These are forge-hooks `events.rs`, forge-render `rules.rs::plan_rule` and `changes.rs::compute`, and forge-cli `status.rs::status` and `apply.rs::apply`. Each mixes I/O, decisions and output, and they grew one feature at a time, step by step (the commit messages show it).

Things that are fine:
- No TODO/FIXME/HACK anywhere.
- Only 6 `#[allow]`.
- Near-zero dead code.
- unwrap/expect are almost all idiomatic: static regexes, piped stdio, mutex locks.
- Pedantic clippy noise is low and mostly `must_use` and doc lints.
- forge-guard, forge-launcher, forge-home, forge-core and forge-tools are in good shape.

## 1. Cross-crate numbers

| crate | src LOC | non-test LOC | fns | fns >80 lines | depth ≥6 | ≥6 params | non-test unwrap/expect | `#[allow]` | commits (2 mo) | own pedantic warnings |
|---|---|---|---|---|---|---|---|---|---|---|
| forge-cli | 7479 | ~7350 | 228 | 16 | 11 | 4 | 13 | 0 | **202** | 119 |
| forge-hooks | 6264 | 5968 | 228 | 11 | 5 | 7 | 0 | 4 | **93** | 138 |
| forge-ecosystems | 4570 | 4090 | 165 | 7 | 6 | 1 | 13 (22 more in docker.rs are tests) | 1 | 13 | 87 |
| forge-render | 4417 | 4007 | 124 | 5 | 3 | 2 | 9 | 0 | 54 | 113 |
| forge-guard | 4108 | 3793 | 137 | 2 | 8 | 3 | 2 | 1 | 21 | 92 |
| forge-detect | 3770 | 3148 | 130 | 2 | 6 | 3 | 11 | 0 | 61 | 85 |
| forge-engine | 3390 | 3078 | 123 | 2 | 6 | 0 | 22 (all mutex/pipe) | 0 | 19 | 83 |
| forge-helpers | 3035 | 2238 | 99 | 1 | 3 | 1 | 6 | 0 | 30 | 88 |
| forge-capabilities | 2325 | – | 76 | 1 | 3 | 0 | 1 | 0 | 13 | 40 |
| forge-tools | 1736 | – | 92 | 0 | 2 | 2 | 3 | 0 | 19 | 59 |
| forge-launcher | 1226 | – | 40 | 0 | 2 | 0 | 0 | 0 | 3 | 25 |
| forge-core | 946 | – | 36 | 0 | 1 | 0 | 2 | 0 | 25 | 26 |
| forge-home | 644 | – | 41 | 0 | 0 | 0 | 0 | 0 | 3 | 23 |

Other counts:
- **TODO/FIXME/HACK/XXX:** 0 in every crate.
- **`#[allow]`, all 6:**
  - `forge-hooks/src/snapshot.rs:111,117` (type_complexity)
  - `forge-hooks/src/guard.rs:102,139` (too_many_arguments)
  - `forge-ecosystems/src/python/types.rs:406` (type_complexity: a raw `&[(usize,String,usize,usize)]`, where the TypeScript twin uses an `Item` alias)
  - `forge-guard/src/parse.rs:135` (too_many_arguments, `build`, 9 params)
- **Pedantic clippy:** in every crate, `must_use_candidate` plus `missing_errors_doc` plus `doc_markdown` make up 50–75% of the warnings. The signals that matter:
  - `items_after_statements`: 14 in forge-cli (nested `fn walk` etc.)
  - `struct_excessive_bools`: 2 in forge-cli (`project::Flags` has 4 bools)
  - `too_many_lines`: `parse.rs::emit` 242/100, `activate.rs::active_packs` 145/100, `roles.rs::read_value` 128, `launcher` 116
  - float-precision casts in forge-helpers/forge-hooks (`as f64` on u64 timestamps)
- **Dead code** (pub items referenced nowhere): only `forge-cli/src/check.rs:303 checker_for`.
- **Pub items never used outside their crate:**

  | crate | pub items | used only inside |
  |---|---|---|
  | cli | 120 | 52 |
  | hooks | 124 | 52 |
  | render | 131 | 57 |
  | ecosystems | 86 | 39 |
  | detect | 98 | 30 |
  | tools | 72 | 30 |

  These could be `pub(crate)`. That would make the real crate APIs visible.
- **Domain content** (tool/language names in non-test Rust): little outside forge-ecosystems, which is pack code by design. The real exceptions are listed in §3 (forge-cli `tool_configs.rs`) and §2.4/2.5 (Claude Code's own vocabulary, which is legitimately engine knowledge but is stringly typed).

### Crate dependency graph (in-scope edges)

| crate | depends on |
|---|---|
| cli | all 15 crates |
| hooks | capabilities, check, core, detect, engine, guard, home, launcher, packs, render, tools |
| render | core, detect, ecosystems, launcher, packs, tools |
| detect | ecosystems, **engine**, packs |
| ecosystems | core, engine, packs |
| capabilities | core, guard, home, packs, tools |
| engine | core, packs |
| helpers | core, packs |
| tools | core, home, launcher, packs |
| guard | core, detect, packs |
| launcher | home |
| core, home | none |

Layering smells:
- **detect → engine exists for one function.** forge-detect pulls in the LSP daemon crate only for `forge_engine::types::{PackageLayout, package_in}` (`forge-detect/src/deps.rs:77-83`). The package-on-disk lookup (`forge-engine/src/types.rs:46-147`) is not engine code. Move it to forge-detect (or forge-ecosystems) and invert the edge.
- **render owns hook-command text.** forge-render depends on forge-launcher only for `hook_wrapper` (`render/src/hooks.rs:293`). That is acceptable, but it is one of three places that know the hook event names (§2.4).

---

## 2. Cross-crate duplication (the biggest lever)

### 2.1 git invocation: 15 call sites, 4 wrappers, 3 different "repo root" definitions

`Command::new("git")` or an equivalent appears at:
- forge-cli: `test_cmd.rs:104`, `check.rs:84`, `staged.rs:23`, `project/status.rs:109`, `project/apply.rs:344,467`, `mcp.rs:171`
- forge-hooks: `proc.rs:125,168`
- forge-ecosystems: `typescript/types.rs:596`
- forge-render: `precommit.rs:158`
- forge-detect: `lib.rs:35,59`
- forge-helpers: `util.rs:72`

Private wrappers:
- `forge-cli/src/staged.rs:22 git()`
- `forge-hooks/src/proc.rs:111 git()` (with timeout, via `git_exe()`, which resolves the *real* git and skips shims)
- `forge-render/src/precommit.rs:157 git()`
- `forge-helpers::util::ls_files`

Repo root, three definitions:
- `forge-cli/src/check.rs:83` and `forge-cli/src/test_cmd.rs:103` are **byte-identical** `repo_root()` copies.
- `forge_detect::git_toplevel` (`detect/src/lib.rs:57`) is the same thing again.
- `forge-hooks/src/guard.rs:349 git_root()` instead walks ancestors looking for a `.git` entry. This behaves differently under `GIT_DIR`/`GIT_WORK_TREE` and differs from `rev-parse` for nested repos.

`ls-files` exists twice with different flags: `detect::list_repo_files` (`-z --cached --others`, existence-filtered) and `helpers::util::ls_files` (`-co`, line-split, so it breaks on newlines in names).

Only forge-hooks uses `git_exe()`. Every other site runs whatever `git` is first on PATH, so behaviour differs between hook runs and CLI runs.

**Refactor:** one `forge_core::git` module (or forge-home) providing:
- `Git::at(root).run(args, timeout) -> Result<Output>`
- `toplevel(cwd)`
- `ls_files(root, LsFiles{…})` (NUL-separated)
- `exe()` (the hooks' real-git resolution)

Delete the 4 wrappers and both `repo_root` copies.

### 2.2 Atomic writes: 6 hand-rolled tmp+rename schemes, one racy

| site | temp name |
|---|---|
| `forge-hooks/src/state.rs:34 write_atomic` | `.{name}.{pid}.tmp` |
| `forge-cli/src/check.rs:280` | `{file}.tmp.{pid}` |
| `forge-cli/src/mcp.rs:337` | `.{file}.{pid}` |
| `forge-capabilities/src/answers.rs:131` | `{path}.tmp{pid}` |
| `forge-capabilities/src/setup.rs:97` | **fixed `{path}.tmp`, so two concurrent writers clobber each other** |
| `forge-launcher/src/note.rs:99` | `.launcher-{kind}.{pid}.tmp` |

Meanwhile `forge-tools/src/fsutil.rs` already has `temp_sibling`, `TempPath` (auto-cleanup), `replace_dir` and `replace_symlink`, but no `write_atomic`. Also, `forge-cli/src/project/io.rs:35 write_text` writes non-atomically for every file apply writes.

**Refactor:** move `fsutil` to forge-home (forge-launcher can depend on it; forge-tools already does). Add `write_atomic(path, bytes, mode)` there and replace all six sites.

### 2.3 `$HOME` and the Claude config dir: 7 reads, 2 tilde formatters, misplaced resolver

`$HOME` is read at:
- `cli/project/mod.rs:140`
- `hooks/lib.rs:117`
- `ecosystems/docker.rs:80`
- `render/rules.rs:548`
- `render/plan.rs:49,65` (two copies of the same `~/` shortening, in `permission_path` and `display_path`)
- `guard/ctx.rs:81`
- `home/lib.rs:59`

`claude_config_dir` lives in `forge-render/src/lock.rs:41`, which is the lock module. Its environment is read in `cli/project/mod.rs:136` and separately in `hooks/lib.rs:118`.

**Refactor:** forge-home already models these environment variables (`HomeVars`). Add `claude_config_dir()` and `tilde(path)` there, and pass `Home`/`Env` instead of calling `var_os("HOME")`.

### 2.4 Hook event vocabulary in three crates, as strings

- **kebab-case CLI names:** 25 non-test literals across `render/hooks.rs` (writes them into settings.json), `launcher/policy.rs:31,51` and `launcher/hook.rs:27` (parses them), and `hooks/lib.rs:290-304` (dispatches them).
- **Claude Code event names** (`"PreToolUse"`, `"PostToolUse"`, `"SessionStart"`…): 39 literals across `hooks/{agents,events,lib,capabilities}.rs` and `render/hooks.rs`.
- **The "user" variants are separate strings** (`user-pre-tool-use`, `user-permission-request`, `user-agents`, `user-notification`) and are threaded as `user: bool` through 6 hook functions.

A rename in one crate silently breaks another. Only the e2e test would catch it.

**Refactor:** `forge_core::hook::Event` enum with `cli_name()`, `claude_name()` and `FromStr`, plus `Level::{Project, User}` instead of `user: bool`.

### 2.5 Claude Code tool names and input keys, stringly typed

- `"Edit" | "Write" | "MultiEdit" | "NotebookEdit"` is matched in:
  - `hooks/events.rs:359,382`
  - `hooks/guard.rs:240-245,486-506`
  - `hooks/testedit.rs:225-227`
  - `hooks/agents.rs` (`edits()` at `:356`)
- `"file_path"` / `"notebook_path"` lookups: 15 sites (hooks events, testedit, guard, behaviour; capabilities `digest.rs`).
- The same "path the tool names, made absolute against cwd" logic is written twice: `guard.rs:228 file_call` and `events.rs:379 written_paths`.

**Refactor:** `HookInput::file_target(cwd) -> Option<(FileTool, PathBuf)>` with `enum FileTool { Read, Edit, MultiEdit, Write, NotebookEdit, NotebookRead }`. The MCP read/edit mapping (`guard.rs:229-238`) goes into the same function.

### 2.6 Hashing: the same "sha256, hex, first N chars" written 7 times

Sites: `hooks/review.rs:131`, `hooks/events.rs:617`, `hooks/snapshot.rs:39`, `hooks/capabilities.rs:222`, `render/lock.rs:60`, `engine/lib.rs:177`, `capabilities/answers.rs:45`, `home/lib.rs:369`, `tools/http.rs:129,189`.

**Refactor:** `forge_core::hash::{sha256_hex, short_id(bytes, n)}`.

### 2.7 Small helpers duplicated

- `fn now() -> f64` appears three times in forge-hooks (`agents.rs:167`, `review.rs:137`, `behaviour.rs:207`), plus `capabilities/log.rs:25` (u64).
- `cli/project/tool_configs.rs:512 join` duplicates `forge_core::text::join` (`core/text.rs:66`).
- `relative()` exists twice: `cli/tool_configs.rs:521` and `render/precommit.rs:168`.
- Process kill shells out to `Command::new("kill")` in `hooks/proc.rs:75` and `engine/lib.rs:407`.
- Two ureq agents are built with identical TLS config: `capabilities/jev.rs:50` and `tools/http.rs:97`.

### 2.8 Config-file editing: three implementations

1. `forge-helpers/src/edits.rs`: `toml_keys`, `json_key`, `lines`, `yaml_items`, `ini_*`, `insert_members`.
2. `forge-render/src/settings.rs`: a tree-based JSONC editor (`add_entries`, `remove_entries`, `set_value`, `get`). This is the robust one.
3. `forge-cli/src/project/tool_configs.rs`: ad-hoc string surgery.
   - `add_to_array` (`:535`) does `text.find("\"key\"")`, so it takes the *first textual occurrence* of the key, including a nested one or one inside a string.
   - `string_to_list` (`:553`) has the same flaw.
   - `eslint_include` (`:571`) pattern-matches 4 JS export shapes, including `"tseslint.config("`.
   - `ConfigFormat::EslintFlat` handling is spread over `:209,251,280,464`.

**Refactor:** one editing module, forge-helpers `edits` (rename the crate, see §4.8). JSON edits go through the JSONC tree editor that is now in render `settings.rs`. ESLint-specific shape knowledge is tool knowledge: it belongs in pack data (the ESLint adapter's include template) per the "Forge is the engine" rule, not in forge-cli.

### 2.9 INI parsing: two parsers with different semantics

- `forge-helpers/src/util.rs:165 Ini`: lowercases keys like configparser.
- `forge-detect/src/roles.rs:93 parse_ini`: regex-based, case kept, continuation lines joined with a space.

A role read from `setup.cfg` and a `keys` assertion on the same file can see different keys. Keep one: the helpers one, since it matches configparser.

---

## 3. forge-cli: thin frontend or business logic?

**Verdict: not thin. Split it.** It has the highest churn in the workspace (202 commits in 2 months; `apply.rs` alone has 36).

| file | non-test LOC | what it is | belongs in |
|---|---|---|---|
| `project/offers/mod.rs` | 981 | Offer **interpreter**: `when` conditions (`Env::holds` :443, `pins` :466), step building (`step` :670, 89 lines), package resolution (`packages` :821), running installer commands (`command` :898), tool ops, file keep/restore | forge-extensions or forge-render (offers are pack data; evaluating them is engine work) |
| `project/apply.rs` | 836 | Orchestration of everything below. `apply()` (:88, 165 lines) runs a `for _ in 0..3` fixed-point loop that re-computes `context()`/`changes()` after offers. It also writes `.claude/settings.local.json` itself in `plugins_off`/`plugins_back` (:511-620), outside forge-render's `Changes`/lock model, and has its own `walkdir_files` (:285) and `commit_line` (:333) | model in forge-render; CLI keeps only prompts and printing |
| `mcp.rs` | 740 | MCP **proxy supervisor**: threads, restart window, handshake replay (`proxy` :625, 115 lines, depth 7), LSP hub path resolution (`hub_path` :501, depth 8), server install/index/probe (`check` :155, 124 lines) | forge-engine (it already has `hub.rs` with the same restart/try_wait pattern at `hub.rs:349`) |
| `project/tool_configs.rs` | 656 | Config-include **editing engine** (§2.8). `setup_tool` (:224, 116 lines, depth 7, 6 params), `include_in` (:383, 107 lines, depth 7, 6 params), `local_file` (:132, 91 lines, 6 params) | forge-helpers edits + forge-render plan (the plan should carry the edits; CLI just writes) |
| `project/status.rs` | 554 | `status()` (:129) is **298 lines, depth 7**. It builds the model and renders it twice inline: a `json!` branch (:225) and 74 `println!` | forge-render `report` (a `Serialize` `Status` struct with one text renderer) |
| `check.rs` | 467 | Rule **selection** (`select_with` :117, `context_now` :176), a selection cache keyed by hashes (`select_cached` :257), checker construction, engine start | forge-check |
| `test_cmd.rs` | 403 | The pack-examples **test runner** (`run` :202, 127 lines; `install_projects` :333) | forge-check, or a forge-test module |
| `staged.rs` | 230 | Hide unstaged changes via git patch, plus signal holding | ok in CLI (precommit runtime), but should use the shared git module |
| `project/remove.rs` | 241 | `remove()` (:14) is **187 lines, depth 6**. It computes the inverse of apply by hand | forge-render (`Changes::removal(lock)`) |
| `project/mod.rs` | 437 | `Ctx`, `context()` (:180), legacy migration wiring (:224-257) | keep `Ctx`; drop migration |
| frontend proper | ~1.4k | `lib.rs` (clap), `hook.rs` (`Checker` adapter, fine), `use_cmd.rs`, `provisioning.rs`, `io.rs`, `decisions.rs`, `engine_setup.rs`, `precommit.rs`, `capabilities.rs` | stay |

Other forge-cli smells:
- **Legacy migration** (forge 0.5 / TypeScript Forge): `apply.rs:39-40,99,118-140,184,206,322,662-663`, `status.rs:194`, `project/mod.rs:23,127,224-257`. See §4.4 for the render side.
- **`hook.rs:39 record_timings`** writes non-atomically.
- **14 `items_after_statements`**, for example nested `fn walk` at `apply.rs:775,791`.
- **Unwraps** (13, idiomatic): `expect("piped")` at `mcp.rs:190,192,591,592`; `status.rs:406 pre.expect("project")` is a logic assumption that could be a `let … else`.

**Top refactorings:**
1. Move the offers interpreter out (`offers/mod.rs`).
2. Move the MCP proxy into forge-engine.
3. Move selection and caching into forge-check.
4. Give forge-render a `Status` model and a `removal()` change set.
5. Make `plugins_off`/`plugins_back` part of `Changes`.
6. Delete the migration code.

Target: forge-cli under 2k LOC of clap, prompts and printing.

---

## 4. Per-crate

### 4.1 forge-hooks: reshape

**Module map (LOC):**
- `events.rs` 1120 (no inline tests). Handlers and their lengths:
  - `session_start` :54, 112 lines
  - `prompt` :242
  - `post_tool_use` :438, 98 lines
  - `post_tool_batch` :538
  - `typecheck` :729, 119 lines
  - `stop_check` :968, 102 lines
  - `new_pack_context` :582
  - `relock` :857
- `rules.rs` 591: `rebuild` :354, 135 lines
- `agents.rs` 576: the review agent's lifecycle
- `guard.rs` 563: `pre_tool_use` :19, `bash` :140 (84 lines, 7 params), `mcp_call` :103 (8 params, 3 bools), `names_internal` :449 (90 lines, depth 6)
- `snapshot.rs` 531
- `behaviour.rs` 434: `check` :223, 107 lines, 6 params
- `outside.rs` 409
- `review.rs` 381: `review_ask`, `log_verdict` and `review_prompt` each take 6 params
- `capabilities.rs` 336: `give_for` :116, 95 lines
- smaller: `lib.rs` 327, `testedit.rs` 254 (`decide` :105, 8 params), `proc.rs` 223 (`run` :19, 90 lines, depth 7)

**Churn:** `events.rs` 34 commits, `guard.rs` 18, `lib.rs` 17, `rules.rs` 16 (plus `tests/spec_hooks.rs` 58).

**Are handlers separated from decision logic? Partially.**

Good:
- `Runtime` (`lib.rs:135`) injects the checker (`Checker` trait with `NoChecker`, `checker.rs:67-118`), the capability engine and the environment.
- The Bash guard decision is a pure library (`forge_guard::GuardSet::evaluate`).
- Behaviour counting is pure and unit-tested (`behaviour.rs:61 count`, `:142 classify`).

Not good:
- `events.rs` handlers interleave input decoding, filesystem/state I/O, snapshot metadata, decisions, `catch_unwind` around the checker, and output JSON assembly. In `post_tool_use` (:438-535) these are all inline. There are 39 `fs::` calls in events/guard/review/agents.
- Output JSON is hand-built at 10 sites (`"hookSpecificOutput"` in `events.rs` ×5, `agents.rs` ×2, `lib.rs` ×2, `review.rs` ×1). Only `pre_decision` and `stop_continue` (`lib.rs:312-327`) are typed helpers.
- `user: bool` runs through 6 functions. `mcp_call(…, user, mine, snapshot)` and `bash(…, user, snapshot, …)` need `#[allow(too_many_arguments)]` (`guard.rs:102,139`).
- Config strings are matched in several places: `Some("always")`/`Some("never")` (`review.rs:56`, `events.rs:688`), `Some("blocks")`/`Some("runs")` (`events.rs:697`). These should be enums deserialized once.
- 65 string-literal matches in non-test code, the most of any crate (§2.4, §2.5).

**Refactorings:**
1. Typed output builders: `Output::context(Event, text)`, `Output::deny(reason)`, `Output::permission(Decision)`.
2. A per-call `Call { rt, input, cwd, project, who, level }` struct. This removes the bool parameters and both `#[allow]`s.
3. Split `events.rs` into `session.rs`, `post_edit.rs`, `typecheck.rs` and `stop.rs`. In each, a `decide(…) -> Decision` function takes plain data, and a thin `handle()` does I/O and output.
4. The `FileTool` and `Event` enums (§2.4, §2.5).
5. One `now()` function.
6. Leave `proc.rs`'s own `run` with timeout as is, but use `Child::kill` rather than spawning `kill`.

### 4.2 forge-render: reshape

**Module map:**
- `precommit.rs` 838: shell parsing via regexes at :577-612
- `changes.rs` 668: `compute` :331, **224 lines, depth 7**
- `rules.rs` 562: `plan_rule` :248, **272 lines, depth 8, 7 params**; `select` :115, 102 lines, 7 params
- `settings.rs` 490
- `report.rs` 439: `rule_enforcement` :198, 103 lines
- `lock.rs` 416
- `plan.rs` 408: `plan` :235, 174 lines
- `hooks.rs` 375

**Churn:** `rules.rs` 17, `plan.rs` 17, `hooks.rs` 15, `report.rs` 12.

**Findings:**
- **Legacy migration** (no-backward-compat violation):
  - `changes.rs:1-4` (module doc), `:158-260` (`Migration`, `old_owned`, `detect_migration`), `:335,548` (the `migration` parameter of `compute`)
  - `lock.rs:304-336` (`OldLock`, `old_owned_hash`, `OLD_PROJECT_LOCK`/`OLD_USER_LOCK`)
  - `precommit.rs:829` (test)

  Together that is about 150 LOC in render and about 40 in cli. Delete it.
- `plan_rule` is the single worst function in scope: 272 lines, depth 8, 7 params (`rule, empty_roles, site, level, settings, out, warnings`). Split it by target kind (keys, files, guard, behaviour) with a `RulePlanner { site, level, settings, out, warnings }` struct.
- `changes::compute`: split into phases (`files`, `settings`, `blocks`, `lock`), each returning its part of `Changes`.
- `claude_config_dir` sits in `lock.rs:41` and `~/` display is duplicated at `plan.rs:49,65`. Move both to forge-home (§2.3).
- `rules.rs:417` contains `e.starts_with("guard")`, a stringly enforcement kind. Use the enum.
- Doesn't own enough: forge-cli writes settings outside `Changes` (plugins) and recomputes removal by hand. render should expose `Changes::removal` and a `Status` model (§3).

### 4.3 forge-ecosystems: keep (minor reshape)

**Module map:**
- `typescript/types.rs` 1210: `check` :787, 113 lines; `declared` :933, 85 lines, 7 params; `check_change` :1058; `inlay_hints` :323, depth 8
- `python/types.rs` 823: `check` :407, 114 lines, with the `#[allow(type_complexity)]`; `declared` :523
- `typescript/tsscan.rs` 672
- `docker.rs` 418
- `python/untyped.rs` 364
- `python/environment.rs` 135: `python_paths` :42, **94 lines, depth 9**, the deepest in scope

**Churn:** low (13 commits).

Language names in this crate are by design: it is the registry of pack code (`forge_packs::for_each_form` etc.), so this is not a violation of "Forge is the engine".

**Refactorings:**
1. Python and TypeScript `check`/`declared` share the same skeleton (dedupe ranges into `slot`, ask the server, map back). Extract the range/slot bookkeeping into a shared helper. Have Python use an `Item` alias like TypeScript does, which drops the `#[allow]`.
2. Flatten `python_paths` (early returns, one helper per source).
3. Move `forge_engine::types::{PackageLayout, find_package, package_in}` here or into forge-detect (§1).

### 4.4 forge-guard: keep

**Module map:**
- `parse.rs` 1281: `emit` :775, **251 lines, depth 8**, which pedantic clippy flags at 242 code lines; `build` :136, 9 params with an `#[allow]`; `word_parts` :679
- `lex.rs` 291: `run` :83, 176 lines, depth 7
- `rule.rs` 400
- `checks/ephemeral.rs` 377
- `checks/package.rs` 375: `bypass_at` :236, 6 params

**Churn:** low (21; `checks/package.rs` 9).

Only 2 unwraps. The tree-sitter node-kind matches are inherent to a parser, not hacks. The crate is well bounded: library API `GuardSet::evaluate`, corpus tests.

**Refactorings:**
1. Turn the 9 parameters of `parse.rs:136 build` into a struct.
2. Split `emit` into one method per node kind; the dispatch at :334-338 already exists.
3. `lex::run` could become a state-machine `match` per state.

These are optional. The crate is not a priority.

### 4.5 forge-detect: keep (drop a dependency, merge the INI parser)

**Module map:**
- `roles.rs` 1053 (954 non-test): `read_value` :341, 92 lines, depth 6; `expand` :742, 6 params; `apply_values` :509, 6 params; `parse_ini` :93
- `facts.rs` 804: `read_dir_facts` :234, 7 params; `workspace_places` :401, depth 6
- `signals.rs` 717
- `place.rs` 376
- `deps.rs` 244
- `tools.rs` 209
- `activate.rs` 192: `active_packs` :67, 126 lines (clippy: 145/100)

**Churn:** `tools.rs` 15 on 209 lines. The commit messages show it absorbing each new tool family ("Readers: hadolint, zizmor, …", "JS package managers get uv's treatment", "Forge's pinned npm tools need no bun"). No hardcoded names remain in it, so the data move worked.

**Refactorings:**
1. Remove the forge-engine dependency (`deps.rs:77-83`).
2. Replace `roles.rs:93 parse_ini` with the helpers `Ini` (§2.9).
3. Split `active_packs` into "candidates", "when evaluation" and "reasons".
4. `list_repo_files`/`git_toplevel` (`lib.rs:33-67`) become the shared git module (§2.1).

### 4.6 forge-engine: keep

**Module map:**
- `hub.rs` 859: `serve` :140, depth 6; `on_client` :384; `did_open` :458, depth 7
- `lib.rs` 546: `kill` via `Command` at :407
- `daemon.rs` 526: `serve` :49, 101 lines; `handle` :418, 95 lines, depth 7
- `types.rs` 377
- `rpc.rs` 283
- `spec.rs` 251
- `text.rs` 222

**Churn:** low (19).

The 22 non-test `expect`s are mutex locks and piped stdio, which is acceptable. A `lock()` helper that recovers from poisoning would remove most of them.

**Refactorings:**
1. Move the package layout lookup out (`types.rs:46-147`).
2. Accept forge-cli's MCP proxy (§3). Its restart and handshake-replay logic belongs next to `hub.rs`'s restart logic.
3. `daemon.rs:418 handle` should be split into one function per request variant.

### 4.7 forge-helpers: reshape and rename

What it is: "config-file readers and key assertions (`keys`), config edits (`edits`), small readers (`util`)". The crate doc still narrates history ("The helpers that used to live here…", `lib.rs:7`), and the name says nothing about the contents.

**Module map:**
- `keys/mod.rs` **1398 production lines**, the largest single production file in scope. `entries` :603, 108 lines, depth 7; `fails` :436, 6 params; `switched` :840, 6 params; `set_names` :1173.
- `keys/tests.rs` 567
- `edits.rs` 437
- `util.rs` 397, including `Ini`

**Refactorings:**
1. Rename the crate to `forge-config`. It should own reading, parsing (including the single INI parser) and editing of config files, absorbing `render/settings.rs`'s JSONC editor and `cli/tool_configs.rs`'s editing (§2.8).
2. Split `keys/mod.rs` into `load.rs`, `compare.rs` (`compare`/`require`/`fails`), `entries.rs`, and `versions.rs` (`lowest`/`version_ge`/`at_least`/`version_at_least`).
3. Fix the float casts on durations (5 clippy `cast_precision_loss` warnings).

### 4.8 forge-capabilities: keep

**Module map:**
- `jev.rs` 408
- `digest.rs` 387: `previous_turn` :185, depth 8
- `duplicates.rs` 314: `check` :102, 87 lines, depth 7
- `render.rs` 222
- `examples.rs` 113: `run` :17, depth 8

**Churn:** low.

**Refactorings:**
1. `setup.rs:97` uses a fixed `.tmp` name (a race, §2.2).
2. `answers.rs:131` has its own atomic write.
3. `jev.rs:50` duplicates the TLS agent setup in `tools/http.rs` (§2.7).
4. Flatten `digest.rs:185 previous_turn`: it walks JSONL transcript events with nested matches on `"user"`, `"assistant"`, `"text"` and `"tool_use"` (:203-220). Serde-tag an enum instead.

### 4.9 forge-tools: keep

Module map: `provision.rs` 611 (`install_package` :326, 6 params; `vars` :121, 6 params), `forge_release.rs` 276, `http.rs` 200, `catalog.rs` 151, `fsutil.rs` 136, `platform.rs` 121, `archive.rs` 111.

Clean, data-driven ("Nothing here knows a tool"). The `fsutil` primitives should move to forge-home so the other crates stop reimplementing them (§2.2).

### 4.10 forge-launcher: keep

Module map: `lock.rs` 478 (a hand-rolled scanner of the top-level TOML table), `lib.rs` 369, `note.rs` 158, `policy.rs` 98.

The scanner is justified: it runs before every hook, avoids a TOML dependency, and is checked by a differential test against the `toml` crate (`tests/lock_differential.rs`). Event names are parsed as strings (`policy.rs:31,51`); use the shared enum (§2.4). Low churn (3).

### 4.11 forge-core: keep, and grow it a little

Clean: 0 hacks, 2 unwraps. It is the natural no-dependency home for:
- `hook::Event` and `FileTool` (§2.4, §2.5)
- the `hash` helpers (§2.6)
- possibly `git` (§2.1)

### 4.12 forge-home: keep, and grow it

Clean. It should own:
- `claude_config_dir`
- `tilde()`
- all `$HOME` reads
- `fsutil` with `write_atomic` (§2.2, §2.3)

---

## 5. Distribution glue (python/, npm/, install.sh)

- `python/pyproject.toml` (28 lines): a maturin bin wheel. Clean.
- `npm/claude-forge/bin/claude-forge.js` (34) and `npm/stage.mjs` (62): a platform-package shim. Clean.
- `install.sh` (102): sha256-checked download, curl/wget fallback, version validation. Clean.

Minor: the supported-platform matrix (darwin/linux × arm64/x64, musl on Linux) is spelled out in four places: `npm/claude-forge/bin/claude-forge.js:8-13`, `npm/stage.mjs`, `install.sh:30-40` and `crates/forge-tools/src/platform.rs`. Adding a target means editing all four. Consider generating the npm table from one list in the release workflow. Churn: 1 commit.

---

## 6. Prioritized refactoring list

| # | what | where | why | size |
|---|---|---|---|---|
| 1 | Delete the forge 0.5 / TypeScript-Forge migration | `render/changes.rs:158-260,335,548`; `render/lock.rs:304-336`; `cli/project/apply.rs` (11 sites); `cli/project/mod.rs:224-257`; `cli/project/status.rs:194` | violates no-backward-compat; adds a parameter and branches to `compute` and `apply` | S |
| 2 | Shared infrastructure: `forge_core::{hook::Event, FileTool, hash}`, `forge_home::{fs::write_atomic, claude_config_dir, tilde}`, one git module | §2.1–2.7 | removes about 40 duplicated sites; fixes the `setup.rs:97` race and the repo-root inconsistency | M |
| 3 | Move business logic out of forge-cli: offers interpreter, MCP proxy to engine, selection/cache to check, `Status` and removal models to render, plugins into `Changes` | §3 | the CLI is the churn hotspot (202 commits) because it is where logic accretes | L |
| 4 | Merge config editing into one crate (rename forge-helpers to forge-config); drop the string-surgery JSON edits and the duplicate INI parser; move ESLint shape knowledge to pack data | `cli/tool_configs.rs:535-660`, `render/settings.rs`, `helpers/edits.rs`, `detect/roles.rs:93` | correctness (first textual match of a key) and the "Forge is the engine" rule | M |
| 5 | forge-hooks: typed `Output` builders, a `Call` context with a level enum, `events.rs` split into decide-and-handle per event | `hooks/events.rs`, `guard.rs:102-150`, `review.rs`, `agents.rs` | separates decisions from I/O; removes 2 `#[allow]`s and the bool parameters | M |
| 6 | Split the monster functions: `render/rules.rs:248 plan_rule` (272 lines), `cli/status.rs:129 status` (298), `parse.rs:775 emit` (251), `changes.rs:331 compute` (224), `remove.rs:14 remove` (187), `apply.rs:88 apply` (165) | listed | top complexity combined with high churn (rules.rs 17, apply.rs 36) | M |
| 7 | Remove the detect → engine dependency (move package-layout lookup) | `engine/types.rs:46-147`, `detect/deps.rs:77` | layering | S |
| 8 | Make internal-only items `pub(crate)` (cli 52, hooks 52, render 57, ecosystems 39, detect 30, tools 30); delete `cli/check.rs:303 checker_for` | – | makes the real crate APIs visible | S |
