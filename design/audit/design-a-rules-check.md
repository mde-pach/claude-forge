# Design A: the domain model for Rules, Enforcement, Change and the Check pipeline

Scope: RULE, ENFORCEMENT (ast-grep, grep, tool, keys, files, check/run, guard, permission,
sandbox, behaviour history/once, after_edit), CHANGE (turn, staged, branch, full; base,
attribution), the CHECK PIPELINE (phases; post-edit, Stop, commit, audit), FINDINGS / NOTES /
ADVICE, ACCEPT, RATCHET.

Code read: `crates/forge-check/src/{checker.rs, change.rs, select.rs, scope.rs, scratch.rs,
diagnostics.rs, readers.rs, builtins/{mod,context,whole,lock,keys,machinery}.rs}`,
`crates/forge-render/src/rules.rs`, `crates/forge-hooks/src/{checker,rules,events,behaviour,guard}.rs`,
`crates/forge-packs/src/model.rs`, `crates/forge-core/src/{lib,builtin}.rs`,
`crates/forge-cli/src/{hook,check,provisioning}.rs`. Git history: 2 months on
forge-check, forge-hooks and forge-render.

This report does not repeat audits 1, 3 and 4. It assumes their findings: checker.rs is a
god file, `Options` holds a flag soup, there are six process runners, `Adapters::of` acts as a
service locator, and the vocabulary is overloaded. The question here is a different one:
**which concepts does the code lack, so that every function has to work them out again from
bools, `Option`s, strings, env vars and marker files?**

---

## 0. Thesis in one page

The code has good data types at the *edges*: `Target` (packs DTO), `ChangeSet`, `Exit`,
`Finding`/`Note`, `NoteKind`, `Attribution`. What it lacks are the *middle* concepts, the
ones a run is made of. Each of the following exists only implicitly:

| # | Missing concept | Today it is… | Sites that re-derive it |
|---|---|---|---|
| 1 | **Trigger + RunPolicy** (who asked: after-edit / turn-end / commit / CI / audit; with what powers: write, download, advice, budget, caps, stop-at-first) | `Phase` × `Options.staged` × `Options.audit` × `change::Mode` (4) × `forge_core::builtin::Scope` (3) × `builtins::RunMode` (4) × `FORGE_MODE`/`FORGE_SCOPE`/`FORGE_TOOL_DOWNLOAD` × `download: bool` × `scratch: bool` | **~35 decision sites, 4 translation tables** (§1.1) |
| 2 | **Base** (what the change is compared with: HEAD, turn snapshot, merge base, branch start, none) | `Mode` variant + `base_rev: Option` + `snapshot: Option` + `all: Option<Vec>`; the snapshot's on-disk layout is parsed by hand | **6 parsers of the snapshot layout in 4 crates** (§1.2) |
| 3 | **CompiledRule / Enforcement** (a rule resolved for *this* repository: its placement, its effective enforcements, its judgement) | `Rule` (the DTO) + `RuleStatus` (`Vec<String>` enforced/not_enforced) + `ActiveRule.check_dirs` keyed by *index into* `enforce` + `synthesized_checks` recomputed | **synthesized checks computed 4×, joined back by struct equality 2×; target kind sniffed from shell text 4×** (§1.3) |
| 4 | **Phase traits** (what format / lint / typecheck / test *mean* to the pipeline) | `match stage` / `== Stage::X` inline | **~20 sites** (§1.4) |
| 5 | **RuleRun outcome** (not triggered / skipped(why) / not applicable / ran → verdict) | `CheckResult::Pass` + a free-text note; `checked` set rebuilt by reading notes back | **8 early `return CheckResult::Pass` in `check_ran`** that mean 6 different things (§1.5) |
| 6 | **Attribution** (whose finding: added line, changed file, caused elsewhere, whole project) | `Attribution` enum, but also `diagnostics::attributed(stage, whole)`, a marker file `FORGE_ATTRIBUTED`, `Read.attributed`, `whole::settled(…, attributed: bool)`, the branch "own" filter, `base_compare`, `typecheck_compare`, and a separate after-edit typecheck path in forge-hooks | **9 places** (§1.6) |
| 7 | **Disposition of a finding** (blocks / advice / accepted / out of scope / already said / capped) | `Severity` + the `FORGE_ADVISED` marker file + a severity round trip through stdout + `accept` (3 matcher semantics) + `within_paths` + `Scratch::keeps` (a code parsed from the message) + `cap(…, 15/25/MAX)` + three "advice once" mechanisms + a status recomputed after the fact | **accept: 12 sites; cap/budget numbers: 16 sites; "advice once": 3 mechanisms** (§1.7) |
| 8 | **The checker↔builtin contract** | 17 `FORGE_*` env vars, 4 marker/side files, text findings parsed back (`path:0`, trailer folding, `forge:` stdout notes) | the fix commits below are mostly about this (§2) |
| 9 | **Turn gate** (the Stop loop's state machine) | `pass`, `fail`, `fail.reason`, `blocks`, `ended` marker files plus `stop_hook_active` | `events.rs:968-1069`, one function (§1.9) |
| 10 | **Hook decisions** (deny/ask precedence; behaviour rules) | `"deny"`/`"ask"` strings in the cache; `Vec<Target>` holding only 2 of 12 kinds; `None => Class::Kind(0)` | 3 precedence implementations (§1.10) |

Most of the "if statements for micro conditions" the owner sees are one of three things.
Some are a **projection of #1** (`if mode == Changed`, `if audit`, `if phase == PostEdit`).
Some are a **projection of #4** (`if stage == Typecheck`). The rest **compensate for #8**: text
goes through a process boundary and has to be put back together. Nineteen of the ~25 inline
branches added by the fix commits I sampled fall in those three groups (§2).

---

## 1. Concept by concept: where it lives, where it is decided

### 1.1 Trigger and RunPolicy (the run's kind and powers)

**Representations (seven, for one concept):**

- `checker::Phase { PostEdit, Stop }` — checker.rs:70
- `checker::Options { phase, budget, staged: bool, audit: bool }` — checker.rs:122-181; four
  constructors (`stop`, `audit`, `commit`, `post_edit`) are the only legal combinations
- `change::Mode { Changed, Since(String), All, Turn(PathBuf) }` — change.rs:29
- `forge_core::builtin::Scope { All, Changed, Turn }` — builtin.rs:~35, env `FORGE_SCOPE`
- `builtins::RunMode { All, Changed, Since, Turn }` — builtins/context.rs:26, env `FORGE_MODE`;
  `RunMode::parse` maps *any unknown string to `All`* (context.rs:51-56), so a missing variable
  means "whole project, no base"
- `tools::ENV_DOWNLOAD` (`FORGE_TOOL_DOWNLOAD`), set only when `phase == Stop`
  (checker.rs:2060), plus a separate `download: bool` on `checker_of` (forge-cli/check.rs:289)
- `scratch: bool` and `download: bool` on `HookChecker::after_edit` (forge-cli/hook.rs:67-75)

**Translation tables between them:** checker.rs:2027-2043 (Mode→Scope, Mode→RunMode);
change.rs:42-48 (`Mode::scope`); context.rs:139-145 (Scope→RunMode); forge-cli/hook.rs:143-147
(`Status`→`StopStatus`, a second copy of the same enum at forge-hooks/checker.rs:9).

**Decision sites (each asks "what kind of run is this?" again):**

| Decision | Sites |
|---|---|
| Stop at the first failing step? | checker.rs:633 (`every = opts.audit`) |
| Cap findings? | checker.rs:160 (`Options::cap`), called at 1349, 1581, 1624, 1639, 1682, 1726, 1741, 1826, 1841, 1865, 1876 |
| Exit 0 on advice alone? | checker.rs:612 (`mode == Changed \|\| opts.audit`) |
| Is advice shown, given once, or dropped? | readers.rs:143-145 (`mode==All && scope==All` / `mode==Changed`); builtins/whole.rs:129 (`mode == Turn`); machinery.rs:276, 290 (`inv.turn()`) |
| Which advise/ratchet modes are listed? | checker.rs:1029-1033 (`edit \|\| audit`, `audit && NoIncrease`) |
| May the run write files? | checker.rs:1499 (`keep = Changed \| Since`); builtins/lock.rs:324, 370 (relock only off-CI, message differs at `Changed`); keys.rs:170 (offer `setup` only at `Turn`); scratch.rs:67-72 (mutates the rule) |
| May it download tools? | checker.rs:2060 (env); forge-cli/hook.rs:110-115 (`download` true for outside files at post-edit); provisioning.rs:94 (reads env back) |
| Use `changed_run` or `run`? | checker.rs:1489 |
| Compare a failure with the base? | checker.rs:1659, 1825 (`phase == PostEdit` → note) |
| Compute a branch change? | checker.rs:1260-1261 (`phase == Stop && mode ∈ {Changed, Turn}`) |
| Is there a base at all? | checker.rs:1446, 2045, 2197; change.rs:146, 441, 471; readers.rs:211, 387; keys.rs:48; files.rs:67; lock.rs:70 (`mode==All \|\| scope==All`: the *same* fact from two encodings); repo.rs:146; machinery.rs:84 |
| Is this the agent's turn? | builtins/mod.rs:110 (`scope==Turn && snapshot.is_some()`); tests.rs:123; related.rs:271 |

That makes **≈35 sites** and **4 translation tables**.

**Illegal states it allows today:**

1. **After an edit, before the first prompt, the run is a "commit".**
   `ChangeSet::for_files_excluding` uses `Mode::Changed` when there is no snapshot
   (change.rs:343). Every site that reads `Changed` as "commit" then treats an after-edit run
   as a commit:
   - readers.rs:145 returns the reader's advice the way a commit does;
   - lock.rs:370 would tell the agent "Add it and commit again.";
   - checker.rs:612 picks the commit exit code.

   `Mode` conflates *what the base is* with *who asked*.
2. **Download policy has two sources.** For outside files after an edit, forge-cli passes
   `download = true` (hook.rs:115), so the checker's own `missing_tool` may install a tool.
   The builtin subprocesses do not get that permission: `FORGE_TOOL_DOWNLOAD` is set only when
   `phase == Stop` (checker.rs:2060). The comment "installed on first use, as at Stop" holds
   only because `has_tool` happens to install the tool before the builtin looks for it.
3. **`Options { phase: PostEdit, audit: true }` and `staged: true` with `Mode::Since` can be
   built.** `staged` means something only with `Mode::Changed` (change.rs:244).
4. **An unknown `FORGE_MODE` reads as the whole project** (context.rs:55). An unknown
   `FORGE_SCOPE` reads as `Scope::All` too (builtin.rs `from_env`).

### 1.2 Change and Base

`ChangeSet` (change.rs:105) is the closest thing to a real concept: it holds the changed,
existing, deleted and inbase files and the added lines. What it lacks is a typed **Base**:

- `base_rev: Option<String>`, `snapshot: Option<PathBuf>` and `mode` together say what the base
  is, and `base_name()` (change.rs:159) re-derives a label from `mode`.
- `all: Option<Vec<String>>` is `Some` only when `mode == All`. The "whole project" is a
  separate *coverage*, not a change, yet `on_added` special-cases it (change.rs:146), as do
  `scope_files` (change.rs:140) and checker.rs:1446.
- The branch change reuses `Mode::Since(r)` (change.rs:312), so a branch change passes itself
  off as a `--since` run.
- **The turn snapshot's on-disk layout** (`head`, `dirty` = `path\thash|-`, `files/`) is read
  by hand in change.rs:201, 335, 379, 536; forge-hooks/events.rs:917-940 (`base_copy`);
  testedit.rs:183-193; review.rs:256-262; forge-guard/ctx.rs:62; snapshot.rs:228. That is
  **6 independent parsers of one format in 4 crates**. After-edit relock (events.rs:917)
  rebuilds "the file as it was at the start of the turn", which `ChangeSet::base_copy` already
  provides.

### 1.3 Rule, Enforcement, and what is effective here

The pack DTO `Rule { enforce: Vec<Target>, … }` (model.rs:544) is used **as is** at run time,
after a lossy round trip through the plan:

1. forge-render `plan_rule` (rules.rs:~250-520) decides what enforces each target. It records
   the result as **`enforced: Vec<String>` / `not_enforced: Vec<String>`**, sentences for the
   person, next to typed copies (`astgrep: Option<Placed<…>>`, `checks: Vec<Placed<…>>`,
   `greps`, `guards`, `audits`).
2. forge-check `select::active_rule` (select.rs:79-120) then **re-joins** the planned targets
   to the rule's `enforce` by struct equality (`st.checks.iter().find(|p| p.target == *c)`,
   select.rs:96, 106). It re-derives which targets are kept (`st.astgrep.is_some()`,
   `!st.greps.is_empty()`), and stores placement as `check_dirs: BTreeMap<usize, …>` keyed by
   the **index into `rule.enforce`**, so the index layout is a contract.
