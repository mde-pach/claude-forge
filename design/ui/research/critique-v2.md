# Critique of the UI portfolio (v2)

Reviewer stance: demanding product designer and staff engineer. Read-only review of `design/ui/portfolio.html`
(45 concepts in `C`, plus findings, metaphors, channel table, architecture, rejected, roadmap, questions) against
`spec/01`, `05`, `07`, `08`, `09`, `10`, `11`, `12`. Spec references are behaviour numbers.

Verdict in one line: the thesis (one report, many renderers, no score) is right. But the portfolio is a research
wall, not a product. It does not walk the owner's scenario end to end. About a dozen claims about Forge are wrong
or stale. Four concepts break principles without saying so.

---

## 1. The owner's scenario, end to end

The scenario: a newcomer to a Python project sets Forge up (CLI or a UI built from real project data), sees it work
end to end, then raises the project toward the recommended setup (uv, ty, ruff, pydantic v2) and sees progress
"from Forge's point of view". Walking it through the concepts:

| Step | Concepts that cover it | Gap |
|---|---|---|
| 1.1 Install, first look before anything is written | none | No "what Forge sees here" moment before `forge apply`. `forge status` already works before apply (`not applied yet (run forge apply)`, 11 Formats `forge` row), so a pre-apply report is free. No concept uses it. |
| 1.2 First `forge apply` | plan-status, apply-steps | The heaviest first-contact burden is missing: **the decision questions** (07.25, one prompt per pack, `[p]roject / [e]ach person / [o]ff / [c]hoose per rule`). On a real Python repo that is dozens of prompts with no recommendation, no preview of what each rule finds today, and no "decide later" semantics explained. Undecided binds as `project` (07.12). apply-steps covers setups and shared-file consent only. |
| 1.3 User level and machine | none | `forge apply --user` (10.69), the reviewer definition (10.37), capability-selector consent and disclosure (05.36–05.40), and the deferral rule (09) appear in no concept. The owner's newcomer must do this once per machine. |
| 1.4 "It works end to end" | doctor (partly) | No proof moment. Research track "onboarding" proposed a **self-ticking setup checklist** driven by `forge status` facts (onboarding-fleet-ai-native.md §191). It was dropped from the portfolio, yet it is the exact answer to "it works end to end": hooks registered, tools resolved, audits satisfied, commit check installed, CI command copied, first full report run. |
| 1.5 Choosing what to improve | opportunities, radar, loadout, ladder, tree, moves-issue | Six overlapping views of one data set (see 2). None defines **the target**. "The recommended setup" is never a computable state. |
| 1.6 Doing a move | handoff, dual-run, stay | handoff duplicates what the spec already does (3.6). The **re-apply loop after a move** is missing. After `uv.lock` or `ty` is declared, new packs activate. New rules arrive undecided, or worse, silently decided by a pack entry (3.8). New include setups open, and the old tool's rules step aside (`replaces`). That loop is where a person gets lost, and no concept shows it. |
| 1.7 Seeing progress | journal, opportunities, poster | The journal is right, but its engine claim is wrong (3.4). No "before / after this move" view, which is the single most rewarding moment in the scenario. |
| 1.8 Teammate clones the repo | none | The second person is the commonest real arrival: the session-start "Forge is not installed" message (10 Formats), the version launcher pin (12), the personal file (07.20–07.24). There is no concept for that person. |

**Fixes.**
- 1a. Add a **"first run" storyboard** as the portfolio's spine: seven frames (1.1–1.7), each naming the concept that renders it and the report section it reads. Every concept that fits no frame is a candidate for cutting.
- 1b. Add a **decision assistant** for 07.25. Per pack: what its rules would find today (`forge check --all --rules <pack's rules>`, which 11 says runs active or not), the pack's own recommended decision (pack data, not engine judgement), and an explicit warning that "later" means "binds as project now".
- 1c. Define **the target** as a deterministic checklist computed from the report: no undecided item; every audit `satisfied` or decided; no missing tool; every move done or decided (its `migrate-<name>` capability `off` with a reason); commit check installed; CI wired. This is also the honest form of the "achievements" the owner asked for (see 5.7).
- 1d. Add a **move lifecycle** card: `proposed` (norm + migrate capability active, 05.107) → `declared` (the project depends on the new tool) → `applied` (new packs active, setups accepted) → `enforced` (audits satisfied) → `old tool gone`. Each stage is a fact from the report.

