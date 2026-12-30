# 08. Runs

A run judges a change (or the whole project) with the active rules of chapter 04. Who asks for it, its trigger,
fixes everything it may do, through one table. `forge check` starts the person's and CI's runs; the hooks start the
agent's (chapter 09). What a run prints and its exit codes are chapter 11.

## Definitions

- **Run**: one judgement of a coverage by the plan's rules, from one trigger, ending in a run result.
- **Trigger** (a run trigger; chapter 01 has the one concept): what the run is started for. `after-edit` (a file tool
  changed files; with an **area**), `turn-end` (the agent stops), `commit` (the commit check), `pull-request` (CI on a
  branch against a reference), `full-report` (the whole project).
- **Area** (after-edit only): `repo` (files of the repository), `outside` (files the agent wrote outside the
  repository), `scratch` (files in the session's scratch directories, chapter 09).
- **Run policy**: everything a run may do, given by its trigger in the table of 08.6; nothing else in Forge decides
  by the kind of run.
- **Coverage**: what a run judges: a **change** against a **base**, or the **whole** project (no base).
- **Change**: the paths that differ from the base: **changed** (all of them), **existing** (still there), **deleted**,
  **in base** (the base has them); each existing changed file's **added lines**; each changed file's **base copy**.
- **Base**: what a change is compared with: `turn` (the turn snapshot), `head` (HEAD), `merge-base` (of a reference
  and HEAD), `branch-start` (the merge base of HEAD with the default branch), `none` (no commit yet).
- **Turn snapshot**: as chapter 09 defines it; written by the session, read here.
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
  `not-reported` (advice a run whose policy does not report advice drops: neither shown nor counted in the run
  status), `already-said`, `beyond-cap`.
- **Advice ledger**: the advice findings shown in the current turn, by rule and text; owned by the turn (chapter 09).
- **Run status**: `pass`, `fail`, `advice-only`, `not-run`. **Run result**: the run status, findings, notes, and the
  rule runs.
- **Budget** (of a run): the time a run's actions may take together. **Cap**: the most findings one rule run reports.
- **Action request** / **action response**: the typed values an engine function or pack extension is called with and
  answers.
- **Run scratch directory**: `<state>/<repo-id>/runs/<run-id>/`, the directory of one run's own files.

## Behaviours

### Triggers

- **08.1** `forge check --changed` is a `commit` run, `forge check --since <ref>` a `pull-request` run, `forge check --all`
  (and `forge check` alone) a `full-report` run; two of these options together are refused (chapter 11).
- **08.2** The hooks start `after-edit` runs on the files a file tool changed, and `turn-end` runs when the agent
  stops (chapter 09); an after-edit run before the session's first prompt is still an `after-edit` run, against HEAD.
- **08.3** `forge check` outside a git repository, or with packs that do not load, does not run (run status
  `not-run`).
- **08.4** `forge check` selects rules as apply would (chapter 10) and needs no record.
- **08.5** Never part of a change or of the whole project: the files 03.52 leaves out (under a `.forge/`, `.claude/`
  or `.git/` directory at any depth), and the files of each role marked `excluded` (chapter 03); a submodule, whatever
  changed in it, and another repository inside this one, whether or not a turn is open. Which of the edited files are
  judged is this one answer, for the hooks (09.57) and for runs, on the inner repositories git shows: the submodules, and
  the untracked repositories it does not ignore. Paths are read NUL-separated, so any file name is
  taken as it is.
- **08.69** Every command and hook runs under one trigger, whose run policy decides what it may do even when it starts
  no run (its `tool downloads` cell, 06.96): `forge check` under the trigger of 08.1; the Stop hook under `turn-end`;
  `forge apply`, `forge pack test` and `forge serve` under `full-report`; every other command and hook (`forge status`,
  `forge explain`, `forge diff`, `forge exec`, `forge activate`, PostToolUse, SessionStart, …) under `after-edit`, the
  agent's hot path.

### The run policy

- **08.6** Each trigger's run follows its column of this table; each cell is one behaviour, tested as such.

| | after-edit repo | after-edit outside | after-edit scratch | turn-end | commit | pull-request | full-report |
|---|---|---|---|---|---|---|---|
| started by (08.69) | a file tool's change; every command and hook not named below | a change outside the repository | a change in the scratchpad | the Stop hook | `forge check --changed` | `forge check --since` | `forge check --all`, `forge apply`, `forge pack test`, `forge serve` |
| change | the edited files | the edited files | the edited files | the turn's | the staged index | the branch | none: whole |
| test edits (04.72) | judged | not judged | not judged | judged | not judged | not judged | not judged |
| base | turn, else head, else none | the previous copy (chapter 09), else none | the previous copy, else none | turn, else head | head | merge-base | none |
| rules | all active | all active | `scope.outside_repository` | all active | all active | all active | all active |
| steps | ratchets, patterns; format, lint | ratchets, patterns; format, lint | patterns; lint | all | all | all | all |
| typecheck | after the run, asynchronous (chapter 09) | asynchronous | not run | in order | in order | in order | in order |
| after a failing step | go on | go on | go on | stop | stop | stop | go on |
| an action that rewrites files | kept | kept | not run | kept | file restored; finding | file restored; finding | file restored; finding |
| fixes | applied | applied | not applied | applied | not applied | not applied | not applied |
| tool downloads | no | no | no | yes | yes | yes | yes |
| `advice` rules run | yes | yes | yes | yes | no | no | yes |
| `advice-in-turn` gives | advice | advice | advice | advice | errors | errors | errors |
| errors | block | become advice | block | block | block | block | block |
| advice | once per turn | once per turn | once per turn | once per turn | shown, never blocks | not reported | listed |
| base-relative enforcements | judged | judged | judged | judged | judged | judged | not applicable |
| findings only in unchanged files | dropped, with a note | dropped | dropped | compared with a base run | compared | compared | all count |
| `base: branch` enforcements | the run's base | the run's base | the run's base | branch-start | branch-start | the run's base | none |
| cap per rule run | 15 | 15 | 15 | 15 | 15 | 15 | none |
| budget | 45 s | 45 s | 45 s | 300 s | 300 s | 300 s | 1800 s |
| a `run` action's `timeout` when it gives none | 300 s | 300 s | 300 s | 300 s | 300 s | 300 s | 300 s |
| advice-only status ends as | advice-only | advice-only | advice-only | advice-only | pass | pass | pass |

### Change and base

- **08.7** A turn-end change is every path whose content differs from the turn snapshot, commits made during the turn
  included; the person's uncommitted work from before the turn, unchanged since, is not part of it.
- **08.8** A commit change is the paths the index changes against HEAD (every staged path before the first commit),
  judged at their staged content (08.36).
- **08.9** A pull-request change is `git diff --name-only <merge-base>` plus untracked files not ignored; a reference with no
  merge base with HEAD does not run, saying `no merge base for <ref> and HEAD (fetch it: git fetch origin <branch>, or
  check out with fetch-depth: 0)`.
- **08.10** The whole project is every tracked file and every untracked file not ignored.
- **08.11** A base copy comes from the base commit, or, for a path uncommitted at the turn's start, from the turn
  snapshot; a path absent from the base has no base copy. A path uncommitted at the turn's start and too large to copy
  (09.35), or that could not be read then, existed with a content nobody kept: it is part of the change when its content
  differs from what it was (its blob id is kept), but nothing in it counts as added by the change, and the run gives the
  `not-enforced` note `<path>: uncommitted at the start of the turn and not copied then (too large, or it could not be
  read), so what this change added to it is unknown: nothing in it counts as added`; a deleted one gets no note. A file
  that cannot be read now is not judged, with the `not-enforced` note `<path>: it cannot be read, so it is not judged`,
  and is never taken for a deleted one; everything else is judged. A copy from a commit is the file as git checks it out,
  its line endings and filters (`.gitattributes`) applied: what the working tree holds when nothing changed it.
- **08.70** A symbolic link is what git keeps of it: its content is its link text, never what it points to, at the base
  and now, for whether it changed, its copies, its added lines and the patterns read in it. An edit made through a link
  is one of the file the link leads to, in the repository or outside it. Whether a path is a link is read in the tree the
  run judges: the index for a commit. A program is given no link among its files:
  what the link leads to is judged at its own path. A `check` of settings reads a configuration as its tool does, through the
  link.
- **08.12** Added lines are those `git diff --no-index -U0` reports against the base copy (Myers, git's slider
  heuristics, in process); a file absent from the base is added whole; an edited or moved line counts as added.
- **08.13** Where a file is one of a `format` entry in effect whose tool formats its standard input (06.148), the base copy is also formatted with it, and a line counts
  as added only when added against both copies (a line equal to one added against the formatted copy counts, once);
  when the tool is missing, fails or prints nothing, the plain comparison applies.
- **08.14** The base copy is formatted in each run, as the formatter is configured then; no formatted copy is kept from
  one run to the next.
- **08.15** An enforcement with `base: branch` in a turn-end or commit run is due only when the run's own change
  touches its scope, and then judges the change since branch-start: files differing from it (committed on the branch,
  uncommitted, untracked) plus the run's changed files, with their copies at branch-start.
- **08.16** The default branch is what `origin/HEAD` names, else the first existing of `main`, `master`,
  `origin/main`, `origin/master`; on the default branch, branch-start is HEAD.
- **08.17** A finding of a `base: branch` enforcement about a file the run itself did not change is dropped; one with
  no path stays.
- **08.18** With no default branch or no merge base, a `base: branch` enforcement judges the run's own change, with the
  note `compared with <base> instead of the branch's start: <why>`.

### Steps and phases

- **08.19** Steps run in order: `ratchets` (every pattern with a `mode`), `patterns` (every other one),
  then each phase in phase order; a step's rule runs are those of enforcements of its kind and phase.
- **08.20** Where the run policy says stop, the run ends after the first step holding a blocking finding; advice
  never ends a step. When later steps hold a rule run that is due (08.22), it says so: `not checked: <steps> (the
  check ends at the first step that fails)`, the steps by name in run order; `forge check` as a `not-enforced` note,
  Stop in the note of 09.72.
- **08.21** The rule runs of one phase run concurrently, at most one per core; their results are taken in rule-id
  order, so the run result equals a sequential run's.
- **08.22** In a change, a `run` enforcement is due when one of its files changed (the entry's, of its scope, 04.67), there or
  deleted (a deleted file can break the files that used it), or when a file it watches did (`when_changed`, 04.76, which says what waits for the end of the turn). The files of a rule without a scope and of an entry without `files` are all the unit's: any change makes it due. A `settings` or `files` enforcement is due when its scope holds a changed file, there or deleted (a
  deleted file lost its settings); a pattern when it holds one there, a ratchet's deleted ones too. In the full report,
  every enforcement is due, a `run`, `settings` or `files` one even where its scope holds no file. What reads only the
  files it is given (a pattern, a fix, a files action, an operation reading files, 06.71) does not run without one, in the full report too: it passed
  nothing (08.32).
- **08.23** In a change, a due `run` enforcement with `on_files` runs it on its changed files, mapped
  through `files_via` when given; otherwise it runs its whole action. When a file it watches changed (04.76), it runs its
  whole action, on every file it judges in the unit (an operation reading files is not due where there is none).
- **08.24** Phase traits:

| Phase | Failure header | Diagnostics attributed by file | Findings only elsewhere | In after-edit runs | In scratch runs | Excerpt lines |
|---|---|---|---|---|---|---|
| `format` | `The formatting check failed:` | when the whole action ran | base run, lines compared | files action, silently, in place (the files it rewrote are in the result); its actions run alone | no | 15 |
| `lint` | `The lint check failed:` | yes | base run, lines compared | fixes, then files action | yes | 15 |
| `codegen` | `The generated code is not up to date:` | no | — | not run | no | 15 |
| `typecheck` | `The type check failed:` | yes | base run, diagnostics compared | asynchronous (chapter 09) | no | 15 |
| `migration` | `The migration check failed:` | no | — | not run | no | 15 |
| `test` | `Tests failed:` | no | — | not run | no | 25 |

- **08.25** A rule active in several units runs in each, from the unit's directory with its files relative to it; the
  paths of its candidates are made repository-relative.
- **08.67** A rule's whole action that is a tool operation in a unit and in units under it is one run when it would run the same there:
  the same resolved tool and environment (06.150) and the same config location (06.56). The run goes from the top
  unit's directory, given the scope's files of every unit in it; each unit takes the findings in its own files (the deepest unit holding the file), and a finding
  naming no file is the top unit's. A unit under it that runs apart (another tool, environment or config, or the rule
  not active there) is left out of the run: when the enforcement has `on_files` and its phase does not rewrite
  (08.24), the run is given the files of its units instead of running the whole action; otherwise it runs it, and the
  findings in the unit apart are dropped (04.74). A whole action that is a pack extension declaring tools is shared the same way
  when the same `with` would run its declared tools the same in each unit: it is called once, as the top unit, given
  the files of every unit it judges and seeing their listings and roles as the top unit's, and its tool runs (a run
  on the tree as it was at the base included) are that one call's. A shell command as whole action, which says something of
  its own unit, runs in each.
