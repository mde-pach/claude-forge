# Review 2: crates/forge-check (special cases and complexity)

Read-only review of every file under `crates/forge-check`. Line numbers refer to the files as they are on `forge/rework` now.
Pack usage counts come from `grep -rl <field> packs/`.

## Coverage

| Path | Lines | Verdict |
|---|---:|---|
| Cargo.toml | 40 | findings #22 |
| README.md | 98 | findings #12 (describes the example and the deferred part) |
| examples/check.rs | 346 | findings #12 (a 4th copy of the composition root) |
| src/lib.rs | 40 | clean (re-exports; `NoEngineFunctions` see #12) |
| src/scratch.rs | 32 | clean |
| src/error.rs | 42 | clean |
| src/writes.rs | 59 | clean |
| src/types.rs | 61 | clean |
| src/tools.rs | 89 | clean |
| src/manifest.rs | 122 | findings #2, #3, #5 |
| src/outcome.rs | 140 | findings #12 (`Ran::OnlyMachine` dead) |
| src/interrupt.rs | 142 | findings #21 |
| src/settle.rs | 219 | clean |
| src/base_tree.rs | 240 | findings #23 (untyped `environment` spec) |
| src/policy.rs | 455 | findings #6 |
| src/change.rs | 495 | findings #1, #13, #19 |
| src/run.rs | 1453 | findings #5, #6, #7, #8, #9, #12, #17, #18, #20, #23 |
| src/functions/mod.rs | 140 | findings #1, #11 |
| src/functions/locks.rs | 254 | findings #11, #19 |
| src/functions/tests.rs | 333 | findings #6, #11, #14 |
| src/exec/mod.rs | 357 | findings #8, #12 |
| src/exec/action.rs | 1251 | findings #2, #4, #5, #6, #8, #11, #12, #13, #14, #17 |
| src/exec/shell.rs | 282 | findings #4 |
| src/exec/filter.rs | 51 | clean (builds one-covering `Formatters` per call: minor) |
| src/exec/astgrep.rs | 231 | findings #9, #22 |
| src/exec/pattern.rs | 350 | findings #4, #9, #12, #14 |
| src/exec/records.rs | 278 | findings #10 (`installs`) |
| src/exec/files.rs | 263 | findings #1, #14 |
| src/exec/files/forms.rs | 477 | findings #10 |
| src/exec/files/sets.rs | 502 | findings #3, #4, #5 |
| src/exec/files/related.rs | 350 | findings #4, #5, #14 |
| src/exec/keys.rs | 713 | findings #1, #3, #7, #14, #16, #23 |
| src/exec/keys/doc.rs | 166 | findings #3 |
| src/exec/keys/path.rs | 273 | findings #3 |
| src/exec/keys/ops.rs | 1009 | findings #4, #15, #16 |

All 35 files were read in full.

## Findings (most valuable first)

### 1. Three copies of the "change view": read a file now, at the base, changed or created
- `functions/mod.rs:70-120` `Moments` (`now`, `base`, `exists`, `existed`, `changed`)
- `exec/files.rs:35-200` `Tree` (`now`, `base`, `is_changed`, `in_base`, `created`, `existing`)
- `exec/keys.rs:114-236` `Tree` (`now`, `base`, `is_changed`, `created`, `read(Side)`)
- The same work done inline: `pattern.rs:295-296`, `astgrep.rs:149-150` (`change.base_copy(f).and_then(read)`), `action.rs:1194-1204` (`gives_new_dependency`), `locks.rs:206-214`.

Each one decides on its own what "base" means for an unchanged file (keys and files: the file as it is now; Moments: only `in_base`), what "created" means, and how to decode bytes. Small differences in meaning creep in from that.
**General design:** `Change` (and the request's `forge_sdk::action::Change`) gets `text_now(path)`, `text_at_base(path)`, `is_changed`, `created`, `existed`. The executors call those, and each `Tree` keeps only its unit-relative path mapping. **Saves ~120 lines.**

### 2. A unit's dependencies are read three times, with different semantics
- `manifest.rs:80-121` `Manifests::declared` is a near-copy of forge-model `deps.rs:148-200`. It even carries a private copy of `forge-model/src/doc.rs:39` `navigate` (`manifest.rs:45-65`, "as forge-model navigates manifests"). The copy leaves out precedence (`Precedence::First`), "last declaration in a file wins", and pins.
- `action.rs:358-382` `normalised` + `declared_names` read the manifests from disk a third time for `drop_uninstalled`. They skip every glob source (`!f.contains(['*','?','[','{'])`), even though `ProjectFacts` already holds the unit's dependencies.
- The name-normalisation rule exists three times: `manifest.rs:111-114`, `action.rs:359-365`, `deps.rs:140-145`.

**Why it costs:** `lock-updated`, `unless_new_dependency`, the type check's "not installed" note and the project facts can disagree about what a manifest declares.
**General design:** forge-model exposes the per-file part of `read`, e.g. `declared_in(name, text) -> deps`, and forge-check calls it for both moments. `drop_uninstalled` reads `facts.deps(unit)`. **Saves ~110 lines.**

### 3. Config documents are parsed and walked by four implementations, and the format names diverge in meaning
- `keys/doc.rs:30-86` `Format` + `parse` covers 7 formats, as does forge-model `doc.rs:10-34` (`DataFormat`) under the same names. Two of them behave differently:
  - `KvLines`: check strips quotes and builds lists from repeated keys and `key[]`; model does neither.
  - `Text`: check takes the first non-comment line; model takes the whole text.
- `files/sets.rs:482-499` `key_value` picks the format from the extension (json/yaml/toml only) and has its own dotted walk.
- Other key walks: `shell.rs:228` (`{setting.a.b}`), `manifest.rs` `navigate`, `keys/path.rs` `KeyPath`, and `keys.rs:425-436` `setup_values`, which reads the setup step's `keys`/`key`/`pointer`/`value` straight from JSON.

**General design:** one parser keyed by the packs' `DataFormat`, in forge-model or forge-core, with agreed semantics, and one key-path type (`KeyPath`) used everywhere. **Saves ~100 lines** and removes the divergence.

### 4. Placeholder substitution is written about eight times
Each version handles unknown placeholders, escaping and `{` scanning differently:
- `shell.rs:178-241` `expand` / `value`
- `keys/ops.rs:971-1009` `render` / `fill`
- `files/sets.rs:84-90` `fill` and `447-479` `fact_data`
- `pattern.rs:89-99` `render` and `181-194` `message` (`{0}`…)
- `records.rs:212-220` `says`
- `action.rs:431` (`{file}`), `673-686` `per_code` (`{code}`) and `1157-1158` (`{files}`, `{codes}`)
- `related.rs:78-85` `template`

**General design:** one `render(text, lookup: &dyn Fn(&str) -> Option<String>, escape)` in forge-core. Each executor only supplies its lookup. **Saves ~120 lines**, and placeholder behaviour becomes the same across kinds.

### 5. File-list matching is written seven ways, though forge-packs already has a typed `FilePatterns`
- `run.rs:186-207` `matches_patterns` uses the typed `FilePatterns` (roles, anchor, polarity) for a run's `when_changed`/`config_files`.
- `files/sets.rs:92-148` `Globs` re-parses `@role`, `!` and `/anchor` from raw strings.
- `action.rs:1171-1184` `changed_matching` handles a **fix's** `when_changed`: plain globs, unit-relative, no roles. The same key name in the same rule therefore has two meanings: `when_changed` used 57 times in packs.
- `action.rs:421-438` `reader_files` matches `names`/`cannot` and recompiles globs for every file.
- Also: `related.rs:315-329` `files_via`, `manifest.rs:33-42` `of_source`, `keys.rs:90-95` `Place::matches` (compiles on every call), `sets.rs:251-280` `Comments`.

**General design:** every file list a pack writes is loaded as `FilePatterns`, and one `matches(facts, unit, path)` serves them all. The fix `when_changed` special case goes away. **Saves ~80 lines.**

### 6. Branches on trigger or phase outside the two tables
`policy.rs:1-3` says nothing else decides by the kind of run or by phase, and README:19-20 repeats it. These places still do:
- `run.rs:281-285`: `matches!(request, Request::Commit)` twice, for the interrupt guard and the unstaged patch. **Fix:** a run-policy cell, e.g. `judges: StagedContent`.
- `run.rs:336-339`: `part` is pulled from the request by a match.
- `functions/tests.rs:258-260`: `judges(trigger)` matches `Trigger::AfterEdit{Repo} | TurnEnd` directly. This contradicts `functions/mod.rs:2-3` ("never from a branch on the kind of run"). **Fix:** a policy cell, or the rule's `when` in the pack.
- `run.rs:710`: `check.phase == Phase::Format` runs alone. **Fix:** a `PhaseTraits` field.
- `action.rs:293`: `job.step == Step::Phase(Phase::Typecheck)` triggers `drop_uninstalled`. **Fix:** apply it whenever the tool's diagnostics declare `unresolved`, which is already the real condition, or use a phase trait.
- `action.rs:1081`: `unless_new_dependency` only under `PhaseMode::AfterEdit`.
- `policy.rs:352-360`: the TurnEnd row sets `advice` twice (field and `change(...)` argument).
- `Exec` carries `trigger` (`exec/mod.rs:60`), so any executor can branch on it.

**General design:** add the missing cells and drop `trigger` from `Exec` and the action request's decision paths. Few lines saved, but it is the stated invariant.

### 7. Which KeyOps compare with the base is listed twice, and one enum carries two kinds
- `run.rs:159-183` `base_relative` and `keys.rs:249-264` `Asserted::compares` list the same 7 ops.
- Because one enum holds both comparisons and requirements, `keys.rs:578` (`_ => Vec::new()`) and `keys.rs:678` (`KeyCheck::Op(_) => Vec::new()`) need dead catch-all arms.
- `base_relative` also encodes the exception "no-increase runs with no base" (`run.rs:156-158`).

**General design:** split `KeyOp` into `Compare` and `Require` in forge-packs, or give it `fn compares()`. Give `Enforcement` a `base_relative()` method (part of the known "model without behaviour" theme). **Saves ~30 lines**, and the matches become exhaustive.

### 8. Comparing with the base tree is done twice; attribution is spread over six functions
- `run.rs:477-573` `compare_with_base` keys candidates by the phase's `BaseComparison`.
- `run.rs:601-638` `compare_keyed` keys them by the reader's attribution key, through a one-off `Done.rerun` field (`exec/mod.rs:277-287`).
- The base re-run setup is copied (`run.rs:513-517` vs `621-624`), and so is the "could not be compared" note (`561`/`631`).
- The multiset count-and-remove loop is written twice (`run.rs:530-542` vs `action.rs:1004-1014`).
- Origin is changed after the fact in six places: `mapped_are_the_changes` (1346), `only_the_runs` (1332), `elsewhere` (1432), `finish` (1190-1197), `compare_with_base`, `attribute_by_key`.

**General design:** every candidate carries a comparison key, set by its executor (the reader key or the phase key). One base comparison and one attribution pass over the change. **Saves ~90 lines.**

### 9. The grep and ast-grep executors share an identical driver
- `pattern.rs:271-301` and `astgrep.rs:128-155` have the same three arms: forbid / listed-as-advice, not-applicable, and ratchet with per-file before/after counts.
- `astgrep.rs` `run` and `typed` repeat the grammar lookup and compile preamble (115-123 vs 161-169). The grammar is resolved again even though `prepare` already resolved it (`run.rs:914`).
- `prepare` computes `not_due` with slightly different rules per kind (`run.rs:910, 929, 984-985, 991-992`).

**General design:** `pattern_run(exec, job, mode, scan: impl Fn(&str) -> Vec<(u32, String)>)` used by both, and one due rule in `prepare`. **Saves ~50 lines.**

### 10. The `files` form and parts of fix and grep are piles of one-pack options
`files/forms.rs:88-105` `ForbiddenW` has 9 options, and each has its own branch (`forms.rs:402-462`). Most serve exactly one pack rule:

| Option | Only user |
|---|---|
| `size_over`, `unless_attribute` | packs/git/rules/large-files.yaml |
| `copy_of`, `added_only` | packs/code/rules/no-versioned-duplicates.yaml |
| `directories` | packs/git/rules/no-build-artifacts.yaml |
| `sibling` | packs/secrets/rules/env-not-committed.yaml |
| `pair.companion` (`forms.rs:158-160`, early return into a different algorithm, 263-301) | packs/docker/rules/dockerignore.yaml |
| Fix options `requires`, `applied`, `unless_new_dependency` (`action.rs:1057-1064`) | packs/python/uv/rules/lock-sync.yaml |
| Reader `neutralise` | packs/sql/tools/squawk.yaml |

The grep executor also has a whole `installs` sub-engine (`records.rs:181-278`, forge-guard command models, `says` keys `requirements`/`sync`/`packages`/`instead`/`option`) for the docker rules.

**General design:**
- `forbidden` becomes a selector, a list of predicates (`attribute`, `size_over`, `copy_of`, …) and one placement enum (`at: file | directory | marker | sibling`), typed in forge-packs.
- `companion` becomes its own form.
- The install and lock-sync specifics move to pack check extensions, so the engine keeps general mechanisms only.

**Saves 100-200 lines** from forge-check (estimate).

### 11. Engine functions hold domain content, and their request is a special path
- Hard-coded advice text:
  - `locks.rs:248`: "Run `…` to update the lock file; it is not edited by hand. If it cannot run here, tell the user."
  - `tests.rs:313`, `320`: "Test doubles, fixtures and helpers … (e.g. a property alias for a moved attribute)".
- Hard-coded names: op names `lock-check`/`lock` (`locks.rs:21-22`), data names, rule ids `forge-test*` (`tests.rs:22-24`).
- `locks.rs:46-62` `Stale` mirrors `Rewrites` one to one. Matching `Rewrites` directly would do.
- `Engine.active` (`functions/mod.rs:31`, read at `locks.rs:203`) duplicates `request.active_rules`, which `action.rs:808` already fills. Removing it drops a parameter from `Engine::new` at 5 call sites (forge-app ×2, forge-hooks, forge-cli, example).
- `action.rs:711-737` `request(... entry: Option<Option<&CodeEntry>>)`: an engine function gets every data and every role, plus a magic `with.tool`. That is a separate path from extensions.

**General design:** engine functions declare data, roles and tools the way code entries do (one path). Their texts move to pack `says` fields. **Saves ~40 lines**, and follows "Forge is the engine".

### 12. Dead or vestigial code
- `outcome.rs:92-93` `Ran::OnlyMachine` is never built.
- `exec/mod.rs:39-47` `NoEngineFunctions` has no user outside the crate's re-export and README.
- `EditPart::Deferred` (`change.rs:42-49`) is never requested: forge-hooks sends only `Immediate` (`forge-hooks/src/runtime/checks.rs:157,163`), and no caller reads `RunResult.deferred`. So the deferred step path (`run.rs:342-346, 363-366`, `StepTime::Deferred`) never runs; the after-edit type check is unwired. *Unsure whether this is planned chapter-09 work; either wire it or delete it.*
- Unused parameters kept alive by `let _ =`: `action.rs:439` (`exec` in `reader_files`), `action.rs:1153` (`findings`), `pattern.rs:141` (`record` in the `unless` closure), `pattern.rs:221` (`c.at`).
- `run.rs:1041`: `.filter(|_| !pr.units.is_empty())` is always true, since the caller iterates `pr.units`.
- `examples/check.rs` (346 lines) is a 4th copy of the composition root, with its own pack.yaml parsing, a `Lenient` inventory and a `Naive` ecosystem stand-in hard-coding `.venv/bin` and `node_modules/.bin`. Its header says "type services, not ported yet", which looks stale. forge-tests cover the real path, so the example and README:89-98 can go. **Saves ~360 lines.**

### 13. Two lists of "Forge's own files" that disagree, with Claude Code paths hard-coded
- `change.rs:255-257` `never_judged`: `.forge/`, `.claude/worktrees/`, `.git`.
- `action.rs:1031-1033` `forge_file`: `.forge/`, `.claude/`.

**General design:** one function in forge-core paths, or a pack role marker. **~10 lines**, plus correctness.

### 14. `catalog.data(name)` exists but is re-implemented eight times
`all_data().find(|d| d.name.as_str() == name)` appears at:
- `action.rs:615`, `728`, `740`
- `pattern.rs:307` (the same file uses `exec.catalog.data(t)` at line 118)
- `files.rs:161`
- `keys.rs:309`
- `related.rs:316`
- `tests.rs:155`

**Saves ~20 lines.**

### 15. Ad hoc version parsing next to `forge_core::version`
`keys/ops.rs:715-725` `lowest`, `884-892` `lowest_major` and `849-854` `full_version` are three regex readers of ranges. forge-model has its own `lowest` (`deps.rs`), and `forge_core::version::VersionRange` already parses ranges.
**General design:** `VersionRange::lowest()`. **Saves ~40 lines.**

### 16. `keys` parameters are one flat bag of about 30 options
- `keys/ops.rs:111-153` `Params` is shared by 13 ops, and each op picks its own subset. Nothing stops `stricter` being written on `contains-any`.
- `split` is stringly typed (`"words" | "lines" | <sep>`, `ops.rs:312-317`).
- The `if` precondition is checked inside `entries_hits`, `coverage` and `switched`, and again in the driver (`keys.rs:637`).
- `entries_hits(..., new: bool)` flips direction, and some parameters apply in only one direction.

**General design:** typed per-op parameters validated by the loader, with `if` judged once by the driver. **Saves ~30 lines**, and wrong combinations become loader errors.

### 17. "Which action a run job runs" is selected in five places, two different ways
- With `check.files.as_ref()`: `run.rs:721-724`, `969-972`.
- With `files.unwrap_or(whole)`: `run.rs:1391-1394`, `1400-1403`, `action.rs:882-885`.
- `keeps_absent` and `uses_tool_op` (`run.rs:1390-1405`) are the same function with a different `matches!`.
- `needs_unit_data`, `roles_for` and `scratch_lint_tool` (`run.rs:222, 1121, 1408`) each walk the rule's actions on their own.

**General design:** `RunCheck::action(mode)` and `Rule::actions()` in the model. **Saves ~40 lines.**

### 18. `Fixes::Needed` blocking is done twice
`run.rs:730-752` (inside a step) and `run.rs:420-437` (after all steps) both turn a rule's enforcements into `NotDue` when its fix check failed. One set carried across steps would do. *Unsure:* the in-step pass also saves running them. **~15 lines.**

### 19. Smaller duplications in `change.rs` and `locks.rs`
- "Base at HEAD" is written three times: `change.rs:300-306`, `307-316` and the `None` arm of `turn_or_head` (366-370).
- Base-copy writing is copied: `take_in` 181-188 vs `change` 438-445.
- `deleted` can be derived as `changed − existing`, but it is kept as state that `take_in` has to keep in sync.
- `branch_change` (`change.rs:345-351`) reimplements "on the default branch" with raw `git symbolic-ref` and `origin/` stripping. That belongs in `GitRepo`.
- `imara-diff` setup is written twice: `change.rs:478-495` `added_lines` and `locks.rs:149-166` `changed_lines`.

**Saves ~40 lines.**

### 20. Confirms the known "three thread pools" theme
`run.rs:753-771` runs `chunks(cores)` with `thread::scope`. Each chunk waits for its slowest job.

### 21. `Hold` for `forge pack test` lives in forge-check
`interrupt.rs:65-80` holds the signals for an app command (`forge-app/src/pack.rs:206`). Signal handling is a forge-core world port concern; forge-check should only mark a commit run as interruptible.

### 22. Linked grammars are listed twice
`astgrep.rs:19` `LINKED` and the `ast-grep-language` features in `Cargo.toml:26` must be kept in sync by hand. **Small.**

### 23. Confirms the known untyped-`Section` theme
There are 14 `serde_json::from_value` re-parses in forge-check. Beyond the wire structs, magic keys are read directly:
- `run.rs:906` `g.options.get("prose")`
- `run.rs:935` `serve.get("types").get("language")`
- `action.rs:731` `with.get("tool")`
- `keys.rs:427-431` setup step `keys`/`key`/`pointer`/`value`
- `base_tree.rs:79` `e.spec.get("environment")`

`Enforcement::` is matched 33 times in `run.rs` alone. `prepare` (`run.rs:779-1009`, 230 lines) holds one big match over the kinds.

## Themes
- **The same concept implemented per executor:** change views, dependency reading, document parsing and key walks, placeholders, file matching. Each copy has drifted in meaning. Lifting each one into a single owner (forge-model, forge-core or forge-packs) is the biggest simplification, roughly 500 lines.
- **Invariants claimed in headers that the code breaks:** "only the policy and phase tables branch on trigger or phase". The fix is more table cells, not code.
- **Executors as piles of one-pack options:** `files.forbidden`, `pair.companion`, fix options, grep `installs`, engine-function texts. These should be typed general mechanisms or pack extensions.
- **Vestiges to delete:** `OnlyMachine`, `NoEngineFunctions`, the unwired deferred part, `let _ =` parameters, the example crate binary.