3. The checker **re-synthesizes** the keys and file checks from the index again
   (checker.rs:376-387, and once more in `check_change` at 563-575 to list check ids).

`synthesized_checks` / `synthesized_at` are called at forge-render/rules.rs:~300,
select.rs:79-97, checker.rs:376-383 and checker.rs:567-571: **4 computations of one derived
fact**.

**Level validity** ("project-level only") is decided at plan time by four inline warnings
(rules.rs: behaviour ~285, ast-grep ~358, check ~456, grep ~496). It is a static property of
the target kind, known at load time.

**Kind sniffed from shell text** (the enforcement's *real* kind is a builtin name hidden in a
command string):

- checker.rs:682 — `c.commands().all(|cmd| cmd.contains("forge_advise"))` decides
  "relative / not applicable";
- forge-cli/hook.rs:161 — `cmd.contains("forge_test_edits")` finds the test-edit rule;
- checker.rs:1363-1369 — `fix_command` parses `forge_do <tool> <op> {files}` by splitting on
  whitespace;
- checker.rs:718, 794, 1496 — `contains("{files}")` decides whether a command takes files.

**Behaviour** is a predicate (`Rule::is_behaviour`, model.rs:604). Its consumers filter
`enforce` again and must cope with the other 10 kinds:

- forge-hooks/rules.rs `file_rules` (`filter(!is_behaviour)` then `Target::Permission … via == Hook`);
- `behaviour_rules` (keeps `Guard | Permission(Hook)` into **`targets: Vec<Target>`**);
- behaviour.rs `target()` (`_ => false`, `_ => Decision::Ask` for kinds that cannot be there);
- `history: None` encoded as `Class::Kind(0)`, meaning "every call counts" (behaviour.rs `check`);
- "a role with no files" encoded as `files: Some(vec![])` and tested by `inert()`.

### 1.4 Phase (stage) traits

`Stage { Format, Lint, Codegen, Typecheck, Migration, Test }` is a bare enum. What each phase
*means* is spread across the code:

| Trait | Sites |
|---|---|
| failure header text | checker.rs:325-334 |
| output is per-file diagnostics | checker.rs:1760; diagnostics.rs:325-331 (`attributed(stage, whole)`: Format only when whole) |
| findings cap 25 for tests, else 15 | checker.rs:1634 |
| errors elsewhere compared by diagnostic diff vs base re-run | checker.rs:1603 |
| missing-dependency split (environment, not change) | checker.rs:1555 |
| runs after an edit (format silently, fix, lint) | checker.rs:705, 708, 743, 779, 2396 |
| may run on scratch files (reports diagnostics, never rewrites) | scratch.rs:51 |
| typecheck languages for the engine | forge-hooks/rules.rs:292; engine.rs:138 |
| `format_stdin` / `config_files` only for some stages | validate.rs:272, 285 |
| format examples run as whole-project | examples.rs:274 |
| a readers' format check exists | readers.rs:498 |

That is about **20 sites**. Each new phase-specific behaviour has so far meant another
`if stage == …`.

### 1.5 The outcome of running one rule

`CheckResult { Pass, Fail(Vec<Finding>), Advice(Vec<Finding>) }` (checker.rs:216) has no case
for "did not run". `check_ran` (checker.rs:1444-1640) returns `CheckResult::Pass` for:

1. not triggered: `when_changed` matched nothing (1462);
2. no files in scope (1471);
3. missing tool, with a note (1478);
4. fact gate unmet, with an optional note (1485);
5. budget spent, with a note (1512);
6. could not start, with a note (1528);
7. Forge's own files only, with a note (1592);
8. warnings only, with a note (1612);
9. typecheck failures all environmental (1569);
10. exit 0.