- **08.72** An action run in each project (06.168, 04.75) runs in the projects its unit holds and in the one its unit is in: in
  the full report in all of them, on a change only in those of the files that make it due (08.22), a unit with none of
  them being not due. Units that are due for the same project share its one run. It runs from the project's directory, as the
  unit holding it, given the files no project below it holds.
- **08.26** In an after-edit scratch run, a `lint` run enforcement runs only when its tool has codes in a scratch
  rule's `tool` enforcement, and only those codes' diagnostics, and one without a code (06.72), are candidates; it runs with Forge's configuration
  built from the scratch rules alone (chapter 06), whatever the project configures: a file outside the project is
  not held to the project's configuration.

### Rule runs

- **08.27** A rule run is `not-due` when 08.22 does not make it due; it says nothing.
- **08.28** In the full report, a base-relative enforcement is what holds a change alone: a `no-increase` or
  `no-decrease` pattern, or a `run` whose engine function or extension reads only what a change does, which its code
  says and no pack has to mark. It is `not-applicable`: what the project already has is not a finding. A rule whose
  every enforcement is not applicable is listed with the note `not applicable to the whole project: it holds what a
  change does, against what was there before` (kind `not-applicable`).
- **08.29** A rule run is `skipped`, never failing, with its note, when: its tool is unavailable (the reason's note,
  06.29); a change it is due for holds files, none of them one its operation reads (`not checked: <tool>/<op> reads
  *.sql, and the change holds none`; nothing after an edit, or when the change only deleted files); its rule's `when`, evaluated at run time, does not hold (04.12); the budget ran out (`not
  checked: the run's time budget ran out after <n>s, before this check finished`); its action could not start (`not
  checked: the check could not start (<why>)`); its pattern does not compile (the `forge-failure` note `not checked:
  <why>`: Forge could not check it); the type service cannot answer its
  `where`: one note per reason for the rules it skips (`not enforced: the type service is not available (<why>); the
  rules whose matches need it are not checked: <rule>, <rule>…`, about no item); the packages its `typed_by` names (04.27) are not installed
  (`not enforced: the type service needs <names>, not installed in the project's environment`). A run only asks the
  type service for the unit (`forge check` starts it first and the Stop hook launches its starter first, 06.126, 09.29;
  a unit the service has not loaded when it is asked is such a reason), each question within the time the budget has
  left; a match the service answers `unchecked` is dropped with the `not-enforced` note `not checked:
  <why>`.
