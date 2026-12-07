# Design D: the session, apply and decisions as concepts in code

Scope: `crates/forge-hooks` (lib, events, guard, behaviour, review, agents, capabilities, testedit,
batch, snapshot, state, input), `crates/forge-guard` (Outcome), `crates/forge-render` (changes,
lock, plan, rules, hooks, settings), `crates/forge-cli/src/project/{apply,remove,status,decisions,
offers,tool_configs,mod}.rs`, `crates/forge-cli/src/hook.rs`, `lifecycle/moments.yaml`. Read-only
audit at `3525c260`. This does not repeat audits 1, 3 and 5 (crate layering, duplicated git/atomic
write/hash helpers, the pack format). It asks one question: where does the code *name* a concept,
and where does it re-derive one from files, strings and booleans at each call site?

---

## 0. Summary

The pattern behind "if statements for micro conditions everywhere" comes down to five missing
types. Each concept exists in the spec and in people's heads, but in the code it exists only as
what its call sites happen to share.

| Missing concept | How it exists today | Cost |
|---|---|---|
| **The hook event, typed** (`HookEvent`, `ToolCall`, `Actor`, `Prompt`) | the event as a `&str` in 3 vocabularies (`EVENTS` lib.rs:60, dispatch lib.rs:283-301, matcher strings hooks.rs:93-117); `HookInput` is 17 `Option`s (input.rs:9-46); handlers re-read `hook_event_name` (events.rs:447, 430; agents.rs:279) and match tool names as strings at 9+ sites | protocol fixes land as `if` chains (`DELIVERED_TAGS`, `MultiEdit` missing from a matcher, `Task|Agent`) |
| **The session's scope** (which level answers what, the project, the caches) | `user: bool` passed through guard/review/agents (20 branches); "the user level is set up so the project defers" re-derived 3 times (guard.rs:62, review.rs:150, agents.rs:273); `rt.project(input)` called 20 times, up to 5 times in one PreToolUse | one PreToolUse = up to five repo-root lookups; each new refusal must remember to defer |
| **The Turn, a state machine** | existence of files: `turn/head` = has a snapshot, `turn/ended` = closed, `blocks` = counter, `pass`/`fail`/`fail.reason`, `last-pass`/`last-fail`, `prompt`; the turn's end is inferred from the serialized output (`out.stdout.is_empty() && out.code == 0`, events.rs:959) | 88ed71cc and 2a2ffd7b both patched turn semantics by adding a marker file and a prompt-prefix check |
| **The hook response, typed** | 37 hand-built `json!` / `pre_decision("deny"/"ask"/"allow", ..)` sites; the same permission in 5 representations (`model::Decision`, `guard::Outcome`, `StoredFileRule.decision: String`, `"behavior": "allow"`, verdict `(bool, String)`) | Claude Code protocol changes (block vs additionalContext, SubagentHandback) are patched in each handler |
| **Apply as Desired → ChangeSet → Record** | `Changes` (20 fields, changes.rs:288-316) mixes the change, diagnostics and the lock; four kinds of write bypass it (project tool-config includes apply.rs:214, `.forge/local/tools` apply.rs:256, plugins turned off apply.rs:570, agents apply.rs:622); `remove` is a hand-written inverse (remove.rs:14-202) that does not undo the includes; drift is re-derived in 4 places | `forge diff`/`--dry-run` do not show every change; `remove` leaves the project's `ruff.toml` extending a `.forge/tools/ruff.toml` it just deleted (by reading the code; not reproduced) |

Decisions sit in between. `Decided` (model.rs:1524-1543) is a good enum, but `select` immediately
collapses it into `just_me: bool` + `undecided: Vec` + `disabled: Vec` (render/rules.rs:132-211).
Six consumers then re-filter `just_me`, and offers read `Decided` with a different rule than rules
do (offers/mod.rs:111). The fix is the same in every area: **parse at the edge into a type that
names the concept, decide in one pure function, serialize at the edge.**

---

## 1. The session: representation and decision sites

### 1.1 The hook event and its input

**Representation.**
- Forge's own event names: `EVENTS: &[&str]` (lib.rs:60-77). Dispatch is a string `match`
  (lib.rs:283-301). The settings side has its own copy as `HookCommand.event: &'static str`
  (render/hooks.rs:52-61).
- Claude Code's event names: string literals in `hookEventName` (8 sites, §1.7), in
  `HookGroup.event` (hooks.rs:64-68), and in `agents::hook`'s `match (event, me)` on
  `"PreToolUse"`, `"PostToolUse"`, `"SubagentStart"` and `"SubagentStop"` (agents.rs:279-332).
- One Forge event serves several Claude events, and the handler recovers which one from the input:
  - `post-tool-use` and `post-tool-use-failure` both reach `post_tool_use`, which re-reads
    `hook_event_name` (events.rs:447-450).
  - `moment` echoes `hook_event_name` back unchecked (events.rs:430).
  - `agents` dispatches on `hook_event_name` inside (agents.rs:279).
- `HookInput` (input.rs:9-46) is one flat struct with every event's fields as `Option`s, plus
  `raw: Value` and `tool_input: Value`. Accessors such as `input_str("file_path")` and
  `input_str("notebook_path")` re-learn each tool's shape at each call site.
- Tool names as strings. Lists of edit tools or file tools appear at:
  - events.rs:359 and 382 (`"Edit" | "Write" | "MultiEdit" | "NotebookEdit"`)
  - guard.rs:94 (`"Edit" | "Write" | "MultiEdit"`, **without NotebookEdit**)
  - guard.rs:241-248 (`file_call`)
  - guard.rs:490-500 (`names_internal`)
  - agents.rs:352 (`EDITS`)
  - agents.rs:159 (`"Agent" | "Task"`)
  - render/hooks.rs:93-117 (`FILE_TOOLS`, `EDITS_AND_BASH`, `AGENT_TOOL`, `REVIEW_TOOLS`)
  - behaviour.rs:99 (`named_file`)

  Commit 93312212 was the bug this produces: MultiEdit was missing from one matcher, so the
  internals refusal never saw it and its edits were never checked.
- MCP tools: `mcp_edit(input) -> Option<Option<&str>>` (events.rs:403). Its two `Option` layers
  encode "is an MCP edit / knows its path". `changed_files` then sets `tool = "Bash"` for an MCP
  edit (events.rs:333-337), so an MCP edit takes the Bash path by renaming the tool.

**Decisions re-derived per call.**
- "Is this the person's prompt?":
  - `DELIVERED_TAGS` prefix test (events.rs:237, 243-248)
  - the reviewer's `<agent-message` handling (also listed in commit 2a2ffd7b)
- "Which file did this call write?":
  - `changed_files` (events.rs:320-399)
  - `written_paths` (events.rs:376-400)
  - `file_call` (guard.rs:231-260)
  - `typecheck` (events.rs:741-763), which re-decides Bash vs edit and file_path vs snapshot list

### 1.2 The actor (who made the call)

`agents::Who { Main, Reviewer, Other }` (agents.rs:141-157) is the right shape. It is used as a
guard clause, `if who(input) == Who::Reviewer { return silent }`, at:
- events.rs:424 (moment), 443 (post_tool_use), 733 (typecheck)
- review.rs:52
- guard.rs:25, where it becomes two booleans: `mine`, and `checks = !mine`. `checks` is then
  passed as a parameter named **`snapshot`** to `mcp_call` (guard.rs:103-111) and `bash`
  (guard.rs:140-149).

So the rule "Forge's reviewer is not judged by Forge" is written 6 times, and in guard.rs it
changes name twice on the way down.

### 1.3 Level and responsibility at hook time

- `user: bool` is a parameter of `pre_tool_use` (guard.rs:19), `permission_request`
  (review.rs:145) and `agents::hook` (agents.rs:270). guard.rs branches on it 15 times.
