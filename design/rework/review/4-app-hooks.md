# Review 4: forge-app and forge-hooks (special cases and complexity)

Scope: every file under `crates/forge-app` and `crates/forge-hooks`. Neither crate has an `examples/` directory. 51 files, 13,810 lines, all read in full.

## Coverage

| Path | Lines | Verdict |
|---|---:|---|
| crates/forge-app/Cargo.toml | 32 | clean |
| crates/forge-app/README.md | 74 | clean (its Gaps section confirms #10 and #15) |
| crates/forge-app/src/lib.rs | 45 | clean |
| crates/forge-app/src/types.rs | 25 | clean |
| crates/forge-app/src/capability.rs | 42 | findings #15 |
| crates/forge-app/src/context.rs | 45 | clean |
| crates/forge-app/src/report/unified.rs | 86 | clean |
| crates/forge-app/src/self_update.rs | 98 | findings #21 |
| crates/forge-app/src/port.rs | 108 | clean |
| crates/forge-app/src/writing.rs | 110 | findings #8, #21 |
| crates/forge-app/src/analysis.rs | 112 | findings #15, #17 |
| crates/forge-app/src/forge_yaml.rs | 113 | clean |
| crates/forge-app/src/remove.rs | 120 | findings #3 |
| crates/forge-app/src/exit.rs | 121 | findings #6 |
| crates/forge-app/src/status.rs | 169 | findings #8, #13 |
| crates/forge-app/src/project.rs | 231 | findings #15, #19, #21 |
| crates/forge-app/src/check.rs | 334 | findings #2, #6, #9, #15, #17 |
| crates/forge-app/src/audit.rs | 369 | findings #2, #9, #11 |
| crates/forge-app/src/wiring.rs | 401 | findings #1, #15, #16, #21 |
| crates/forge-app/src/pipeline.rs | 447 | findings #2, #7, #16, #21 |
| crates/forge-app/src/servers.rs | 515 | findings #1, #2, #16, #17 |
| crates/forge-app/src/apply.rs | 558 | findings #7, #19, #21 |
| crates/forge-app/src/report/mod.rs | 760 | findings #8 |
| crates/forge-app/src/report/build.rs | 905 | findings #2, #7, #9, #17, #19, #21 |
| crates/forge-app/src/pack.rs | 1808 | findings #1, #2, #9, #10, #11, #12, #13, #14, #15 |
| crates/forge-hooks/Cargo.toml | 30 | clean |
| crates/forge-hooks/README.md | 76 | clean |
| crates/forge-hooks/src/lib.rs | 167 | clean |
| crates/forge-hooks/src/engine.rs | 37 | clean |
| crates/forge-hooks/src/error.rs | 70 | clean |
| crates/forge-hooks/src/response.rs | 74 | clean |
| crates/forge-hooks/src/budgets.rs | 124 | clean |
| crates/forge-hooks/src/notes.rs | 131 | findings #9, #22 |
| crates/forge-hooks/src/scope.rs | 132 | findings #15 |
| crates/forge-hooks/src/event.rs | 355 | findings #5 |
| crates/forge-hooks/src/wire.rs | 305 | findings #3, #5 |
| crates/forge-hooks/src/store.rs | 372 | clean |
| crates/forge-hooks/src/turn.rs | 388 | findings #21 |
| crates/forge-hooks/src/review.rs | 245 | findings #3 |
| crates/forge-hooks/src/snapshot.rs | 247 | clean |
| crates/forge-hooks/src/cache.rs | 439 | findings #1, #2, #15 |
| crates/forge-hooks/src/decide/mod.rs | 406 | clean |
| crates/forge-hooks/src/decide/pre.rs | 392 | findings #3, #4, #5, #6, #23, #24 |
| crates/forge-hooks/src/decide/agents.rs | 199 | findings #3, #4, #5, #21 |
| crates/forge-hooks/src/decide/events.rs | 470 | findings #5, #18, #19, #23 |
| crates/forge-hooks/src/decide/stop.rs | 40 | clean |
| crates/forge-hooks/src/decide/norms.rs | 76 | findings #20 |
| crates/forge-hooks/src/runtime/mod.rs | 716 | findings #14, #15, #20, #22 |
| crates/forge-hooks/src/runtime/types.rs | 231 | findings #1, #2 |
| crates/forge-hooks/src/runtime/planning.rs | 237 | findings #15, #22 |
| crates/forge-hooks/src/runtime/checks.rs | 223 | findings #2, #14, #15 |

## Findings (most valuable first)

### 1. Ecosystem `installed`/`environment`/`install` and tool `serve` sections are parsed from raw JSON in about 10 places, with different defaults
This is the consumer side of the known `Section(Value)` finding. In these two crates the cost is concrete: each place has its own rules.
- Ecosystem `installed`:
  - `wiring.rs:166-182` (`FactsUnits::build`) reads `installed` only when `format` is `json`, and requires `manifest`, `name` and `version`.
  - `servers.rs:365-393` (`package_dir`, `installed`) reads `/installed/manifest` and `/installed/version` with a default of `"version"`, checks no `format`, and ignores `name`.
- `FactsUnit::manifest_version` (`wiring.rs:115-136`) and `ProjectServers::installed` (`servers.rs:376`) both answer the same question: what version a package's installed manifest gives.
- Ecosystem `environment`:
  - `wiring.rs:193-201` reads `dir`/`bin` and walks the units upward through `parent_unit`.
  - `servers.rs:397-412` reads `dir`/`bin`/`runtime`/`marker` and walks the directories upward by string with `up()`. That is two different meanings of "above".
  - `pack.rs:1034-1040` reads `install` and `/environment/dir`.
- Tool `serve`:
  - `serve.mcp` is read in `servers.rs:226-323` (`holding`, `mcp_servers`, `mcp_entry`, `project_files`), `report/build.rs:702-711` (`/lsp/languages`, `/mcp/server`) and `cache.rs:305-325` (`server_of`).
  - `serve.types.language` is read in `runtime/types.rs:130-132`.
  - `serve.types.tests` (`defaults`, `files`, `types`, `requirement`, and the `{dependencies}`/`{types}`/`{requirements}` templating in `Fill`) is read in `pack.rs:514-536` and `956-1023`.
  - `mcp_entry` has its own mini-language as well: `{project}`, and `{runtime}`/`{package}`/`{version}`/`{tool}` substitution. `project_files` has a `{languages}` line expansion.
- **Why it costs:** one shape has four readers with diverging defaults. Changing the ecosystem format means editing app, hooks and pack test. MCP domain logic (the language holding rules of 06.141, `.mcp.json` entry building) lives in the use-case layer, not in `forge-services::mcp`, which already has `tool_for` and `prepare`.
- **General design:**
  - Add typed `EcosystemSpec { installed, environment, install }` and `ServeSpec { types, lsp, mcp }` in forge-packs (or forge-tools), with behaviour: `installed_version(dir)`, `package_dir(unit_dirs)`, `environment(dirs)`.
  - Move `holding`, `mcp_entry` and `project_files` into `forge_services::mcp`.
  - Then `FactsUnits`, `ProjectServers`, `SessionPlan::of` and pack test all call one method.
- **Saves:** about 200 lines here, plus one source of truth.

### 2. "Active", "asks types", "type units" and "tools an enforcement calls" are each recomputed with different predicates
- **What "active" means differs between places:**
  - `build.rs:232` uses `placement.at().is_some() && audience != Nobody`.
  - `audit.rs:43`, `check.rs:88`, `apply.rs:263,533`, `build.rs:368,387-406` and `pipeline.rs:259` use `placement.at().is_some()` only.
  - `servers.rs:117,165`, `cache.rs:173,186` and `runtime/types.rs:174` use `audience != Nobody` only.
  - `hooks runtime/checks.rs:172-173` uses `!r.units.is_empty()`.
- **What "asks types" means differs too:**
  - forge-model has `RuleInUnit::asks_types`: ast-grep `where`, or a `typecheck` run *when the language has a type service*.
  - `pack.rs:963-967` copies it without the `served` check.
  - `servers.rs:172-176` collects only `Enforcement::AstGrep(a).needs`.
  - `runtime/types.rs:174-182` keeps only the `typecheck` runs.
- **`type_units` is duplicated:** `servers.rs:111-124` (`ProjectServers::type_units`) and `cache.rs:186-195` (`SessionPlan::of`) are the same computation.
- **"Tools an enforcement calls" is duplicated:** `pipeline.rs:198-216` (`enforcement_tools`/`action_tools`) and `cache.rs:271-285` (`called_tools`) are identical. The same action walk is redone in `build.rs:624-627` (`unenforced_by_version`) and `pack.rs:850-879` (`read_ecosystems`, which also parses `{op:<tool>/` out of shell scripts by string).
- **Why it costs:** each reader picks a slightly different meaning of "active", so status counts, audits, check, provisioning and hooks can disagree on the same rule. Every new enforcement kind means finding all of these places.
- **General design:**
  - Add `Plan::active_rules()` and `active_policies()`, defined once.
  - Use `RuleInUnit::asks_types` everywhere, with a `Plan::type_units()`.
  - Give enforcements `Enforcement::tools()` and `Run::actions()`, which should be behaviour on the forge-packs model types (this confirms the known "model without behaviour" finding with exact duplicates).
- **Saves:** about 100 lines, and the inconsistency goes away.

### 3. The reviewer is a hard-wired one-off threaded through both crates
- **`remove.rs:31-79`:**
  - `keep_shared_reviewer`, `other_records` and `lists` (about 50 lines) exist for one file, `REVIEWER_FILE`.
  - `other_records` builds `Bases::project(PathBuf::from("/"), …)` as a fake root to read other repositories' machine records.
  - The `same || own_machine` skip logic is hard to follow.
- **`pipeline.rs:52-55,81-84`:** reviewer model and effort are part of `MachineSide`.
- **`wire.rs:164-167` (`is_reviewer_type`), `event.rs:252-259` (`AgentKind::Reviewer`):** the reviewer is classified at the wire, but whether it really is the session's reviewer needs the state (`pre.rs:37-44`).
- **`is_reviewer(ctx)` is re-checked at the head of every handler:** `pre_tool`, `post_tool`, `post_tool_types`, `trigger`, `subagent_stop`, `permission` (`events.rs:298,381,447`, `agents.rs:143,165`).
- **`review.rs:155`:** the agent name `"quality-reviewer"` is hard-coded in the text instead of using `REVIEWER`.
- **General design:**
  - Make "a machine-wide file listed by several records is released, not deleted" the normal path of `remove`. The diff should release *any* change whose path another record lists, using `Home` to enumerate the records instead of the `"/"` trick. The reviewer then needs no code of its own.
  - Resolve the actor once when building `Ctx` (`Actor::Reviewer` only when the state confirms it), and let `decide` dispatch on it instead of each handler re-asking.
- **Saves:** about 60 lines.

### 4. Ask-to-reviewer routing is written twice
- `pre.rs:264-305` (`route`) and `agents.rs:157-199` (`permission`) run the same flow:
  1. Get the `AskPolicy`.
  2. Build the `AskKey`.
  3. Answer from a cached verdict (`texts::settled`).
  4. Otherwise add a `Review` with the built `PromptFacts` unless one with that key exists.
  5. Answer `REVIEW_NEEDED`.
- They differ only in the `Asked` variant, the concern/question/created/changed values, and the response wrapper (`Pre` vs `Verdict`).
- **General design:** `fn ask(ctx, asked: Asked, call, facts) -> Either<Verdict, Vec<Effect>>`, with each caller mapping the result to its own response.
- **Saves:** about 30 lines.

### 5. Server tools are classified again at every use
- `wire.rs:99-100` makes every `mcp__*` call a `Tool::Server`.
- Its read/edit/refused kind is then looked up through `ctx.ports.plan().map(|p| p.server_tool(..))` in `pre.rs:89` (touched), `pre.rs:159` (act), `pre.rs:188-199` (refusal verdict), `pre.rs:311` (`snapshotted`), `agents.rs:103` and `events.rs:178` (`snapshot_id`).
- `pre.rs:308-316` `snapshotted` and `events.rs:175-184` `snapshot_id` are the same predicate.
- The hooks README says "its kind is the server facet's", but no code makes it so.
- **General design:** resolve `Tool::Server` into `Tool::Read`/`Tool::Edit`/`Tool::Refused` (carrying the server) once, when the plan is first needed (a `Ctx` step). After that, server tools take the normal path of every built-in tool.
- **Saves:** about 40 lines and four special cases.

### 6. The list of commands the agent may run exists three times, and the copies disagree (verified)
- `forge-cli/src/cli.rs:246-256` lets the agent run `pack dump`.
- `forge-hooks decide/pre.rs:33-34` `AGENT_COMMANDS` does not list `["pack","dump"]`. So the PreToolUse hook denies `claude-forge pack dump`, which the CLI itself would accept.
- `forge-app check.rs:46-47` repeats the list in a doc comment.
- `pre.rs:28-29` `BY_HAND` duplicates the text of `AppError::RunByAgent` (`exit.rs:89`).
- **General design:** one table, for example `forge_core::AGENT_COMMANDS` or a function on the command enum exported for the hooks, plus one message constant.
- **Saves:** about 10 lines, and fixes a divergence.

### 7. `apply` handles proposals through two parallel mechanisms, and fixes up forge-apply's output
- **Two kinds of proposal:**
  - Change-set proposals (`Consent::Proposal`: `GitHook`, `Block`, `Include`, `Setup`) are prompted in `apply.rs:374-421`.
  - `SetupProposal`s are prompted again in `apply.rs:463-499`.
  - Each has its own decline and "setup is incomplete; re-run with --yes" messages (`411-414`, `492-496`).
- **Near-duplicates inside the first mechanism:**
  - `GitHook` and `Block` are almost the same arm; only `yes_accepts` and the question differ.
  - `Include | Setup` share the question "Add forge's include to …". This is possibly wrong text for `Setup` (unsure).
- **The app corrects forge-apply's output:**
  - `pipeline.rs:183-190` (`prepare`) post-filters include proposals whose setup is decided `off` (05.90). forge-apply should never produce them.
  - `build.rs:537-542` repeats the same `Decision::Off` lookup.
  - `build.rs:524-530` merges both proposal kinds again for the report.
- **General design:** one proposal type in forge-apply that carries its question and whether `--yes` accepts it. Hand the decisions to `forge_apply::build`, so that off includes are never in the change set. `round()` then has a single loop.
- **Saves:** about 60 lines.

### 8. Report sections: "one table" is in fact six parallel switches
- Adding a section touches:
  - the `SectionKey` enum and `ALL`;
  - the `key()`, `is_empty()`, `json_of()` and `text_of()` matches (`report/mod.rs:86-697`);
  - a `Report` field;
  - `about()` per-field retains (`735-759`);
  - the explain exclusion list in `status.rs:142-146` (`Forge | Counts | CommitCheck | Ci`).
- `status.rs:142-146` repeats the "never empty" list in `is_empty` (`mod.rs:458`).
- One-off flags and rules:
  - `holds()` makes a special case of `Capabilities`.
  - `PackLine::Inactive.explain_only` is a `#[serde(skip)]` field for one rule (168), used only by `for_status`.
- `forge diff` text is built twice: `writing.rs:20-30` (`diffs`/`diff_text` over a `ChangeSet`) and `Report::diff_text` (`mod.rs:718-725`).
- **General design:**
  - A `Section` value (key, heading, `Serialize` payload, `render_text`, `is_empty`, `about(item)`, `in_explain`), with `Report` as an ordered `Vec<Section>`.
  - Status and explain filters become properties of the section, not lists at call sites.
  - One diff text.
- **Saves:** about 120 lines.

### 9. Enum-to-word tables for types owned elsewhere live in the use cases
- `build.rs`: `kind_of` (129), `origin` (122), `ownership` (821), `edit_kind` (832), `decision` (109), plus the delivery, availability and `PatternSource` maps (482-491, 573-578) and the audit status map (354-364).
- `check.rs:290-304` (status and severity words), and `JsonFinding` re-serialising `Finding`.
- `agents.rs:54-57` (allow/deny, although `AllowDeny` already derives lowercase serde).
- `notes.rs:21-28,91`: a `KINDS` table to parse `NoteKind` back from text.
- `audit.rs:83-90`: `weight()`, which could be `Ord` on `AuditStatus`.
- `pack.rs`: a stringly `expect: &'static str` (`"match"`, `"no_match"`, `"selected"`, `"not_selected"`), compared with `case.expect == "match"` in `want()` (1442). `forge_tools::audit::Expect` already exists.
- **General design:** `as_str`/`Display`/`FromStr`/`Serialize` on the owning types (forge-apply, forge-model, forge-core). Pack test uses `Expect`.
- **Saves:** about 100 lines.

### 10. Pack test's glob-to-path guesser is deletable
- `case_path`, `fill`, `alternatives`, `first_alternative` and `fill_inner` (`pack.rs:278-457`, about 175 lines) guess a text case's path.
- The crate README (Gaps) says resolution 157's `path:` replaces this once packs are migrated.
- `fill` re-implements the brace walk `alternatives` already does.
- `audit.rs:170` uses `case_path` only to get an extension.
- **General design:** give the case its `path`, and derive the extension from the language's `example`.
- **Saves:** about 175 lines.

### 11. Pack test judges a case along two paths, through a back door into the audits
- `pack.rs:1237-1252` routes a rule whose enforcements are all `tool` (plus stand-ins, counted by matching `AstGrep`/`Grep` `StandIn::Allowed` only) to `audited()` (`1396-1440`).
- That path goes through `audit.rs:339-369` (`CaseRepository`, `case_hits`), which builds a throw-away `Auditor` and calls `runs(…, effective: false)`. The `effective: bool` flag exists only for this caller.
- `case_hits` also re-maps `AuditStatus` to strings.
- Every other rule goes through `Check::run`.
- **General design:** let forge-check run a rule's `tool` enforcement against a case on a turn-end request, the same way it runs the other kinds. Then pack test has one judging path, and the audit's internals stay private.
- **Unsure:** 04.85 specifies "as the audit hands a test", so this may need a spec change first.
- **Saves:** about 100 lines.

### 12. Pack test re-implements apply's tool layering
- `pack.rs:1454-1525` (`tool_layers`) rebuilds what `forge apply` writes for tool layers and includes (06.59-06.64), "as `forge apply` writes them".
- **General design:** take the case plan's `Desired` from forge-apply, keep only the tool-layer and include artifacts, and write them with forge-apply's writer. The hooks already do exactly this for setup actions (`runtime/mod.rs:181`, `write_action`).
- **Saves:** about 60 lines, and the two can no longer drift.

### 13. Reading an item's file from its provenance is copied three times
- `status.rs:106-113` (`item_file`), `pack.rs:93-104` (`file_json`) and `pack.rs:1779-1786` (`CapabilityCases::recording`) each turn a provenance into bytes.
- Each uses `strip_prefix("packs/")` / `".forge/"` against the bundled tree or the root.
- **General design:** `Provenance::read(&Inputs)` in forge-packs.
- **Saves:** about 25 lines.

### 14. Two implementations each of `Surroundings` and `ToolsHere`, and they disagree
- **`Surroundings`:** `pack.rs:1528-1561` (`CaseSurroundings`) and `hooks runtime/mod.rs:261-299` (`Around`). `is_executable` is `is_file()` in one and the exec bit in the other.
- **`ToolsHere`, and with it 05.18 "of an active pack":**
  - `pipeline.rs:268-291` (`TableHere`) counts a pack active anywhere (`activation().at(pack).is_some()`).
  - `hooks runtime/checks.rs:75-103` (`Here`) counts it active only at the root (`is_active(pack, ROOT)`).
  - So `forge use` and status can disagree with the hooks about capability availability.
- **Also duplicated:** `runtime/mod.rs:241-244` and `541-545` build resolver, views and `Here` twice in the same file.
- **General design:** one facts-backed `Surroundings` in forge-guard or forge-model, and one `ToolsHere` in forge-capabilities, with one definition.
- **Saves:** about 50 lines.

### 15. Setup copies: confirming the known finding, with counts
- **Building the pipeline from scratch:** the facts, plan, `ToolBase`, resolver, `machine`, `FactsUnits` and `tool_table` prefix is copied in `capability.rs:26-33`, `analysis.rs:53-60`, `check.rs:79-86`, `servers.rs:45-52` and `pack.rs:1191-1236`. The hooks rebuild it in `runtime/planning.rs` and `runtime/checks.rs:36-71` (`with_resolver`, a copy of `ToolBase::of_specs` and `resolver`).
- **"Accepted tool specs" is computed five ways:** `wiring.rs:311-320` (`ToolBase::specs`), `wiring.rs:399-401` (`accepted_specs`), `planning.rs:140`, `checks.rs:44` and `runtime/mod.rs:314`. A single app command builds them twice: `Loaded::plan` uses `accepted_specs`, then `ToolBase::new` builds them again.
- **Small exact copies:**
  - `ToolsConfigured`: `wiring.rs:380-396` and `planning.rs:228-237`.
  - `read_optional`: `project.rs:225-231` and `planning.rs:48-54`.
- **Constants:**
  - `forge.yaml` and the personal-file path are defined in `project.rs:21-23` and `cache.rs:26-28`, and appear as a literal in `scope.rs:17`.
  - `ProjectServers { … }` is built field-for-field in `analysis.rs`, `check.rs`, `servers.rs` and `pack.rs`.
- **General design:** one `Session` or `Analysis` built once in a shared crate (as already proposed), owning specs, resolver, units and servers.

### 16. Finding a unit by directory is re-implemented in each place
- **Unit of a directory, falling back to the root:**
  - `FactsUnits::at` (`wiring.rs:227-229`, falls back to `units[0]`)
  - `AppSetupRunner::unit` (`pipeline.rs:308-311`)
  - `ProjectServers::unit_id` (`servers.rs:105-108`)
- **"Directories above" is defined two ways:** `parent_unit` (`wiring.rs:239-253`, by units) and `ProjectServers::up` (`servers.rs:350-361`, by string directories).
- **The unit's package manager is found by iterating ecosystems twice:** `AppSetupRunner::manager` and `tool_package` (`pipeline.rs:314-371`).
- **General design:** `Units::owning(dir)` and `Units::ancestors(id)` in forge-model, plus `ProjectFacts::manager(unit)`.
- **Saves:** about 40 lines.

### 17. Service plumbing is repeated, and the server inventory is computed twice by different rules
- **Repeated inside `servers.rs`:** `types`, `hub` and `mcp` (`159-250`) each repeat the `Platform::current()` error, the `installed`/`package_dir` closures and the `Resolution { … }` literal.
- **`Starter { … }` is built twice:** `servers.rs:129-136` and `build.rs:670-677`.
- **Which type services exist is decided two ways:**
  - Status (`build.rs:680-696`) lists a type service per unit of an active language pack.
  - Check and the hooks start them for units whose active rules ask types.
  - So status can list services that check never starts, or the reverse.
- **General design:** `ProjectServers::names()` as the one inventory, used by status, check, serve and the hooks' cache; a private `fn resolution(&self, table, dir)`; and one `Starter::of(world, exe)`.
- **Saves:** about 50 lines.

### 18. Decision code reads the store directly
- `decide/mod.rs:1-3` states that decisions read state and ask only the `Ports`.
- But `events.rs:195` (`changed_files`) and `events.rs:390` (`post_tool_types`) call `ctx.scope.store.bash(id)` themselves.
- **General design:** add the Bash snapshots to `SessionState` (loaded with the rest), or add a port.
- **Saves:** a few lines, and keeps the stated invariant.

### 19. The user level is a special case threaded through the code, partly redundantly
- **forge-app:** `Target::User` or `loaded.root.is_none()` branches in:
  - `apply.rs:66,77,204,463`
  - `project.rs:129-143,178-186,190-191,209-210`
  - `analysis.rs:61-64`
  - `build.rs:109-111,849-853,895-899` (`"not at user level"`), `328,412,665,776`
  - `audit.rs:30`
- **forge-hooks:** `events.rs:311` and `pre.rs:362` test `ctx.scope.level == Level::User` / `Level::Project` right before `applied_project(ctx)`, which already returns `None` at user level (`events.rs:26-28`). Those checks are dead.
- **General design:** the level as a value with capabilities (`has_decisions`, `has_setups`, `root()`), or a user level modelled as an empty project. Consumers then need no branch. Delete the redundant hook checks now.

### 20. Hooks parse forge-apply's norms-file format
- `decide/norms.rs:9-33` re-derives forge-apply's file naming (`forge-<pack>[-<8 hex>].md`) and body format (frontmatter, `DEFAULTS` line).
- `runtime/mod.rs:331-349` lists the directory by that prefix.
- **General design:** forge-apply's `desired::norms` module, which writes the files, exposes `read_written(dir) -> per-pack texts`.
- **Saves:** about 40 lines moved, and the format has one owner.

### 21. Small items: dead code, stringly logic, one-offs
- **Dead parameter:** `apply.rs:546` `print_notes(…, take: bool)` is always called with `true` (`429`, `505`).
- **Redundant fallback:** `project.rs:62-64` `claude_dir` adds `or_else(home/.claude)`, but `Env::claude_config_dir` (`forge-core world/env.rs:186-188`) already falls back to `~/.claude`.
- **Inconsistent fallback:** `hooks runtime/mod.rs:168` falls back to `<project>/.claude`, a third rule. It is unreachable in practice.
- **Vestigial line:** `agents.rs:75` `let _ = (since, wrong);`.
- **Trivial wrapper:** `turn.rs:312-314` `cap()` wraps `TextCap::apply`.
- **Repeated pattern:** `Turn::Open(d) | Turn::Ended(d)` is matched six times in `turn.rs`; a `fn data()` would replace them.
- **Stray doc:** `build.rs:68-69` has a doc comment for `atom_text` glued onto `seen_atoms`.
- **Stringly matching:** `writing.rs:90` matches drift to stuck paths with `d.to_string().starts_with(&p.to_string())`; `ChangeSet` should give the drift of a path.
- **Debug text shown to the person:** `apply.rs:351` `command_line` shows `{other:?}` for any command other than `AddPackages`; `checks.rs:45` formats an error with `{e:?}`.
- **Stripping a lower layer's prefix:** `apply.rs:489,538` call `trim_start_matches("forge: ")`; the error should not carry it.
- **One-off fallback:** `pipeline.rs:115-120` `this_os` maps every non-Darwin OS to `Linux`.
- **Fragile key:** `wiring.rs:110,209` key `holds` by `format!("{c:?}")`, a `Debug` string.
- **Layout coupling:** `pack.rs:1152` skips state entries named `types-*`, which couples to forge-services' state layout.
- **Integer round-trip:** `check.rs:138-142` maps `exit_code()` back to `Exit` through an integer.
- **Arms as data:** `self_update.rs:59-75`, one arm per install method, could be a method-to-hint table.

### 22. User-level state paths are built by hand in the hooks
- `notes.rs:18,74` (`user_state_dir().join("notes")`), `planning.rs:161` (`user_state_dir().join("plan")`) and `runtime/mod.rs:648` (`user_state_dir().join("verdicts.log")`) build paths by hand.
- The repository-level equivalents are methods on `Home` (`notes_dir`, `plan_cache_dir`, `verdicts_log`).
- **General design:** `Home` takes a level, or a `StateDir` per level, and owns these paths.

### 23. Two path normalisers in the hooks
- `pre.rs:60-74` (`absolute`, with `~`/`$HOME` expansion) and `events.rs:158-161` (`absolute_path`, without) both normalise a path.
- **General design:** one function, with the home directory optional.

### 24. Two verdict sources are bolted onto the guard's verdicts in the hooks
- `pre.rs:169-201` appends the test-edit ask (`test_edit_ask`, `206-245`) and the MCP server refusal to `guard.decide`'s verdicts before `precedence`.
- The test-edit path is one engine function (`EngineFunction::TestEdits`) carried through its own pieces:
  - `SessionPlan.test_edits` and `runs_test_edits`
  - the `test_edits` port
  - `Effect::Approve` and `turn.approved`
- **General design:** feed both into the guard as ordinary decision inputs (a server refusal is a policy-like deny; test edits are an engine-function verdict the guard asks through a port), so all of a call's verdicts come from one place.
- **Unsure:** this is worth it only if the guard's port can stay narrow.

## Themes
- **Pack data is interpreted by its consumers.** Ecosystem and `serve` sections are read as JSON in app, hooks and pack test, each with its own defaults and its own small templating language. Typed specs with behaviour would remove most of #1, #12 and #17.
- **Plan questions have no single answer.** "Active", "asks types", "type units", "tools called", "of an active pack" and "unit of a directory" are recomputed per caller, and the copies disagree (#2, #14, #16, #17). Methods on Plan, Units and Enforcement would make each the normal path.
- **One-off features have their own code paths.** The reviewer, the test-edit ask, server tools, user level and include-off are carried as dedicated branches across many files (#3, #5, #7, #19, #24), not as values that the general mechanism handles.
- **Use cases copy each other.** Pack test, status, check, apply and the hooks each rebuild the pipeline, layering, surroundings and report text (#8, #11, #12, #13, #15). The known shared-setup refactor plus a `Section` model removes about 1,000 lines across these two crates.