- **08.30** A `ran` rule run is exactly one of: `clean` (nothing to report); `failed` (Forge failed, 08.33: passes); `only-warnings` (an action that takes any status but 0 as a
  failure, 06.80, exited 0 with findings: passes, with the `not-applicable` note `ok: only warnings` about the rule);
  `only-forge-files` (every candidate is in a file 03.52 leaves out: passes, with no note and no
  finding); `timed-out` (stopped by its timeout, with 08.31's finding as its candidate); `found` (candidates). A run
  whose every candidate is the machine's state (08.45) is `clean`, with that note.
- **08.31** A run past its enforcement's `timeout` is stopped with its process group (08.55) and is the finding `timed out
  after <n>s and was stopped (a hung test, or a service that never answers?); its output until then:` and an excerpt
  (on the next lines), an error with no location; the rule run is `timed-out`. When the run's budget would end before the
  enforcement's `timeout`, the action gets what is left of the budget, and being stopped then is 08.29's skip `not
  checked: the run's time budget ran out after <n>s, before this check finished`, not a finding. This is the one
  model of a timeout in a run; 06.50 does not apply in a rule run.
- **08.32** The rules counted as checked are those with at least one `ran` rule run; skipped and not-applicable runs
  are never counted as checked.
- **08.33** A failure of Forge itself is a note of kind `forge-failure` about the rule and never fails a run: a shell
  action that exits other than 0, 1 or 77, or is killed by a signal (`the shell command exited <n> (<why>)`, about the rule so its text does not name it again,
  `<n>` the status or the signal, `<why>` its output's last lines as 06.73 reads them without `errors`), a tool operation killed by a signal (06.50's text), a tool operation that could not be read (06.73's note), a type service that did not
  start, a check that broke (`Forge broke while it ran this check`), whatever its phase. The rule run is then `failed`: it counts as checked (08.32), and the run's status and exit are what its other
  rule runs make them.

### Writes and fixes

- **08.34** Where the run policy keeps rewrites, a formatter's or fixer's changes stay in the files: they are the
  agent's change.
- **08.35** Where it restores them, an action given files runs alone (no other action reads the tree meanwhile); each
  file whose content it changed is put back as it was and is the finding `<path> This file is not as its formatter or
  fixer writes it: run `<command>`, then add it and commit again.`, the command being the action's resolved command
  line, run from the unit's directory (`(cd <unit> && …)`) when the unit is not the root.
- **08.36** A commit run judges the staged content: unstaged edits of tracked files are saved as a patch
  (`forge-unstaged.patch` in git's own directory of the working tree: `.git/`, or a linked worktree's), those files get
  their index copy, the run goes, the patch is applied again and deleted; a file not added stays as it is and is not judged.
- **08.37** Putting edits back never overwrites a file changed during the run; a patch that does not apply is kept, the
  run ends `not-run`, and its message names the patch where it is and says `git apply <patch>`; a patch left by an earlier
  run makes the next commit run end `not-run` the same way.
- **08.38** An interrupt (INT, HUP, TERM) during a run stops every action's process group at once and ends the run
  `not-run`; a commit run puts the edits back first. A type service the run held is left (06.126).
- **08.39** A fix is applied as chapter 04 says (04.78–04.81), in its rule's phase, before the rule's `run`
  enforcements; in an after-edit run, fixes apply after the `format` step and before the `lint` step. What a pattern
  writes in place of its matches (04.135) is written first in the run, before any pattern is judged.

### Attribution

- **08.41** A pattern match in a changed file counts, at any line of the file (`in-changed-file`).
- **08.42** A diagnostic of a run whose phase attributes by file counts when it is in a changed file, at any line.
- **08.43** When a run's diagnostics name only unchanged files, the run policy decides: in turn-end, commit and
  pull-request runs the action runs again on a copy of the base tree and only its new output counts (`caused-elsewhere`); lines are
  compared with their digits removed (`format`, `lint`), diagnostics by their text without location (`typecheck`);
  nothing new: it passes with the note `ok for this change: what it reports was already there at <base>`.
- **08.44** The base tree copy holds the files git sees with the change undone; the files of roles marked
  `tool_cache` are left out, and each
  unit's environment (03.66) whose root is inside the repository is linked whole and readied by its ecosystem's
  `prepare` code (03.54), or, of an ecosystem without one, rebuilt from links to its packages; one outside it is used where it is; every command run there, an extension's tools included, has the
  variables that preparation gives; when it cannot be made or run, or
  the run there is stopped by its timeout, the
  note `could not be compared with <base>: <why>; all of it counts` (typecheck: `… only those in the changed files
  count`) and the stated candidates count.
- **08.45** A `typecheck` diagnostic about a module that is not installed (06.82) for a module a declared
  dependency of the tool's ecosystem provides is the machine's state, not the change's: it is dropped, and the note
  `dependencies are not installed in the environment Forge type-checks with: <dist> (<module>), …; their imports are
  not checked until they are` (kind `machine`) is given; a module of an undeclared package, or of a declared one
  installed in the unit's environment (03.66), stays.
- **08.46** A failure not attributed by file (codegen, migration, test, a crash, a run naming no file) counts as it is,
  whatever the base had (`unlocated`).
- **08.47** An unattributed failure's output becomes candidates: for `format`, `lint`, `typecheck`, one per line naming
  a file; for other phases, one per location when the excerpt starts with one; else one candidate holding the phase's
  header and an excerpt of at most the phase's excerpt lines; an empty output reads `(it printed nothing)`.
- **08.48** An action response marked `self-attributed`, and the findings of `settings` and of files
  (04.66) are taken as they are (`self-attributed`); the findings of an action that takes `only_new` ones (06.83) likewise.
- **08.49** In the full report every candidate is `whole-project`.

### Disposition

- **08.50** Each candidate is settled once, in this order: (1) scope: a candidate about a file out of its rule's scope
  is `out-of-scope`; (2) attribution: one not the change's by 08.41–08.48 is `not-the-change`; (3) accept: one an accept
  entry holds (07.30–07.31) is `accepted` and dropped (07.32); (4) severity by policy (08.6): errors block, or become advice (outside), advice is shown,
  listed, or `not-reported`; (5) once: advice the ledger already holds is `already-said`; (6) cap: past the cap,
  `beyond-cap`. A candidate equal to one already settled in the run (its rule, path, line, column, code and message) is said
  once, whether the same rule run gave both (a file compiled for a library and for its tests) or two did (two units one
  config is for). So is a finding saying that a tool could not read a file (06.72), which several rules may be
  given: by the first rule it blocks for, else by the first that shows it. One about no file, from a unit that is not the root, says which unit it is about: its
  message starts with `<unit>: ` unless it names the unit's directory.
- **08.51** A rule run past its cap reports its first findings, the last ending `... and <n> more`; a finding about no
  file is never the one that carries the count.
- **08.52** Advice shown in an after-edit or turn-end run is added to the advice ledger, keyed by its rule and its
  message without its location; the same rule and message is not shown again that turn, wherever it is found.
- **08.53** The run status is computed from the settled candidates: `fail` when one blocks, else `advice-only` when advice
  is shown, else `pass`; the run policy's last row maps `advice-only`.

### Budgets

- **08.54** A run's actions share its budget (08.6); Forge's own time is not counted; an action's own `timeout` still
  applies.
- **08.55** An action's process runs in a process group of its own; when its time ends (its `timeout`, or the budget) the
  group is interrupted (INT), as a person stopping it would, so that a test program stops the services it started; what is still running
  when the action's process ended, or 5 seconds later, is killed.
- **08.68** A Forge process that starts a process group first starts, once, a watcher of its own (Forge's binary,
  in its own process group), and tells it each group it starts and each whose process ended. When that Forge
  process ends, however it ends (killed with SIGKILL too), the watcher stops every group still running, then ends.
  A detached start (a service, 06.114; the version launcher's download, 12.33) is not watched: it outlives its caller.

### The contract with engine functions and pack extensions

- **08.56** An engine function or pack extension is called with one action request and answers one action response
  (Formats), typed by the SDK the packs' code is written on; no environment variable, marker file or stdout text passes
  between Forge and them.
- **08.57** An action request holds only the roles, data and tools the action declared (its code entry, chapter 02),
  and the unit's known facts; a pack extension asking for another gets a `forge-failure` note and nothing.
- **08.58** An action response's candidates keep their severity, location (a whole-file location stays a whole-file one) and
  code through every disposition; their rule is the rule that ran the action.
- **08.59** An action response with `attribution: self` is taken as it is (08.48); with `attribution: by-file`, its candidates
  go through 08.41–08.47; with `attribution: by-key`, they go through 08.71; with `attribution: only-new`,
  only those the same action at the base did not give count, matched by `key` alone, in whatever file they are.
- **08.71** A `by-key` candidate counts when it is in, or `about`, a file the change touched. The others are compared,
  where the run policy compares with the base (08.43), with the same action run at the base: each candidate of
  that run removes at most one with its file and `key`, and what is left is the change's (`caused-elsewhere`). A candidate in a
  file the change created is compared by `key` alone with those of the files it deleted: code that moved does not bring its
  findings along. That run is made on the base tree (08.44); an action whose tool can read other texts for files says so
  (`by-key` `in-place`), and is then run in the working tree, where nothing is copied: its request gives each changed file
  with its base copy, an empty file for one the base did not have, and the action has its tool read them so. When a
  changed file is, or was, a symbolic link, the base tree is used. A run at the base that is skipped, fails (08.33) or is
  stopped at its timeout says nothing of the base. Without the comparison only what is in or about the changed files
  counts, with 08.44's note when it failed.
- **08.60** A function or extension that cannot do its work answers with a skip (`skipped` and its why), the note of a
  declared tool that is unavailable (`unavailable`: the very note the rule's own tool would give, 06.29, so the rule
  run is skipped as 08.29 says), or a `forge-failure` note; it never fails a run by its own failure. Pack code of any
  kind that breaks is a `forge-failure` note naming it, in the run's report or `forge status`, and its caller goes on
  without its answer; a language server whose code broke is started again (06.114). A note it gives
  about no item is about its rule; one it gives about another item keeps it.
- **08.61** Accept entries are applied by the run (08.50), never by a function or extension; they are not in the
  action request.
- **08.64** A pack extension runs a declared tool only by naming one of its operations (06.33), with the arguments,
  codes, files, base tree and directory it hands it; the tool's file gives the command line (06.39) and, where the
  operation says its `findings`, reads its output (06.70–06.79, what it `prepares`, its `copies` and the call's codes included), so the
  extension gets findings with the fields read; an operation without `findings` gives its output unchanged
  (06.51). A refusal (06.35, 06.36), usage error (06.47) or a run that could not check reaches the extension as that one note.
- **08.65** An action request carries the unit's file listing (its project files, excluded ones and symbolic links not), its declared
  dependencies as the project's facts read them, and the
  extension's pack's section of `forge.yaml`'s `settings` (07.35); an extension lists files by a declared role or by
  a file glob (03 Formats) over that listing, and reads no `forge.yaml` of its own.
- **08.66** A `check` code entry with `runs` is called only at the triggers it names; at another its action finds
  nothing and the extension is not called. One that reads only a change needs no `runs` for the full report: 08.28.

### Exit code

- **08.62** The exit code of `forge check` is its run status's, after 08.6's last row: `pass` 0, `fail` 1, `not-run`
  2 (chapter 11).

### Run scratch directory

- **08.63** Each run gets its own run scratch directory, `<state>/<repo-id>/runs/<run-id>/` (`<run-id>` unique on the
  machine), created when the run starts and removed with its contents when the run ends, whatever its run status;
  what a killed run leaves is swept at a SessionStart (09.31).
  A shell action's `{scratch}` is in it (04.73).

## Formats

### Action request

| Field | Type | Meaning |
|---|---|---|
| `rule` | `{id, description, severity}` | the rule whose action this is |
| `trigger` | `{kind, area?}` | 08 Definitions |
| `root` | absolute path | the repository |
| `unit` | repository-relative directory | where the action runs |
| `files` | list of unit-relative paths | the run's files for this action |
| `change` | `null` (whole) or `{base, changed, existing, in_base, unknown, added, base_copies}` | what the run changed in the unit's directory, its paths relative to it; `base`: `{kind, rev?, reference?}` (`turn`, `head`, `merge-base`, `branch-start`, `previous`, `none`); the deleted paths are `changed` less `existing`; `unknown`: the paths of `in_base` whose content there is not known (08.11; their base copy is their content now, and nothing in them is `added`), and each path that cannot be read now, which is not in `changed` and is not judged; `added`: path → line ranges; `base_copies`: a directory holding each changed file's base copy |
| `roles` | name → list of paths | the declared roles, each with its files that are no symbolic link |
| `dependencies` | ecosystem → name → version | the unit's declared dependencies (03.24), names normalised by their ecosystem |
| `facts` | name → value | the unit's known facts |
| `data` | name → parsed value | the declared data, in its consumer's schema |
| `tools` | id → its program and version, or an unavailable note | the declared tools (chapter 06); the note is 06.29's |
| `config` | id → list of `{file, format, table, section, always}` | every declared tool's config places, in its search order (its tool file's `config.files`, 06.56) |
| `active_rules` | list of rule ids, sorted | the rules active in the unit whose `when` holds on this machine, whatever the run selects (the engine passes the list; an extension's own data says what it does with it) |
| `active_packs` | list of pack ids, sorted | the packs active in the unit: which packs are active together (a service pack of a language beside the packs reading a service) |
| `listing` | list of unit-relative paths | the unit's files, sorted (08.65) |
| `settings` | value \| `null` | the extension's pack's section of `forge.yaml`'s `settings` (08.65) |
| `as_base` | list of `{file, text}` \| none | in a run at the base in the working tree (08.71): each changed file, a deleted one included, and the absolute path of its text at the base (an empty file when the base has none) |
| `new_dependencies` | list of `{ecosystem, name, written, value, file, line?}` | the packages the run's changed manifests, at any depth of the unit, declare and their base copies did not (03.24), every declaration of each, a pinned package manager aside: name normalised and as written, what the manifest says of it, where; empty for the whole project |
| `with` | map | the action's `with` |
| `downloads` | `allowed` \| `forbidden` | the invocation's downloads: the run policy's cell, `forbidden` whatever the trigger under `FORGE_NO_DOWNLOAD` (06.96) |
| `timeout_ms` | integer | the action's time left in milliseconds: its own `timeout` or the run's budget, whichever ends first (08.31, 08.54); its tool calls through the SDK are stopped when it ends (08.55) |
| `tmp` | absolute path | a directory of the call's own |

A pack extension of kind `setup-action` (chapter 05) is called with the same unit fields (`root`, `unit`,
`roles`, `dependencies`, `facts`, `data`, `tools`, `config`, `active_rules`, `active_packs`, `settings`, `downloads`,
`timeout_ms`, 05.108, `tmp`), `installed` (ecosystem → name → version: what the unit's environment holds of its
`dependencies`, 06.15), what its action gives (`with`) and `templates` (path in the setup's directory → text, 05.85).

### Action response

| Field | Type | Meaning |
|---|---|---|
| `outcome` | `ran` \| `{skipped: <why>}` \| `{unavailable: <note>}` \| `{failed: <note>}` | 08.60 |
| `candidates` | `[{location, message, code?, severity, same?}]` | `location`: `{file, line?}` \| `{files: [..]}` \| `nowhere`; `same`: `{key, about: [path]}`, what tells it in two runs, never a line, and the other files it is about (08.71) |
| `attribution` | `self` \| `by-file` \| `only-new` \| `by-key` (`on-tree` \| `in-place`: where it runs at the base, 08.71) | 08.59 |
| `notes` | `[<note>]` | chapter 11 Formats' `<note>`: `kind`, `about` (`null`: the rule), `text`, `next` |