- "When the user level is set up, it answers the refusals and reviews and the project level
  defers" is re-derived as `rt.user_lock().is_some_and(|l| l.is_file())` at:
  - guard.rs:62 (`refusals_here`, added by fix 8619a390)
  - review.rs:150
  - agents.rs:273 (`reviews_here`)
- The user-level hook cache is loaded by an identical 20-line block in `bash` (guard.rs:151-172)
  and in `file_rule` (guard.rs:270-291).
- At user level, the project's cache is read **raw**: `std::fs::read(p.state.join("hook-cache.json"))`
  at guard.rs:36-42. This bypasses `rules::load`'s staleness checks (rules.rs:315-352), so a stale
  grammar or stale facts are used without anything noticing.
- The user level's session directory is computed twice
  (`rt.user_state().join("sessions").join(input.session_key())`), at agents.rs:237 and
  review.rs:169.
- Which root the guard judges: `project.root`, else `git_root(cwd)` (a `.git` ancestor walk,
  guard.rs:349), else `cwd`. This chain appears twice (guard.rs:165-169 and 284-288).

### 1.4 Project and session resolution

`Runtime::project(input)` (lib.rs:243-259) calls `find_repo_root`, `RepoId` and `SessionId::parse`.
It is called 20 times across the crate:
- events.rs: 62, 249, 421, 439, 539, 730, 961, 969, 1112
- guard.rs: 28, 37, 130, 151, 270
- review.rs: 149, 246, 335
- testedit.rs: 21, 38
- agents.rs: 236

One Bash PreToolUse that asks can resolve the project at guard.rs:28, 37, 151, then review.rs:246
and 335 (through `turn_facts` and `session_request`). `Project::rules()` (lib.rs:198) re-loads the
cache, and the `OnceCell` in `pre_tool_use` (guard.rs:29-34) is a local patch for this. `bash`
still calls `rules().cloned()`, and post_tool_use loads the cache twice (events.rs:583 and 653).

### 1.5 Session state: files whose existence carries meaning

state.rs:1-11 documents 6 entries. The code uses 24:

| File (under `sessions/<id>/` unless noted) | Meaning | Written | Read |
|---|---|---|---|
| `turn/{head,tree,dirty,untracked,files/}` | the turn's base | snapshot.rs:173-225 | lib.rs:187, snapshot.rs:227, events.rs:922-934, testedit.rs:183-193, review.rs:256-262, **forge-check** change.rs:201, 332-379, 536, **forge-guard** ctx.rs:62-63 |
| `turn/head` exists | "the turn has a snapshot" | snapshot.rs:198 | lib.rs:187, change.rs:332 |
| `turn/ended` exists | "the turn is closed" | events.rs:963 | events.rs:260 |
| `turn/pass`, `turn/fail`, `turn/fail.reason` | Stop verdict per tree hash | events.rs:1050-1062 | events.rs:991-1025 |
| `last-pass`, `last-fail` | the same, without a snapshot | same | same |
| `blocks` | Stop blocks this turn (u32 as text) | events.rs:1014 | events.rs:1004; removed at 978, 1006, 1029, 1063, **279** |
| `prompt` | the person's request | events.rs:263-284 | testedit.rs:163, review.rs:337 |
| `turn/tests-pending/<tool-key>` | an approved test edit | testedit.rs:156 | testedit.rs:247 |
| `context.json` | pack context shown | events.rs:637, 664 | events.rs:568 |
| `rewake` | cached `blocks`/`runs` probe | events.rs:723 | events.rs:696 |
| `bash/<key>.tree`, `.files`, the sentinel text `"skipped"` | Bash before/after | guard.rs:325-345, events.rs:353 | events.rs:340-345, 452-458, 741-750 (polls up to 60 s) |
| `held/<id>` | findings held for the batch | batch.rs:45 | batch.rs:61 |
| `outside/` | scratch mirror | outside.rs | outside.rs |
| `history/<agent>.json` | behaviour counts | behaviour.rs:303 | behaviour.rs:276 |
| `capabilities/{given,turn,once,kept/<m>/<k>}` | selection memory | capabilities.rs:200-207, 248-266 | capabilities.rs:29, 241-242, 293 |
| `agents/reviews/<key>.json`, `agents/closing/<agent>`, `agents/ids` | reviewer lifecycle | agents.rs:203, 250, 376 | agents.rs:214, 260, 386 |
| `review-cache` (TSV) | verdicts | agents.rs:526 | agents.rs:564 |
| `<state>/engine-head`, `timings.*.json`, `hook-cache.json`, `notes/hooks.jsonl`, `reviews.log`, `local-settings.json` | repo-level | events.rs:291, hook.rs:51, rules.rs:317, state.rs:73, review.rs:226, project/mod.rs:265 | … |

Two problems stand out:
- **The turn snapshot format is parsed in 7 places in 4 crates.** `base_copy` (events.rs:917-946)
  and `base_text` (testedit.rs:179-205) are the same function written twice, one returning a path
  and one returning text.
- **The meaning lives in existence checks.** "The turn is open" is
  `p.snapshot().is_some_and(|t| !t.join(TURN_ENDED).is_file())` (events.rs:260). When git status
  fails at a prompt, `remove_dir_all(turn_dir)` (events.rs:274) deletes the snapshot. That closes
  the turn implicitly and also discards `ended`.

### 1.6 The Turn and the Stop decision

`stop_check` (events.rs:968-1069) is a 100-line function with 9 exits. Each exit is one state
transition, and none of them is named:

```
no project | no session dir        → Silent                                  (970, 973)
!stop_hook_active                  → delete `blocks`                         (976-979)
git status fails                   → Silent (and so: turn ends!)             (980-982)
snapshot tree == now               → Silent ("nothing done this turn")       (987-990)
pass == hash                       → Silent                                  (1000-1002)
blocks >= MAX_BLOCKS               → note + Silent                           (1005-1012)
same failure shown once            → note + Silent                           (1025-1035)
check: Fail                        → write fail/reason, block(text)          (1049-1053)
check: AdviceOnly with findings    → write pass, block(text)                 (1054-1059)
otherwise                          → write pass, delete fail/reason/blocks, Silent
```

Then `stop` (events.rs:954-966) decides that **the turn ended** by inspecting the serialized
answer: `out.stdout.is_empty() && out.code == 0`. The domain fact "Forge let the agent stop" is
recovered from the wire format. The same fact feeds the reviewer's request
(`session_request`), the capability turn file (capabilities.rs:103), the outside mirror
(`outside::new_turn`, events.rs:280) and the `blocks` reset (events.rs:279), each through its own
file.

`StopStatus { Pass, Fail, AdviceOnly }` (checker.rs) is copied from `forge_check::Status` by a
`match` (hook.rs:139-143). Then `StopStatus::Fail if outcome.report.fails()` (events.rs:1049)
checks the same thing a second way.

### 1.7 Hook responses

There are 37 sites that build the answer by hand:
- `pre_decision(&str, &str)` (lib.rs:319-327) is called with `"deny"`, `"ask"` and `"allow"`
  literals 20+ times (guard, behaviour, testedit, review, agents).
- `Output::json(json!({...}))` with `hookSpecificOutput` appears at events.rs:150-160, 309-313,
  427-434, 476-478, 551-554, agents.rs:335-354, and review.rs:207-209 (with
  `{"behavior": "allow"}` as a third spelling of a permission).
- `{"decision": "block", "reason": ..}` for a subagent stop (agents.rs:257, 404-407) vs
  `stop_continue` (lib.rs:312-316) for the main agent. The difference is documented in a comment
  only.
- asyncRewake is `Output { stderr, code: 2 }` (events.rs:848-852).
- `Output::silent()` means three things: "no opinion", "not a project", and "Forge failed".
  `run` turns a panic into a silent answer too (lib.rs:276-280).

The same permission decision exists as:
- `forge_packs::model::Decision { Deny, Ask }` (model.rs:72)
- `forge_guard::Outcome { None, Ask(Verdict), Deny(Verdict) }` (set.rs:59)
- `StoredFileRule.decision: String`, compared as `f.decision == "deny"` (rules.rs:59,
  guard.rs:300-306)
