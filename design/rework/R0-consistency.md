# R0: consistency pass over the specification

The pass over `spec/01`–`spec/12` that applies [R0-resolutions.md](R0-resolutions.md), unifies the vocabulary,
fixes cross-references and removes contradictions and duplicates. It also adds `spec/README.md` and
`design/benchmark.md`, and amends PLAN §2's Setup row. Resolution numbers (`R1`–`R48`) are those of
R0-resolutions.md. Behaviour ids below are **new** ids unless marked *old*.

## 1. Changes by category

### 1.1 Resolutions applied

| R | Where | Change |
|---|---|---|
| 1 | 02.56, 02 Formats, 03.43, 07 | `forge.yaml` keys are `decisions`, `roles`, `settings: {<pack id>: …}`. `pack.yaml`'s `settings` is one Shape. `enforce:` now only names a rule's list of enforcements. |
| 2 | 06.29, 06.62, 06.69, 06.87, 06.92, 06.93, 05.44 | Note kind `setup` → `config`; the refused selector key is a `config` note. |
| 3 | 06.138, 12 layout | A server's home is `<cache>/servers/<tool>/home/`. |
| 4 | 09.46, 11.30 | `forge test` → `forge pack test`; the agent-allowed list is 11.30's, and 09.46 refers to it. |
| 5 | 02.58, 02.66 | "exits non-zero" → exits 1. |
| 8 | 03 Definitions, 03.51, 03 role format, 04.32, 04.72, 05.11, 06.128, 08.5, 08.44, 09.20, 09.57 | Engine roles replaced by a closed list of role markers (`vendored`, `non_source`, `excluded`, `tests`, `prose`, `tool_cache`, `type_environment`, `packaging`), fields of role files; every engine reference reads a marker. |
| 10 | 02.27 | A project rule under an inactive pack: `forge status` says why. |
| 11 | 02.37 | Unchanged (already so). |
| 12 | 05.67 | A setup's `when` is judged per unit; a setup is open in a unit. |
| 13 | 02.15 | The host-pair rule applies "anywhere among the loaded packs". |
| 14 | 07.13 | `deprecated` absent; an unknown id in `forge.yaml` is a `config` note and `apply`/`diff`/`check` exit 2. Applied to `decisions`, `accept`, `packs` and `roles` alike (old 07.10, 07.36, 07.38 merged into it). |
| 15, 16, 35 | — | R4 migration items; nothing in the spec contradicts them (04.73 already passes values by placeholders only). |
| 17, 20, 21 | 08.6 | Already so; left. |
| 18 | 01 kinds table, 04.98–04.107 | `commands/<cmd>.yaml` format stays in 06; reading and matching moved to 04 (old 06.143–06.148 → 04.102–04.107; old 06.149 merged into 04.75). |
| 19 | 04 Definitions, 04.90, 09.41 | Deny wins over ask over allow, whatever the evaluation order, behaviours included; one precedence function; 09's ordered "first answer wins" list replaced; old 09.51 removed. |
| 22 | 05 | Already so. |
| 23 | 05.63, 05.64, 12 layout | Capability tests run for real; a case the selector cannot answer fails (no `NOT RUN`); answers kept in `<cache>/selector/<request hash>.json` keyed by the hash of the whole call. |
| 25 | 05.15, 07.18 | Capabilities may be `personal` (old 05.18 refusal removed). |
| 26 | 05.90, 11 `setups` section | A declined include setup leaves the audit unsatisfied; status says so with a `config` note. |
| 27 | — | No `forge setup` command anywhere. |
| 28 | 05.17 | Already so. |
| 29 | 05.3, 05.6, 05 Definitions, 05 Formats, glossary | Norms files: one per pack for the norms holding in all its units, one per distinct unit set otherwise (`forge-<pack>-<unit set>.md`). |
| 30 | 12.43, 11.31 | No cache root: fatal at startup, exit 2; no fallback. |
| 31 | 06.54, 06 Formats `codes` | `codes.renames: [{code, since, earlier}]`; no `until`. |
| 32 | 06.119, 09.29, 09 and 11 env tables | `FORGE_TYPES` removed; `FORGE_SERVERS=off` is the one switch. |
| 33 | 06.117 | One supervision table for every server kind. |
| 34 | 06 Definitions, 06.124, 06.126, 06.129, 12 layout | The type service is per unit: `<cache>/types/<repo-id>-<unit id>.sock`. |
| 36 | 06.69 | The personal option is given in the SessionStart context (09.27), not in norms. |
| 37 | 06 Definitions, 06.124, 06.133, 06.138–06.140, 09.29, 11.30, 11.35, 11 commands | `forge serve types \| lsp <language> \| mcp <server>` replaces `forge mcp`, `forge lsp`, `forge types serve/start`; `forge types <op>` stays for type questions. |
| 38 | 01 Setup row, 01.21, 05 Definitions, 05.78, 05.89, 06 Forge's layer, 06.64, 10.31, PLAN §2 | The include line is proposed as a setup, then owned and recorded `included`; `forge remove` takes it out. |
| 39 | `design/benchmark.md`, 09 Budgets | Latency targets moved to the benchmark; 09's run budgets now cite 08.6. |
| 40 | 09.2 | Already so. |
| 41 | 05.10, 02.19 | The user level writes no norms file; `norms` in a user-level pack is rejected. |
| 42 | 05.57–05.60, 10 | `forge use` behaviours stay in 05; 10's copy removed (old 10.85–10.88, 11.13). |
| 43 | 10.39 | The reviewer definition's other owners are found by reading the user record and every machine record. |
| 44 | 10.18 | Already so. |
| 45 | 09 Definitions, 09.20 | Session-plan inputs: record, whole `forge.yaml`, personal file, `.forge/` items, `packaging`-marked files. |
| 46 | 07 (old 07.3 removed), 07.26, 07 Formats, 11.29 | `forge.yaml` has no `forge:` key. |
| 47 | 12 Definitions, 12.12, 12.19 (new), 12.38, 12 layout | Install marker `<state>/install.toml` (`script`, `npm`, `pypi`, `cargo`). |
| 48 | 11 commands | `forge internal <function>` kept, hidden. |