The "which rules actually checked something" set (`Outcome.checked`) is therefore tracked
**beside** the result (`run.ran(c.id())` at 1486; `ran` sets in `step_forbid`). In an audit it
is **repaired by reading the notes back**: checker.rs:657-665 filters notes of kind
`NotApplicable` to remove rules from `checked` (commit 034916ca). Whether a rule is
"applicable to the whole project" is computed by `not_applicable` (checker.rs:673-700) from
target modes and a `"forge_advise"` substring.

### 1.6 Attribution (whose finding is it?)

The question "is this finding the change's?" is answered in nine places:

1. `diagnostics::attributed(stage, whole)` (diagnostics.rs:325): whether to attribute at all.
2. `diagnostics::attribute` → `Attribution { Changed, Other, Forge, Warnings, None }`
   (diagnostics.rs:309).
3. `check_ran` dispatch over `Attribution × stage × all` (checker.rs:1586-1631).
4. `base_compare`: re-run on the base tree and diff lines without digits (1648-1742).
5. `typecheck_compare`: diagnostic keys diff (1804-1877).
6. The **`FORGE_ATTRIBUTED` marker file**: a builtin says "already attributed"
   (checker.rs:1578, keys.rs:217, lock.rs:318, readers.rs:147, whole.rs:121).
7. `readers::read`: `attribute`, `unattributed`, `whole` flags (readers.rs:209-214, 306-321)
   and `own_files` (readers.rs:327).
8. The branch "own" filter in `run_check` (checker.rs:1297-1311).
9. **forge-hooks `typecheck`** (events.rs:729-856), a whole separate after-edit typecheck
   pipeline:
   - it has its own attribution ("no base copy: every error counts");
   - its own cap (20);
   - its own missing-dependency split, which uses **`Adapters::builtin()`**
     (events.rs:828), not the repository's adapters, while the checker uses
     `Adapters::of(&self.root)` (checker.rs:1559).

   The two disagree as soon as a repository has its own adapter.

### 1.7 Disposition of a finding

Several things decide whether a finding the agent sees blocks, is advice, or is dropped.

**Severity** is mostly typed. But a builtin's *advice-only* result is printed **as an error
without its prefix**: `builtins::finish` (mod.rs:255-270) does this and creates the
`FORGE_ADVISED` marker file (mod.rs:279). The checker turns it back into advice when the marker
exists (checker.rs:1313-1323). The same round trip happens in `forge_once`
(machinery.rs:283-286). Severity is lost through the protocol and rebuilt from a side channel.

**Accept** has 12 sites and 3 matcher semantics:

| Site | What it matches with |
|---|---|
| checker.rs:1201 `accepted`, 1207 `accepts` | `Accept::holds` (file glob + `Loose{message:true}`) |
| checker.rs:1215 `drop_accepted` | same |
| checker.rs:608 final `retain` | same |
| checker.rs:1008 step_counts | same, multi-path |
| checker.rs:1105 step_forbid | same |
| checker.rs:2402 `cap(…, accepted)` | same, called ×6 |
| checker.rs:2066-2071 writes `accepted.<rule>` | **only `change` strings: the `file` glob is dropped**, so builtins never see file accepts |
| forge-core builtin.rs:117 `BuiltinCtx::finish` | `accepts(…, ACCEPT_ENTRY)` |
| builtins/keys.rs:73 `accepted` | `Loose{message:true}` |
| builtins/mod.rs:257 `finish` → `keys::accepted` | same |
| readers.rs:118-122 | **`*a == text \|\| a.contains(&text)`**: a third semantic, and it applies only when the reader has a `hint` |
| forge-extensions/support/accepting.rs:33 | its own `Loose` |

**Scope** (does the rule judge this file?) is decided before running, by `RuleScope::matches`
at checker.rs:711, 747, 800, 950, 1045, 1465 and 2396. It is decided again *after* running, by
`within_paths` (checker.rs:1191, applied at 608). And again for scratch files, by
`Scratch::keeps` (scratch.rs:85), which **parses the diagnostic code out of the message's first
line**, because `Finding` has no `code`.

**Caps and budgets** (16 numbers):

- 15: checker.rs:829, 1349, 1581, 1624, 1638, 1700, 1826…;
- 25 for tests: checker.rs:1634;
- `usize::MAX` in an audit: checker.rs:160;
- 20: events.rs:534, 548 (`agent_text(20)`), 806 (typecheck lines), 416 (`EDIT_FILES_MAX`);
- 40 lines and 6000 chars: events.rs:1046, 1072-1084;
- 40: forge-cli/check.rs:434;
- budgets 300 / 1800 / 45 s: checker.rs:142, 153, 177;
- 60 s and 120 s waits in events.rs:752, 781.

**"Advice once"** has three mechanisms:

- `not_reported(snapshot, rule, texts)`: whole.rs:141, machinery.rs:280;
- the Stop hook writes the tree hash to `pass` after showing advice (events.rs:1054-1059);
- the batch hold for after-edit findings (batch.rs).

**Status** is recomputed after the steps: checker.rs:604-623 downgrades `Fail` to
`AdviceOnly`/`Pass` when the final accept/paths filter removed errors. The steps had already
decided `failed` on unfiltered findings, so the status is fixed up after the fact.

### 1.8 The checker↔builtin contract

A builtin is a subprocess. Its input is:

- 17 env vars: `FORGE_ROOT, BASE, CHANGED, RULE, SCOPE, NOTES, ACCEPTED, FILES, SNAPSHOT,
  ADVISED, ATTRIBUTED, ROLES, ADDED, CHECK_RULE, CHECKS, MODE, WS_ROOT, TMP`, plus
  `TOOL_DOWNLOAD`;
- 8 side files written per run or check (`roles.json`, `checks`, `changed`, `existing`,
  `deleted`, `inbase`, `added`, `rule.<id>.json`, `accepted.<id>`), plus the `base` symlink.

Its output is:

- **text** findings on stdout, which the checker parses back with `findings_of` and the
  adapters' formats;
- notes as JSON lines in `FORGE_NOTES`;
- notes as `forge:<rule> text` lines on stdout, "the old protocol" (checker.rs:1982-1993),
  still used by 4 pack rules;
- two marker files, `advised` and `attributed`;
- the exit code.

Fix commits keep landing here (§2): `<path>:0` (b755d6f5), trailer lines and the cap counter
glued to findings (c67c97fe), launcher total lines (034916ca, 9d68496e).

### 1.9 The turn gate (Stop loop)

`stop_check` (events.rs:968-1069) is a state machine whose state lives in five files:

- `pass` / `fail` hold a tree hash;
- `fail.reason`;
- `blocks` is a counter capped by `MAX_BLOCKS = 3`;
- `ended` is written by `stop()`.

Its inputs are `stop_hook_active` and whether a snapshot exists. Its transitions are a chain of
`if`s:

- nothing changed since the prompt → silent;
- `pass == hash` → silent;
- `count >= MAX` → note + silent;
- `same_failure && reason exists` → note + silent;
- `Fail && fails()` → block;
- `AdviceOnly && has_findings` → write pass + block;
- anything else → pass.

The note texts double as documentation of the states.

### 1.10 Guard, permission and behaviour decisions

- The hook cache stores `decision: String` (forge-hooks/rules.rs `StoredFileRule`), although
  `forge_packs::model::Decision { Deny, Ask }` exists (model.rs:72). `file_rule` compares
  strings with `hit("deny")` and `hit("ask")` (guard.rs:295-301).
- **Deny-before-ask precedence** is implemented three times: guard.rs:295-301,
  behaviour.rs `target()` (`[Decision::Deny, Decision::Ask].into_iter().find_map(…)`), and the
  guard set in forge-guard.
- `FileRule::parse(&f.rule)` runs on every call, for every rule (guard.rs:298;
  behaviour.rs `target()`): a parse at use time, not at load time.
- `user: bool`, `mine: bool` and `checks: bool` thread the actor through `pre_tool_use`
  (guard.rs:19-101). "Is this Forge's reviewer?" is asked again in events.rs:443 and 735.
- **after_edit (sync)** runs in forge-hooks/events.rs:857-894 (`relock`), with its own process
  spawning and its own base copy. The `lock` builtin also relocks at turn time (lock.rs:366),
  and keys `setup` writes offer edits at turn time (keys.rs:163-205). That makes three places
  where a rule *writes* the project's files, each with its own gating.