- the strings passed to `pre_decision`
- the PermissionRequest `"behavior"`
- the verdict `(bool, String)` from `cached_verdict` (agents.rs:564)

### 1.8 Routing an ask (person or reviewer)

`review::review_ask(..).unwrap_or_else(|| pre_decision("ask", reason))` is written out at 4 sites:
- guard.rs:192-210 (Bash guard)
- guard.rs:308-322 (file rule)
- behaviour.rs:315-328
- testedit.rs:162-174

Each site builds an `Ask` and picks `state` and `session_dir` by hand. `permission_request`
(review.rs:145-210) repeats the whole flow: the key normalisation (review.rs:155-163 vs 81-93),
the cache lookup and the review request. It differs only in the answer format and in using the
`"permission"` key prefix. `wanted()` (review.rs:51-66) reads the environment strings
`"always"`/`"never"` and the entrypoint list on every call.

### 1.9 The reviewer's lifecycle

`Review` (agents.rs:176-195) holds an implicit state machine:
- `agent: None` means waiting.
- `agent: Some, started: Some` means running.
- `refused` counts answer retries.
- The file's absence means answered or abandoned.
- A **separate** marker file `agents/closing/<agent>` means the answer was recorded and the
  reviewer must now stop.

`review_answered` (agents.rs:517-561) branches on `(Ok/Err, refused < MAX, in_time, handback)`.
`reviewer_call` (agents.rs:456-468) checks time with `REVIEW_CAP = 170` (agents.rs:36), a number
tied to the hook timeouts of 180 in hooks.rs:76, 87, 99.

### 1.10 Budgets

Budgets are scattered constants, and the same idea ("cap what the agent reads") is written three
ways:
- `EDIT_FILES_MAX` 20 (events.rs:416)
- `agent_text(20)` (events.rs:534, 548) and `agent_text(40)` (events.rs:1046)
- `cap()` with 40 lines / 6000 characters (events.rs:1072)
- capabilities at 8000 characters (inside render)
- `PROMPT_MAX` 8000 (events.rs:240)
- `MAX_BLOCKS` 3 (events.rs:949)
- `ANSWERS_MAX` 3 and `REVIEW_CAP` 170 (agents.rs)
- `FACTS_MAX` 20 (review.rs:239)
- `SCAN_*` (outside.rs:156-158)
- `MAX_NOTES` 50 (state.rs:77)
- engine connect timeouts of 200 ms / 2 s / 120 s (events.rs:130, 289, 786, 1115)
- sweeps after 1 day and 3 days (events.rs:214, 224)
- held findings after 1 h (batch.rs:20)
- `COPY_MAX` 1 MiB (snapshot.rs:24)

### 1.11 Capabilities at triggers

This is the best-modelled area. Moments are data (`lifecycle/moments.yaml`), and selection is one
call (`rt.capabilities.select`). Remaining issues:
- The gate `rt.env.capabilities` is checked **after** side effects. `on_prompt` deletes the turn
  file and runs `moments_request`, which writes `once` and `kept` files, and only then checks
  whether capabilities are on (capabilities.rs:101-110 and 278-283). It is checked again in
  `after_compaction` (290) and `given_line` (301).
- `give_for` (capabilities.rs:116-210) does six things: it selects, applies `yields_to`, splits
  by `Deliver`, renders, records notes, and persists `given`/`turn`. Its result is
  `Option<String>`, so the caller cannot tell "nothing selected" from "the engine failed" from
  "capabilities off".

### 1.12 Pack context shown once

The `ContextSeen.key` string `"{rule_set}|{lock_meta}|{facts_key}"` is composed twice
(events.rs:584-589 and 654-659). `new_pack_context` is called from post_tool_use (events.rs:457)
and Stop (events.rs:1016). Its "shown" bookkeeping is a separate call, `mark_context_shown`, that
each caller must remember to make.

---

## 2. Apply and generated output

### 2.1 Plan → Changes → write → lock, today

```
context(flags)                        project/mod.rs:180-262   plan + lock + migration + Previous + tool Setup
  Previous { files, settings, local_record, blocks, rules, capabilities, roles, tools, lock_text }
  prev.tools = forge_tools::lock_pins()     ← "previous" overwritten with THIS Forge's pins (mod.rs:233-238)
  keep_pre_commit_hook(&mut plan, &prev)    ← desired mutated from the record (changes.rs:557)
  plan.files.extend(tool_configs.files)     ← .forge/tools/* owned (mod.rs:241-247)
ctx.changes() → changes::compute(plan, prev, blocks, migration, version)   changes.rs:331-555
write(ctx, ch)                         apply.rs:642-675
+ ctx.tools.edits written by hand      apply.rs:213-220   (Included: NOT in Changes, NOT in lock)
+ write_local_tools                    apply.rs:256-283   (.forge/local/tools: NOT in Changes)
+ install_agents                       apply.rs:622-640   (~/.claude/agents: NOT in Changes)
+ provision / mcp_ready → plugins_off  apply.rs:383-470, 570-620 (settings.local.json edit: NOT recorded)
+ format_written                       apply.rs:677-690   (re-writes settings files after the lock)
```

`Changes` (changes.rs:288-316) has 20 fields in three groups:
- **changes**: `writes`, `deletes`, `settings`, `blocks`, `old_deletes`, `lock_text`,
  `local_settings`
- **diagnostics**: `drift`, `conflicts`, `block_drift`, `missing_entries`, `overridden`,
  `rules_changed`, `capabilities_changed`, `roles_changed`, `old_modified`
- **derived flags**: `lock_changed`, `local_record_changed`

"Is there a change?" is defined twice: `Changes::any()` (changes.rs:319-327), and
`print_diff`'s return value (apply.rs:68-72), which adds `missing_entries`, `rules_changed` and
the other diagnostics.

`apply` (apply.rs:88-254) recomputes `context(flags)` up to 6 times (90, 96, 162, 194, plus the
loop) and `ctx.changes()` 4 times. It sums the counts by hand from `Changes` fields plus extras
(`written`, `deleted`, `settings`, `any`, `committed`, `shared`, `overridden`; apply.rs:180-210).
Fix be6ca615 exists because the agents file was not in that count.

### 2.2 Ownership categories: spec vs code

spec/04-ownership.md §4.2 names seven categories. Only three have a representation in the change
model:

