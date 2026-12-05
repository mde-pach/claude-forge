# 08. Runs

A run judges a change (or the whole project) with the active rules of chapter 04. Who asks for it, its trigger,
fixes everything it may do, through one table. `forge check` starts the person's and CI's runs; the hooks start the
agent's (chapter 09). What a run prints and its exit codes are chapter 11.

## Definitions

- **Run**: one judgement of a coverage by the plan's rules, from one trigger, ending in a verdict.
- **Trigger**: who asked for the run. `after-edit` (a file tool changed files; with a **place**), `turn-end` (the agent
  stops), `commit` (the commit-time check), `review` (CI on a branch against a reference), `full-report` (the whole
  project).
- **Place** (after-edit only): `repo` (files of the repository), `outside` (files the agent wrote outside the
  repository), `scratch` (files in the session's scratch directories, chapter 09).
- **Run policy**: everything a run may do, given by its trigger in the table of 08.6; nothing else in Forge decides
  by the kind of run.
- **Coverage**: what a run judges: a **change** against a **base**, or the **whole** project (no base).
- **Change**: the paths that differ from the base: **changed** (all of them), **existing** (still there), **deleted**,
  **in base** (the base has them); each existing changed file's **added lines**; each changed file's **base copy**.
- **Base**: what a change is compared with: `turn` (the turn snapshot), `head` (HEAD), `merge-base` (of a reference
  and HEAD), `branch-start` (the merge base of HEAD with the default branch), `none` (no commit yet).
- **Turn snapshot**: the state of the repository when the turn began: HEAD then, each path uncommitted then (its
  blob, or deleted), which of those were untracked, a copy of each; written by the session (chapter 09), read here.
- **Step**: a group of rule runs that ends together: `ratchets`, `patterns`, then one step per phase.
- **Phase**: `format`, `lint`, `codegen`, `typecheck`, `migration`, `test`, in this order; its **traits** (08.24) say
  what it means to a run.
- **Rule run**: what became of one enforcement (or fix) of one rule in one unit in one run: `not-due`,
  `not-applicable`, `skipped` (with why), or `ran` (with its result).
- **Candidate**: a finding before the run decides what it means: rule, location, message, code (optional), severity,
  origin.
- **Location**: `file` (a path, with a line or about the whole file), `files` (several paths: a count), `nowhere`.
- **Origin**: why a candidate is the change's: `in-changed-file`, `caused-elsewhere` (new against a base run),
  `self-attributed` (its producer compared with the base), `unlocated`, `whole-project`.
- **Disposition**: what a candidate becomes: `blocks`, `advice`, `accepted`, `out-of-scope`, `not-the-change`,
  `already-said`, `beyond-cap`.
- **Advice ledger**: the advice findings shown in the current turn, by rule and text; owned by the turn (chapter 09).
- **Status**: `pass`, `fail`, `advice-only`, `not-run`. **Verdict**: status, findings, notes, and the rule runs.
- **Budget**: the time a run's actions may take together. **Cap**: the most findings one rule run reports.
- **Tool-config audit**: the check that a tool's configuration, where the tool is configured, enforces the codes of a
  rule's `tool` enforcement; verdicts `satisfied`, `unsatisfied`, `skipped`, `unavailable`.
- **Request** / **response**: the typed values an engine function or pack extension is called with and answers.

## Triggers

- **08.1** `forge check --staged` is a `commit` run, `forge check --since <ref>` a `review` run, `forge check --all`
  (and `forge check` alone) a `full-report` run; two of these options together are refused (chapter 11).
- **08.2** The hooks start `after-edit` runs on the files a file tool changed, and `turn-end` runs when the agent
  stops (chapter 09); an after-edit run before the session's first prompt is still an `after-edit` run, against HEAD.
- **08.3** `forge check` outside a git repository, or with packs that do not load, does not run (status `not-run`).
- **08.4** `forge check` selects rules as apply would (chapter 10) and needs no record.
- **08.5** Never part of a change or of the whole project: `.forge/`, `.claude/worktrees/`, any path in a `.git`
  directory, and the files of each role marked `excluded` (chapter 03); paths are read NUL-separated, so any file
  name is taken as it is.

## The run policy

- **08.6** Each trigger's run follows its column of this table; each cell is one behaviour, tested as such.

| | after-edit repo | after-edit outside | after-edit scratch | turn-end | commit | review | full-report |
|---|---|---|---|---|---|---|---|
| change | the edited files | the edited files | the edited files | the turn's | the staged index | the branch | none: whole |
| base | turn, else head, else none | the previous copy (chapter 09), else none | the previous copy, else none | turn, else head | head | merge-base | none |
| rules | all active | all active | `scope.scratch` | all active | all active | all active | all active |
| steps | patterns; format, lint | patterns; format, lint | patterns; lint | all | all | all | all |
| typecheck | after the run, asynchronous (chapter 09) | asynchronous | not run | in order | in order | in order | in order |
| after a failing step | go on | go on | go on | stop | stop | stop | go on |
| an action that rewrites files | kept | kept | not run | kept | file restored; finding | file restored; finding | file restored; finding |
| fixes | applied | applied | not applied | applied | `needed` finding | `needed` finding | `needed` finding |
| tool downloads | no | yes | yes | yes | yes | yes | yes |
| `advice` rules run | yes | yes | yes | yes | no | no | yes |
| `advice-in-turn` gives | advice | advice | advice | advice | errors | errors | errors |
| errors | block | become advice | block | block | block | block | block |
| advice | once per turn | once per turn | once per turn | once per turn | shown, never blocks | not reported | listed |
| base-relative enforcements | judged | judged | judged | judged | judged | judged | not applicable |
| ratchet `no-increase` matches | — | — | — | — | — | — | listed as advice |
| findings only in unchanged files | dropped, with a note | dropped | dropped | compared with a base run | compared | compared | all count |
| `base: branch` enforcements | the run's base | the run's base | the run's base | branch-start | branch-start | the run's base | none |
| cap per rule run | 15 | 15 | 15 | 15 | 15 | 15 | none |
| budget | 45 s | 45 s | 45 s | 300 s | 300 s | 300 s | 1800 s |
| advice-only status ends as | advice-only | advice-only | advice-only | advice-only | pass | pass | pass |

## Change and base

- **08.7** A turn-end change is every path whose content differs from the turn snapshot, commits made during the turn
  included; the person's uncommitted work from before the turn, unchanged since, is not part of it.
- **08.8** A commit change is the paths the index changes against HEAD (every staged path before the first commit),
  judged at their staged content (08.36).
- **08.9** A review change is `git diff --name-only <merge-base>` plus untracked files not ignored; a reference with no
  merge base with HEAD does not run, saying `no merge base for <ref> and HEAD (fetch it: git fetch origin <branch>, or
  check out with fetch-depth: 0)`.
- **08.10** The whole project is every tracked file and every untracked file not ignored.
- **08.11** A base copy comes from the base commit, or, for a path uncommitted at the turn's start, from the turn
  snapshot; a path absent from the base has no base copy.
- **08.12** Added lines are those `git diff --no-index -U0` reports against the base copy (Myers, git's slider
  heuristics, in process); a file absent from the base is added whole; an edited or moved line counts as added.
- **08.13** Where a run in a file's scope has `format_stdin`, the base copy is also formatted with it, and a line counts
  as added only when added against both copies (a line equal to one added against the formatted copy counts, once);
  when the filter is missing, fails or prints nothing, the plain comparison applies.
- **08.14** Formatted base copies are kept with the turn snapshot and dropped when a configuration location (chapter
  06) of the formatting tool is newer than them.
- **08.15** An enforcement with `base: branch` in a turn-end or commit run is due only when the run's own change
  touches its scope, and then judges the change since branch-start: files differing from it (committed on the branch,
  uncommitted, untracked) plus the run's changed files, with their copies at branch-start.
- **08.16** The default branch is what `origin/HEAD` names, else the first existing of `main`, `master`,
  `origin/main`, `origin/master`; on the default branch, branch-start is HEAD.
- **08.17** A finding of a `base: branch` enforcement about a file the run itself did not change is dropped; one with
  no path stays.
- **08.18** With no default branch or no merge base, a `base: branch` enforcement judges the run's own change, with the
  note `compared with <base> instead of the branch's start: <why>`.

## Steps and phases

- **08.19** Steps run in order: `ratchets` (every ratchet-mode pattern), `patterns` (every `forbid`-mode pattern),
  then each phase in phase order; a step's rule runs are those of enforcements of its kind and phase.
- **08.20** Where the run policy says stop, the run ends after the first step holding a blocking finding; advice
  never ends a step.
- **08.21** The rule runs of one phase run concurrently, at most one per core; their results are taken in rule-id
  order, so the verdict equals a sequential run's.
- **08.22** In a change, a `run` enforcement is due when a changed file in its scope exists, or with `when_changed`
  when a changed file matches it (even with none in scope); in the full report, every enforcement is due.
- **08.23** In a change, a due `run` enforcement with a `files` action runs it on its changed files in scope (plus
  changed `config_files`), mapped through `files_via` when given; otherwise it runs `whole`.
- **08.24** Phase traits:

| Phase | Failure header | Diagnostics attributed by file | Findings only elsewhere | In after-edit runs | In scratch runs | Excerpt lines |
|---|---|---|---|---|---|---|
| `format` | `The formatting check failed:` | when `whole` ran | base run, lines compared | `files` action, silently, in place | no | 15 |
| `lint` | `The lint check failed:` | yes | base run, lines compared | fixes, then `files` action | yes | 15 |
| `codegen` | `The generated code is not up to date:` | no | — | not run | no | 15 |
| `typecheck` | `The type check failed:` | yes | base run, diagnostics compared | asynchronous (chapter 09) | no | 15 |
| `migration` | `The migration check failed:` | no | — | not run | no | 15 |
| `test` | `Tests failed:` | no | — | not run | no | 25 |

- **08.25** A rule active in several units runs in each, from the unit's directory with its files relative to it; the
  paths of its candidates are made repository-relative.
- **08.26** In an after-edit scratch run, a `lint` run enforcement runs only when its tool has codes in a scratch
  rule's `tool` enforcement, and only those codes' diagnostics are candidates; where the project does not configure
  the tool, it runs with Forge's configuration built from the scratch rules alone (chapter 06).

## Rule runs

- **08.27** A rule run is `not-due` when 08.22 does not make it due; it says nothing.
- **08.28** In the full report, a base-relative enforcement is `not-applicable`; a rule whose every enforcement is
  not applicable is listed with the note `not applicable to the whole project: it holds what a change does, against
  what was there before` (kind `not-applicable`).
- **08.29** A rule run is `skipped`, never failing, with its note, when: its tool is unavailable (`skipped: <tool> not
  installed`, kind `missing-tool`); its rule's machine-fact `when` does not hold (04.14); the budget ran out (`not
  checked: the run's time budget ran out after <n>s, before this check finished`); its action could not start (`not
  checked: the check could not start (<why>)`); its pattern does not compile; the type service cannot answer its
  `where` (`not enforced: its matches need the type service, which is not available`).
- **08.30** A `ran` rule run is `clean`, `only-warnings` (passes, note `ok: only warnings`), `only-forge-files`
  (candidates only in files Forge owns: passes, with a note), `only-machine` (passes; 08.45), `found` (candidates), or
  `timed-out`.
- **08.31** A run past its enforcement's `timeout` is stopped with its process group and is the finding `timed out
  after <n>s and was stopped (a hung test, or a service that never answers?); its output until then:` and an excerpt.
- **08.32** The rules counted as checked are those with at least one `ran` rule run; skipped and not-applicable runs
  are never counted as checked.
- **08.33** A failure of Forge itself (an action that broke, a type service that did not start) is a note of kind
  `forge-failure` and never fails a run.

## Writes and fixes

- **08.34** Where the run policy keeps rewrites, a formatter's or fixer's changes stay in the files: they are the
  agent's change.
- **08.35** Where it restores them, an action given files runs alone (no other action reads the tree meanwhile); each
  file whose content it changed is put back as it was and is the finding `<path> This file is not as its formatter or
  fixer writes it: run `<command>`, then add it and commit again.`, the command being the action's resolved command
  line, run from the unit's directory (`(cd <unit> && …)`) when the unit is not the root.
- **08.36** A commit run judges the staged content: unstaged edits of tracked files are saved as a patch
  (`.git/forge-unstaged.patch`), those files get their index copy, the run goes, the patch is applied again and
  deleted; a file not added stays as it is and is not judged.
- **08.37** Putting edits back never overwrites a file changed during the run; a patch that does not apply is kept, the
  run ends `not-run`, and its message says `git apply .git/forge-unstaged.patch`; a patch left by an earlier run makes
  the next commit run end `not-run` the same way.
- **08.38** An interrupt (INT, HUP, TERM) during a commit run stops every action's process group at once, puts the
  edits back and ends `not-run`.
- **08.39** A fix is applied as chapter 04 says (04.81–04.84), in its rule's phase, before the rule's `run`
  enforcements; in an after-edit run, fixes apply after the `format` step and before the `lint` step.
- **08.40** Where the run policy does not apply fixes, a fix with a `check` that fails gives its `needed` finding, and
  the rule's enforcements do not run in that unit.

## Attribution

- **08.41** A pattern match in a changed file counts, at any line of the file (`in-changed-file`).
- **08.42** A diagnostic of a run whose phase attributes by file counts when it is in a changed file, at any line.
- **08.43** When a run's diagnostics name only unchanged files, the run policy decides: in turn-end, commit and review
  runs the action runs again on a copy of the base tree and only its new output counts (`caused-elsewhere`); lines are
  compared with their digits removed (`format`, `lint`), diagnostics by their text without location (`typecheck`);
  nothing new: it passes with the note `ok for this change: what it reports was already there at <base>`.
- **08.44** The base tree copy holds the files git sees with the change undone; the tool caches are left out, and each
  ecosystem's environments are linked or rebuilt as their data says (chapter 03); when it cannot be made or run, the
  note `could not be compared with <base>: <why>; all of it counts` (typecheck: `… only those in the changed files
  count`) and the stated candidates count.
- **08.45** A `typecheck` diagnostic the tool's reader marks unresolved-import (chapter 06) for a module a declared
  dependency of that ecosystem provides is the machine's state, not the change's: it is dropped, and the note
  `dependencies are not installed in the environment Forge type-checks with: <dist> (<module>), …; their imports are
  not checked until they are` (kind `machine`) is given; a module of an undeclared package, or of a declared one
  installed in the project's environment, stays.
- **08.46** A failure not attributed by file (codegen, migration, test, a crash, a run naming no file) counts as it is,
  whatever the base had (`unlocated`).
- **08.47** An unattributed failure's output becomes candidates: for `format`, `lint`, `typecheck`, one per line naming
  a file; for other phases, one per location when the excerpt starts with one; else one candidate holding the phase's
  header and an excerpt of at most the phase's excerpt lines (failures first, as the tool's reader's `excerpt` says,
  chapter 06); an empty output reads `(it printed nothing)`.
- **08.48** A response marked `self-attributed`, and the findings of `keys`, `pair`, `immutable` and `related`
  enforcements, are taken as they are (`self-attributed`); a reader that attributes itself (chapter 06) likewise.
- **08.49** In the full report every candidate is `whole-project`.

## Disposition

- **08.50** Each candidate is settled once, in this order: (1) scope: a candidate about a file out of its rule's scope
  is `out-of-scope`; (2) attribution: one not the change's by 08.41–08.48 is `not-the-change`; (3) accept: one an accept
  entry holds is `accepted`; (4) severity by policy (08.6): errors block, or become advice (outside), advice is shown,
  listed or not reported; (5) once: advice the ledger already holds is `already-said`; (6) cap: past the cap,
  `beyond-cap`.
- **08.51** An accept entry (chapter 07) holds a candidate when its `rule` is the candidate's, its `file` glob (when
  given) matches the candidate's path (for a `files` location, every path; never a `nowhere` one), and its `change`
  (when given) equals the candidate's text as the agent reads it, or its message alone, whitespace at the ends aside.
- **08.52** An accepted candidate is dropped where found: it never fails its step, and a rule run whose candidates are
  all accepted passes.
- **08.53** A rule run past its cap reports its first findings, the last ending `... and <n> more`; a finding about no
  file is never the one that carries the count.
- **08.54** Advice shown in an after-edit or turn-end run is added to the advice ledger; the same rule and text is not
  shown again that turn.
- **08.55** The status is computed from the settled candidates: `fail` when one blocks, else `advice-only` when advice
  is shown, else `pass`; the run policy's last row maps `advice-only`.
- **08.56** A commit run that fails ends, for a person (not `--json`, not under Claude Code), with the accept entry
  that would accept each failing finding (by rule and file, or by rule and change for a one-line finding with no path),
  and where to put it in `forge.yaml` (chapter 11).
- **08.57** A rule's `hint` is shown once after its findings in a run where it has a shown finding.

## Budgets

- **08.58** A run's actions share its budget (08.6); Forge's own time is not counted; an action's own `timeout` still
  applies.
- **08.59** An action's process runs in a process group of its own; when the budget ends it is stopped with its group.

## Tool-config audits

- **08.60** A tool-config audit runs for each `tool` enforcement in effect, in each unit where its tool is configured,
  in apply, status and explain (chapter 10, 11), at project level; never in a run or a hook.
- **08.61** The tool is found through the tool table (chapter 06); not found: `skipped` with `<tool> is configured but
  not installed (<where it was looked for>)`.
- **08.62** The installed release must have the tool's `audit` operation (chapter 06); a release no version range
  covers, or one that cannot do it: `unavailable`, saying which release is needed; an unavailable audit gives no
  settings.
- **08.63** The configuration the tool runs with is read as the tool's `audit` facet says (printed by an operation, or
  read from the configuration and what it includes); a code not on at a blocking level: `unsatisfied` with `not on at a
  level that blocks in the config <tool> runs with here: the project's config switches it off, or does not include
  Forge's settings (forge apply says what to change)`.
- **08.64** A code newer than the installed release (by the tool's code history): `unavailable` with `<code> needs
  <tool> ≥ <since>; this project has <version>`.
- **08.65** Each test case of the rule is run through the tool with the project's configuration, written in the rule's
  scope next to that configuration under a name no other audit uses, and removed afterwards; a fixture of several files
  is written under its own directory.
- **08.66** Every `match` case reported with a rule's code (its `code` when it names one) as an error, and no
  `no_match` case reported with it: `satisfied`; a `match` case without it: `unsatisfied` with `<code> not reported
  for: <case>`; only as a warning: `unsatisfied` with `<code> is only a warning in your <tool> config, and Forge's
  checks do not block on warnings (e.g. <case>)`; a `no_match` case with it: `unsatisfied` with `<code> reported for a
  no_match case: <case>`. A rule with no `match` case is decided by its configuration alone.
- **08.67** Output that cannot be read, or a case the tool reports it could not parse: `skipped`, saying why.
- **08.68** Cases longer than 60 characters are cut to 57 and `...` in these texts; a stricter configuration
  satisfies the rule.
- **08.69** A rule's `tool` enforcement is enforced in a unit when every audit of it there is `satisfied`; the full
  report lists each other one as `not enforced: the <tool> config lacks <codes> (forge apply says what to add)`.

## The contract with engine functions and pack extensions

- **08.70** An engine function or pack extension is called with one request value and answers one response value
  (Formats); both have a JSON schema generated from their types; no environment variable, marker file or stdout text
  passes between Forge and them.
- **08.71** A request holds only the roles, facts, data and tools the action declared (its `code:` binding, chapter
  02); a pack extension asking for another gets a `forge-failure` note and nothing.
- **08.72** A response's candidates keep their severity, location (a whole-file location stays a whole-file one) and
  code through every disposition; their rule is the rule that ran the action.
- **08.73** A response with `attribution: self` is taken as it is (08.48); with `attribution: by-file`, its candidates
  go through 08.41–08.47.
- **08.74** A function or extension that cannot do its work answers with a skip (`skipped` and its why) or a
  `forge-failure` note; it never fails a run by its own failure.
- **08.75** Accept entries are applied by the run (08.50), never by a function or extension; they are not in the
  request.

## Output

- **08.76** A finding reads `<path>:<line> <message>`, `<path> <message>` without a line, the message alone without a
  path; `Advice: ` precedes an advice message; it never holds a rule id.
- **08.77** Notes are for the person: `forge check`'s output, and, from the hooks, the session's state that status
  prints (chapter 11); a note never reaches the agent.
- **08.78** The full report reports every candidate of every rule (no cap), lists the rules that ran and passed, the
  rules not covered (missing tools, not-enforced, Forge failures), the not-applicable rules, and per rule the counts of
  errors and advice and of files; the text form is chapter 11's.
- **08.79** The exit code of `forge check` is the status's, after 08.6's last row (chapter 11).

## Formats

### Request

| Field | Type | Meaning |
|---|---|---|
| `rule` | `{id, description, severity}` | the rule whose action this is |
| `trigger` | `{kind, place?}` | 08 Definitions |
| `root` | absolute path | the repository |
| `unit` | repository-relative directory | where the action runs |
| `files` | list of unit-relative paths | the run's files for this action |
| `change` | `null` (whole) or `{base, changed, existing, deleted, in_base, added, base_copies}` | `base`: `{kind, rev?}`; `added`: path → line ranges; `base_copies`: a directory holding each changed file's base copy |
| `roles` | name → list of paths | the declared roles |
| `facts` | name → value | the declared facts of the unit |
| `data` | name → parsed value | the declared data, in its consumer's schema |
| `tools` | id → resolved invocation or unavailable reason | the declared tools (chapter 06) |
| `with` | map | the action's `with` |
| `downloads` | `allowed` \| `forbidden` | the run policy's cell |
| `tmp` | absolute path | a directory of the call's own |

### Response

| Field | Type | Meaning |
|---|---|---|
| `outcome` | `ran` \| `{skipped: <why>}` | |
| `candidates` | `[{location, message, code?, severity}]` | `location`: `{file, line?}` \| `{files: [..]}` \| `nowhere` |
| `attribution` | `self` \| `by-file` | 08.73 |
| `notes` | `[{kind, text}]` | kinds of chapter 11 |