---

## 2. Fix-on-fix: what each patched branch was compensating for

| Commit | What it patched | The branch it added | Really compensating for |
|---|---|---|---|
| **edef8c97** Advice at commit shown, exit 0 | checker.rs `exit = if AdviceOnly && mode == Changed {0}`; whole.rs `if check.mode == Changed` | 2 branches on `mode` | **Missing RunPolicy** (#1): "advice is shown and never refuses" is a property of the Commit trigger. Decided in the wrong place (exit code computed in the checker, advice routing in a builtin). |
| **ce573ce3** (the next day) Advice at commit: a reader's only | moved the `Changed` branch from whole.rs to readers.rs:145 | 1 branch moved, 1 deleted | Same missing policy. Two producers of advice (reader vs extension) needed **different** policies, and with no policy object the fix was to move an `if`. Fix on fix. |
| **034916ca** Audit: `checked` leaves out not-applicable rules | checker.rs:657-665 filters notes by kind to fix `checked`; `without_totals` before `failure_findings` | 2 | **Missing RuleRun outcome** (#5): "ran / not applicable" lives in notes. Also the **text protocol** (#8): a launcher's total line became a finding. |
| **9d68496e** Audit round 2 | adapters' `totals`, `messages[].info`, "what ran is said", `prose: true` | ~6 branches across checker / diagnostics / output | Mostly **text protocol / output shape** (#8). `prose` is pack data (fine). "What ran" is the missing RuleRun (#5) again. |
| **c67c97fe** Trailer line and capped count belong to a finding; accepts before cap | `findings_of` folds non-located lines into the last finding; `cap` takes an `accepted` closure | 2 + signature change at 6 call sites | **Untyped findings across the process boundary** (#8) and **no fixed disposition order** (#7): accept-then-cap order was implicit, so it was wrong. |
| **b755d6f5** A whole-file finding is written `<path>:0` | builtins/mod.rs `finish` sets `line = Some(0)`; forge-core `accepts` gains a `:0` form | 2 | **Text protocol** (#8): `Location::File { line: None }` cannot survive `path message` text. The `:0` is an encoding hack that then leaked into the accept matcher. |
| **344b7712** Lock-sync findings at the lock file | lock.rs: `.at(lock)` and wording per mode | 2-3 | **Missing Location type** (a finding about a file vs about nothing) plus RunPolicy (#1): `if mode == Changed` picks the agent message. |
| **0f42b7ee** Stop checks only the project's files; outside → advice; `scope.paths` anchored | checker.rs `within_paths` after the run; hook.rs routing | 2 + a post-hoc filter | **Scope decided after running** (#7): `scope.paths` should restrict the files a rule is *given*, not filter its findings afterwards. Also **missing Place** (repo / outside / scratch) as part of the trigger (#1). |
| **66122a92 → 606f8a4e → cab3c1d1** Scratch files: three successive commits | scratch.rs: select rules; keep only diagnostics runners; strip `fix_run`; parse the code from the message | ~5 branches + **mutating `rule.enforce`** | **Missing WritePolicy** (#1): "this run must not write" is expressed by deleting `fix_run` from a copy of the rule. **Missing `Finding.code`**: the code is re-parsed from text. Three commits to converge = the concept was never named. |
| **ecd2bfac** Nothing is written in a commit or in CI | checker.rs:1499-1525: keep/restore files under an `RwLock`, `rewritten` out-param, `check_attributed` | ~6 | **WritePolicy** (#1) again, a third encoding (after post-edit format-in-place and scratch's stripped fixes). |
| **82bfb0cc** Ctrl-C at commit; a package's format command | shell.rs interrupt; `fix_command` parses `forge_do x y {files}` and computes `cd` per dir | ~5 | Partly real (signals). `fix_command` compensates for **commands as strings**: the enforcement does not know its own tool and operation, so it re-parses the shell text (#3). |
| **307ade71** The commit check reads the staged files | `Options.staged`, `compute_staged`, `Mode::Changed if staged` | 3 | **Missing Trigger::Commit** (#1): a bool that means something only with one `Mode` variant. |
| **8cfcf4c3** Installed dependency's unresolved import | missing.rs | 1-2 | Legitimate domain refinement, but in **2 copies** (checker vs hooks typecheck, #6.9), with different adapters. |
| **3fd8febc → 66122a92** (scope.scratch semantics changed twice in a week) | packs + scratch.rs | data | The decision belongs in pack data (`scope.scratch`). Good: the second change was data only. |

**Tally of the ~25 branches the sampled fixes added:**

- missing RunPolicy / Trigger: **9**;
- untyped protocol / finding location: **6**;
- missing RuleRun outcome: **2**;
- disposition order / accept: **2**;
- commands as strings: **2**;
- genuine new domain facts (signals, unresolved imports, prose, scratch membership as data): **~4**.

Most of these fixes would not have been needed (or would have been one table entry) if
Trigger/RunPolicy, RuleRun, a typed builtin result and `Finding { code, location }` had
existed.

---

## 3. Target domain model

### 3.1 Overview

```
                     composition root (forge-cli: argv, hook input, FORGE_* env)
                                        │  parses once
                                        ▼
  Trigger ──policy()──▶ RunPolicy        Change (Base + files + added)   Repo (Adapters, Formats, Roles, Tools)
      │                      │                     │                             │
      └──────────────┬───────┴─────────────────────┴─────────────────────────────┘
                     ▼
            Plan = Vec<CompiledRule>      (load: DTO Rule → CompiledRule, once; level/kind checks there)
                     │
                     ▼  Pipeline::run(trigger, change, plan)
   ┌────────────── Steps (ordered, policy says which & whether to stop) ─────────────────┐
   │ 1 Deletions/Ratchets  2 Patterns (forbid/advise)  3 Phases: Format→Lint→Codegen→   │
   │                                                     Typecheck→Migration→Test       │
   │ each enforcement:  Selection ──▶ Execution ──▶ RuleRun ──▶ Vec<Candidate>          │
   └─────────────────────────────────────────────────────────────────────────────────────┘
                     │
                     ▼  Dispositions (ONE module, fixed order):
             scope → attribution → accept → severity-by-policy → once-per-turn → cap
                     │
                     ▼
            Verdict { status, findings, notes, ran: RuleLedger }  ──▶ exit code (policy)
                                                                  ──▶ TurnGate (hooks)
```

### 3.2 Trigger and RunPolicy: one table instead of ~35 ifs

```rust
/// Who asked for the run. Built once, at the composition root.
pub enum Trigger {
    /// PostToolUse: the files an edit touched.
    AfterEdit { place: Place },
    /// Stop: what the turn changed.
    TurnEnd,
    /// `forge check --changed` from the pre-commit hook: the index as staged.
    Commit,
    /// `forge check --since <ref>`: CI on a pull request.
    Review,
    /// `forge check --all`: the full report.
    Audit,
}

/// Where the judged files are.
pub enum Place { Repo, Outside, Scratch }

/// Everything a run may do, derived from the trigger in ONE function. A new kind of run is
/// a new row here; no other code matches on Trigger.
#[derive(Clone, Copy)]
pub struct RunPolicy {
    pub steps: Steps,               // AfterEdit: EditSteps; others: AllSteps
    pub on_failure: OnFailure,      // StopAtFirst | RunAll (Audit)
    pub writes: WritePolicy,        // InPlace (AfterEdit Repo, TurnEnd) | Never(RestoreAndReport) (Commit, Review)
                                    // | Never(Silently) (Scratch) | Never(N/A) (Audit)
    pub downloads: bool,            // tools may be installed (TurnEnd, Commit?, Audit, AfterEdit Outside)
    pub advice: AdvicePolicy,       // OncePerTurn | ShowNeverBlock (Commit) | ListAll (Audit) | Drop (Review)
    pub listed: ListedModes,        // Forbid; +Advise (AfterEdit, Audit); +NoIncrease (Audit)
    pub elsewhere: ElsewherePolicy, // CompareWithBase | DeferToTurnEnd (AfterEdit)
    pub branch_checks: bool,        // TurnEnd, Commit
    pub caps: Caps,                 // { findings: 15, test_findings: 25 } | Caps::NONE (Audit)
    pub budget: Duration,           // 45 s | 300 s | 1800 s
    pub fixes: Fixes,               // Apply (AfterEdit Repo) | Never (Scratch, everything else)
}

impl Trigger {
    pub const fn policy(&self) -> RunPolicy { /* the table, §3.2.1 */ }
}
```

#### 3.2.1 The policy table (this *is* the spec)

| | AfterEdit(Repo) | AfterEdit(Outside) | AfterEdit(Scratch) | TurnEnd | Commit | Review | Audit |
|---|---|---|---|---|---|---|---|
| steps | edit | edit | edit (diagnostics only) | all | all | all | all |
| on_failure | — | — | — | stop | stop | stop | run all |
| writes | in place | in place | never | in place | restore + finding | restore + finding | never |
| fixes | apply | apply | never | — | — | — | — |
| downloads | no | yes | yes | yes | yes | yes | yes |
| advice | once per turn | **advice only** (0f42b7ee) | once | once per turn | show, never block | drop | list |
| listed modes | forbid, advise | forbid, advise | forbid | forbid | forbid | forbid | forbid, advise, no-increase |
| elsewhere | defer | defer | defer | compare base | compare base | compare base | n/a |
| caps | 15/25 | 15/25 | 15/25 | 15/25 | 15/25 | 15/25 | none |
| budget | 45 s | 45 s | 45 s | 300 s | 300 s | 300 s | 1800 s |
| exit on advice only | — | — | — | 4 | **0** | 4 | **0** |

Every row is an `if` today; the table cells are its file:line sites in §1.1. The table
**makes the after-edit-before-a-prompt case unambiguous**: it is `AfterEdit`, whatever its
base is.

### 3.3 Change and Base

```rust
/// What the change is compared with. The label for people is a method, not a match elsewhere.
pub enum Base {
    Head { rev: Option<Rev> },           // None: before the first commit
    Turn(TurnSnapshot),                  // the start of the agent's turn
    MergeBase { reference: String, rev: Rev },
    BranchStart { default: String, rev: Rev },
}

/// The ONE reader of the snapshot layout (head, dirty, files/). Used by forge-check,
/// forge-hooks (relock, test-edit, review) and forge-guard.
pub struct TurnSnapshot { dir: PathBuf, head: Option<Rev>, dirty: BTreeMap<String, DirtyEntry> }
pub enum DirtyEntry { Deleted, Blob(Hash) }
impl TurnSnapshot {
    pub fn open(dir: &Path) -> Result<Self, SnapshotError>;
    pub fn base_copy(&self, path: &str) -> BaseCopy;   // Absent | File(PathBuf) | Blob { rev, path }
}

/// What a run judges.
pub enum Coverage {
    Change(Change),          // changed/existing/deleted/inbase + AddedLines, vs a Base
    Whole(ProjectFiles),     // --all: every file; NO base, no added lines (unrepresentable, not checked)
}
pub struct Change { pub base: Base, pub files: ChangedFiles, pub added: AddedLines, base_tree: TempDir }
```

The legal pairs come from the trigger:

| Trigger | Coverage |
|---|---|
| `AfterEdit` | `Change { base: Turn \| Head }` |
| `TurnEnd` | `Change { base: Turn \| Head }` |
| `Commit` | `Change { base: Head }` built from the index |
| `Review` | `Change { base: MergeBase }` |
| `Audit` | `Whole` |

A `ChangeSource` enum (`Edit(files)`, `Turn`, `Index`, `Since(ref)`, `All`) replaces
`compute_excluding` / `compute_staged` / `for_files_excluding` / `branch_excluding` and the
`staged: bool`.

### 3.4 CompiledRule and Enforcement: parse, don't validate

The DTO (`forge_packs::model::Rule`/`Target`) stays the file format. **One compile step**
turns it into the run-time model, at load time (forge-packs or a new `forge-rules` crate). The
plan then decides *effectiveness here* on the compiled form.

```rust
pub struct RuleId(String);                         // validated `a/b(/c)*`

pub struct CompiledRule {
    pub id: RuleId,
    pub description: String,
    pub scope: Scope,                              // language + files + paths + scratch, roles resolved
    pub gate: Option<FactGate>,                    // `when`: deps/facts; its note
    pub review: Option<String>,
    pub enforcements: Vec<Enforcement>,            // keys/file targets ALREADY folded into a Run
    pub examples: Option<Examples>,
}

pub enum Enforcement {
    Pattern(Pattern),             // ast-grep and grep: matched by Forge on lines
    Run(RunCheck),                // `check`, and the synthesized keys/files checks
    ToolConfig(ToolExpectation),  // `tool`: audited at apply; stands in for Pattern when present
    Guard(GuardSpec),             // PreToolUse Bash
    Permission(Permission),       // settings entry, or hook-decided with a reason
    Sandbox(SandboxEntry),
    Behaviour(Behaviour),         // history and/or once: hook-decided from the session's calls
    Sync(Sync),                   // after_edit: a derived file kept in sync
}

/// What a match means: absolute or relative to the base.
pub enum Judgement {
    Forbid,
    Advise,
    Ratchet(Direction),           // no-increase / no-decrease
}
pub enum Direction { NoIncrease, NoDecrease }
impl Judgement {
    pub const fn relative(self) -> bool { matches!(self, Judgement::Ratchet(_)) }
    pub const fn severity(self) -> Severity { match self { Judgement::Advise => Severity::Advice, _ => Severity::Error } }
}

pub struct Pattern { pub engine: PatternEngine, pub judgement: Judgement, pub prose: bool }
pub enum PatternEngine { AstGrep(AstRule /* compiled, typed where_ */), Grep(GrepRule /* compiled */) }

pub struct RunCheck {
    pub phase: Phase,
    pub whole: Command,                     // `run`
    pub per_files: Option<FilesCommand>,    // `changed_run`: holds {files} — checked at load
    pub fix: Option<Fix>,                   // fix_run (+ fix_lints)
    pub format_stdin: Option<FileCommand>,  // only if phase.traits().formats — load-time
    pub trigger: Option<GlobList>,          // when_changed, roles expanded
    pub base: BaseScope,                    // Change | Branch
    pub timeout: Option<Duration>,
    pub judgement: Judgement,               // Advise for forge_advise/forge_once checks: no string sniffing
    pub relative: bool,                     // compares with base (keys ratchet, pair, immutable): one field, set at compile
    pub fix_hint: Option<Operation>,        // `forge_do <tool> <op>` parsed at load (fix_command no longer splits text)
}

/// A command whose files are given: `{files}` is proven present by its type.
pub struct FilesCommand(Command);

pub struct Behaviour { pub counting: Counting, pub deciders: Vec<Decider> }
pub enum Counting { EveryCall, History(History) }          // replaces `None => Class::Kind(0)`
pub enum Decider { Guard(GuardSpec), File { rule: FileRule /* parsed once */, decision: Decision, reason: String } }
pub enum FileSet { Globs(GlobList), Empty /* a role with no files: matches nothing */ }  // replaces Some(vec![]) + inert()
```

**Load-time rejections** (from `validate.rs` and the plan's warnings). Each was an inline
check before:

- A target kind's levels are a property of the kind: `Enforcement::levels() -> &[Level]`.
  This removes the four "project-level only" warnings (rules.rs).
- `per_files` without `{files}` is rejected, so `contains("{files}")` goes away
  (checker.rs:718, 794, 1496).
- A builtin call's role (advise, once, test_edits) is read **once** from the command's AST
  when compiling, into `judgement` / `role: Option<RunRole>`. This removes checker.rs:682 and
  forge-cli/hook.rs:161.

**Placement and effectiveness**: the plan maps `CompiledRule` to `PlacedRule`. It no longer
produces sentences:

```rust
pub struct PlacedRule {
    pub rule: Arc<CompiledRule>,
    pub audience: Audience,                         // Project | JustMe  (Decided)
    pub dirs: Placement,                            // Root | Packages(Vec<Dir>)
    pub effective: Vec<Effective>,                  // one per enforcement, same order, no index maps
}
pub enum Effective {
    Enforced { placement: Placement },
    StoodInFor { by: ToolName },                    // ast-grep covered by a configured tool
    NotEnforced(NotEnforced),
}
pub enum NotEnforced {
    EmptyRole(Vec<RoleName>), SwitchedOff { pack: String, reason: String }, ToolNotConfigured(ToolName),
    ExtensionInactive { ext: String, pack: String }, MissingTypeDeps(Vec<String>), OtherOs,
}
impl Display for NotEnforced { /* the status sentences live HERE, once */ }
```

`select::active_rule` (select.rs:79-120), `ActiveRule.check_dirs: BTreeMap<usize,_>` and the
four `synthesized_*` calls are gone. The checker iterates `effective` directly.

### 3.5 Phase traits: one table

```rust
pub enum Phase { Format, Lint, Codegen, Typecheck, Migration, Test }

pub struct PhaseTraits {
    pub header: &'static str,                // "The type check failed:"
    pub output: OutputShape,                 // Diagnostics | Failure
    pub attribute_by_file: AttributeWhen,    // Always (lint, typecheck) | WholeRunOnly (format) | Never
    pub elsewhere: Elsewhere,                // DiagnosticDiff (typecheck) | RerunOnBase (others)
    pub environment_errors: bool,            // typecheck: split missing deps out (§10.4)
    pub after_edit: AfterEditRole,           // FormatSilently | FixThenLint | NotRun
    pub reports_diagnostics: bool,           // eligible for scratch files
    pub cap: CapKind,                        // Findings | TestFindings
    pub allows_format_stdin: bool,           // load-time validation
    pub allows_config_files: bool,
}
impl Phase { pub const fn traits(self) -> PhaseTraits { /* one match */ } }
```

All ~20 sites of §1.4 read `phase.traits().x`. A new phase is one new row in this match.

### 3.6 Execution and RuleRun: the outcome of one rule is a value

```rust
/// What became of one enforcement in this run. The ledger of these replaces `checked`,
/// the NotApplicable-note repair, and the 10 `return CheckResult::Pass`.
pub enum RuleRun {
    NotTriggered,                         // when_changed matched nothing / no files in scope
    NotApplicable,                        // relative judgement under Coverage::Whole
    Skipped(Skip),
    Ran(RunResult),
}
pub enum Skip {
    MissingTool(ToolLabel),
    FactUnmet { note: Option<String> },
    BudgetSpent { after: Duration },
    CouldNotStart(String),
    DoesNotCompile(String),
    NeedsTypes,
}
pub enum RunResult {
    Clean,
    OnlyWarnings,
    OnlyForgeFiles,
    OnlyEnvironment(Vec<MissingDep>),
    Found(Vec<Candidate>),
    TimedOut { after: Duration, excerpt: String },
}
impl Skip { pub fn note(&self, rule: &RuleId) -> Note { /* the sentences live here */ } }
```

`check_ran` turns into a **pipeline of small total functions**, each returning early with a
*variant* rather than an `if` + note + `Pass`:

```rust
fn run_one(&self, cx: &RunCx, e: &PlacedRun) -> RuleRun {
    let sel = match select_files(cx.coverage, e) { Selection::None => return RuleRun::NotTriggered, s => s };
    if let Err(skip) = self.ready(e) { return RuleRun::Skipped(skip) }      // tools + gate
    let cmd = e.check.command_for(&sel, cx.policy);                          // Whole | PerFiles
    let exec = cx.write_guard(cmd.writes(), || self.exec(cx, e, &cmd));      // policy.writes decides
    let out = match exec.exit { Exit::Ok => return RuleRun::Ran(RunResult::Clean), /* … */ };
    RuleRun::Ran(classify(e.check.phase.traits(), out, cx))                  // §3.7
}
```

### 3.7 Candidates, Attribution and Disposition: one ordered module

```rust
/// A finding before the run decides what it means.
pub struct Candidate {
    pub rule: RuleId,
    pub location: Location,
    pub message: String,
    pub code: Option<String>,          // the tool's code (B006, unused-awaitable): no re-parsing (scratch.rs:85)
    pub severity: Severity,            // from the Judgement / reader / builtin, typed end-to-end
    pub origin: Origin,
}
pub enum Location {
    File { path: RepoPath, line: Option<u32> },   // `line: None` = about the file: no `:0` hack
    Files(Vec<RepoPath>),                          // a count over several files (ratchet)
    Nowhere,                                       // a failure naming no file
}
pub enum Origin {
    AddedLine,
    ChangedFile,
    CausedElsewhere,                               // after base comparison
    SelfAttributed,                                // builtin/reader compared with base itself
    Unlocated,
    WholeProject,
}

/// What became of a candidate. The ONLY place that decides blocking.
pub enum Disposition {
    Blocks,
    Advice,
    Accepted(AcceptRef),
    OutsideRuleScope,
    AlreadySaid,
    BeyondCap,
    NotTheChanges,
}

pub struct Dispositions<'a> { policy: RunPolicy, accepts: &'a AcceptSet, said: &'a AdviceLedger, plan: &'a Plan }
impl Dispositions<'_> {
    /// Fixed order: scope → attribution → accept → severity-by-policy → once → cap.
    pub fn settle(&self, run: Vec<Candidate>) -> Settled { … }
}
```

This absorbs:

- the 12 accept sites (one `AcceptSet::holds(&Candidate)` with one semantics, applied once;
  builtins get no `accepted` file at all);
- `within_paths` (scope is applied to the files *given* and once more here, typed);
- `Scratch::keeps` (`policy` + `code`);
- `cap(…, 15)` ×11;
- the advised marker;
- the three "advice once" mechanisms (one `AdviceLedger` on the `TurnSnapshot`);
- the status fix-up at checker.rs:604-623 (status is computed *after* dispositions, so it is
  never patched).

### 3.8 The checker↔builtin contract: typed both ways

```rust
/// Written once per check as JSON (fd or one file): replaces 17 env vars + 8 side files.
#[derive(Serialize, Deserialize)]
pub struct CheckRequest {
    pub rule: CompiledRuleRef, pub trigger: Trigger, pub coverage: CoverageView,   // base dir, changed, added
    pub files: Vec<RepoPath>, pub cwd: Dir, pub ws_root: Option<PathBuf>, pub roles: RoleMap,
    pub may_download: bool, pub scratch_dir: PathBuf,
}
/// Returned by every builtin (JSON on a dedicated fd/file). Stdout stays the tool's own output.
#[derive(Serialize, Deserialize)]
pub struct CheckResponse {
    pub candidates: Vec<Candidate>,   // typed: severity, location, code survive
    pub notes: Vec<Note>,
    pub self_attributed: bool,        // replaces FORGE_ATTRIBUTED marker
}
```

The marker files (`advised.*`, `attributed.*`), `finish`'s severity rewrite, the `:0` path
convention, the trailer folding for builtin output, and the `forge:` stdout protocol (plus
the 4 pack rules still printing it) all go away. `forge_core::builtin::{Scope, BuiltinCtx}`
and `builtins::RunMode` collapse into `CheckRequest`. Shell `run:` commands stay for packs;
only the *builtins'* channel becomes typed.

### 3.9 The run as a state machine

```
Trigger ──▶ Prepared { policy, coverage, plan }
          ──▶ for step in policy.steps:            // Deletions, Ratchets, Patterns, Phase(p)…
                 Step::run(&Prepared) -> StepResult { runs: Vec<(RuleId, RuleRun)> }
                 if policy.on_failure == StopAtFirst && step.blocks() { break }
          ──▶ Settled (Dispositions)
          ──▶ Verdict { status: Status, findings, notes, ledger: RuleLedger }
          ──▶ policy.exit(status)                   // 0/1/4: AdviceOnly→0 at Commit/Audit: in the table
```

`Status` is defined once; forge-hooks' `StopStatus` is deleted.

**TurnGate** (forge-hooks), replacing the five marker files:

```rust
pub enum TurnGate {
    Open,                                            // no verdict for this tree yet
    Passed { tree: TreeHash },                       // pass (or advice shown once)
    Blocked { tree: TreeHash, times: u8, reason: String },
    Released { why: Release },                       // MaxBlocks | SameFindingsTwice | NothingChanged
}
impl TurnGate {
    pub fn on_stop(self, tree: TreeHash, continuing: bool, verdict: impl FnOnce() -> Verdict) -> (TurnGate, Output);
}
```

It is stored as **one JSON file** in the snapshot. The transitions are a `match (self, …)` that
can be tested without a filesystem.

### 3.10 Where each decision lives, exactly once

| Decision | Lives in | Today's sites removed |
|---|---|---|
| Kind of run and its powers | `Trigger::policy()` | ~35 (§1.1) |
| What the change is compared with | `Base` + `TurnSnapshot` | 6 snapshot parsers, `base_name` match |
| Does the rule apply in this repo / for whom | plan: `PlacedRule.audience`, `Effective` | select.rs re-join, `RuleStatus` strings |
| Is the enforcement effective, and why not | `Effective` / `NotEnforced` (+ `Display`) | rules.rs string pushes |
| Which files does it judge | `select_files(coverage, scope, trigger, placement)` | 7 `filter(scope.matches)` (checker.rs) + `within_paths` + `CheckCtx::scope_files` |
| Does a phase attribute by file, compare elsewhere, cap 25… | `Phase::traits()` | ~20 |
| Did the rule run, and if not why | `RuleRun` | 10 `return Pass` + notes→checked repair |
| Is a finding the change's | `Origin` set by attribution (one module) | 9 (§1.6), incl. hooks' typecheck copy |
| Accepted? out of scope? advice? once? capped? blocks? | `Dispositions::settle` | 12 accept + 16 caps + 3 once + status fix-up |
| May it write / fix / download | `RunPolicy.{writes, fixes, downloads}` | scratch rule mutation, keep/restore `matches!`, env-vs-bool download |
| Exit code | `RunPolicy::exit(Status)` | checker.rs:612 |
| Deny vs ask precedence | `Decision::PRECEDENCE` + `Decider` | 3 implementations |
| Stop loop | `TurnGate` | events.rs:968-1069 marker files |

---

## 4. Before → after, on real code

### 4.1 The exit code and advice routing (edef8c97, ce573ce3)

**Before**: three files, three encodings of "is this a commit?".

```rust
// checker.rs:611-616
let exit =
    if status == Status::AdviceOnly && (run.change.mode == Mode::Changed || opts.audit) {
        0
    } else { status.exit_code() };

// readers.rs:143-145
let audit = env.check.mode == crate::builtins::RunMode::All
    && env.ctx.scope == forge_core::builtin::Scope::All;
if audit || errors.is_empty() && env.check.mode == crate::builtins::RunMode::Changed { … }

// builtins/whole.rs:126-130
let Some(snap) = check.snapshot.as_ref().filter(|_| check.mode == RunMode::Turn) else { return r };
```

`Mode::Changed` is also what an after-edit run gets before the first prompt (change.rs:343),
so all three misfire there.

**After**: readers and builtins return typed `Candidate`s with `severity: Advice`. They do not
know the trigger.

```rust
// dispositions.rs — the only place
fn severity(&self, c: &Candidate) -> Disposition {
    match (c.severity, self.policy.advice) {
        (Severity::Error, _)                       => Disposition::Blocks,
        (Severity::Advice, AdvicePolicy::Drop)     => Disposition::NotTheChanges,
        (Severity::Advice, AdvicePolicy::OncePerTurn) if self.said.has(c) => Disposition::AlreadySaid,
        (Severity::Advice, _)                      => Disposition::Advice,
    }
}
// verdict.rs
pub fn exit(&self, s: Status) -> u8 { match (s, self.policy.advice) {
    (Status::AdviceOnly, AdvicePolicy::ShowNeverBlock | AdvicePolicy::ListAll) => 0, (s, _) => s.code() } }
```

"A reader's advice but not an extension's" (ce573ce3) becomes a field on the candidate's
producer (`ReaderAdvice` vs `TurnAdvice`) or a pack datum on the reader, never an `if` on the
mode.

### 4.2 Severity through the builtin protocol (the advised marker)

**Before**: advice is printed as an error, then fixed back up from a file's existence.

```rust
// builtins/mod.rs:255-280 (finish)
let mut f = if fails || f.severity != Severity::Advice { f.clone() }
            else { Finding { severity: Severity::Error, ..f.clone() } };
if f.path.is_some() && f.line.is_none() { f.line = Some(0); }          // b755d6f5
let _ = writeln!(out, "{}", f.agent_text());
…
if report.findings.iter().any(|f| f.severity == Severity::Advice) { inv.mark_advised(); return 1; }

// checker.rs:1313-1323 (run_check)
if !run.files.path(&advised_name(c.id())).exists() { return result; }
match result { CheckResult::Fail(mut f) => { for x in &mut f { x.severity = Severity::Advice; } … } }
```

The `:0` hack then leaks into the accept matcher (forge-core builtin.rs:173-180).

**After**:

```rust
// builtin side
CheckResponse { candidates: report.candidates, notes: report.notes, self_attributed }.write(&req.reply)?;
// checker side
let resp = CheckResponse::read(&reply)?;            // severities and `Location::File { line: None }` intact
RuleRun::Ran(RunResult::Found(resp.candidates))
```

The following all disappear:

- `ENV_ADVISED`, `ENV_ATTRIBUTED` and their marker files;
- `advised_name`, `attributed_name`;
- `mark_advised`, `mark_attributed`;
- the `:0` branch in `accepts`;
- trailer folding for builtin output.

### 4.3 `check_ran`'s ten `Pass`es and the `checked` repair (034916ca)

**Before** (checker.rs:1476-1486, 1509-1530, and the repair at 657-665):

```rust
if let Some(t) = self.missing_tool(c) {
    run.note(note(NoteKind::MissingTool, c.id(), format!("skipped: {t} not installed")));
    return CheckResult::Pass;
}
if self.gated(c.active).is_some() { … return CheckResult::Pass; }
run.ran(c.id());
…
Exit::Budget(s) => { run.note(note(NoteKind::ForgeFailure, …)); return CheckResult::Pass; }
…
// stop_steps, audit only:
let inapplicable: Vec<String> = run.report.notes.iter()
    .filter(|n| n.kind == NoteKind::NotApplicable).filter_map(|n| n.rule.clone()).collect();
run.checked.retain(|r| !inapplicable.contains(r));
```

**After**:

```rust
match self.ready(e) { Err(skip) => return RuleRun::Skipped(skip), Ok(()) => {} }
…
Exit::Budget(after) => return RuleRun::Skipped(Skip::BudgetSpent { after }),
// the ledger answers "what ran" by construction:
ledger.iter().filter(|(_, r)| matches!(r, RuleRun::Ran(_)))
// notes are DERIVED from the ledger (Skip::note), never read back
```

`not_applicable` (checker.rs:673-700, with its `"forge_advise"` substring) becomes:
`if coverage.is_whole() && e.judgement().relative() { return RuleRun::NotApplicable }`.

### 4.4 Scratch files: a rule mutated to express a policy (66122a92 → 606f8a4e → cab3c1d1)

**Before** (scratch.rs:46-77, 85-97; forge-cli/hook.rs:80-101):

```rust
// it reports, and fixes nothing: the agent's file stays as it wrote it
for t in &mut a.rule.enforce {
    if let Target::Check(c) = t { c.fix_run = None; c.fix_lints = None; }
}
…
pub fn keeps(&self, f: &Finding) -> bool {
    match self.runners.get(&f.rule) {
        None => true,
        Some(codes) => f.message.lines().next().unwrap_or("")
            .split(|c: char| c.is_whitespace() || matches!(c, '[' | ']' | ','))
            .map(|w| w.trim_end_matches(':')).any(|w| codes.contains(w)),
    }
}
// hook.rs: after the run
if let Some(f) = filter { report.findings.retain(|x| f.keeps(x)); }
```

**After**:

```rust
Trigger::AfterEdit { place: Place::Scratch }.policy()
  // → fixes: Never, writes: Never(Silently), steps: diagnostics-reporting phases only
  //   (Phase::traits().reports_diagnostics), listed: Forbid
// plan: scratch membership stays pack data (scope.scratch); the runner-for-codes table is computed
// at compile time from ToolExpectation, and filtering is a Disposition:
(Place::Scratch, Some(code)) if !self.scratch_codes.allows(&c.rule, code) => Disposition::OutsideRuleScope,
```

The rule is never mutated, and the code is never re-parsed from prose.

### 4.5 (bonus) Behaviour targets: kinds that cannot be there

**Before** (forge-hooks/behaviour.rs `target`, rules.rs `behaviour_rules`):

```rust
pub targets: Vec<Target>,            // may hold any of 12 kinds
…
let decision = |t: &Target| match t { Target::Guard(g) => g.decision, Target::Permission(p) => p.decision,
                                       _ => Decision::Ask };                // unreachable by construction, not by type
let matches = |t: &Target| match t { …, _ => false };
… None => Class::Kind(0),            // "no history" = every call counts
```

**After**: `Behaviour { counting: Counting::EveryCall | History(h), deciders: Vec<Decider> }`
with `Decider::{Guard, File { rule: FileRule, decision, reason }}` parsed at load time, and
`Decision::PRECEDENCE: [Deny, Ask]` used by guard, file rules and behaviour alike.

---

## 5. How each category of today's edge cases is absorbed

| Category of edge case today | Example sites | Absorbed by |
|---|---|---|
| "if this is a commit / audit / turn / after edit" | §1.1 (~35) | a cell of the `RunPolicy` table (variant of `Trigger`) |
| "if this stage is typecheck / test / format" | §1.4 (~20) | a field of `PhaseTraits` |
| "a builtin's finding lost its path / severity / was split" | b755d6f5, c67c97fe, finish() | typed `CheckResponse`, `Location`, `Severity` |
| "a launcher's/tool's summary line became a finding" | 9d68496e, 034916ca, 1bc35aae | adapter data (`diagnostics.totals`, `messages.info`): already pack data; keep it there |
| "rule X skipped, say why, and don't count it as run" | check_ran ×10, 657-665 | `RuleRun::Skipped(Skip)` / `NotApplicable` |
| "is this finding the change's" | §1.6 ×9 | `Origin` set by one attribution module; hooks' typecheck reuses it |
| "accepted / out of scope / capped / once" | §1.7 | `Disposition` in a fixed order |
| "a target kind only valid at project level / with a stage" | rules.rs ×4, validate.rs | load-time rejection on `Enforcement::levels()`, `PhaseTraits::allows_*` |
| "what kind of builtin is this command" | `contains("forge_advise")`, `"forge_test_edits"`, `fix_command` split | compile the command once: `RunCheck.judgement`, `role`, `fix_hint: Operation` |
| "where does this check run (packages)" | `check_dirs` by index, select.rs re-join | `Effective::Enforced { placement }` in order |
| "the file as at the start of the turn" | 6 snapshot parsers | `TurnSnapshot::base_copy` |
| "may this run write files" | 3 encodings | `RunPolicy.writes` / `.fixes` |
| "a tool's codes", "which tool runs a check" | scratch.rs, tools::check_tools(text) | `Candidate.code`; `RunCheck` knows its `Operation`s |
| domain facts (which rules judge scratch files, which readers' advice shows at commit) | 3fd8febc/66122a92 | **pack data**: `scope.scratch`, a reader attribute `advice: commit` like `no_base: advice` (64bf98a4 already did this right) |

---

## 6. Design rules for contributors

These are derived from what went wrong above. Each one is small enough to check in review, and
several can be checked by a lint or by CI grep.

1. **Parse, don't validate: DTO → domain once.** `forge_packs::model::*` types are file
   formats. Code under `forge-check/src/pipeline`, `forge-hooks` and `forge-render/src/rules.rs`
   takes `CompiledRule` / `PlacedRule`, never `Rule` / `Target`. Anything that can be checked
   from the file alone (`{files}` present, stage-compatible fields, levels, a command's builtin
   role, a permission's `FileRule`) is rejected or parsed **at load time**.
2. **No match on the run's kind outside `Trigger::policy()`.** If you need to know "commit or
   turn", add a field to `RunPolicy`, fill one cell per trigger, and read the field.
   *CI: grep for `Mode::Changed|RunMode::|Scope::Turn|opts.audit|Phase::` outside
   `policy.rs`.*
3. **No match on `Phase` outside `Phase::traits()`.** The same rule, for format, lint,
   typecheck and test.
4. **No `bool` parameters for modes.** `edit: bool`, `staged: bool`, `scratch: bool`,
   `download: bool`, `user: bool`, `whole: bool`, `branch: bool`: each is a two-variant enum or
   a policy field. *Clippy `fn_params_excessive_bools` at `deny`, threshold 1, in the pipeline
   crates.*
5. **No `FORGE_*` env reads below the composition root.** forge-cli parses env, argv and hook
   input into `Trigger`, `Coverage` and `CheckRequest`. Library crates take values.
   `FORGE_TIMINGS` (checker.rs:1141) becomes a field. *CI: grep `env::var` in
   forge-check/forge-hooks/forge-render.*
6. **A process boundary carries typed JSON, never prose to re-parse.** Builtins exchange
   `CheckRequest` / `CheckResponse`. Text parsing (`findings_of`, the formats) is only for
   **third-party tool output**, and its quirks are adapter data.
7. **A "did not happen" is a variant, not `Pass` + a note.** Every early return in an executor
   returns a `RuleRun` / `Skip` variant. Notes are derived from variants (`impl Skip { fn note }`),
   never parsed back.
8. **One place decides blocking: `Dispositions::settle`, in a fixed order.** No `cap(…)`,
   `accepted(…)`, `retain(within_paths)` or severity rewrite anywhere else. New filters are new
   `Disposition` variants with their position in the order stated.
9. **Numbers are policy.** Caps, budgets, waits and line limits live in `RunPolicy` /
   `PhaseTraits` / a `HookLimits` const struct. No bare `15`, `20`, `25`, `40`, `300` in logic.
   *CI: deny `clippy::unreadable_literal` and grep for those literals.*
10. **No string sniffing of commands or messages.** `cmd.contains("forge_…")`,
    `contains("{files}")`, splitting `forge_do` text, and parsing a code from a message's first
    line are all forbidden. Compile the command, and carry `code` on the finding.
11. **New edge case ⇒ a new variant, a new table cell, or pack data; never an inline `if` on a
    name, a mode or a stage.** A PR adding `if x == "some-tool"`, `if mode == …` or
    `if stage == …` to a pipeline function is sent back. Domain facts (a tool's summary line, a
    rule that judges scratch files, a reader whose advice is shown at commit) go to packs,
    following 64bf98a4 (`no_base: advice`).
12. **One reader per on-disk format.** The turn snapshot, the hook cache, the run directory:
    one type each, with `open`/`write`. Other crates use the type, never `join("dirty")`.
13. **Make the unreachable unrepresentable.** If a match needs `_ => false` or
    `_ => Decision::Ask` for kinds that "cannot be there", narrow the type (`Decider`, not
    `Target`).
14. **Fix rounds land in the model first.** An E2E or audit fix states which concept it
    corrects: a policy cell, a phase trait, a disposition, adapter data, or a load-time
    rejection. If none fits, the fix starts by adding the missing concept, not a branch. This
    turns "Audit round 2 / E2E round 4" into one-line table changes.

---

## 7. Order of work (no backward compatibility needed)

1. **`Trigger` + `RunPolicy` + `Base`/`TurnSnapshot`** (forge-check + forge-cli + forge-hooks).
   Delete `Phase`, `Options`'s bools, `Scope`, `RunMode` and `StopStatus`. Fixes the
   after-edit-before-prompt-is-a-commit ambiguity and the download divergence. Smallest change
   with the largest payoff: §1.1's ~35 sites.
2. **`CheckRequest` / `CheckResponse`** for builtins and extensions, with `Candidate` carrying
   `Location` and `code`. Delete the marker files, the `:0` convention, the `forge:` protocol
   (and fix the 4 pack rules), and the accepted-file. Unblocks 3.
3. **`RuleRun` + `Dispositions`**: one accept semantics, one cap policy, one advice ledger.
   Status is computed after dispositions.
4. **`Phase::traits()`**, and fold the after-edit typecheck in forge-hooks onto the checker's
   attribution (same adapters, same caps).
5. **Compile step** (`CompiledRule`, `Enforcement`, `Judgement`, `Effective`): plan output
   without sentences, no index-keyed `check_dirs`, no re-synthesis, load-time level and field
   rejections, `Behaviour`/`Decider`, `Decision` in the hook cache.
6. **`TurnGate`** as one JSON state in the snapshot.

Each step deletes more lines than it adds, and each can be checked by the existing container
e2e and spec tests, since the behaviour tables above are the current behaviour.