---

## 2. Too spread out: merges and the minimal product

Forty-five concepts for one report model is a list of renderings, not a portfolio of products. Many cards are skins
of one view or one engine need.

| Merge into | Concepts | Why |
|---|---|---|
| **`forge status` (shared + machine)** | plan-status, doctor, two-badges | status already has the machine sections (`tools`, `servers`, `commit_check`, `notes`) and the shared ones (11 Formats). "Doctor" is a layout of status. "Two badges" is a display convention, not a concept. |
| **`forge explain` (by id or by path)** | path-to-enforced, path-explorer, when-tree, source-map | These are one inspector with two entry keys (an id or a path) and three panes (activation tree, enforcement checklist, provenance). |
| **Moves view** | opportunities, radar, loadout, tree, ladder, moves-issue | One data set (the report's `why` reasons, grouped by cause, plus 05.107 moves). Pick one primary layout (the opportunities list) and one secondary (the ladder for versioned moves). Radar, loadout and tree are skins. The issue is a markdown render of the same list. |
| **Move lifecycle** | handoff, dual-run, stay | All are stages of one move (1d). |
| **Decision history** | ledger, decision-review, journal, pack-update, impact (rules part) | All are diffs of `forge.yaml` and `forge.lock` between two refs, plus `check --rules`. One engine piece: a report diff between refs. |
| **Event-log views** | session-report, rule-page, context-budget, statusline's "last intervention", impact (guard part), otel | Six cards hang on one open engine question. Present it once, with the six as its payoff. |
| **Authoring** | workbench, pack-lsp, repo-preview, guard-tester, reader-debug, relevance | For maintainers. Keep pack-lsp and repo-preview, and park the rest. |
| **Renderers, not concepts** | report-html, tui, mod-pane, claude-built | These are surfaces. They belong in the channel table, not the concept grid. |
| **Cut** | poster, fleet, fleet-sync, otel, loadout | Out of the owner's scenario, or principle-breaking (see 6). |

**Minimal coherent product (five pieces, one engine ask):**
1. `forge status` re-laid out: health checklist first (the self-ticking setup checklist), then the plan, then moves.
   This is a renderer only.
2. `forge explain <id|path>` as the one inspector: activation tree, enforcement checklist, provenance. Engine asks:
   a path entry point, and provenance per artifact.
3. A **moves section** in the report, with the target checklist (1c) and the move lifecycle (1d). This is the
   single engine ask that unlocks the "improve" half.
4. A static HTML render of `status --json` + `explain` + lock history (journal, ledger), written outside the
   repository (see 6.3).
5. A `--format github` render of `check --since` + the lock/`forge.yaml` diff for PRs.

Everything else waits until these five exist.

---

## 3. Claims about Forge that are wrong or stale

3.1 **"Forge needs an *audience* marked on every output" (finding 6, architecture, roadmap 1).** Outputs are
already typed by reader: a finding, capability or catalogue goes to the agent, a note to the person (01.1, 11
Definitions). Artifacts already carry an audience, shared or machine (10 Definitions), and "audience" is already a
spec term with that meaning. What is missing is a classification of **surfaces** (the channel table), and that is
renderer policy, not a new field. *Fix:* drop the engine ask. Rename the table "which surfaces count as the agent".
Do not reuse the word *audience*.

3.2 **"Forge keeps no log of denies or blocks today, so any session history needs an event log."** Half true.
These already exist per repository: `verdicts.log`, one line per reviewer verdict (09.97, 12 state table); the
capability log, with each selector decision and each load (05.48); the notes file (09.110). The turn's stop record
also exists (09, Definitions). Only denies, Stop blocks and returned findings are unlogged. *Fix:* split the
session report. A **verdict review** (what the reviewer allowed or denied while you were away) needs no engine
change. Only the rest is "your call".

3.3 **PR summary: "New vs existing needs the base run; Forge's attribution already does it."** Wrong. A pattern
match or a by-file diagnostic in a changed file counts **at any line** (08.41, 08.42). Only diagnostics that name
unchanged files are compared with a base tree (08.43). Those then pass with a note, without being listed. So a
pre-existing finding in a touched file is the PR's in Forge's model. *Fix:* either drop "already there", or state
the engine need: a full-report run at the base and a diff by message without location.

3.4 **Journal: "Reading old reports needs old Forge versions or a compact summary written into the lock."** The
lock already holds, per commit, every project-bound rule and policy id (`[rules]`), the capabilities, the role
patterns, the tool pins and a plan fingerprint (10 Formats, "The record"; 07.14–07.15). Rule-set deltas over git
history need no old Forge. But the sketch line `+6 ty 0.0.5 resolved` and any "enforced" count are **machine
facts**: they are never in the lock and must never be (01.28, 01.29). *Fix:* the journal reads `[rules]`,
`[tools]` and `forge.yaml` decisions over history, and nothing machine-dependent. Drop the "summary line in the
lock" idea: an enforced count there would break 01.28.

3.5 **"Decided to stay" needs a new decision value (`python/mypy: {stay: …}`).** The spec already has this
mechanism. Each move is an on-demand capability `<pack>/migrate-<name>` (05.107). A capability decided `off` with
a reason is listed under `off` (07.18), and a declined setup is already recorded as `off` with its reason (05.77).
The sketch is also harmful as written: an entry on the pack id `python/mypy` decides **every item of that pack**
(07.10, 07.11), not the move. *Fix:* "stay" = `{off: reason}` on `python/mypy/migrate-mypy-to-ty`, at zero engine
cost. One real open question remains for the owner: does the pack's norm ("…read `claude-forge use
migrate-<name>`", 05.107) stay when its capability is `off`? If it does, the norm points at an inactive
capability.

3.6 **Hand-off brief (`forge handoff`) is presented as new core work.** The spec already hands the move to the
agent. Where the project is on the old tool, a norm tells the agent "keep to <from>; before a change that moves
to <to>, read `claude-forge use migrate-<name>`". The capability holds the guide and its sources (05.107). The
person just asks Claude to "move to ty". *Fix:* keep only the novel part, the **expected plan vs actual plan**
check after the move. That is a report diff between two refs (the same engine piece as decision-review).

3.7 **Per-code rule ids (`python/ruff/S608`, in path-to-enforced, ledger, tui).** Rules are one per tool
configuration, `<lang>/<package>/<tool>`, and codes are grouped (01.19). The record example is `"python/ruff"`.
The ledger's `python/ruff/S608` accept is also not how an accept targets a code: `rule` + `text` (07.29–07.30).
*Fix:* redraw these sketches at rule level, with the code as an enforcement detail. Otherwise the UI teaches the
wrong model.

3.8 **Pack update review: "You decide each one before it binds" and `[l]ater`.** False on two counts. A new rule
in a pack that already has a pack-level entry (`python: project`) is decided by that entry on arrival and is
**never asked** (07.10, 07.11, 07.25 asks only undecided). A rule with no entry binds as `project` while undecided
(07.12), so "later" means "now". This is the most important governance finding in the review: under a pack-level
decision, a Forge upgrade silently binds new rules for everyone. *Fix:* promote pack-update to core. Its honest
form is a diff of the lock's `[rules]` between the pinned and the upgraded Forge (`apply --upgrade`, 11 flags),
with today's findings per new rule. Raise "should a pack-level decision bind rules it never saw?" as a spec
question.

3.9 **"Every action names who acts … Forge's own part is never a code change" (finding 4).** Accepted setups do
change project files: structural edits, development dependencies added, templates, tool operations, file
deletions (01.20, glossary "Setup action"), and include lines (10.31). *Fix:* "Forge changes project files only
through a setup you accept or an include line it owns; it never makes a move" (05.107).

3.10 **Doctor: "This is where notes go, instead of scrolling past on stderr."** Report commands already print
notes on stdout in the report (11.8). Hook notes are recorded and printed by `forge status`/`apply`, then cleared
(11.9, 11.10). Notes already have a home, and doctor would duplicate it.

3.11 **Doctor fix `→ install ty, or decide python/ty personal`.** A `forge.yaml` decision binds the whole project
(07.9, 07.15). Suggesting a shared decision to fix one machine's missing tool reverses the shared/machine line
(01.9, 01.29). `forge apply` also provisions the plan's pinned tools (11 commands table). *Fix:* the fixes for a
machine problem are machine actions only.

3.12 **Condition debugger: "branches no test case covers greyed out".** Conditions (`when`) have no test cases.
Tests belong to rules, policies and catalogues (02.62–02.63, 05.106). *Fix:* drop the coverage claim, or raise
condition tests as an engine ask.

3.13 **Source map sketch shows `env.PYTHONPATH overridden by settings.local.json`.** Forge does not write that
key, and the card's own challenge limits the view to Forge-written keys. A `permissions.deny` from a policy exists
only when the policy is decided by settings, not by the hook (10.22). *Fix:* use a real Forge entry, such as
`permissions.ask Edit(forge.yaml)` (10.21).

3.14 **Opportunities "Decided" mixes `accept` with `off`.** An accept sets aside findings; its rule stays
enforced (07.29–07.33). Counting accepts among rule states double-counts and misleads. *Fix:* rule states
(enforced, fixable, out of reach, machine, off), with accepts as a separate exceptions count.

3.15 **Radar rings "Preferred · Supported · Moving away".** The data has a `preferred` pointer on a tool and a
range's `migration` (06 tool format, 05.107), and no "supported" tier. A third ring means new pack data. *Fix:*
two states (current, has a preferred move), or name the new field as an engine and pack ask.

3.16 **Ask evidence "above the permission dialog".** The ask already carries the rule id, the concern and the
rule's `review` question (glossary "Ask", 09). In unattended sessions the ask goes to the reviewer, never a
dialog (09). The mod adds only the command-model reading. *Fix:* reduce the card to that, and say it serves
attended sessions only.

3.17 **"No HTTP stack."** There is an HTTP client (`ureq`) for downloads. The accurate claim is "no server and
no async runtime". This is minor, but the portfolio is read by an engineer.

---

## 4. Missing personas, moments and ideas

4.1 **The trust and security reviewer** (platform lead, security team), who asks "what does Forge do to my repo
and my machine?" All of it is already deterministic data: the change set (10), the hook entries with
`onFailure: block` on Bash (09, 10 Formats), the permissions it grants (`Bash(claude-forge use *)` 10.24,
`mcp__<server>` 10.32), the user plugins it **disables** (`enabledPlugins … false`, 10.35), the reviewer
definition written into `~/.claude/agents/` (10.37), downloads with checksums (06, 12), what the selector sends
off-machine (the disclosure, 05), and `forge remove`'s exact inverse (10.61). A one-page **trust sheet** rendered
from `apply --dry-run` + the disclosure is high value at no engine cost. It is also the strongest adoption
argument.

4.2 **The teammate who clones** (1.8): not installed, pinned version, personal decisions to take
(07.21–07.24). It needs a "you joined a Forge project" frame.

4.3 **The person who does not own the repo**: `--settings-local` (10.20, 10.34). Servers are not set up, and
entries are machine-only. The UI must say what is missing in that mode.

4.4 **User level `~/.claude`.** There is no concept. It needs a view of what the user level answers (duties and
the deferral rule, 09), the reviewer model and effort (`FORGE_REVIEW_*`), and selector consent state.

4.5 **The reviewer subagent.** A "verdicts while you were away" queue built from `verdicts.log` (09.97) needs
nothing new (3.2). Research proposed it as an annotation queue (policy-and-agent-observability.md §248), and the
portfolio lost it.

4.6 **Capability selector consent.** The disclosure is the one place a third party sees the person's prompts
(05.36–05.40). A UI should show the current disclosure, the consent state per machine, and from the capability
log what was selected and loaded (05.48–05.49, already in `status`). The relevance tuner's replay of logged
prompts is **a new use of data beyond the consented disclosure**, and it needs its own consent.

4.7 **Offline and air-gapped.** `FORGE_NO_DOWNLOAD`, `FORGE_TOOL_CACHE` and the `cache-only` network policy
(06, 12) mean some tools resolve from a read-only cache, or not at all. The UI should show tool provenance
(`repo`, `environment`, `pin`…, glossary "Provenance") and "would download" per tool. The static report must
embed everything: no Google Fonts (which the portfolio page itself uses), no CDN.

4.8 **The stuck moment.** Claude keeps getting blocked at Stop until the stop-blocks budget lets it through
(09.73), or a Forge failure is silently skipping checks (`forge-failure` notes, 01.4). This is when a person most
needs Forge's view, and the portfolio has no "why is my session stuck" frame. The statusline could carry it
(open Stop block count), and the data for the current turn exists in the stop record.

4.9 **The agent-refusal moment.** The agent runs `forge status` and is refused (11.30). The person should
understand why and where to look.

4.10 **Monorepo.** Units are first-class (03). Counts summed across units double-count a rule active in several
units. The root unit shown as `""` (sketches: `in ""`) is jargon. The path explorer and opportunities need a unit
selector. "Fleet" should be redone as "units of this repo" before any multi-repo view.

4.11 **CI setup.** Forge never writes CI files (untouched, 10 Formats), and the report's `ci` section gives only
commands. A "wire CI" frame with copyable snippets per host belongs in the setup storyboard. It must also say that
CI has no personal file (07.15) and no session state.

4.12 **Accessibility.** Terminal sketches carry state by colour alone (red/green/yellow). Every state needs a
glyph and a word, and `NO_COLOR` must be honoured. The radar SVG needs a table equivalent. Pills need text, not
just tint. The static report needs keyboard navigation and contrast in both themes.

4.13 **Uninstall.** The `forge remove` dry run is the trust moment in reverse (10.59, 10.61). It needs one frame.

---

## 5. Verdicts I disagree with

5.1 **handoff: core → fold.** The spec already delivers the guide to the agent (3.6). Keep only the after-move
plan diff.

5.2 **doctor: core → merge into status.** Same data, and the "status = shared, doctor = machine" split fights
11.17's one report. Instead, order status's sections: health first.

5.3 **two-badges: core → convention.** It is a rule for every renderer, not a deliverable. Add the caveat that
"enforced" is per machine, and on a CI artifact it reflects the CI machine.

5.4 **radar: core → strong at most.** It has two real states in the data (3.15). The opportunities list says the
same thing more precisely.

5.5 **stay: core (needs engine) → core, zero engine.** See 3.5.

5.6 **pack-update: strong → core.** See 3.8. This is the governance hole.

5.7 **Achievements: rejected wholesale → keep one honest form.** The owner asked for a game feel. Research
already found the defensible form (games-and-visual-metaphors.md §148): **milestones are named report states**,
such as "no rule undecided", "every audit satisfied", "on the preferred formatter", "every move done or decided".
They are deterministic and can't be faked silently. Turning rules off to reach a milestone shows up in the `off`
list, with reasons, in the decision-review comment. Rejecting badges and streaks is right, but rejecting
milestones leaves the owner's request unanswered. These are the target checklist of 1c.

5.8 **claude-built page: strong → reject as stated** (6.1).

5.9 **session-report: your call → split.** The verdict review is free (3.2). The rest is your call.

5.10 **shadow decision: your call → reject.** `forge check --rules <ids>` runs rules "whether or not they are
active" (11 flags of `forge check`). Run it in CI or locally on an `off` rule, and you get "log mode" with no new
decision value, no new note kind (the kinds are a closed list, 11.6) and nothing to explain.

5.11 **otel: maybe → reject.** Network I/O from hooks on the per-edit path fights 01.32 (cheap hooks, budgets).
Traces belong to tools that already have them.

5.12 **statusline: core → strong, with a caveat.** `statusLine` is one scalar that a person often already owns
(ccstatusline). Forge sets scalars only when absent (10.15). Writing it at project level imposes it on every
teammate. It is a user-level or opt-in composition (`forge statusline` called from the person's own script), not
an apply artifact.

5.13 **when-tree: core → strong.** Fold it into explain, and drop the coverage claim (3.12).

---

## 6. Concepts that break a principle without saying so

6.1 **claude-built page.** It breaks 01.2 and 11.30. Any Claude Code model is "the agent" (glossary). A note
never reaches it, whichever session it is in, and `forge status --json` run from a Claude Code command
(`CLAUDECODE` set) is refused before it does anything (11.30). "This Claude must not be the coding session's
agent" is not an exception the spec allows. *Fix:* Claude writes the view templates once, at development time.
At run time, a deterministic renderer fills them from JSON the person produced.

6.2 **handoff brief.** It is agent text, so 01.25 applies: no Forge internals, no pack ids, no "python/black
inactive, +2 enforced". It must also hold no note content (01.2). The sketch breaks both. 05.107 already words the
move without internals.

6.3 **Static report and editor LSP as "safe for notes".**
- A `forge report --html` written inside the repository is readable by the agent's Read tool. Only Forge's cache
  and state roots are refused to the agent (01.26). The report also must not be committed (01.24). *Fix:* write
  it under the state root, or to a path the person names outside the repository.
- An "editor-only" LSP is not agent-free when the editor is connected to Claude Code. The IDE integration gives
  Claude the editor's diagnostics (verify the current `getDiagnostics` behaviour). The channel table rows "Terminal,
  static report, editor-only LSP: yes" need these caveats.

6.4 **doctor's "decide personal" fix** turns a machine fact into a shared decision (01.9, 01.29; see 3.11).

6.5 **Journal summary line in the lock**, if it held enforced counts, breaks 01.28. Two machines would write
different bytes (3.4).

6.6 **Loadout slots** (formatter, linter, type checker…). If the slot taxonomy lives in renderer or engine code,
it names kinds of tools, against 01.14. The card says "Engine: None" while its challenge admits the slots must be
new pack data. *Fix:* call it a new pack field, or cut it.

6.7 **otel** puts network on the hook hot path (01.32 spirit; see 5.11).

6.8 **Relevance tuner** sends logged prompts to the selector again, outside the consented disclosure (05.36–05.38;
see 4.6).

6.9 **PR comment, moves issue.** Notes posted where AI reviewers read them. The portfolio raises this as question
3, which is good, but the moves issue (marked strong) and the PR summary (marked core) ship before the answer.
*Fix:* until it is decided, PR and issue surfaces carry findings and decisions only.

---

## 7. Smaller points

- 7.1 The map has 7 moments × 6 surfaces = 42 cells for 45 concepts, and most of the signal is in two columns
  (Arrive, Improve). A storyboard (1a) would communicate better than the grid.
- 7.2 The impact preview is named `forge diff --impact`, but `forge diff` has fixed semantics and exit codes
  (11.23–11.24). Use another command name, or fold it into `check --rules`.
- 7.3 Sketch data should be consistent. The same repo shows ruff 0.6.2 everywhere but "ty 0.0.5 resolved" in the
  journal while doctor says "ty missing". 612 + 41 + 23 + 6 + 38 = 720 is never tied to the `counts` section's
  `active` / `enforced` / `not_enforced` (11 Formats).
- 7.4 The roadmap's "Bet 1" lists four engine asks (audience tag, session cache file, and implicitly a path query
  and provenance). After 3.1 and 3.2, the real first engine asks are: path entry for explain, provenance per
  artifact, a report diff between refs, and a moves section.
- 7.5 The "Questions" section lacks the two most consequential questions this review found. First: should
  pack-level decisions bind rules added by a later Forge (3.8)? Second: does a move's norm stay when its migrate
  capability is off (3.5)?
