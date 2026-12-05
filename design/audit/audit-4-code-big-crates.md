# Audit 4: code quality in the three biggest crates

Scope: `crates/forge-check` (17,282 LOC in src), `crates/forge-packs` (16,604 + 870 in build.rs), `crates/forge-extensions` (9,315).
I did not edit anything in the repo. Clippy ran with `CARGO_TARGET_DIR=<repo>/target`.
The repo's first commit is dated 2026-10-20, so every commit is inside the last two months: "churn" below covers the whole life of each file.

## 0. Method and headline numbers

| | forge-check | forge-packs | forge-extensions |
|---|---|---|---|
| src LOC (inline tests included) | 17,282 | 16,604 (+870 build.rs) | 9,315 |
| src LOC before the first `#[cfg(test)]` | ~15,050 | ~15,580 | ~8,150 |
| files | 35 | 35 | ~60 |
| commits touching the crate | 151 | 122 | 26 |
| functions > 80 lines (awk heuristic) | 25+ | 10 | 12 |
| `#[allow]` | 7 × `too_many_arguments` | 0 in src (1 `dead_code` in build.rs) | 1 × `too_many_arguments` |
| TODO/FIXME/HACK | 0 | 0 | 0 |
| `.unwrap()` outside tests | 0 | 0 | 0 |
| `.expect()` outside tests | 20 (mostly regex literals) | 31 | 16 |
| `.clone()` outside tests | 260 | 114 | 99 |
| `Result<_, String>` signatures | 34 | 68 | 13 |
| pub structs / pub fields | 48 / 159 | 243 / 1,201 | 40 / 149 |
| clippy pedantic warnings in the crate itself | 347 | 386 | 260 |

Default clippy is clean. Most pedantic warnings are cosmetic: about 45% are `must_use` and 15% are missing `# Errors` docs. The pedantic lints that point at real problems:
- `too_many_lines`: 14 hits in forge-check, 9 in forge-packs, 6 in forge-extensions.
- `struct_excessive_bools`: 7 hits in forge-packs (adapter.rs:970, adapter.rs:1024, model.rs:1805, cli.rs:174, keys/mod.rs:305, reader.rs:425, reader.rs:459).
- `format_push_string`: 19 / 24 / 5.
- `redundant_closure`: 28 / 13 / 21.
- `case_sensitive_file_extension_comparisons`: 16 in forge-extensions.
- `cast_possible_truncation` (usize→u32): 9 in forge-check.

Note: `cargo clippy -p X` also prints warnings for workspace path dependencies. The raw `uniq -c` the brief asked for therefore mixes crates: forge-extensions' raw total is ~1,550 lines, but only 260 of them are its own. The counts above are attributed to each crate by its `-->` paths.

How to read the overall picture: there are no panics on user data, no TODO markers and no lint suppressions to speak of. The mess is structural, not hygienic:
1. A few god files and functions grow by accretion. checker.rs: +3,261 / −788 lines over 43 commits. model.rs: +2,077 / −160 over 44.
2. The same infrastructure exists 3 to 12 times: running a subprocess, listing repository files, globs, regex caches, "both outputs" helpers, vocabulary macros.
3. Policy flags and magic numbers are threaded by hand through long parameter lists.
4. Components talk through implicit side channels: global per-root caches, env vars, marker files, `forge:` stdout lines.

---

## 1. forge-check

### 1.1 Module map (LOC)

```
2473 checker.rs        <- god file (43 commits, +3261/-788)
1542 readers.rs        (+1668/-126)
1186 probe.rs
1012 builtins/files.rs
 928 diagnostics.rs
 873 change.rs
 816 adapters.rs       (29 commits)
 700 grep.rs
 504 tools.rs (22 commits)   504 builtins/machinery.rs (16)
 487 examples.rs  451 engine.rs  425 scope.rs  406 builtins/lock.rs  403 builtins/related.rs
 386 builtins/mod.rs (20 commits)  332 base_tree.rs  322 builtins/keys.rs  309 shell.rs (25 commits)
 ... 15 smaller files (53–305)
```
`lib.rs` makes all 23 modules `pub`. The crate has no internal/public boundary.

### 1.2 Largest functions (lines, max brace depth)

| fn | file:line | lines | depth |
|---|---|---|---|
| `audit_target` | probe.rs:616 | 252 | 5 |
| `check_ran` | checker.rs:1444 | 197 | 5 |
| `read` | readers.rs:172 | 174 | 4 |
| `edit_steps` | checker.rs:702 | 170 | 4 |
| `audit_text` | output.rs:40 | 168 | 7 |
| `pair` | builtins/files.rs:380 | 143 | 6 |
| `related` | builtins/files.rs:709 | 142 | 7 |
| `config` | engine.rs:206 | 138 | 6 |
| `excerpt` | diagnostics.rs:518 | 126 | 5 |
| `changed_lines` | builtins/lock.rs:181 | 117 | 5 |
| `run` | shell.rs:117 | 116 | 6 |
| `step_counts` | checker.rs:899 | 115 | 5 |
| `exec` | checker.rs:1892 | 112 | 6 |
| `build` | change.rs:357 | 111 | 6 (8 params) |
| `step_forbid` | checker.rs:1020 | 107 | 5 |
| `effective_on` | probe.rs:873 | 105 | 6 (8 params) |
| `base_compare` | checker.rs:1648 | 95 | 8 (7 params) |
| `ere_to_regex` | grep.rs:16 | 90 | 8 |