| Category (spec) | Representation | Recorded | Undone by `remove` |
|---|---|---|---|
| Owned (rules files, `.forge/tools/*`, pre-commit hook) | `plan.files` + `FileWrite`; `is_owned_path` (changes.rs:97-109) by path prefix | lock `[files]` hash | yes, by `lock.files` |
| Appended (settings entries) | `SettingsEntry`/`DesiredEntry` (settings.rs:12-32); shared vs machine by **file-name suffix** (`ends_with("settings.local.json")`, changes.rs:430; remove.rs:115; `is_machine_entry` lock.rs:209) | lock `[[settings]]` or `local-settings.json` | yes, hand-written |
| Marked block | `LockBlock` + `BlockWrite` | lock `[[blocks]]` | yes, hand-written |
| **Included** (the include key in the project's `ruff.toml`, `biome.json`, …) | `tool_configs::Edit` (tool_configs.rs:36-42), written in apply.rs:214-220 | **no** | **no**: remove deletes `.forge/tools/ruff.toml` (owned) and leaves the include pointing at it |
| Audited | `report::audit_rules` | n/a | n/a |
| Created once (init templates) | `init_files` (apply.rs:771) | no (by design) | no (by design) |
| *(unnamed)* this person's `.forge/local/tools/*` | `write_local_tools` | no | no |
| *(unnamed)* plugin turned off in `settings.local.json` | `plugins_off` (apply.rs:570-620), using `settings::set_value` directly | **no** | `plugins_back` (apply.rs:511-568) re-derives it from the user's `enabledPlugins`, so a `false` the person wrote themselves is also removed |
| *(unnamed)* the reviewer agent in `~/.claude/agents` | `install_agents` | no | only `remove --user` (remove.rs:177-185) |
| *(unnamed)* a tool's runtime state (`.serena/cache`) | — | no | `ignored_state` (remove.rs:204-228) reads the deleted `.gitignore`'s literal lines |

### 2.3 Drift: four derivations

1. `compute` handles file drift and conflicts (changes.rs:338-363), block drift (455-457),
   missing entries (409-413) and overridden scalars (400-405).
2. `apply` turns these into "stuck" plus a print loop (apply.rs:99-123). `diff` has another print
   loop (apply.rs:75-86).
3. `status` builds `drift: Vec<String>` from 12 sources by hand (status.rs:142-203), including
   `ctx.tools.edits`, which `compute` does not know about.
4. `remove` re-derives file drift (`owned_hash(&t) != lock.files[*f]`, remove.rs:148) and block
   drift (remove.rs:170) itself. Here drift only warns ("removing it anyway").

### 2.4 Remove: the hand-written inverse

`remove` (remove.rs:14-202) re-reads the lock and re-merges the local record. The merge is a
second copy of `Previous::add_local_record` (changes.rs:57-65 vs remove.rs:36-45). It then
re-groups entries per file (remove.rs:59-76), re-computes block removal (remove.rs:90-103),
separately confirms shared settings (remove.rs:114-125), and runs the four side paths of §2.2.
Each fix in this area (dd683aef, be6ca615, ba400d74) added code to *both* apply and remove.

### 2.5 Level

`Level { Project, User }` exists. It is tested with `level == Level::Project` (or `!=`) 41 times
across forge-cli/project and forge-render. Level-specific facts live in separate functions:
- `settings_files(level)` and `lock_path(level)` (plan.rs:77-92)
- `is_owned_path` (changes.rs:97)
- `groups(level)` (hooks.rs:268)
- config/facts/roles per level (mod.rs:185-211)
- the user-relative path fixups (changes.rs:85-89 and 197-206)

### 2.6 The 0.5 migration contradicts "no backward compat"

- `Migration`, `detect_migration` and `old_owned` (changes.rs:161-261)
- `OldLock`, `old_owned_hash`, `OLD_*_LOCK` (lock.rs:304-330)
- the migration prompt in apply (apply.rs:127-141)
- `ch.old_*` in `write` (apply.rs:665-669)
- the status line (status.rs:192-196)
- ba400d74's "a lock from an earlier Forge that records local entries is still read"

This is about 150 lines of branches that exist only for a layout no user has. Delete it.

### 2.7 status and explain: two renderers of an implicit model

`status` builds a JSON object field by field (status.rs:207-240) and then prints text from the
same locals (status.rs:241-425). The two drift:
- JSON `"just_me"` vs text `(just me)`
- JSON `"off"` vs text `Off:`
- JSON `"undecided"` vs a text sentence
- `pre_commit` appears in JSON as a struct, in text as derived prose
- text prints "Tool pins" only when `ctx.lock.is_some()`, while JSON always prints `tool_pins`

Nothing makes them agree. `explain` (status.rs:428-553) is a third ad-hoc renderer.

---

## 3. Decisions and setups

### 3.1 Decisions

- **Good:** `ProjectConfig::decided(id) -> Decided { Undecided, Project, JustMe, Off(String) }`
  (model.rs:1524-1543) resolves the nearest entry (`deciding`, model.rs:1505-1515) and the
  person's file.
- **Collapsed immediately:** `rules::select` (render/rules.rs:132-211):
  - calls `decided` in a `retain`
  - pushes `Off` into `disabled: Vec<Disable>`
  - puts `JustMe` into a local `BTreeSet`
  - copies it later into `RuleStatus.just_me: bool` (rules.rs:39-40, 206-208)
  - calls `decided` **again** for the same rule to fill `undecided: Vec<String>` (rules.rs:210)

  User level skips all of it (`if project && let Some(c)`).
- Consumers re-filter the boolean:
  - plan.rs:332, so a personal rule's settings stay out of shared files
  - hooks rules.rs:532
  - tool_configs.rs:61 and 104
  - offers/mod.rs:382
  - status.rs:221 and 271

  `out.settings.truncate(before)` (rules.rs:209) undoes the settings a personal rule's planning
  already pushed. The decision is applied after the fact, by truncation.
- **Interpreted three ways:**
  - Rules: `Off` drops the rule, everything else keeps it.
  - Capabilities: only `Off` matters (render/capabilities.rs:41).
  - Offers: `Project | Undecided` is offered, `JustMe` is **not** (offers/mod.rs:111). The rule
    "an offer changes shared files, so it is never one person's" lives only in a comment there.
- Vocabulary: `DecisionWord::Local` (YAML `local`), `Decided::JustMe`, "(just me)", `"just_me"`,
  and the spec's "personal": four names for one value.
- `accept:` is applied inside forge-check at 5 sites (checker.rs:594, 854, 1005, 1116, 1176).
- `tool_off` is a third, separate path (`SwitchedOff`, rules.rs:185-195). It is not a `Decided`.

### 3.2 Setups

There are four mechanisms with no shared type:
- **offers** (pack data): `offers/mod.rs`, with their own rollback `keep_files`/`put_back`
  (offers/mod.rs:280-360), asked at two stages and then in a loop of up to 3 iterations
  (apply.rs:190-212)
- **the pre-commit offer**: `precommit::offer` (precommit.rs:21), separate code that writes into
  `ctx.blocks`
- **the `.forge/tools` include**: `tool_configs` (written without consent; reported as drift by
  status)
- **init templates**: `apply::init` (apply.rs:739-770)

Apply's "did something change → recompute the context → recompute the changes" loop exists
because a setup changes the inputs of the plan. Nothing names that dependency.

---

## 4. History: what the fixes compensated for

Commits from the last two months touching these crates, with the patch and the concept that was
missing.

| Commit | Patch | Missing concept |
|---|---|---|
| 8619a390 refusals given once by the user level | `refusals_here = user \|\| !user_lock().is_file()` in guard.rs:62 (copying review.rs:150 and agents.rs:273) | **Responsibilities**: which level answers which concern, computed once per session |
| 88ed71cc a background task's end does not start a new turn | `DELIVERED_TAGS`, `TURN_ENDED` marker, the turn end inferred from the output (events.rs:954-966), prompt appending | **Turn** state machine; **Prompt::{Person, Delivered}** at the edge |
| 2a2ffd7b agents and Stop on newer Claude Code | `<agent-message` check, SubagentHandback branch in agents::hook, `stop_continue` vs `decision: block`, `identity()` key canonicalisation | **HookResponse** owned by one serializer; **Review** state machine |
| f92d71d4 findings given when the batch ends | `batch::hold/release` files keyed by `tool_use_id`, `if let Some(id) … hold` in post_tool_use (events.rs:526-532) | **Delivery** (now / at batch end) as a property of agent output |
| 93312212 MultiEdit and NotebookEdit matched | new matcher constants; guard.rs:94 still omits NotebookEdit | a **Tool** enum whose matchers are generated from the same table the handlers match on |
| 0c0f4e0b user level refuses Forge files to file tools | another matcher group at user level | the hook table derived from **which handlers each level runs** |
| e8a161c5 locks readable, only changes refused | closures `internal`/`on_path`/`reads`/`lock`/`changes` + `only_read` (guard.rs:449-560) | **Access {Read, Write} × PathClass {Internal, PathDir, Lock}** as a policy table |
| 03319fb7 PATH directory readable | another closure (`on_path`) threaded through the same expressions | same |
| ba400d74 settings.local.json entries recorded per machine | `is_machine_entry` by file suffix, `local-settings.json`, `Previous::add_local_record`, remove's second merge | **Audience {Shared, Machine}** on each recorded change; one **Record** with two stores |
| dd683aef / be6ca615 remove: Serena state, plugin back, agents | `ignored_state`, `plugins_back`, `uninstall`, count fixes | apply's writes recorded as a **ChangeSet**; remove = its inverse |
| 88584f5f pack context mid-session | `ContextSeen` key strings, `new_pack_context` + `mark_context_shown` pairs | **Session memory** of what the agent was told |
| 240bf1b0 who a rule is enforced for | `Decided`, then `just_me: bool` threaded through 6 consumers | **Resolved<T>{decision}** carried by every planned item |

In every row, the fix added a condition at one or more call sites. None of them added a type that
would make the next similar fix unnecessary.

---

## 5. Target domain model

Principles:
1. Parse once at the edge into types that name the concept.
2. Decide in pure functions over those types.
3. Return typed results plus a list of effects.
4. Serialize and perform the effects at the edge.

The two edges are the hook process (stdin JSON in, stdout/stderr/exit code out, state directory
read and written) and the CLI (repository files in, repository files plus lock out, text or JSON
out).

### 5.1 The hook edge: `HookEvent`

```rust
// forge-hooks/src/protocol.rs — the only module that knows Claude Code's JSON
pub enum Level { Project, User }

pub struct Call<'a> {                // one tool call, parsed once
    pub id: Option<ToolUseId>,
    pub tool: Tool<'a>,
    pub raw_input: &'a Value,        // kept for the reviewer's identity and rewrites
}

pub enum Tool<'a> {
    Bash { command: &'a str },
    Read { path: PathBuf },                        // Read, NotebookRead, Grep/Glob base, MCP read
    Edit { path: PathBuf, kind: EditKind },        // Edit, Write, MultiEdit, NotebookEdit, MCP edit
    McpOther { server: &'a str, tool: &'a str, refused: Option<&'a str> },
    Agent { subagent_type: Option<&'a str> },      // Agent | Task
    Handback { message: &'a str },
    Message { to: Option<&'a str> },
    Other(&'a str),
}

impl Tool<'_> {
    /// The matchers in settings.json are generated from this table, never written by hand.
    pub const EDITS: &'static [&'static str] = &["Edit", "Write", "MultiEdit", "NotebookEdit"];
    pub fn parse(name: &str, input: &Value, cwd: &Path) -> Self { /* mcp::tool_of here, once */ }
}

pub enum Actor { Main, Subagent { id: AgentId }, Reviewer { id: AgentId } }

pub enum Prompt<'a> { Person(&'a str), Delivered /* <agent-message, <task-notification> */ }

pub enum HookEvent<'a> {
    SessionStart { source: StartSource },          // Startup | Resume | Clear | Compact
    Prompt(Prompt<'a>),
    PreTool(Call<'a>),
    PostTool { call: Call<'a>, failed: bool },
    Typecheck(Call<'a>),
    Batch { ids: Vec<ToolUseId> },
    Moment { claude_event: ClaudeEvent, call: Option<Call<'a>> },
    Stop { continuing: bool },                     // stop_hook_active
    SubagentStart, SubagentStop { last_message: &'a str },
    PermissionRequest(Call<'a>),
    Notification { message: &'a str },
    SessionEnd,
}

pub struct Envelope<'a> { pub level: Level, pub actor: Actor, pub session: SessionId,
                          pub cwd: PathBuf, pub event: HookEvent<'a> }

impl<'a> Envelope<'a> {
    pub fn parse(forge_event: ForgeEvent, input: &'a HookInput) -> Option<Self>;
}

/// `forge hook <event>`: one enum. EVENTS, dispatch and hooks.rs's table all come from it.
pub enum ForgeEvent { SessionStart, Prompt, PreTool, PostTool, PostToolFailure, Typecheck, Batch,
                      Moment, Stop, PermissionRequest, SessionEnd, Agents, Notification }
impl ForgeEvent { pub const ALL: &[ForgeEvent]; pub fn name(self) -> &'static str;
                  pub fn level(self) -> &'static [Level]; }
```

`user: bool` disappears; it is `Envelope.level`. `Who` becomes `Actor`, and the reviewer rule
(1.2) becomes one dispatch arm: `(Actor::Reviewer{..}, ev) => reviewer::handle(ev)`, ahead of
everything else, instead of 6 guard clauses.

### 5.2 Scope: what this session is, loaded once

```rust
pub struct Scope {
    pub level: Level,
    pub project: Option<ProjectSession>,   // root, id, session dir, resolved ONCE per process
    pub rules: Lazy<Option<HookCache>>,    // one loader (rules::load) for both levels; no raw read
    pub user_rules: Lazy<Option<HookCache>>,
    pub duties: Duties,
}

/// Which level answers each concern in this session (§9.3, §9.5): computed once, never re-derived.
pub struct Duties { pub refusals: Level, pub reviews: Level }

impl Duties {
    pub fn of(user_level_installed: bool) -> Duties {
        let l = if user_level_installed { Level::User } else { Level::Project };
        Duties { refusals: l, reviews: l }
    }
    pub fn mine(&self, concern: fn(&Duties) -> Level, me: Level) -> bool { concern(self) == me }
}
```

### 5.3 Session state: one typed store

```rust
/// Everything a session remembers. One module owns the layout; nothing else joins file names.
pub struct SessionStore { dir: PathBuf }

impl SessionStore {
    pub fn turn(&self) -> Turn;                         // reads turn/ once
    pub fn save_turn(&self, t: &Turn);
    pub fn request(&self) -> Option<Request>;           // the prompt file
    pub fn reviews(&self) -> ReviewQueue;
    pub fn told(&self) -> Told;                         // context.json + capabilities given/once/kept
    pub fn bash(&self, id: &ToolUseId) -> BashSnapshot; // Before(Tree) | Skipped | After(Vec<..>)
    pub fn held(&self) -> HeldFindings;
}

/// The turn snapshot on disk, read by one type (forge-core, so forge-check and forge-guard
/// stop parsing `dirty`/`head`/`files/` themselves: 7 parsers become 1).
pub struct TurnBase { pub head: Option<Rev>, pub tree: TreeHash, dirty: BTreeMap<String, BlobState> }
impl TurnBase {
    pub fn read(dir: &Path) -> Option<TurnBase>;
    pub fn text_at_start(&self, root: &Path, file: &str) -> Option<String>; // base_copy+base_text
    pub fn changes_since(&self, now: &Status) -> TurnChanges;                // turn_facts
}
```

### 5.4 The Turn as an explicit lifecycle

```rust
pub enum Turn {
    /// No prompt yet this session, or the snapshot could not be taken.
    None,
    Open { base: TurnBase, request: Request, stops: StopRecord },
    /// Forge let Claude stop: the next person's prompt opens a new turn.
    Ended { base: TurnBase },
}

pub struct StopRecord {
    pub blocks: u8,
    pub last: Option<(TreeHash, StopVerdict)>,   // replaces pass / fail / fail.reason / last-*
}

pub enum StopVerdict { Passed, Failed { shown: AgentText }, Advised }

impl Turn {
    /// UserPromptSubmit. A Delivered prompt never reaches here (the edge drops it).
    pub fn on_prompt(self, text: &str, now: Option<TurnBase>) -> Turn {
        match self {
            Turn::Open { base, mut request, stops } => {
                request.append(text);
                Turn::Open { base, request, stops }
            }
            _ => match now {
                Some(base) => Turn::Open { base, request: Request::new(text), stops: StopRecord::default() },
                None => Turn::None,
            },
        }
    }
}

/// Stop, as a pure decision over the turn and a check run lazily.
pub enum StopDecision { LetStop { note: Option<Note> }, Block(AgentText) }

pub fn decide_stop(turn: &Turn, tree: TreeHash, budget: &Budgets,
                   check: impl FnOnce() -> StopOutcome) -> (StopDecision, Turn) { /* the table of §1.6 */ }
```

Two things follow from this shape. First, `stop` no longer inspects `out.stdout`. A
`StopDecision::LetStop` *is* the end of the turn, and the next state is `Turn::Ended`. Second,
every reset that is spread out today (`blocks`, capability `turn`, outside mirror) becomes a
consequence of `Turn::on_prompt` returning a new `Open`. The modules that care subscribe to
`TurnOpened`; they do not delete their own files.

### 5.5 One decision type, one response type

```rust
/// What Forge decides about a tool call before it runs. Replaces model::Decision (as the
/// outcome), guard::Outcome, StoredFileRule.decision: String, and the "deny"/"ask"/"allow"
/// literals.
pub enum Permission { NoOpinion, Allow(Reason), Deny(Reason), Ask(Ask) }

pub struct Ask { pub rule: RuleId, pub concern: String, pub question: Option<String> }

/// The answer of one hook process, before serialization.
pub enum Response {
    Silent,
    PreTool(Permission),
    Rewrite(Value),                                  // Forge's agents' calls
    Context { text: AgentText, delivery: Delivery }, // additionalContext of the event at hand
    Stop(StopDecision),
    SubagentStop(Option<AgentText>),                 // decision: block for subagents
    Permission(Verdict),                             // PermissionRequest's behavior
    Rewake(AgentText),                               // asyncRewake: stderr + exit 2
    System(String),                                  // shown to the person
    Terminal(String),
}

pub enum Delivery { Now, AtBatchEnd(ToolUseId) }

impl Response {
    /// The ONLY function that writes Claude Code's JSON (lib.rs:312-327, 37 sites today).
    pub fn into_output(self, ev: ClaudeEvent) -> Output;
}
```

### 5.6 Routing an ask, in one place

```rust
pub enum AskRoute { Person, Reviewer(ReviewKey), Settled(Verdict) }

/// review_ask + wanted + permission_request's copy, as one function.
pub fn route(ask: &Ask, call: &Call, scope: &Scope, env: &AskPolicy, store: &SessionStore) -> AskRoute;

pub enum AskPolicy { Always, Never, Auto { unattended: bool } } // FORGE_ASK_REVIEW + entrypoint, parsed once

impl Permission {
    /// The four `.unwrap_or_else(|| pre_decision("ask", ..))` sites become this.
    pub fn resolve(self, call: &Call, scope: &Scope, policy: &AskPolicy,
                   store: &SessionStore) -> (Permission, Vec<Effect>) {
        match self {
            Permission::Ask(a) => match route(&a, call, scope, policy, store) {
                AskRoute::Person => (Permission::Ask(a), vec![]),
                AskRoute::Settled(v) => (v.into_permission(), vec![]),
                AskRoute::Reviewer(k) => (Permission::Deny(Reason::review_call()),
                                          vec![Effect::RequestReview(k, a)]),
            },
            p => (p, vec![]),
        }
    }
}
```

### 5.7 The reviewer as a state machine

```rust
pub enum Review {
    Waiting { key: ReviewKey, prompt: String, created: Instant },
    Running { key: ReviewKey, agent: AgentId, since: Instant, retries: u8 },
    Closing { agent: AgentId },          // answer recorded; replaces agents/closing/<agent>
}
pub struct Verdict { pub decision: AllowDeny, pub reason: String }   // replaces (bool, String)
pub enum AllowDeny { Allow, Deny }

impl Review {
    pub fn on_answer(self, msg: &str, now: Instant, budget: &Budgets) -> (Option<Review>, Response, Option<Verdict>);
}
```

### 5.8 Budgets

```rust
/// Every cap of the session in one place, so they are reviewed together and the coupled ones
/// are derived, not repeated (REVIEW_CAP < guard timeout).
pub struct Budgets {
    pub stop_blocks: u8,            // 3
    pub edit_files: usize,          // 20
    pub agent_lines_edit: usize,    // 20
    pub agent_text_stop: TextCap,   // 40 lines / 6000 chars
    pub capabilities_chars: usize,  // 8000
    pub prompt_chars: usize,        // 8000
    pub review: Duration,           // derived: guard hook timeout - 10 s
    pub review_answers: u8,         // 3
    pub engine_connect: EngineWaits,// 200 ms / 2 s / 120 s by purpose
    pub sweep: Sweeps,              // 1 day bash, 3 days sessions, 1 h held findings
}
```

### 5.9 The hook core: `decide`

```rust
/// Pure except for the narrow ports it takes (the checker, the capability engine, git status).
pub fn decide(env: &Envelope, scope: &Scope, state: &SessionState, ports: &Ports)
    -> (Response, Vec<Effect>);

pub enum Effect {
    SaveTurn(Turn), Note(Note), RequestReview(ReviewKey, Ask), Hold(ToolUseId, Vec<Finding>),
    Told(Told), SnapshotBash(ToolUseId), StartEngine, EngineChanged(Vec<String>),
    ExportEnv(String, PathBuf), Log(LogLine),
}

pub fn run(forge_event: ForgeEvent, stdin: &[u8], rt: &Runtime) -> Output {
    let input = HookInput::parse(stdin);
    let Some(env) = Envelope::parse(forge_event, &input) else { return Output::silent() };
    let scope = Scope::load(&env, rt);
    let state = scope.store().map(SessionStore::load).unwrap_or_default();
    let (resp, effects) = decide(&env, &scope, &state, &rt.ports());
    rt.perform(effects);                          // the only writer of the state directory
    resp.into_output(env.claude_event())
}
```

### 5.10 Apply: Desired, Actual, Record, ChangeSet

```rust
/// Where an artifact lives, and how Forge may touch it (spec §4.2, all seven categories).
pub enum Ownership {
    Owned,                                         // whole file; hash recorded
    Appended { entries: Vec<SettingsEntry> },      // settings
    Block { manager: HookManager },                // marked block
    Included { key: IncludeKey },                  // the one key that includes .forge/tools/<f>
    MachineSetting { entries: Vec<SettingsEntry> },// settings.local.json, plugins off
    Personal,                                      // .forge/local/**: written, never recorded in the lock
    UserConfig,                                    // ~/.claude/agents/quality-reviewer.md
}

pub enum Audience { Shared /* committed, consent asked */, Machine /* this machine's record */ }

pub struct Artifact { pub path: RelPath, pub ownership: Ownership, pub content: Desired }

/// Computed purely from plan + resolved decisions + tool setup + machine facts.
pub struct DesiredState { pub artifacts: Vec<Artifact>, pub level: Level }
impl DesiredState { pub fn empty(level: Level) -> Self }    // what `remove` wants

/// What the previous apply did: the lock (Shared) and the machine record (Machine), one type.
pub struct Record { pub entries: Vec<Recorded> }
pub struct Recorded { pub path: RelPath, pub ownership: Ownership, pub audience: Audience,
                      pub fingerprint: Fingerprint }

pub struct ActualState { /* the files, read lazily by path */ }

pub enum Change {
    Write { path: RelPath, before: Option<String>, after: String, ownership: Ownership },
    Delete { path: RelPath, ownership: Ownership },
    Settings { file: RelPath, add: Vec<SettingsEntry>, remove: Vec<SettingsEntry> },
    Block { file: RelPath, op: BlockOp },
    Include { file: RelPath, op: IncludeOp },
}
impl Change { pub fn audience(&self) -> Audience; pub fn needs_consent(&self) -> bool; }

pub enum Drift {
    Modified(RelPath), NotForges(RelPath), BlockModified(RelPath), EntryMissing(SettingsEntry),
    Overridden { file: RelPath, path: String, theirs: Value, ours: Value },
    IncludeMissing(RelPath),
}

pub struct ChangeSet { pub changes: Vec<Change>, pub drift: Vec<Drift>, pub record: Record }

/// One diff, used by apply (desired = plan), remove (desired = empty), diff and status.
pub fn diff(desired: &DesiredState, actual: &ActualState, record: &Record) -> ChangeSet;

/// One writer: performs the changes in a safe order, writes the record last.
pub fn write(cs: &ChangeSet, base: &Path) -> Result<Record, WriteError>;
```

What this changes:
- `remove()` becomes `write(&diff(&DesiredState::empty(level), &actual, &record), base)`. The
  include, the plugin `false`, the agent file and Serena's directory are each an `Artifact` with
  its own inverse, written once in `Change`'s impl.
- `forge diff` and `--dry-run` print the `ChangeSet`, which now includes the included keys and
  the plugin entries that are invisible today.
- Drift is a field of the `ChangeSet` (typed `Drift`). `status`, `diff`, `apply`'s "stuck" and
  `remove`'s warnings read it; nothing re-derives it.
- `Previous` disappears. `Record` is what was applied, and the desired pins come from the plan,
  not from overwriting `prev.tools`.
- A setup that changes the plan's inputs becomes explicit: `apply` is a fixpoint,
  `loop { cs = diff(desired(plan(inputs))); write(cs); if !setups.accepted_any() { break } }`,
  with the 3-iteration bound as a budget.

### 5.11 One report, several renderers

```rust
#[derive(Serialize)]
pub struct StatusReport {
    pub forge_version: String, pub level: Level, pub base: PathBuf, pub applied: Option<String>,
    pub packs: Vec<PackLine>, pub rules: Vec<RuleReport>,      // each with its Decision
    pub capabilities: Vec<CapabilityStatus>, pub drift: Vec<Drift>, pub setups: Vec<PendingSetup>,
    pub tools: ToolsReport, pub pre_commit: Option<PreCommitState>, pub notes: Vec<String>,
}
impl StatusReport { pub fn build(ctx: &Ctx, probe: &dyn ToolProbe) -> Self; }
impl std::fmt::Display for StatusReport { /* the text */ }
// status --json: serde_json::to_string_pretty(&report). explain: the same report, filtered.
```

### 5.12 Decisions as a resolution layer

```rust
/// Who an item binds (spec glossary: project / personal / off). Resolved once, carried by the item.
pub enum Decision { Project { decided: bool }, Personal, Off { reason: String } }

impl Decision {
    /// Where its artifacts go: the one rule every consumer of `just_me` re-implements today.
    pub fn audience(&self) -> Option<Audience> {
        match self {
            Decision::Project { .. } => Some(Audience::Shared),
            Decision::Personal => Some(Audience::Machine),
            Decision::Off { .. } => None,
        }
    }
}

pub struct Resolved<T> { pub item: T, pub decision: Decision }

/// One pass over everything a pack offers: rules, capabilities, setups, tool switch-offs.
pub fn resolve(config: Option<&ProjectConfig>, level: Level, items: impl Iterator<Item = Id>)
    -> Resolutions;

/// A kind states what each decision means for it, in one place, instead of each consumer:
pub trait Decidable {
    /// Setups: Personal is not allowed (an offer changes shared files).
    fn allows(d: &Decision) -> bool;
}
```

`RuleStatus.just_me`, `Selected.undecided`, `Selected.disabled` and the double `decided()` call
collapse into `Resolved<RuleStatus>`. The planner then routes a personal rule's settings and tool
config to `Audience::Machine` while it plans them, instead of planning them as shared and
truncating (rules.rs:209).

### 5.13 Setups

```rust
pub struct Proposal { pub id: SetupId, pub what: Vec<String>, pub why: Option<String>,
                      pub changes: Vec<Change> /* or steps that run commands */ }

pub trait Setup {
    fn propose(&self, env: &SetupEnv) -> Option<Proposal>;
    /// After acceptance: the project's (offers, init) or recorded (include key, pre-commit block).
    fn ownership_after(&self) -> Option<Ownership>;
}
// impls: PackOffer (data), PreCommit, ToolInclude, InitTemplate
```

---

## 6. Before → after, on real code

### 6.1 Stop and the end of the turn (events.rs:954-1069)

Before (abridged):

```rust
pub fn stop(rt: &Runtime, input: &HookInput) -> Output {
    let out = stop_check(rt, input);
    if out.stdout.is_empty() && out.code == 0          // the turn's end, read off the wire format
        && let Some(t) = rt.project(input).and_then(|p| p.snapshot())
    { state::write_atomic(&t.join(TURN_ENDED), b""); }
    out
}
fn stop_check(..) -> Output {
    let counter = p.session_dir.join("blocks");
    if !input.stop_hook_active { let _ = std::fs::remove_file(&counter); }
    let (pass, fail) = match &snap { Some(s) => (s.join("pass"), s.join("fail")),
                                     None => (p.session_dir.join("last-pass"), p.session_dir.join("last-fail")) };
    if read(&pass).as_deref() == Some(hash.as_str()) { return Output::silent(); }
    let count: u32 = read(&counter).and_then(|c| c.parse().ok()).unwrap_or(0);
    if count >= MAX_BLOCKS { let _ = std::fs::remove_file(&counter); p.note(..); return Output::silent(); }
    if same_failure && reason_file.is_file() { let _ = std::fs::remove_file(&counter); p.note(..); return Output::silent(); }
    // … run, then 3 arms that write/delete pass, fail, fail.reason, counter
}
```

After:

```rust
fn on_stop(turn: Turn, continuing: bool, tree: TreeHash, b: &Budgets, ports: &Ports)
    -> (StopDecision, Turn, Vec<Effect>)
{
    let Turn::Open { base, request, mut stops } = turn else {
        return (StopDecision::LetStop { note: None }, turn, vec![]);
    };
    if !continuing { stops.blocks = 0; }
    let decision = match stops.last_for(&tree) {
        _ if base.tree == tree                       => StopDecision::LetStop { note: None },
        Some(StopVerdict::Passed)                    => StopDecision::LetStop { note: None },
        _ if stops.blocks >= b.stop_blocks           => StopDecision::LetStop { note: Some(Note::gave_up(b.stop_blocks)) },
        Some(StopVerdict::Failed { .. })             => StopDecision::LetStop { note: Some(Note::shown_once()) },
        _ => match ports.stop_check(&base) {
            o if o.fails()      => { stops.record(tree, StopVerdict::Failed { shown: o.text(b) }); StopDecision::Block(o.text(b)) }
            o if o.advises()    => { stops.record(tree, StopVerdict::Advised);                      StopDecision::Block(o.text(b)) }
            _                   => { stops.record(tree, StopVerdict::Passed);                       StopDecision::LetStop { note: None } }
        },
    };
    let next = match &decision {
        StopDecision::LetStop { .. } => Turn::Ended { base },
        StopDecision::Block(_)       => { stops.blocks += 1; Turn::Open { base, request, stops } }
    };
    (decision, next.clone(), vec![Effect::SaveTurn(next)])
}
```

Each branch is one line of the spec's Stop table. "The turn ends" is the `LetStop` arm, not a
property of stdout.

### 6.2 PreToolUse: `user: bool`, duplicated cache loads, deferral (guard.rs:19-101, 140-245, 262-323)

Before:

```rust
pub fn pre_tool_use(rt: &Runtime, input: &HookInput, user: bool) -> Output {
    let mine = agents::who(input) == Who::Reviewer;
    let checks = !mine;
    let project = if user { None } else { rt.project(input) };
    let project_cache = match (user, tool) {
        (true, "Bash") => rt.project(input).and_then(|p| std::fs::read(p.state.join("hook-cache.json")) …),
        _ => None };
    let refusals_here = user || !rt.user_lock().is_some_and(|l| l.is_file());
    if refusals_here && names_internal(..) { return pre_decision("deny", INTERNAL_REASON); }
    …
    match (tool, parsed) {
        ("Bash", Some(parsed)) => bash(rt, input, &cwd, &parsed, user, checks, rules, project_cache),
        ("Edit" | "Write" | "MultiEdit", _) if !user && !mine => testedit::pre(rt, input, &cwd),
        _ => Output::silent() }
}
// bash() and file_rule() each re-load the user cache with the same 20 lines, re-resolve the
// project, and each end in review::review_ask(..).unwrap_or_else(|| pre_decision("ask", ..)).
```

After:

```rust
fn on_pre_tool(env: &Envelope, call: &Call, scope: &Scope, st: &SessionState, p: &Ports)
    -> (Response, Vec<Effect>)
{
    let checks: [&dyn Fn() -> Permission; 5] = [
        &|| refusals::internal(call, scope),        // runs only when scope.duties.refusals == env.level
        &|| refusals::forge_cli(call, scope, st),
        &|| behaviour::judge(call, scope, st),
        &|| permissions::file_rule(call, scope),     // one cache per level, from Scope
        &|| guard::bash(call, scope, st),            // Tool::Bash only
    ];
    let verdict = checks.iter().map(|c| c()).find(|p| !matches!(p, Permission::NoOpinion))
        .or_else(|| testedit::judge(call, scope, st))   // Tool::Edit at Level::Project only
        .unwrap_or(Permission::NoOpinion);
    let (verdict, mut fx) = verdict.resolve(call, scope, &p.ask_policy, &st.store);
    if verdict.lets_through() && matches!(call.tool, Tool::Bash { .. } | Tool::Edit { kind: EditKind::Mcp, .. }) {
        fx.push(Effect::SnapshotBash(call.id.clone()?));
    }
    (Response::PreTool(verdict), fx)
}
```

`Actor::Reviewer` never reaches this function: the dispatcher sends it to `reviewer::handle`.

### 6.3 Ask routing: four copies → `Permission::resolve`

Before, four times (guard.rs:192-210, 308-322; behaviour.rs:315-328; testedit.rs:162-174):

```rust
let ask = Ask { rule: &f.id, concern: &f.reason, question: f.review.as_deref(), request: None };
let state = project.as_ref().map_or_else(|| rt.user_state(), |p| p.state.clone());
let session_dir = project.as_ref().map(|p| p.session_dir.clone());
review::review_ask(rt, input, &ask, &state, session_dir.as_deref(), cwd)
    .unwrap_or_else(|| pre_decision("ask", &f.reason))
```

After: each check returns `Permission::Ask(Ask { rule, concern, question })`, and §5.6's
`resolve` runs once in `on_pre_tool`. `permission_request` is `route()` with a different
`Response` variant.

### 6.4 Remove as the inverse ChangeSet (remove.rs:14-202 vs changes.rs:331-555 + apply.rs:213-224, 570-620)

Before, `remove` hand-codes the inverse for settings (re-merging the local record), blocks,
files, ignored state, plugins and agents. It knows nothing of the included keys apply wrote into
the project's tool configs (apply.rs:214-220), so after `forge remove` a `ruff.toml` written as
`extend = ".forge/tools/ruff.toml"` points at a deleted file.

After:

```rust
pub fn remove(flags: &Flags) -> Result<u8, Error> {
    let ctx = Ctx::load(flags)?;                                  // Record + ActualState
    let cs = diff(&DesiredState::empty(ctx.level), &ctx.actual, &ctx.record);
    for d in &cs.drift { eprintln!("forge: {d}; removing it anyway"); }
    ui::confirm_shared(&cs, flags)?;                              // same consent rule as apply
    if flags.dry_run { ui::print(&cs); return Ok(0); }
    write(&cs, &ctx.base)?;                                       // the Include change removes the key
    Ok(u8::from(cs.has_stuck()))
}
```

### 6.5 status: one report, two renderers (status.rs:129-425)

Before, a `json!` literal of 30 keys (status.rs:209-238) plus about 180 lines of `println!` over
the same locals, with names that differ between the two. After, `StatusReport::build` plus
`Serialize` plus `Display` (§5.11). The drift section prints `Vec<Drift>`, typed and identical in
both formats.

---

## 7. Design rules for contributors

1. **Parse at the edge, once.** Claude Code's JSON is read in `protocol.rs` into `Envelope`. A
   handler never calls `input_str("…")`, never reads `hook_event_name`, and never matches a tool
   name string. A new tool or protocol field means one change to the parser.
2. **Answer with a type.** Handlers return `Response` / `Permission`. Only
   `Response::into_output` writes `hookSpecificOutput`, `decision`, `permissionDecision` or
   `behavior`. Never `json!` in a handler.
3. **No booleans for concepts.** `user: bool` → `Level`; `mine`/`checks` → `Actor`; `just_me` →
   `Decision`; `shared: bool` / `ends_with("settings.local.json")` → `Audience`;
   `(bool, String)` → `Verdict`. A parameter named for its caller's reason (`snapshot` meaning
   "not the reviewer") is a missing type.