R6, R7, R9 needed no change (02 already said so).

### 1.2 Vocabulary (PLAN §3 and the glossary)

- Glossary rewritten: 300 entries, alphabetical, one definition each, every term defined in any chapter's
  Definitions now present (Action, Area, Base-relative enforcement, Call matcher, Coverage, Duty, Hook scope,
  Install marker, Location, Origin, Role marker, Rule run, Run result, Run status, Stand-in, Turn request, …).
- Terms with two meanings across chapters were split:
  - **Change** (core concept: what a run judges) vs 10's diff unit → **artifact change** (10 says "change" locally).
  - **Candidate** (08: a finding before disposition) vs 05 → **candidate capability**.
  - **Request**: 05 keeps it (a trigger's text); 08 → **action request / action response**; 09 → **turn request**;
    05's service calls → **selector call**.
  - **Verdict** (09: the reviewer's answer) vs 08 → **run result**, 06 → **audit status**, 09 stop record → "outcome".
  - **Scope** (04: a rule's files) vs 09 → **hook scope**.
  - **Permission** (04: a Claude Code permission rule) vs 09 → **guard answer**.
  - **Decision** (core concept) vs 04 → **policy decision** (`deny` / `ask`).
  - **Review** (09: an ask under review) vs 08's run trigger `review` → trigger renamed **`pull-request`** (01 already
    called it "a pull request").
  - **Place** (renamed by PLAN §3 to unit / config location) vs 08's after-edit qualifier → **area**.
  - **Status** (08) → **run status**.
- **Trigger** is one concept: 05 and 08 define capability triggers and run triggers as its two kinds.
- "Code binding" (01) dropped for **code entry** (02); "tool-config audit (chapter 08)" → the **audit** (chapter 06).
- `pack.yaml` setups use `actions` (not `steps`); `keys` `setup: {setup, action}` (was `step`).

### 1.3 Cross-references and structure

- Every chapter renumbered sequentially after deletions and moves; all `NN.M` references across chapters
  re-pointed by script and then checked one by one against the behaviour they cite (203 distinct references).
- Bare chapter references in 06 (`(03)`) normalised to `(chapter 03)`.
- 05 and 06 behaviours normalised to the `- **NN.M** text` list form of the other chapters; 04 and 08 given a
  `## Behaviours` heading (their topic headings demoted one level).
- CLI: every command and flag mentioned anywhere is in 11's tables (added `forge hook [--user]`, `forge serve …`,
  `forge types <op>`, `--help`/`--version`); none in the table is unmentioned.
- Environment: every variable read anywhere is in 11's table (added `CLAUDE_CODE_ENTRYPOINT`, `TMPDIR`,
  `CLAUDE_CODE_TMPDIR`, `TERM_PROGRAM`, the selector's `key_variable`, `FORGE_VERSION`, `FORGE_INSTALL_DIR`).
- Paths: every `<cache>/…` and `<state>/…` path is in 12's layout (added `install.toml`, `<repo-id>/plan/`,
  `<repo-id>/verdicts.log`, `user/selector/configuration.yaml`, per-unit type-service sockets, selector answers).
  The undefined `<forge config>` root was replaced by `<state>/user/selector/configuration.yaml`.