Functions with long parameter lists (each has `#[allow(clippy::too_many_arguments)]`):
- change.rs:357 `build`: 8 parameters, including `Option<String>`, `Option<PathBuf>`, `Option<Vec<String>>` and `bool`.
- probe.rs:545 `run_many` and probe.rs:578 `run_example`: 8 parameters each, almost identical lists.
- probe.rs:872 `effective_on`: 8 parameters.
- engine.rs:366 `start`: 8 parameters, including `download: bool` and `session: Option<&str>`.
- checker.rs:1647 `base_compare` and checker.rs:1803 `typecheck_compare`: both thread the same `(cmd, files, uses_files, out)` group.

### 1.3 Smells, with evidence

**God struct and function: `Checker` / checker.rs.**
- One file holds the run lifecycle, stage ordering, the count/forbid steps, accept filtering, fix commands, exec, base and typecheck comparison, env building, the format cache and notes-file plumbing: 90+ fns.
- `check_ran` (1444–1640) mixes seven concerns: when_changed gating, tool presence, fact gating, command selection, write locks that keep and restore files, exit-code mapping, missing-dependency splitting for typecheck, and attribution dispatch.
- `Stage::Typecheck` is special-cased inline (1555, 1610) instead of through a per-stage policy.

**Flag soup in `Options`** (checker.rs:122–181).
- `phase: Phase` + `staged: bool` + `audit: bool` encode four modes: stop, audit, commit, post_edit. The constructors at 138–181 show these are the only legal combinations. `audit` and `staged` mean nothing for `PostEdit`.
- The run's real mode is then split again between `ChangeSet.mode` (`Mode::All | Changed | Since | Turn`) and `Options`. Code re-derives behaviour from the two together: `keep = matches!(mode, Mode::Changed | Mode::Since(_))` at 1494, `all = change.mode == Mode::All` at 1446, `run.opts.phase == Phase::PostEdit` at 1659.

**Magic numbers.**
- Finding caps 15 and 25 are spread through checker.rs: 1588, 1627, 1641–1646, base_compare's `n` argument and more, 11 sites in all.
- Budgets 300 / 1800 / 45 s at 142, 153 and 177.
- The cooldown `259_200` is in shell.rs:27 and again as a literal in forge-extensions/src/lib.rs:131.

**Hidden global state / service locator.**
- `Adapters::of(root)` is called from 22 places across forge-check: checker.rs:1559, 1907, 2169; tools.rs ×5; probe.rs ×5; readers.rs ×2; builtins ×3; engine.rs:221; diagnostics.rs:144; adapters.rs ×2.
- `Checker::formats()` (checker.rs:342) is called 19 times. Each call goes through `Formats::of`'s global `Mutex<HashMap<PathBuf, Arc<Formats>>>` (diagnostics.rs:139).
- These process-wide caches are never invalidated. In a long-lived process (MCP server, engine daemon) an edited `.forge/adapters/*.yaml` is never seen again.
- Every lookup takes a mutex in hot loops. `Checker` already has fields for roles, tools and facts, so adapters and formats belong there too.

**Side-channel protocols between the checker and builtins.**
- 11 `FORGE_*` env vars (builtins/mod.rs:44–66).
- Marker files in the run dir: `notes_name`, `advised_name`, `attributed_name` (checker.rs:2359–2370). For example `run.files.path(&attributed_name(c.id())).exists()` at checker.rs:1580 is a boolean passed by file existence.
- Two note channels coexist: the notes file, and stdout lines starting with `forge:`. The second is parsed at checker.rs:1982–1993 and again at builtins/machinery.rs:263. The comments call it "the old protocol", but packs still emit it: packs/python/django/rules/makemigrations.yaml:11, packs/python/library/rules/py-typed.yaml:10, packs/typescript/vue/rules/typecheck.yaml:9, packs/typescript/prisma/rules/migration-present.yaml:12. That contradicts the owner's "no backward compat" rule: either it is a supported protocol or it should go.

**Four builtin interfaces.**
- `RawFn` (builtins/mod.rs:146), `Builtin` (forge-core), `CheckBuiltin`, and forge-extensions' `RunFn`.
- The registry has `register_raw`, `register` and `register_check` (mod.rs:179–192).

**Duplicated infrastructure inside the crate.**
- Running a subprocess is implemented 6 ways, each with its own NO_COLOR / stdin / capture choices and its own output struct (`Output` with `both()`/`why()` at readers.rs:584):
  - shell.rs:117 `run` (process group, timeout)
  - readers.rs:817 `exec`
  - probe.rs:413 `run` (stdin thread)
  - builtins/domain.rs:169
  - adapters.rs (3 × `Command::new`)
  - builtins/machinery.rs (×2)