4. **One place per decision.** For each question ("is the turn open?", "does this level answer
   refusals?", "is this file drifted?", "who does this rule bind?", "may this ask go to a
   reviewer?") there is one function, and a `grep` for its inputs should find only that function.
   When a fix needs the same condition at a second site, extract the concept first, then fix.
5. **State has a type and one owner.** Every file under the state directory is written and read
   through `SessionStore`/`Record`. File *existence* never encodes meaning on its own: a marker
   file is a field of a serialized state. Formats shared across crates (the turn snapshot) have
   one reader in a low crate.
6. **Lifecycles are enums with transitions.** Turn, Review, BashSnapshot and Setup have explicit
   states and `on_<event>` methods that return the next state. A transition is never inferred
   from output ("stdout empty → the turn ended").
7. **Apply's every write is a `Change` with an `Ownership`.** If apply touches a file, `diff`
   shows it, the `Record` remembers it (or its ownership says it is the project's from now on),
   and `remove` inverts it without a line of remove-specific code. Writing a file outside
   `write(ChangeSet)` is a bug.
8. **Drift is data.** It is a `Drift` value computed by `diff`. Status, diff, apply and remove
   render it; none re-derives it.
9. **One report model per command, many renderers.** Text and JSON are two `impl`s over one
   struct; a field exists in both or in neither.
10. **Decisions are resolved once and carried.** A planned item carries `Decision`. Consumers ask
    `decision.audience()` and never re-read `forge.yaml` or call `decided()` again. What a
    decision means for a kind (setups may not be personal) is in that kind's `Decidable` impl.
11. **Budgets live in `Budgets`.** No numeric literal caps in handlers. Coupled numbers (review
    time vs hook timeout) are derived from each other.
12. **Effects are returned, not performed, in decision code.** `decide` returns `Vec<Effect>`;
    the runtime performs them. A gate (capabilities off, reviewer actor) is checked before any
    effect is produced.
13. **No compatibility branches.** Forge has no users: delete the 0.5 migration and the
    "earlier lock still read" paths instead of carrying them through the new types.

---

## 8. Suggested order (each step stands alone)

1. Delete the 0.5 migration (§2.6). It removes the `old_*` fields before `Changes` is reshaped.
2. `protocol.rs`:
   - `ForgeEvent`, `Tool`, `Actor`, `Prompt`, and the `Response` enum with `into_output`.
   - Generate `EVENTS`, the dispatch and the hooks.rs matchers from them.
   - Mechanical, no behaviour change; it removes the 37 JSON sites.
3. `Scope` + `Duties`: one project resolution and one cache loader per process. This removes
   `user: bool` and the 3 deferral checks.
4. `TurnBase` in forge-core, the single snapshot reader (7 parsers → 1). Then `Turn` +
   `decide_stop` + `SessionStore`.
5. `Permission` + `AskRoute` + the `Review` state machine (§5.5-5.7).
6. `Decision`/`Resolved<T>` in render (§5.12): remove `just_me` and `undecided`.
7. Apply:
   - First `Ownership` + `Change` + `Record`, with `Included`, `MachineSetting` and `UserConfig`
     artifacts brought into the plan.
   - Then `remove = diff(empty)`.
   - Then `StatusReport`.