### 1.4 Duplicates removed (old id → kept new id)

02.15→07.6, 02.16→07.7 · 04.5→02.19 · 04.10→03.18 · 04.49→06.55 · 04.85→02.20 · 05.3, 05.17→03.6 · 05.18→07.18 ·
05.64→10.24 · 05.72→07.19 · 06.143–06.148→04.102–04.107 (moved) · 06.149→04.75 · 07.10, 07.36, 07.38→07.13 ·
07.42→10.21 · 08.51→07.30 · 08.52→07.32 · 08.56→11.29 · 08.57→04.18 · 08.60–08.69→06.104–06.113 · 08.76→11.1 ·
08.77→11.7 · 08.78→11.28 · 09.30→05.54 · 09.51→04.90 · 09.66, 09.67, 09.84→05.11–05.13 · 09.104→05.50 ·
09.105→05.53 · 09.106→05.34 · 09.108→05.55 · 09.121→10.28 · 10.13→05.80 · 10.16→11.36 · 10.17–10.21→05.3–05.10 ·
10.31→04.117 · 10.32→04.116 · 10.41→10.31 · 10.42→05.88 · 10.43→06.68 · 10.57→05.78 · 10.58→07.19 ·
10.72, 10.73→11.23, 11.24 · 10.85–10.88→05.57–05.59 · 10.93→11.37 · 11.13→05.57 · 11.39→10.7 · 11.40→10.43 ·
11.41→02.58 · 12.19, 12.20→10.28 (install command moved into 10's hook-wrapper format) · 12.48→06.88 ·
12.49→06.100 · 12.52→05.40. Old 07.3 (the `forge:` key) removed outright (R46). The norms-file format moved from
10 Formats to 05 Formats.

New behaviours: 05.64 (selector answer cache), 05.90 (declined include setup), 12.19 (npm/PyPI install marker),
and 04.102–04.107 (moved from 06).

## 2. Contradictions found and how they were resolved

| # | Contradiction | Resolution |
|---|---|---|
| 1 | Glob `*`: 04 said it crosses `/`; 03 Formats and 04's own permission matching say one segment. | 03's glob syntax holds everywhere (03.18); old 04.10 removed. |
| 2 | `forge check --staged` (08) vs `--changed` (01, 10, 11). | `--changed` everywhere. |
| 3 | Exit 4 (11: advice only "without `--changed`/`--all`", while `--all` is the default) vs 08.6, where every `forge check` trigger maps advice-only to `pass`. | 08.6 holds: `forge check` exits 0/1/2; exit 4 removed (11.32 "No command exits 3 or 4"); glossary updated. |
| 4 | After-edit `outside`/`scratch` runs allowed downloads (08.6) vs 06.96 and 01.32 (no download on the per-edit path). | After-edit runs never download. |
| 5 | 07.19 wrote a project policy's sandbox entries to shared settings; 10.23 writes them to `settings.local.json`. | 10.23 holds (sandbox values are machine values). |
| 6 | 05 recorded accepted setups (id + files) in the record; 10 says setup-written changes are never recorded and its record has no setups table. | Not recorded; only the include line is (`included`). |
| 7 | 05.19 called a changed capability definition "drift"; drift (10) is disk vs record of artifacts. | The record holds each capability's hash; the drift claim removed. |
| 8 | 05.11 wrote user-level norms files; R41, 10.21 (old) say none. | None; `norms` in a user-level pack rejected (02.19). |
| 9 | 06.69 put a personal-layer option in a pack's norms: norms are committed and identical on every machine (01.28). | Given in the SessionStart context (09.27); 01.25 and 09.25 name it as their one exception. |
| 10 | 01.4 (Forge failing never blocks) vs 09.111 (Bash `pre-tool` fails closed). | 01.4 names the exception. |
| 11 | Audit specified twice with different wording (06.104–06.113, old 08.60–08.69); old 08.69 also had the full report list unenforced audits while both said audits never run in a run. | Kept in 06 with 08's unique texts merged; the full-report listing dropped. |
| 12 | Run's skipped-tool note text (08.29) differed from 06.29's. | 08.29 cites 06.29. |
| 13 | 04.49 refused a code unknown to the tool's codes; 06.55 loads it. | 06.55 holds (`codes` lists only codes with `since`/renames). |
| 14 | `replaces`: a list in 02, a single id in 04 and 05; 04 let a project rule replace any rule, 02 did not. | A list for every kind; a project-owned item may replace any item of its kind (02.21). |
| 15 | `pack.yaml` norms had a `key` dedup field (02) vs dedup by identical text (05). | `key` dropped; 02 cites 05's format. |
| 16 | 02's item-file table (setups `description`/`steps`, capabilities `tools`, policies "exactly one of") disagreed with 04 and 05. | 02's table follows 04 and 05. |
| 17 | Data read "only by code entries" (02.38) vs grep `table`/`records`, `files_via`, `{data[fact].key}` and readers' `writes.data` (04, 06); 04 read "the rule's pack's" data while 02 merges data across packs. | Data names are global and may be read by code entries, rule enforcements and tool readers. |
| 18 | 10's personal-layer path `.forge/personal/tools/[<unit>/]` vs 06.66 (nearest config location directory). | 06.66 holds; old 10.43 removed. |
| 19 | 10.52 (old) proposed the commit check "as a setup", while the block is an owned, recorded, removable artifact. | "Needing consent" (10.40); not a setup. |
| 20 | 06.64 recorded owned-keys "as owned", 10 records the table Forge owns as `included`. | `included`, proposed as the include setup. |
| 21 | 09.41's ordered first-answer list vs R19. | Precedence function (04.90). |
| 22 | 11.26 JSON `status` listed `advice-only`, which `forge check` never ends with (08.6). | `pass`, `fail`, `not-run`. |
| 23 | 11.29's accept snippet wrote a `forge:` key (R46). | Removed. |
| 24 | 07.42 (old) said the `forge.yaml`/`.forge/**` ask is a policy of chapter 04; 10.21 writes it as an always-written entry. | 10.21 holds. |

## 3. Not resolved (recommendations)

1. **`setup-service` code kind** (02 Code kinds: "a setup condition, chapter 05"): chapter 05 never references it and
   no atom uses it. Recommend dropping it from the closed list unless R4 finds a bundled setup that needs it.
2. **Condition sites of chapter 06** (substitute `when`, reader `when`, `provision.expose.when`) and setup action
   `when`: 03's sites table says "chapters 05 and 06 name further sites" but neither gives their evaluation time.
   Recommend: substitute and reader `when` run time; `expose.when` and setup / setup-action `when` plan time; add
   the rows to 03's sites table.
3. **The `rules` atom** was added to 03 (setup sites only) because 05.68 assumes a "rule active" condition; confirm
   it is wanted, or drop 05.68.
4. **`<state>/user/selector/configuration.yaml`**: chosen to give the selector configuration a path in 12's layout
   (the draft's `<forge config>` root did not exist). A user-edited file under the state root is unusual; the
   alternative is a config root in 12 (`$XDG_CONFIG_HOME/forge`). Recommend keeping it unless more user config
   appears.
5. **Unknown ids in `forge.yaml`** (R14) were applied to `packs` and `roles` entries too, for one rule. If a stale
   `packs.add` should only warn, split 07.13.
6. **`forge serve mcp` and the version launcher** (11.35 exempts `serve`): an MCP server started by Claude Code from
   `.mcp.json` arguably should run the pinned version. Recommend exempting only `serve types` and `serve lsp`.
7. **The run's scratch directory** (06.32, `{tmp}` in 04.73) has no stated location; it is not under the cache or
   state roots. Recommend stating it is a per-run temporary directory removed at the end of the run.
8. **09's environment table** duplicates a subset of 11's (consistent). Recommend keeping 11's only and having 09
   cite it.
9. **Owned-keys tools** (ty): the include setup proposes a table Forge then owns; how drift of individual owned keys
   is reported (`entry overridden` vs `include missing`) is not specified.

## 4. ADR candidates

From the spec notes and this pass, one line each:

1. `forge.yaml` `decisions:` instead of `enforce:` — one word, one meaning.
2. Pack settings keyed by pack id under `settings:`; one Shape per pack.
3. `roles:` replaces `files:` in `forge.yaml`.
4. Note kind `setup` → `config`.
5. Exit codes: 1 = the answer is no, 2 = could not run; no 3, no 4.
6. One report model for `status`, `explain`, `diff`, with identical text and JSON section names.
7. Trigger is one concept for runs and capability selection.
8. `forge self update` owns the install, `forge apply --upgrade` owns the pin; the install marker identifies the method.
9. `FORGE_TOOL_CACHE`: a read-only lookup layer Forge never writes (shared test and CI cache).
10. The agent may run `pack validate`, `pack test` and the hidden server/type/internal commands; nothing else.
11. `personal` means "only in the sessions of those who take it" for every decidable kind but setups.
12. Enforcement order: project tools → patterns → permissions/sandbox → hooks.
13. Nested composition over flat packs with `requires`.
14. Holding in the root unit means every unit.
15. One Condition with Kleene truth and a site table; plan sites reject run atoms at load.
16. Machine time is derived from signals, not declared; git-ignored files only through `local_file`.
17. `part_of` is the only role composition.
18. Code names unique per kind, referenced by name, bound only to composing packs; project packs declare no code.
19. Project layer mirrors pack directories; ids from paths.
20. A tool's file lives in the pack named after it.
21. Drop unused features (`yaml_keys`, `always: true`, `facts_any`).
22. Severity is rule-level; `advise` mode and the `forge_advise`/`forge_once` wrappers become `severity`.
23. `fix` replaces `after_edit`, `fix_run` and `fix_lints`.
24. At commit, fixes and rewrites are never applied; findings name the command.
25. Policies are a separate file kind with a decider; `once` becomes `quiet`.
26. Advice-severity rules also run at turn end, deduplicated by the one advice ledger.
27. `scope.paths` merged into `scope.files` (`/`-anchored globs).
28. Deleted tests become a pack rule; engine roles become role markers (closed list).
29. Shell actions receive context only through placeholders; no `FORGE_*` variables or shell helpers.
30. Engine functions and pack extensions share one typed action request/response.
31. Tests required for every rule and policy, with three structural exceptions.
32. Tool enforcement holds `codes` + structured `settings`, not a text snippet.
33. Norm dedup by identical text; no norm ids or keys.
34. Norms files split by unit set.
35. Capability selector = port + data configuration; selector returns values, Forge applies thresholds.
36. Selector answers kept on disk keyed by the whole call's hash (real calls in the one test run).
37. Triggers are Forge's embedded data, named as past participles.
38. Setups replace offers and `forge init` templates; no raw `run:` action.
39. The include line is a setup, then owned and recorded (the one setup change `forge remove` reverts).
40. A declined setup becomes `off` in `forge.yaml`.
41. Tool source is an ordered list of kinds; `project` never yields a machine copy.
42. `pick` becomes substitutes with a condition; single-tool fields become properties of their concepts.
43. Operation parameters declared on the operation; templates are word lists.
44. The tool table is resolved once per (tool, unit) per run and persisted for child processes.
45. Network policy fixed once per invocation, as a table.
46. Config editing through per-format dialects with an explicit `manual` outcome.
47. One supervision lifecycle and table, one switch (`FORGE_SERVERS=off`), one start command (`forge serve`).
48. The type service is per unit.
49. Diagnostics forms applied per called tool.
50. Command models are separate files; their format in 06, their reading in 04.
51. `direct` checked by parsing the shell with the guard's parser.
52. One personal-layer lookup everywhere.
53. Policy precedence: deny wins over ask over allow, whatever the order.
54. Duties and the deferral rule between levels.
55. Hook event names are Forge's own; level passed as `--user`; matchers generated from the tool-kind table.
56. Stop blocks through `additionalContext`, not `decision: block`.
57. The Bash guard fails closed: the one exception to "Forge never blocks on failure".
58. Record with two stores, one format; git's pre-commit hook in the machine record.
59. Remove = diff against the empty desired state; stuck drift stops remove as it stops apply.
60. Plugin switch-offs are ordinary machine entries.
61. The reviewer definition is machine-owned and shared between levels.
62. Latency targets live in the benchmark, run budgets in the spec.
63. `forge.yaml` carries no version; the record pins it.
64. Run trigger `review` renamed `pull-request`; terms with two meanings split (artifact change, candidate capability, turn request, action request, hook scope, guard answer, policy decision, run result, area).