- `git ls-files` is invoked in 10 places: change.rs:240, 258, 306; adapters.rs:79 (its own `has_file`); readers.rs:1481 (its own `repo_files`); base_tree.rs:95, 151; builtins/related.rs:305; keys.rs:60; files.rs:108; machinery.rs:310; context.rs:183. Some go through `change::Git::run`, others build `Command::new(git_exe())` by hand (builtins/repo.rs:15, readers.rs:1489, adapters.rs:74).
- "the check's in-scope files" (`existing.iter().filter(|f| c.scope.matches(f)).cloned().collect()`) is repeated 7 times in checker.rs (711, 747, 800, 950, 1045, 1465, 2396). `missing_tool(c)` gating appears 5 times.
- Regexes:
  - a `re!` lazy-regex macro is defined in diagnostics.rs:20;
  - scope.rs:63 has its own regex cache;
  - readers.rs:1196 `patterns()` recompiles the reader's patterns on every call (called from 1152 and 1295, i.e. on every tool run);
  - probe.rs:316 and examples.rs:113 build regexes inside closures on every call.

**Stringly typed.**
- Rule IDs are compared as literals: `m.rule == "forge-test-support"`, `"forge-test-scope"`, `"forge-test"` at builtins/tests.rs:82–91.
- The `forge_do` / `{files}` literal parse is at checker.rs:1363.
- Builtins pass `&[String]` argv and parse it ad hoc (readers.rs:198 `position(|a| a == "--")`).
- Otherwise forge-check is mostly free of tool-name hacks. The only tool names in non-test code are in comments, consistent with "Forge is the engine".

**Clones.**
- checker.rs alone has 42 non-test `.clone()` calls, for example `checks_where` (377–400): `a.dirs.clone()` twice, `run_dirs.clone().or(a.dirs.clone())`, and `Cow::Owned(c.clone())` for synthesized targets.
- `run.change.existing.clone()` at 706.

**Comments.** Intent-style prose is mostly good. There are 354 `§n.n` spec references across the three crates. They are useful, but they couple the code to SPECS.md numbering. "the old protocol" (checker.rs:1982, machinery.rs:263) narrates history and is false.

**Dead or over-exposed.**
- `checker::tool_targets` (checker.rs:58) has no caller anywhere.
- 31 `pub` items are used only in their own file and should be `pub(crate)` or private. Examples: `grep::GrepPattern`, `grep::RecordSyntax`, `change::{overlaps, read_dirty, staged_paths, status_paths, hash_now, tree_blobs, cat_files}`, `adapters::{first_version, DoOutcome}`, `checker::{FORMATTER_CONFIGS, invalidate_format_cache}`, `engine::{EngineOracle, engine_match, TYPE_ENVIRONMENT}`, `astgrep::{rule_config_value, scan_source}`.

### 1.4 Churn × complexity

| file | commits | +/− | size | verdict |
|---|---|---|---|---|
| checker.rs | 43 | +3261/−788 | 2473 | hottest and largest: accretion |
| adapters.rs | 29 | +1411/−595 | 816 | high rework |
| shell.rs | 25 | +451/−142 | 309 | high churn, small |
| tools.rs | 22 | +879/−375 | 504 | high rework |
| builtins/mod.rs | 20 | +582/−196 | 386 | interface churn |
| probe.rs | 17 | +1466/−280 | 1186 | additive growth |
| readers.rs | 6 | +1668/−126 | 1542 | written in large drops, barely refactored |

Commit subjects show fix rounds landing directly in these files: "E2E round 3/4", "Audit round 2", "bench-fixes". There are 27 such commits on forge-check, each adding a branch inside `check_ran`, `exec` or `failure_findings`. Examples: a launcher's `error: "playwright" exited` line at checker.rs:1755, and Biome notices.

### 1.5 Verdict: forge-check

Functionally rich and defensively written: no unwraps, intent comments. But checker.rs is a 2.5k-line god object, and every new behaviour lands as another branch in `check_ran`, `exec` or `edit_steps`. Process, git and regex infrastructure is re-implemented per module. The configuration of a run is spread over flags, globals, env vars and marker files. This is the crate the owner is describing.

### 1.6 Top 10 refactorings: forge-check

1. **Split checker.rs (2473 lines)** into a `checker/` module:
   - `mod.rs`: `Checker`, `check_change`, status;
   - `steps.rs`: `stop_steps`, `edit_steps`, `step_counts`, `step_forbid`, `run_stage`;
   - `run_check.rs`: `check_ran`, `exec`, `env_for`;
   - `compare.rs`: `base_compare`, `typecheck_compare`, `failure_findings`;
   - `format.rs`: `format_files`, `format_copy`, `format_added_lines`, the format cache at 2108–2330;
   - `accept.rs`.

   Why: 43 commits in one file, five of its functions are over 100 lines, and the file has no seams.
2. **Replace `Options { phase, staged, audit }` with `enum RunKind { PostEdit, Stop, Commit, Audit }`** (checker.rs:122). Hang methods on it (`budget()`, `cap(n)`, `keeps_files()`, `runs_every_step()`) and derive the `Mode::Changed | Since` "keep" rule (1494) from it. Why: it removes illegal combinations and the scattered `matches!` re-derivations.
3. **Make the caps and budgets named policy.** For example `const FINDINGS_CAP: usize = 15; const TEST_FINDINGS_CAP: usize = 25;` or a `Caps` struct on `RunKind` (checker.rs:1588–1646, 142–177). Reuse `shell::COOLDOWN_SECONDS` in forge-extensions/src/lib.rs:131.
4. **Introduce a `CommandPlan { cmd, files, uses_files, whole }` value** built once in `check_ran` (1487–1495) and passed to `exec`, `base_compare` (1648) and `typecheck_compare` (1804). Why: it removes three `too_many_arguments` allows and makes the post-exit flow a match on `(Exit, Attribution, Stage)`.
5. **Inject adapters and formats.** Add `adapters: Arc<Adapters>` and `formats: Arc<Formats>` fields to `Checker` (and to `ReadEnv`/`Invocation`), and delete the 22 `Adapters::of(root)` calls and the `Formats::of` global (diagnostics.rs:139). Why: hidden state with no invalidation, mutex traffic, and code that is hard to test.
6. **One process runner.** A `proc::Cmd` builder (NO_COLOR, stdin null or piped, env, cwd, timeout or process group) returning one `Output { status, stdout, stderr }` with `both()`/`why()`. It replaces shell.rs:117, readers.rs:817/584, probe.rs:413, builtins/domain.rs:169 and adapters.rs, and forge-extensions' cx.rs:193 (whose `Out::both` is a verbatim copy of `readers::Output::both`).
7. **One `RepoFiles` service** on `change::Git`: `tracked()`, `tracked_and_untracked()`, `matching(pathspecs)`, cached per run. It replaces the 10 `ls-files` call sites and the ad hoc `Command::new(git_exe())` in builtins/repo.rs:15, readers.rs:1489 and adapters.rs:74.
8. **Make the checker↔builtin channel explicit.**
   - Pick one note channel and delete the other: the `forge:` stdout parse at checker.rs:1982 and machinery.rs:263, or the notes file. Fix the four pack rules that print `forge:`.
   - Replace marker-file existence (`attributed_name`, `advised_name` at checker.rs:1580, 2363–2370) with a single structured result file (JSON) per check.
9. **Unify the builtin interfaces** (`RawFn`, `Builtin`, `CheckBuiltin`, extensions' `RunFn`) into one trait taking `&Invocation`/`CheckCtx`, with one `Registry::register` (builtins/mod.rs:146–245).
10. **Visibility and dead code.**
    - Make the 31 file-local `pub` items `pub(crate)` or private, and delete `checker::tool_targets` (58).
    - Turn `lib.rs`'s 23 `pub mod`s into a small façade: `Checker`, `Options`, `Outcome`, `builtins` API, `readers` API.
    - Cache `readers::Run::patterns()` (readers.rs:1196) once per reader.

### 1.7 Target structure

```
forge-check/src/
  lib.rs            façade: Checker, RunKind, Outcome, ChangeSet, builtins::{Builtin, Registry}
  run/              (was checker.rs) kind.rs, steps.rs, check.rs, compare.rs, format.rs, accept.rs
  change/           change.rs + base_tree.rs + RepoFiles
  proc.rs           one Cmd/Output runner (shell.rs's process-group runner on top)
  tooling/          adapters.rs, tools.rs, tool_settings.rs, environment.rs, probe.rs (audit)
  findings/         diagnostics.rs, missing.rs, output.rs, readers.rs (split: prepare/exec/parse)
  targets/          grep.rs, astgrep.rs, jsonread.rs, scope.rs, select.rs, examples.rs
  builtins/         one trait, registry, files/lock/related/keys/... unchanged
  engine.rs, facts.rs, scratch.rs
```
`Checker` owns `Arc<Adapters>`, `Arc<Formats>`, `RepoFiles` and `RunKind`. Nothing reads process globals.

---

## 2. forge-packs

### 2.1 Module map (LOC)

```
1918 model.rs   (44 commits, +2077/-160)  243 pub structs crate-wide, 1201 pub fields
1419 adapter.rs (24, +1640/-221)
1080 ecosystem.rs   879 mcp.rs   814 lib.rs (38 commits)   798 files.rs   791 reader.rs
 745 validate.rs (26)   718 lint.rs   684 cli.rs   652 keys/mod.rs   648 loader.rs
 557 offer.rs   454 yaml.rs   362 keys/path.rs   327 provision.rs   320 language.rs
 315 diagnostics.rs  309 types_engine.rs  305 jsonc.rs  294 table.rs  272 moments.rs ...
 870 build.rs
```
30 `pub mod`s. The crate is "every pack data format": schema types, loader, validation, linting, plus MCP, CLI grammars, provisioning, permission-rule matching, offers, settings, the types engine, a strict YAML parser, a JSONC parser, globs and tables.

### 2.2 Largest functions

| fn | file:line | lines | depth |
|---|---|---|---|
| `Ecosystems::check` | ecosystem.rs:702 | 225 | 5 |
| `Reader::check` | reader.rs:578 | 181 | 3 |
| `walk` | loader.rs:395 | 176 | 3 |
| `validate_rule` | validate.rs:497 | 135 | 7 |
| `Adapter::check` | adapter.rs:789 | 133 | 5 |
| `check_fields` | validate.rs:300 | 126 | 5 |
| `parse_strict` | yaml.rs:59 | 119 | 6 |
| `validate_role` | validate.rs:635 | 91 | 4 |
| `Provision::check` | provision.rs:151 | 87 | 5 |
| `load_local_tree` | lib.rs:187 | 82 | 4 |

build.rs also has functions at 188 and 495 over clippy's 100-line limit.

### 2.3 Smells, with evidence

**Validation is scattered and stringly typed.** There are 68 `Result<_, String>` signatures. Each format hand-writes `fn check(&self) -> Result<(), String>` that returns the first error as `format!("{at}: …")`:
- cli.rs:335, 498
- adapter.rs:383, 789
- diagnostics.rs:210
- ecosystem.rs:702
- language.rs:120
- mcp.rs:667
- reader.rs:578, 762
- provision.rs:151

Rule validation lives in validate.rs (`check_facts`, `check_target_fields`, `check_fields`, `check_behaviour`, `validate_rule`, `validate_role`). Cross-set checks live in lib.rs (`check_requires`:271, `check_extensions`:385, `check_local_facts`:422, `check_audited`:488, `check_switch_offs`:525). files.rs has its own `not(side == "needs" || …)` mini-DSL with side names as strings (599–608). There is no shared error type with a path, no error collection, and no single place to find "what is valid".

**Wire model and loaded model are conflated.** `Rule` (model.rs:544–600) mixes the YAML schema with loader-added fields (`file`, `hash`, `origin`, `pack`) behind `#[serde(default)] #[schemars(skip)]`. There are 23 `schemars(skip)` fields in model.rs. Any consumer can construct a "loaded" rule without loading it.

**`Option<bool>` as a "const true" flag.** `CheckTarget.fix_lints` and `fail_on_warnings` (model.rs:1199–1219) carry `schemars(extend("const" = true))`. Callers write `== Some(true)` (checker.rs:758, 1585). Plain `#[serde(default)] bool` says the same thing. There are 5 `Option<bool>` in the crate.

**Three copies of the vocabulary macro.** `vocabulary!` (model.rs:18), `vocabulary_files!` (files.rs:14) and `vocabulary_keys!` (keys/mod.rs:16) are near-identical; files.rs drops `ALL` and `Display`. `Language` and `Ecosystem` newtypes (model.rs:46–115) also hand-duplicate `new` / `as_str` / `PartialEq<&str>` / `Display`.

**Two parsers of a kind.**
- JSONC: `formats::parse_jsonc` (formats.rs, ~95–110) strips comments, then removes trailing commas with a regex `,(\s*[}\]])` over the whole text. That also rewrites `",}"` inside string literals, a latent correctness bug. `jsonc.rs` (305 lines) is a real positional parser and could provide the value form.
- YAML: `yaml.rs` (454 lines, strict) and `formats::parse_yaml` (saphyr).
- build.rs (870 lines) is a third reader of the same pack files. It parses adapters, provision, languages, extensions, ecosystems, offers and settings as untyped `serde_json::Value` (`fn adapters`:91, `provision`:188, `extensions`:495, `ecosystem_code`:634, `offer_code`:713, `settings`:774). That is a parallel, untyped copy of the schema knowledge, and it `#[path]`-includes `src/yaml.rs` with `#[allow(dead_code)]`.

**Three glob dialects.**
- `glob.rs:7` (fancy_regex, `{a,b}`, `[..]`, no cache in `glob_match`:13).
- `permission.rs:75` hand-rolled (`**`, `*`, `?` only). Its "never-matching" fallback `Regex::new("^$")` (106) actually matches the empty string.
- forge-check scope.rs:63 (cached, `Mode::Case`).

**Global caches.** `Adapters::of` (adapter.rs:1094), `PARSED` adapter cache (1010), `diagnostics.rs:109` (a leaking `&'static Regex` cache), `builtin_data.rs:75` and `cli.rs:570`: five process-wide `Mutex<HashMap>` caches with no invalidation.

**History-narrating comments that point at a codebase that no longer exists:**
- "as `src/yaml.ts`" (yaml.rs:1)
- "`src/packs.ts`" (loader.rs:2)
- "`src/core/globs.ts`" (glob.rs:1)
- "`src/core/vocabulary.ts`" (model.rs:17)
- "`src/targets/*.ts`" (validate.rs:2)

**Grab-bag crate.** cli.rs (command grammars for the guard), mcp.rs (MCP server sessions), provision.rs (download pinning), permission.rs (Claude Code permission matching) and moments.rs (lifecycle) each have a reader outside "packs". They live here only because their data is in packs.

**Pedantic profile.** 7 `struct_excessive_bools` (adapter.rs:970, 1024; model.rs:1805; cli.rs:174; keys/mod.rs:305; reader.rs:425, 459), 10 `trivially_copy_pass_by_ref`, 24 `format_push_string`.

**Over-exposure.** ~75 `pub` types are referenced only in their own file. Most are nested schema types: `ToolOff`, `CapabilityNeeds`, `OnceQuiet`, `CallKind`, `SandboxTarget`, `RuleNote`, `RecordAfter`, `OffDecision`, `PackChanges`, `RoleEach`, the offer's `DepName`, `TomlKeys`, `JsonKey`, `PerRole`, `YamlItems`, `Template`, `ServiceModules`, the provision `*Spec`s and the ecosystem `*Decl`s. As fields of pub types they must stay pub, which is why model.rs reads as a wall.

### 2.4 Churn × complexity

| file | commits | +/− | size |
|---|---|---|---|
| model.rs | 44 | +2077/−160 | 1918 |
| lib.rs | 38 | +883/−69 | 814 |
| validate.rs | 26 | +917/−172 | 745 |
| adapter.rs | 24 | +1640/−221 | 1419 |

model.rs and lib.rs are pure accretion (≈10:1 adds to deletes). Every new target or field touches model.rs, validate.rs, lib.rs (a cross-check) and often build.rs.

### 2.5 Verdict: forge-packs

Clean at the line level (zero `#[allow]`, schema-first, good docs). Structurally it is a monolith of 15 data formats. Validation is hand-rolled per format with string errors. The model is one 1.9k-line file. The pack data has two readers (runtime and build.rs), plus duplicate YAML/JSONC/glob implementations. Adding a target kind costs edits in 4–5 places.

### 2.6 Top 10 refactorings: forge-packs

1. **Split model.rs by aggregate:** `model/{rule.rs, target/{check,tool,grep,ast_grep,guard,permission,sandbox,keys,files}.rs, pack.rs, capability.rs, role.rs, config.rs (ProjectConfig/LocalConfig/Accept), vocab.rs}`. Why: 44 commits on one 1.9k-line file.
2. **Separate the wire `Rule` from the loaded rule:** `struct LoadedRule { rule: Rule, file, hash, origin, pack }` (model.rs:544–600), and drop the 23 `schemars(skip)` loader fields from the schema types.
3. **One validation framework:** `struct Issues(Vec<Issue { at: String /* file + JSON pointer */, msg }>)` with `ensure!`-style helpers that collect instead of returning early. Every format implements `trait Validate { fn validate(&self, cx: &Cx, out: &mut Issues) }`. Move lib.rs's `check_*` (271–560) and validate.rs into `validate/{rule,role,set}.rs`, and replace files.rs's `side == "needs"` strings (599–608) with an enum.
4. **One `vocabulary!` macro** (model.rs:18), used by files.rs:14 and keys/mod.rs:16, plus a `name_newtype!` for `Language` / `Ecosystem` (model.rs:46–115).
5. **Make build.rs typed.** Move the pack-data serde types it needs into a tiny `forge-packs-schema` crate (or a `#[path]` module of plain types) that both build.rs and the runtime use, instead of build.rs re-parsing `serde_json::Value` (build.rs:91–809). Why: build.rs is an untyped second copy of the schema.
6. **One JSONC and one glob implementation.**
   - Make `formats::parse_jsonc` call `jsonc.rs`'s parser and convert its tree to a `Value`. Delete the trailing-comma regex (formats.rs ~108), which corrupts strings.
   - Make permission.rs:75 use `glob::source` with a mode, and fix the `"^$"` fallback (106).
7. **Replace `Option<bool>` const-true fields with `bool`** (model.rs:1199–1219, plus the other 3), and fix the 7 excessive-bool structs with small enums. Example: reader.rs:425/459 flags become an enum of modes.
8. **Pull the non-pack domains out of the crate root** into submodules with their own façade: `packs::guard_data::cli`, `packs::session::{mcp, moments, permission}`, `packs::tools::{adapter, provision, reader, diagnostics, types_engine}`. Or move them to the crates that consume them, keeping only the serde types here. lib.rs becomes `load()` + `PackSet` only, with loading in `load/{builtin,local,cross}.rs`.
9. **Explicit adapter loading.** `Adapters::load` should be the only constructor. The caller (`Checker`, hooks) holds the `Arc`. Delete the `BY_REPO` global (adapter.rs:1094) and the leaking regex cache (diagnostics.rs:109).
10. **Strip the `.ts` provenance comments** (yaml.rs:1, loader.rs:2, glob.rs:1, model.rs:17, validate.rs:2). Narrow `pub` on file-local helpers (`loader::load_rule_file`/`load_capability_file`/`load_offer_file`/`role_shown`, `yaml::resolve_plain`, `table::ere_literal`, `offer::find_action`, `roles::history_roles`, `extension::{is_machinery, active_with}`, `lib::load_local_config`).

### 2.7 Target structure

```
forge-packs/src/
  lib.rs          load(), load_builtin(), PackSet, LoadError
  schema/         serde+schemars types only (shared with build.rs): rule/, target/, pack, role, config, vocab
  load/           tree (Disk/Embedded), walk, builtin, local, cache
  validate/       Issues, rule, role, adapter, ecosystem, reader, set (cross-pack)
  lint.rs
  formats/        yaml (strict), jsonc (positional + value), toml, glob (one dialect + modes), table
  tools/          adapter, reader, diagnostics, provision, types_engine, cli
  session/        mcp, moments, permission, offer, settings
```

---

## 3. forge-extensions

### 3.1 Module map (LOC, largest)

```
919 python/pytest/config.rs     779 supply_chain/new_deps.rs   740 typescript/runners.rs
666 python/condor.rs            458 python/import_linter/contracts.rs
454 docker/compose/services.rs  412 typescript/library/public_api.rs
385 python/library/public_api.rs 368 python/django/drf/permissions.rs
345 support/pyast.rs  342 python/sqlalchemy/alembic/migrations.rs  296 docs/mentions.rs
280 support/cx.rs  278 typescript/prisma/drops.rs  249 lib.rs  217 offer.rs ...
```
The layout mirrors the pack tree (`packs/python/sqlalchemy/alembic` ↔ `python::sqlalchemy::alembic`), and the table is generated from pack declarations (lib.rs:153–160). This is the best-structured of the three crates. 26 commits, low churn: the most-touched files are lib.rs (7) and support/cx.rs (6).

### 3.2 Largest functions

| fn | file:line | lines | depth |
|---|---|---|---|
| `condor` | python/condor.rs:386 | 136 | 4 |
| `settings_part` | python/pytest/config.rs:145 | 124 | 4 |
| `run` | python/import_linter/contracts.rs:264 | 114 | 4 |
| `changed_ids` | docs/mentions.rs:86 | 109 | **10** |
| `runners_part` | typescript/runners.rs:151 | 108 | 4 |
| `npm` | supply_chain/new_deps.rs:643 | 108 | 5 |
| `toml_with` | python/pytest/config.rs:659 | 102 | 6 |
| `statement` | typescript/prisma/drops.rs:160 | 100 | 5 (8 params, `#[allow]`) |
| `alembic_fk_index` | python/sqlalchemy/alembic/migrations.rs:236 | 94 | 7 |
| `tflint` | terraform/tools.rs:58 | 93 | 4 |

### 3.3 Smells, with evidence

**Two names and two impl blocks for one type.**
- `support/data.rs:13`: `pub type Run<'a> = crate::Ext<'a>;`
- `support/cx.rs`: `pub type Cx<'a> = crate::Ext<'a>;`

Each alias carries its own `impl` block of overlapping helpers:

| data.rs (`Run`) | cx.rs (`Cx`) |
|---|---|
| `read` | `now` |
| `git` / `ls_files` / `role_files` (104–131) | `git_files` / `repo_files` (57–83) |
| `at` / `note` | `error` / `at_line` |
| `files` / `changed` | `change_files` / `scope_files` |

6 extensions use `Cx` and 6 use `Run`. The module doc (support/mod.rs:1–5) admits these are "the views … they were written against": port-era leftovers.

**Three entry styles for an extension.**
- `RunFn(&Ext, &[String])` (lib.rs:151).
- A `Builtin` trait impl wrapped by a RunFn: `NewDeps` (supply_chain/new_deps.rs:43) and `DrfPermissions` (python/django/drf/permissions.rs:38), constructed per call through `supply_chain/mod.rs:13`.
- `accepting::filter` applied by hand in 4 wrappers (python/library/mod.rs, drf/mod.rs, typescript/library/mod.rs, supply_chain/mod.rs).

**Duplicated helpers.**
- The `re!` lazy-regex macro is copy-pasted in 5 files: docker/dockerfiles.rs:11, kubernetes/helm/lint.rs:12, kubernetes/manifests.rs:11, openapi/specs.rs:10, typescript/snapshots.rs:15. forge-check's diagnostics.rs:20 is a 6th copy.
- The crate also has `support::util::re()`, a leaking `Mutex<HashMap<String, &'static Regex>>` cache (util.rs:8–22). Yet regexes are still compiled per call in typescript/runners.rs:338/472/495, supply_chain/new_deps.rs:462 and python/import_linter/contracts.rs:53–54.
- `normalize(path)` is written twice with different semantics: typescript/snapshots.rs:113 drops a leading `..`, and typescript/library/public_api.rs:32 keeps `..` and absolute paths.
- `Out::both` (cx.rs:182) duplicates forge-check `readers::Output::both`. `cx::run` (cx.rs:193) is a 7th subprocess runner.
- `Command::new("git")` (cx.rs:58, docs/mentions.rs:35, support/data.rs) bypasses forge-check's `git_exe()`. The checker deliberately resolves the real git (change.rs:640–697) to avoid shims, so the two crates behave inconsistently.

**Name clash.** `supply_chain/new_deps.rs:588 struct Registries` is a different type from `crate::Registries` (lib.rs:43).

**Regex parsing of languages despite a tree-sitter layer.** docs/mentions.rs:86–184 (depth 10):
- reads Python and TypeScript declarations line by line with ~15 regexes;
- branches on hardcoded `"python"` / `"typescript"` (98–104);
- calls `re()` (a mutex lock plus a HashMap lookup) on every line of every diff.

`support/pyast.rs` already provides the Python side.

**Constants.** `cooldown: Duration::from_secs(259_200)` (lib.rs:131) duplicates `forge_check::shell::COOLDOWN_SECONDS`.

**Expect.** `forge_packs::extension::find(name).expect("a declared extension")` (lib.rs:209) is guarded by the build-time table, which is fine. `m.get(0).expect("match")` appears 3 times in typescript/library/public_api.rs (208, 249, 288).

**Pedantic.** 16 `case_sensitive_file_extension_comparisons`, for example `f.ends_with(".py")` in condor.rs:434. Some of these check file roles in code that the packs' language/role tables already express.

**Comments.** "ported from the engine's helpers" (support/mod.rs:4, accepting.rs:1, 30) and "no longer edits" (offer.rs:72) narrate history.

### 3.4 Verdict: forge-extensions

The architecture is sound: pack-mirrored modules, build-time registry, declared-tools sandbox (`Declared`, support/mod.rs:91). The rot is the support layer: two aliases of one context type with duplicate helper sets, three entry conventions, five copies of the regex macro plus an unused cache, and a private git and process runner. Individual extensions are long, single-function parsers (condor, pytest config, runners, mentions). They are not yet a mess, but are on the same accretion path as forge-check.

### 3.5 Top 10 refactorings: forge-extensions

1. **Merge `support::data::Run` and `support::cx::Cx` into one `impl Ext`** in `support/ext.rs`. Keep one name per operation: `read`/`now` → `read_now`; `before`/`base` → `read_base`; one `repo_files(specs)`; one `finding_at`. Delete the aliases (data.rs:13, cx.rs:~17).
2. **One extension signature.** Convert `NewDeps` (new_deps.rs:33–80) and `DrfPermissions` (drf/permissions.rs:38) to plain `RunFn`. Make `accepting::filter` a declared property of the extension, applied in `Extension::call` (lib.rs:178), instead of four hand-written wrappers.
3. **Delete the five `re!` macro copies** (dockerfiles.rs:11, helm/lint.rs:12, manifests.rs:11, specs.rs:10, snapshots.rs:15). Use one `support::regex!`-style `LazyLock` macro for literals. Remove the leaking `util::re` cache, or keep it only for dynamic patterns, and use it for the per-call `Regex::new` sites (runners.rs:338/472/495, new_deps.rs:462, contracts.rs:53).
4. **Use forge-check's runner and git** (after forge-check refactorings 6 and 7) in `cx::run` (cx.rs:193), `git_files` (cx.rs:57), `Run::git`/`ls_files` (data.rs:104–131) and docs/mentions.rs:35. This also fixes the `git` vs `git_exe()` inconsistency.
5. **Rewrite `docs/mentions.rs::changed_ids` (86–184)** as a per-language `trait Declarations { fn defs(line) -> …; fn params(line) }`, chosen from the packs' language table, and use `pyast` for Python. Why: depth 10, hardcoded language names, regex lookups in a hot loop.
6. **Split python/pytest/config.rs (919 lines)** into `read.rs` (`config_places`, `read_settings`, `toml_config`, `ini_config`), `edit.rs` (`with_settings`, `ini_with`, `toml_with`) and `offer.rs` (`settings_part`). Do the same for typescript/runners.rs (740). The two files share a "read a tool's config in TOML/INI/JSON/code, then edit it in place" shape that could become `support::config_edit`.
7. **Split supply_chain/new_deps.rs (779 lines)** into `registry.rs` (cache, HTTP), `pypi.rs` and `npm.rs`. Rename its local `Registries` (588) to avoid the clash with `crate::Registries`.
8. **Shared path utility.** Replace snapshots.rs:113 and public_api.rs:32 `normalize` with one `forge_core::text::normalize_rel` with documented `..` semantics.
9. **Prisma `statement` (drops.rs:160, 8 params):** fold `cols`, `pending` and `out` into a `DropScan` struct with a `statement(&mut self, …)` method, and remove the `#[allow]`.
10. **Constants and casing.** Reference `forge_check::shell::COOLDOWN_SECONDS` in lib.rs:131. Replace `ends_with(".py")`-style checks (16 sites) with the packs' language/role matching already used in mentions.rs:98. Fix `public_api.rs`'s `expect("match")` with `let Some(..) else`.

### 3.6 Target structure

```
forge-extensions/src/
  lib.rs            TABLE, Options, Extension::call (applies Declared + accepting by declaration)
  support/
    ext.rs          one impl Ext: files, base copies, roles, findings, notes, data_of
    tools.rs        Declared, read_op, project_tools
    regex.rs        one lazy-regex macro
    config_edit.rs  read/edit a tool config (TOML / INI / JSON / JS)
    pyast.rs, env.rs
  <pack-mirrored modules>  each extension: pure parse + judge functions, one RunFn entry
```

---

## 4. Patterns across the three crates

These are the parts that need coordinating with the cross-crate architecture audit.

| pattern | copies |
|---|---|
| subprocess runner (Command + capture) | 7: shell.rs:117, readers.rs:817, probe.rs:413, domain.rs:169, adapters.rs, machinery.rs, extensions cx.rs:193 |
| `git ls-files` | 13 sites in forge-check and forge-extensions |
| lazy-regex macro `re!` | 6 copies (1 forge-check, 5 forge-extensions) |
| process-wide `Mutex<HashMap>` caches | 7 (forge-check diagnostics.rs:139, scope.rs:63; forge-packs adapter.rs:1010/1094, diagnostics.rs:109, builtin_data.rs:75, cli.rs:570; extensions util.rs:8) |
| never-matching regex fallback | 4 spellings: `"[^\\s\\S]"`, `"$.^"`, and `"^$"` (which is wrong); forge-packs glob.rs:9, permission.rs:106; forge-check scope.rs:73; extensions util.rs:18 |
| glob → regex | 3 dialects (glob.rs, permission.rs, scope.rs wrapper) |
| JSONC | 2 parsers (formats.rs regex, jsonc.rs) |
| vocabulary/enum macro | 3 copies |
| builtin/extension entry interfaces | 4 (RawFn, Builtin, CheckBuiltin, RunFn) |
| `Result<_, String>` | 115 signatures |

Suggested order, highest leverage first:
1. Inject `Adapters`/`Formats` and drop the globals (forge-check 5, forge-packs 9).
2. One process runner and `RepoFiles` (forge-check 6–7, forge-extensions 4).
3. Split checker.rs together with the `RunKind` enum (forge-check 1–2).
4. The validation framework and split of model.rs (forge-packs 1–3).
5. Merge the support contexts in forge-extensions (1–2).
6. Mechanical cleanups: macros, visibility, comments, constants.

Per the owner's memory, these are engine refactorings. Each needs a go before it starts, and none needs backward compatibility.
