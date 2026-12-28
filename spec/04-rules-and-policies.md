# 04. Rules and policies

A pack's `rules/` hold the conventions Forge checks in code and changes; its `policies/` hold the decisions Forge
takes on the agent's tool calls and the settings that bound them. To a person both are rules: the same ids, the same
decisions in `forge.yaml` (chapter 07), the same status (chapter 11). How and when rules run is chapter 08.

## Definitions

- **Rule**: a file `rules/<name>.yaml` of a pack: a convention the project holds, decided only by deterministic
  facts, with the enforcements that check it, the tests that prove it and optionally a fix. Its id is
  `<pack id>/<name>` (chapter 02).
- **Policy**: a file `policies/<name>.yaml` of a pack: what is refused, what a person is asked about, sandbox entries,
  which decide the agent's tool calls or bound them through Claude Code's settings. Its id is `<pack id>/<name>`.
  Rule and policy ids share one namespace.
- **Scope**: the files a rule judges: its language (optional), its file globs and roles, whether it judges scratch
  files.
- **Enforcement**: one way a rule is checked, by exactly one of the checks 04.4 lists; `ast-grep` and `grep` are the two
  **pattern** kinds.
- **Mode** (pattern kinds): left out (each match is a finding), `no-increase`, `no-decrease` (the change's count of
  matches against its base's; the two **ratchet** modes).
- **Base-relative enforcement**: one whose findings exist only against a base: a ratchet mode, a `never` of `check`,
  a `forbidden` with `change`, `needs`, and `beside` but for `git_ignored`.
- **Severity** (of a rule): `error` (its findings block), `advice` (its findings never block), `advice-in-turn`
  (advice in the agent's turn, an error in commit, pull-request and full-report runs).
- **Action**: what a `run` enforcement or a fix does: a **tool operation** (chapter 06), Forge's own code, or a **shell
  command**. A run's **whole action** is the one written beside its `phase`; its **files action** is its `on_files`.
- **Forge's own code**: `forge/<name>`, an **engine function** (generic over pack data, named in this chapter) or a
  **pack extension** (chapter 02) bound in a pack's `code` under `check`. Both follow one contract (chapter 08).
- **Fix**: an action that repairs what a rule reports; runs apply it as their policy allows (chapter 08).
- **Stand-in**: an `ast-grep` enforcement marked `stand_in`, used only where the rule's `tool` enforcement is not in
  effect.
- **In effect here**: an enforcement of an active rule that applies in a unit: none of the reasons of 04.86 holds.
- **Test case**: one input of a rule's or policy's `tests`; `match` cases must be reported, `no_match` cases must not.
- **Policy decision**: `deny` or `ask`, what a policy entry decides about a call. **Precedence**: deny wins over ask,
  ask over allow (04.90).
- **Policy entry**: one thing a policy refuses (`deny`) or asks about (`ask`): a command, reading or changing files,
  calling a tool, what a **decider** finds, or calls that are **repeated**.
- **Simple command**: one command the parsed line runs: its assignments, words (quoting removed), redirections, the
  heredoc or here-string fed to it, the directory it runs in.
- **Command position**: a place in a simple command where a command runs: the command itself, the command a wrapper
  runs, the command a runner runs, as the command models (chapter 06, Formats) say.
- **Decider**: an engine predicate over the parsed command line (and, for `package-add`, an edit to a manifest), the
  command models and project facts:
  `ephemeral-exec`, `package-add`, `package-manager`, `pre-turn-changes`.
- **Sandbox entry**: a key and value under Claude Code's `sandbox` settings.
- **Repeated calls**: the entry of a policy that counts the session's tool calls per agent and decides a call when a
  count is reached, then stays **quiet** for a time.

## Behaviours

### Rules

#### The rule file

- **04.1** A rule's id is its pack's id, `/`, and its file stem; a rule file holding an `id`, `name` or `pack` field
  is refused at load.
- **04.2** `description` is one line (no newline, no tab); it is the text the agent reads with each finding of the
  rule that has no message of its own.
- **04.3** A rule has at least one enforcement; a rule file with an empty or missing `enforce` is refused.
- **04.4** An enforcement entry has exactly one check: `ast-grep`, `grep`, `installs`, `tool`, `run`, `shell`, `format`,
  `check`, `forbidden`, `needs` or `beside`; what says more of it stands beside it. An entry with none is refused, which says
  which there are, and one with two, which names both; an
  unknown field anywhere in a rule is refused. A rule may have several entries of one kind. An entry is about the files
  of the rule's scope, or those of them its own file set names (04.57), beside its check; a `tool` entry has no file
  set: its codes are switched on for the scope. `says`, on an entry, is its message; left out, the rule's description.

#### Scope

- **04.5** Without `scope`, a rule judges every file of the unit it is active in.
- **04.6** With `scope.language`, a rule judges only the files the language declares (chapter 03); a language no
  loaded pack declares is refused at load.
- **04.7** `scope.files` globs are relative to each unit the rule is active in; a file is in scope when it matches one
  entry and no `!` entry. `@<role>` stands for the role's files there (chapter 03), `@<role>/<glob>` for those of them the
  glob matches; a role with no files there matches nothing. `content`, and `key` with `equals` or `matches`, say what the
  files hold (03.38); a deleted file is asked of the text it had. A catalogue's scope says the same (05.95).
- **04.8** A `scope.files` glob starting with `/` is anchored at the repository root and never matches a file outside
  the repository; a glob not anchored matches a file outside the repository by its absolute path.
- **04.9** A rule judges scratch files (chapter 09) only with `scope.outside_repository: true`.
- **04.132** With `scope.unformatted: true`, a rule judges only the files that no `format` entry in effect in the same
  unit has: what a formatter owns is the formatter's to keep.
- **04.10** A finding about a file out of the rule's scope is dropped (chapter 08, disposition `out-of-scope`).

#### When

- **04.11** `when` is a Condition (chapter 03); the rule is active in a unit only where its pack is active and its
  `when` holds.
- **04.12** A `when` evaluated at run time (it has a run atom or a machine fact, chapter 03) is evaluated when the
  rule is about to run, on this machine; the rule stays in the plan, and a run where it does not hold skips the rule
  (chapter 08) with the note `skipped: <condition>: <what was seen>`, of the conditions that decide it.


#### Severity, hint and review

- **04.14** Without `severity`, a rule's severity is `error`.
- **04.15** A rule of severity `advice` gives only advice; one of severity `error` gives errors, and advice where an
  action's tool gives a candidate as advice (chapter 06).
- **04.16** A rule of severity `advice-in-turn` gives advice in after-edit and turn-end runs and errors in every other
  run (chapter 08).
- **04.17** The agent reads an advice finding as `<location> Advice: <message>`; a `description` or message that
  starts with `Advice` is reported by the content lints (chapter 02).
- **04.18** `hint` is one line the agent reads once, after the rule's findings, in a run where the rule has a
  finding.
- **04.20** `review` (one line) is the question a reviewer answers for an ask nobody can answer (chapter 09); on a
  rule it is accepted only when one of its runs is `forge/test-edits`.

#### Pattern enforcements: `ast-grep`

- **04.21** An `ast-grep` enforcement needs a `language`, of the entry or of the scope, and the language a grammar
  (chapter 03); otherwise refused. Of a page of PHP the code alone is judged, what is in `<?php … ?>` or `<?= … ?>`; a match with text of the
  page in it is reported, and never rewritten.
- **04.22** Its `rule`, `constraints`, `utils` and `transform` are ast-grep's rule objects, passed as written; a rule that
  does not compile is refused at load. So is a superglobal of PHP (`$GLOBALS`, `$_GET`, `$_POST`, `$_COOKIE`, `$_FILES`, `$_SERVER`,
  `$_REQUEST`, `$_SESSION`, `$_ENV`) in a pattern of PHP, where it stands for any code, and a variable that starts with a capital or a `_` and has a small letter
  (`$_x`, `$Name`), which ast-grep reads as no variable: the variable is said by
  a constraint, `extract($A)` with `constraints: {A: {regex: '^\$_POST$'}}`. C and Go read a call alone as something else: `free($A);` in C, and in Go a
  pattern with its context.
- **04.23** Without a `mode`, each match in a judged file is a finding at the match's first line, whatever line of
  the file it is on.
- **04.24** With a `mode`, the matches are counted: the count is the number of matches over the change's files the entry
  is about, deleted files counted at their base copy; `no-increase` reports when the count rose, `no-decrease` when it
  fell; moving a match from one file to another changes nothing.
- **04.25** The message of a counted entry is `<its message> (<before> -> <after>)`, and names no match; it is located at
  the file whose count moved, and when several did, at the first of them with the others as related locations (11.1).
- **04.26** An `ast-grep-ignore` comment in the source suppresses the match it applies to, as ast-grep reads it.
- **04.135** `fix` is what replaces a match, as ast-grep writes it: `$NAME` is a part of the match, or one that `transform`
  makes. Forge writes it where the run applies fixes (chapter 08), before the rule's entries are judged, says so as advice (`Forge applied its fix to <files>.`), and
  reports the matches it leaves; of two that overlap, the first is replaced. With a `where`, only a match its types
  confirm is replaced. A `fix` beside a `mode`, and a `transform` without a `fix`, are refused at load.
- **04.27** `where` asks the type service (chapter 06) a question about a metavariable; a match is kept only when the
  answer confirms it. `typed_by` names the packages (chapter 02, no versions) that give the types it asks for: where one
  is not installed, the entry is not in effect (04.86). `where` with a `mode`, and `typed_by` without `where`, are
  refused.
- **04.28** Where the type service cannot answer, an enforcement with `where` is skipped with a note (chapter 08).
- **04.42** `stand_in: true` makes it apply only in units where none of the rule's `tool` enforcements is in effect;
  `stand_in` in a rule with no `tool` enforcement is refused.

#### Pattern enforcements: `grep`, `installs`

- **04.30** A `grep` enforcement matches a regular expression (03's dialect, 03.61; `(?i)` ignores case) against each line
  of a judged file. `mode` counts matching lines as 04.24 and 04.25 say.
- **04.31** A grep enforcement never reads a binary file (one holding a NUL byte).
- **04.32** A grep enforcement does not read the files of any role marked `prose` (chapter 03) unless the `files` of the
  entry or of the scope name such a role.
- **04.33** `table: <name>` reads the data `<name>` (chapter 02), a map of rows: each key is a row's key and its entry the
  row's fields (scalars, lists or `null`). A pattern that names `{key}` or a scalar field, `{<field>}`, is looked for once
  for each row, both regex-escaped; one that names neither is one pattern, and the table is only what `unless_key`
  reads.
- **04.34** `rows` selects the rows whose fields are these values; `null` is an empty field, or none. A row whose field
  named in `says` is empty is left out. `rows` where the pattern names nothing of a row is refused at load.
- **04.35** In `says`, `{<n>}` is the match's group `n`, and, where the pattern names something of a row, `{key}` and
  `{<field>}` are the row's. A line gives one finding per distinct message.
- **04.36** `unless_key: <group>` drops a match where the text of that group is a key of `table`. A match to leave out by
  its own text is written in the pattern (a look-ahead or look-behind, 03.61).
- **04.37** A `table` naming an unknown data name, a `{<field>}` no row has, a pattern that does not compile with a row's
  fields, and a `{<n>}` or an `unless_key` its pattern has not, are refused at load; the data file is part of the rule's
  content hash (chapter 10).
- **04.38** `records: <name>` reads logical records instead of lines, with the record syntax `data/<name>.yaml`
  gives: `continued` (a line it matches goes on with the next, the matched part dropped, joined by a space),
  `comment` (a line it matches is left out), `head` (a record's start; group 1 its key), `stage` (the key that starts a
  stage), `commands` (the key whose records are commands). A pattern reads the whole record, its head included
  (`^RUN .*sudo`).
- **04.39** With `records`, a finding is at the line of the last group its message names, else at the line the match
  starts; `after` keeps only the records that follow one of the same stage it matches.
- **04.40** With `records`, `installs` stands in place of a pattern: it reads the commands of each record that holds some
  as the guard parses them (04.98) and reports installs: `any`, the record's first install of the project's dependencies,
  a requirements file's included; `unlocked`, each that names no package and does not take the lock as it is, by the
  command models; `packages`, each of packages the command names. In `says`, `{command}` is the command, and for
  `unlocked` alone `{locked}` the form of it that takes the lock: with one of its `locked` options
  (`uv sync --locked or --frozen`), or the `sync` subcommand that takes it by itself (`npm ci`).

#### Tool enforcements: `tool`

- **04.43** A `tool` enforcement names a tool (chapter 06) and the `codes` it switches on in that tool's
  configuration, or on its command line where an operation of it says `select` (06.173), its `settings`, or both; a tool
  with neither `select` nor an `audit` section (chapter 06) is refused at load, and so are
  codes for a tool that declares no place for them (06.145).
- **04.44** A rule has at most one `tool` enforcement per tool. The grain is one rule per tool configuration: a
  tool's codes are grouped in one rule, or in a rule per group of codes switched on together
  (`<language>/<package>/<tool>`).
- **04.45** `apply` writes each `tool` enforcement in effect into Forge's layer of that tool
  (chapter 06, chapter 10): its codes switched on at a blocking level, each with its `options` (04.127), and
  `settings` merged in (maps deeply, lists joined, each item once).
- **04.46** `settings` is a map in the tool's configuration schema, relative to the tool's own table; codes are never
  switched on, nor given options, through `settings`. A tool whose config extends no file (06.64) takes no `settings`:
  Forge has no file of its own to write them in.
- **04.47** A `tool` enforcement is in effect only where its tool is configured in the unit (chapter 06; codes on a command line
  need no configuration, 06.173) and its codes
  are not switched off by an active pack (`tool_off`, chapter 02), by their name or that of a group they fall under (06.173); whether the configuration really enforces them is
  the audit (chapter 06).
- **04.48** A `tool` enforcement produces no finding of its own in a run that takes a rule that runs the tool
  in the unit; its codes' diagnostics are findings of that rule (chapter 08), and on scratch files only codes of
  scratch rules count. A run that takes the rule without one (the rule alone: `forge check --rules`, its tests, 04.84)
  runs the whole action of the first rule that runs the tool there (not a `format` run); the diagnostics of
  its codes switched on there (every diagnostic when it names none) are the rule's findings. Where no active rule
  runs the tool in the unit (the tool is not the project's: ruff where the project lints or formats with its own
  tools), an enforcement that names codes runs the same way with the first rule of the catalog that runs the
  tool, active or not; only its codes (and a file it could not read, 06.72) count, so the tool is Forge's engine for its rules, never the project's linter.
- **04.127** `options: {<code>: <value>}` gives the options of codes that take some (ESLint, oxlint, Biome rules):
  apply writes the code switched on at a blocking level and its value, as given, where the tool file's
  `config.codes` entry placing the code says (06.146; ESLint and oxlint `[<level>, <value>]`, Biome
  `{level, options: <value>}`). A code in `options` that is not in `codes`, or options for a tool that places no
  options, are refused at load;
  a code's options never go in `settings`.

#### Settings: `check`

- **04.49** A `check` asks something of the values in the project's configuration files. Each of its items names a setting
  by its `key` (a key path, or a list of them whose matches are checked together) and says what the change may never do to
  it (`never`, 04.51) or what it must be (`must`, 04.53), exactly one of them. A `never` compares the change with its
  base; a `must` is a requirement. The engine knows formats, key paths and tests; which files, keys and values matter is
  the rule's. A parameter that the item's test does not take, and a placeholder of `says` that nothing fills (Formats),
  are refused at load. With `when`, a key test (03.38: `key` with `equals` or `matches`), an item is asked only where it
  holds: in the file now for what is added, set or required now, at the base for what is lost and for what the base
  already failed.
- **04.50** The files checked are those of the entry (04.57), else those the rule's scope names: each that changed, and for
  a `must` each named by its path, there or not. Where the settings are not a whole file of those, `settings` says where
  they are, instead of files of the entry: a list of files with a table of at least one (each a path or a glob from the
  unit's directory, or `{files, key}`: only the table at `key`; an INI file's section is its one name), `{first: [files]}`,
  or a tool's id: its configuration files (chapter 06). The `config-formats` data gives each file's format by its name
  (03.59); a file it does not know is refused at load. Of a list, each changed file is checked. Of `first`, the first file
  that exists, before the change and after it on its own; a pattern there is refused at load. Of a tool, a `never` checks
  each of its configuration files that changed, and a `must` the one it reads for the unit (06.56, 06.57), which may be in
  a directory above it: a change of that file is the unit's, wherever it is, and so is a finding in it (04.10); where the
  tool reads none, nothing is checked.
- **04.51** `never` names a change that is refused: `add`, `remove`, `change`, `add_or_change`, `lower`,
  `lower_or_remove`, `raise_or_remove_limit`, `turn_off_or_remove` or `{become: <value>}` (Formats). Each changed file is
  compared with its base copy, a setting being the same one when its key's wildcards match the same names. `add` and
  `remove` compare entries: a list's items, a map's keys, a text cut as `entries` says, any other value as one entry;
  where the key ends in a wildcard, each match is an entry, named by what the wildcard matched. `only` says which entries
  count. Without `only: selected`, an entry that moved to another file of the enforcement is not removed. A file
  that exists only before or only after the change is not compared, or with `missing_file: empty` as a file without
  settings.
- **04.52** A config **ratchet** is a rule of `never` checks over a tool's configuration: it refuses loosening; a
  stricter value, an added selection, a removed ignore are never findings. Where `settings` is a tool
  whose file says which codes its config selects (06.167; another is refused at load), `only: selected` finds with `add`
  only an added entry that names a code selected before the change, itself or one it starts, those the unit's release
  selects by default where the config selected none; and with `remove` only a removed entry that is selected no longer. `lower` compares levels: `levels` lists them from
  the lowest, those of one level in a list; `unset` among them is the level of a setting that is not there, which is not
  compared without it. A value that is no level is not compared. A setting that is gone has the level its group was given
  (`style: off` holds for `style.x`).
- **04.53** `must` says what a value is: `be_set`, `{at_least}`, `{have_one_of}`, `{matches}`, `{be_in_range_of}` or
  `{same_major_as}` (Formats). It is asked of the file now and at its base: what fails now and did not at the base, or
  fails in a file the change created, is the change's; what the base lacked already is not. A file named by its path that
  is not there has none of its settings. Every `must` but `be_set` says `missing: reported` or `missing: allowed`:
  whether a setting that is not there is a finding. A test that compares two settings (`be_in_range_of`, `same_major_as`, `listed_in`) takes only `allowed`.
- **04.54** With `new_file: {setup: <setup id>#<action id>}` (the `id` of a `set` action, chapter 05; another is refused at
  load), in an after-edit or turn-end run a file of that action's edit that the change created gets that edit before it
  is checked, and the agent reads the advice `<file>: added <path> = <value>.`, one `<path> = <value>` per value the edit
  added, joined by `, `, in the action's order (`<path>`: as the action's `set` writes it; `<value>`: a string as it is,
  any other value as JSON).
- **04.55** An item's message is its `says`, else the entry's, else the rule's description; an entry's that no item needs is
  refused at load. A finding reads `<file>:<line> <says>` at the key's or entry's line (a value the change
  unset: the line of the nearest table left around it), `<file> <says>` when the file lacks it and for an entry that
  `remove` finds without `only: selected`; a changed file that no longer parses is the finding `<file> cannot be parsed
  (<why>)`.
- **04.128** With `listed_in: {files, key}`, a `{matches}` is asked only of the settings whose name (what the last
  wildcard of the item's `key` matched) another file lists: the names that a wildcard at the end of its `key` matches,
  else the entries of its value. An item whose `key` has no wildcard is refused. Another file that an item reads
  (`listed_in`, `be_in_range_of`) is one path, looked for in the unit and the directories above it, the nearest read; with
  `in`, in each of the places it names (chapter 03, "Condition").

#### File enforcements: `forbidden`, `needs`, `beside`

- **04.56** An enforcement asks one thing of files: `forbidden` (they are not there, or not so), `needs` (another change
  comes with theirs) or `beside` (a file beside each is there, and what it holds). Its file set (04.57) says which files
  of the rule's scope; it names no tool.
- **04.57** A file set asks of a file all that it writes: `files` (globs, `@role`, `@role/<glob>`, `!`), `language`, what
  it holds (`content`, `key` with `equals` or `matches`, 03.38), what it does not hold (`not`), what the change made of it
  (`change`: `created`, `modified`, `deleted`), a git `attribute`, `size_over` (bytes: over it now, and not already over it
  before the change), `executable`, and the `nearest` file of a name in its directory or above, with what that one holds.
  Without `files`, every file of the scope; those of a set of the scope narrow it. What it holds is read as the file is now; as it was at the base when `change`
  asks for a file that was there and not for a created one, or the file is not there any more. Text that is not UTF-8 is
  read with its other bytes replaced.
  One thing is meant by a change: a file is `created` or `deleted` when it is there on one side only, whatever it holds,
  and `modified` when its text differs once what `ignore` names is taken out of both (`comments`: the lines that are only
  a comment, 03.58; `re:…`: what it matches; a part of the text), blank lines aside. A new mode alone is no change. Only a
  file is there: a link counts as the file it leads to, one to a directory or to nothing as none.
- **04.58** `needs`: files of the set that changed (created or modified when `change` is left out) come with a change of
  each entry: a file of that set, created or modified when its own `change` is left out; with `key`, one whose value there
  is another than before and passes the test, all else the entry says of the file holding too; `any` is one of several sets. Its globs are of the unit, `/` ones of the whole repository's change. With
  `nearest`, the files under one nearest file are a group, asked together, and `{dir}` in the globs of `needs` is its
  directory. An entry whose roles have no patterns here, or whose `key` no file of it has, before or now, asks nothing.
- **04.59** `beside`: the file beside each: `first` of these that is there, or `every` one that is there. A path is a
  template of `{file}`, `{dir}` and `{stem}` from the unit's directory, a glob when it has a wildcard, or a `replace`
  step that makes another name from the file's own; it can lead to the file itself. Alone, `first` asks that one is there; `content` what it holds;
  `git_ignored` that git's patterns name it (`true`, tracked or not) or that git does not ignore it (`false`), there or
  not. A file is asked about when it was created or modified, and when the change made, changed or removed the one meant
  beside it or one before it; for `git_ignored`, also when it touched a `.gitignore` above that one. A hidden directory is
  one like any other.
- **04.60** A message (`says`, else the rule's description) is said as often as what it names: once for all when it has
  `{files}` (the first three files joined by `, `, then ` and <n> more`) or `{groups}` (every group's directory joined by
  `, `); once for each group when it has `{dir}` (the directory of the nearest file as a repository path, `.` for the root);
  else once for each file. The first two have no location, and can say of the others only `{value}`, for a group. A
  finding for a file can say `{file}`, `{beside}`, `{missing}` (04.63), `{what}` (04.62) and `{value}` (the first value a needed
  `key` has now, `unset` when none). One a check does not give is refused at load, the message naming those it does.
- **04.61** `forbidden` with `change: [modified, deleted]` says that files the base had stay as they were; `ignore` says what
  may change.
- **04.62** `forbidden`: each file of the set is a finding (each project file in the full report, where nothing is asked
  of the change), `{what}` what the change made of it (`created`, `modified`, `deleted`). With `beside`, only where one
  of its files is there, `{beside}`. It stands at the first line that `content` or `key` matched in the file as it is
  now, else at the file; when the set asks only where files are, those under a directory that one of its globs, or of the globs
  of a role it names, takes whole (`<dir>/**`) are one finding at the shallowest such directory (`<dir>/`), which `{file}` then says, where the
  rule's scope holds that directory; a file that `accept` holds (07.30) is not one of them. When `change`
  is left out, a file is asked again when the change touched its `nearest` file or the one beside it.
- **04.63** `beside` with `names`: the steps (Formats, "Step") that take the names a file declares, or the `first` of several whose
  part is in the file, even if it names nothing there. The names the change adds (those the base copy had by any source
  left out) must stand in the file beside it as whole words (a `$` before one is not part of it), where that one already
  holds a name of the file; its comment lines (03.58) are not read. Each file that lacks some is one finding with no location,
  `{missing}` the names it lacks, in the order they are declared. With `mention`, a template that stands for the names:
  one of the files beside holds it, asked only where the first one there holds that of another file of the set in the
  same directory that declares names; the finding stands at the first new name. Steps that take no name are refused at
  load.
- **04.64** In a message, `{managers[<fact>].<key>}` is a command (`add`, `sync` or `exec`) of the package manager the
  unit's `<fact>` names, an ecosystem's `manager` fact (03.75), else the fact's value. `{file}` and `{beside}` are
  repository paths. A fact no ecosystem names as its `manager` is refused at load.
- **04.65** `phase` (default `lint`) and `base` (`change` or `branch`, chapter 08) apply to the enforcement. Refused at
  load, each entry at its own place and all of them at once: a list with no entry that adds files, a pattern that cannot be
  read, a role no pack has, a `key` read in a file of no known format (03.59), an `ignore` where no modified file is asked
  for, a `{dir}` in `needs` without `nearest`, `every` with nothing asked of the files.
- **04.66** What compares with the base (`needs`, `beside` but for `git_ignored`, `forbidden` with `change`) does not apply
  in the full report. The findings are taken as they are (chapter 08, origin `self-attributed`), a place once.

#### Run enforcements: `run`, `shell`, `format`

- **04.67** A run enforcement is an action with a `phase` (`format`, `lint`, `codegen`, `typecheck`, `migration`,
  `test`; left out, `lint`), run on the whole project; `on_files` is the action run on the changed files instead (chapter
  08 chooses). It is about the entry's files (04.4): it is given those, is due for those, and what it finds in another
  file is not a finding of it.
- **04.68** An action is exactly one of `run: <tool>/<operation>` (a tool operation, chapter 06), `run: forge/<name>`
  (Forge's own code) and `shell` (a shell command), with what it takes beside it: `args`, `codes`, `only_new` and
  `new_file` are of a tool's operation, `with` of Forge's own code, `findings` of a shell command; one beside another is
  refused at load, and so is one that does nothing where the action stands: a `fix` has no `only_new` nor `new_file`,
  and `codes` only where its operation is told them (`prepares`, 06.72; `select`, 06.173) or its result is the lint's (04.81).
- **04.69** A shell command of `on_files` holds `{files}`, or `{file}` with `in_each: file`; otherwise refused at load.
  An operation that takes no files is run as it is: the tool finds what changed itself.
- **04.70** A tool operation runs through the tool table (chapter 06); its output is read by the operation's `findings`, each
  carrying its location, code and severity. The action may take only the findings of some `codes` (06.72), a list or
  the data entry that lists them, and `only_new` ones (06.83), what is then new about a file the base did not have being an error or, with
  `new_file: advice`, advice.
- **04.71** `forge/<name>` is an engine function (04.72), else a pack extension, bound under `check` in the
  `code` of the rule's pack or of a pack the rule's pack composes (its parent chain, the pack its condition
  names); otherwise refused at load. A project pack binds no code (chapter 02).
- **04.72** Engine functions: `lock-sync` (a unit's lock matches its manifest, from its manager's `locks`, 03.55,
  03.57; `with: {tool}`, whose operations `lock-check` and `lock` it runs; a lock the project never had is missing in
  the full report only, since a library may have none on purpose, and one a change removed is missing in that change's
  run too), `lock-updated` (a changed manifest's lock changed for each changed dependency; `with: {ecosystem}`, whose
  locks it looks for; the lock is the one at the manifest's project root, 03.23, and one an active `lock-sync` rule of
  its manager keeps is left to that rule); neither judges a lock git ignores (03.14), there or missing, and both say
  so in a note (`git ignores <lock>: each clone has its own, so it is not judged`); `test-edits` (tests in files of
  roles marked `tests` that existed at the turn's start and were changed or removed without approval, the tests found
  by the `test-blocks` data, 03.63; it also drives the test-edit ask, 09.50).
- **04.73** A shell command runs with `sh -c`, from the directory of its run (the unit's, or what `in_each` says, 04.75);
  it receives Forge's values only through placeholders, expanded and shell-quoted, paths relative to that directory:
  `{files}` (the run's files; of the whole project, those of the rule), `{file}` (with `in_each: file`), `{base}` (a
  directory holding each changed file's base copy), `{scratch}` (the folder of this run, empty at first and removed after
  it, 08.63), `{state_dir}` (the rule's own state directory, kept across runs, 04.131),
  `{role:<name>}` (the role's files, newline-separated), `{fact:<name>}` (the unit's fact), `{setting.<key>}` (the
  value of `<key>` in the rule's pack's settings, 07.35; empty when unset; a key the pack's `settings` Shape does not
  declare is refused at load), `{op:<tool>/<op>}` (the operation's resolved command line, the one way to a tool of a tool
  file). No environment variable
  passes Forge's context. A run with no change has no base copy: a command naming `{base}` is skipped there, with a
  `not-enforced` note. Any other brace is the command's own (`awk '{print}'`, `{a,b}`, `HEAD^{commit}`, `${name}`), but
  one near a placeholder is refused at load: a name of three letters or more with one letter added, left out or two
  neighbours swapped (`{filez}`, `{rol:sources}`), and `{tmp}`, which is `{scratch}`. `\{files}` writes `{files}`. The same holds
  wherever Forge fills a text of another language: an operation's template, a hook manager's block, an MCP server's
  file, a test's or an example's file, an install line.
- **04.74** A shell command's output is read as its `findings` say, as a tool operation's are (06.75–06.79), its `exits`
  being those of 04.130 where it gives none. Without `findings`, it is read as lines `path:line[:col] message`, and lines
  `path: message` about a whole file where `path` is a file there; a path is made the repository's as 06.77 says; each line
  naming no location ends the finding before it. Exit 0 with no finding is a pass. A finding without a message says the
  entry's `says`, else the rule's description.
- **04.75** `in_each` runs an action once in each of: `file` (its files, `{file}`), `directory` (the directories of its
  files, each given its own), or the directories that hold this file or folder (`go.mod`, `app/`), as 08.72 says, each given
  the files no such directory below it holds. A finding that names no path is about the file of its run, or says the
  directory before its message. Beside a tool's operation it stands for the operation's own (06.168). Refused at load:
  beside Forge's own code, which has all its files at once; `file` or `directory` beside an operation that takes no files;
  anything but `file` beside one that takes one file; `dir`, `files` and the like, for the word that is meant.
- **04.76** `when_changed` (globs, `@role`) makes the run due, whole, when one of these files changed, `!` leaving out as everywhere:
  a file below the unit, those of its members included (or of the repository, for a glob starting with `/`), or the
  configuration its tool reads for the unit, now or at the base, wherever it is (06.56). Of a file several tools share, only a change at the key of this one
  counts (`config.files`). After an edit too, but for a run that is given files (with `on_files`, or whose
  operation reads the rule's files) and for a configuration outside the unit: these wait for the end of the turn, so the edit of a
  linter's configuration does not lint the project at once. `timeout` is a duration
  from `1s` to `10m` (absent: `5m`, 08.6); `files_via` maps the run's files to those the files action gets (04.129).
- **04.79** `format: <tool>` runs the operations the tool's file marks (`formats`, 06.148): the one that checks on the
  whole project, the one that writes on the changed files, and the one that reads standard input for the lines a change
  added (08.13). Where none checks, that last one is given each file, which is badly formatted when what is printed for it differs
  (06.148). A tool with neither of the two is refused at load. Its phase, left out, is `format`.
- **04.77** `base: branch` makes the enforcement's change the branch's (chapter 08); a rule with one and a `fix` is
  refused.
- **04.129** `files_via: {data: <name>}`, beside `on_files`, maps each of the run's files through the `related` entry of the data
  `<name>` (`data/<name>.yaml`, Formats); a data name that is not loaded, or whose data has no `related` entry or a
  malformed one, is rejected at load. A file takes the first rule of the entry whose `named` matches its path or its name, and is replaced by the files its
  `related` templates name that exist (a template with a wildcard: the project's files it matches); a file no rule
  names is dropped. A run whose mapping leaves no file runs nothing.
- **04.130** A shell command's exit status: 0 is a pass (04.74), 1 reports its findings (04.74; none read: its output
  is one finding), 77 skips the enforcement for this run with the note `skipped: <the first non-empty line of its
  stdout>` (a `not-enforced` note, chapter 11); any other status is the `forge-failure` note `the shell
  command exited <status> (<why>)` about the rule (08.33), and no finding.
- **04.131** A rule's state directory is `<state>/<repo-id>/rules/<rule id>/` (chapter 12): created before the rule's
  first action that names `{state_dir}` (a shell command, or an operation's template, chapter 06), kept across runs, never in the repository; only that rule's actions
  write it, and deleting it loses nothing but time.

#### Fix

- **04.78** A rule's `fix` is an action, given the run's files in scope; it applies before the rule's run
  enforcements in every run that applies fixes.
- **04.80** After applying a fix that changed a file, the agent reads the advice `Forge applied <codes> to <files>.`
  (the codes the fix's output names, 06.81, else `safe fixes`).
- **04.81** A fix whose operation has `findings` (chapter 06), in a rule whose first `lint` run enforcement with
  `on_files` runs there an operation of the same tool: in an after-edit run the fix's result is that enforcement's, what is new taken as that `on_files` takes it (`only_new`, `new_file`); the files action is run only for a file the fix was not given or that was
  written since.

#### Tests

- **04.82** A rule has `tests` with at least one `match` case, except: a rule whose enforcements are all `tool`
  enforcements without `settings`; a rule whose `when` is evaluated at run time (04.12).
  A missing `tests` otherwise is refused at load.
- **04.83** A test case is a fixture `{head, files}`: `head` committed first, `files` written over it as the change;
  `files` names each path, its value the file's text, or `{text, executable: true}` for one git marks executable. A plain-text case (a string) is allowed only when the rule's scope is
  one literal path (a single glob without `*`, `?`, `[` or `{`): it is that file's text. A text case of any other
  rule is refused at load. `tests.deps` lists the packages (chapter 02), each at one version (`pypi:django 6.1.2`), that the case's project
  declares, every package its rule's and packs' conditions need: they are declared
  in the case's manifest as the ecosystem's `test_manifest` says (03 Formats), but those it declares already, which keep
  the case's version. `forge pack test` installs only those its tools or type
  service read (every declared ecosystem when a tool the project's environment can give runs, a `project` source, since it is looked for in every environment; and the type service's), with the
  ecosystem's `test_install` (an operation, of Forge's pin of its tool) once per set of manifests, under the cache
  root's `test-projects/` (chapter 12), linking the installed environment into the case's repository; the rest are
  declared and not installed. A `fails` case `{head?, files, says}` is a fixture where the rule's tool fails: it
  passes when the rule's run says `says`: its skip note, a note of the run (06.73), or a finding (a failure nothing
  is read in, 08.47).
- **04.84** A case is judged by a turn-end run (chapter 08) of the rule alone on a temporary repository, the turn
  opened at the case's head, as `forge check` runs one. The case's `forge.yaml` adds the rule's pack and the packs its
  conditions name outside a `not` (`packs.add`), and decides the rule `project`; the project's other rules are active
  there, not run, so a case where a rule reports what it leaves to another one decides that one `off` in its own
  `forge.yaml`. The head is committed with the tool configs `forge apply`
  writes for that project (Forge's layers and their includes, 06.59–06.64). A `match` case passes when the rule reports at least one finding (advice
  counts) and none of its actions failed: a run stopped at its timeout, or a tool that failed with an output nothing
  reads as findings, is no finding of the rule. A `no_match` case passes when the rule reports no error, and, for a
  rule whose severity is `advice`, no advice either; it passes too where the rule's own `when` does not hold in the case's
  project. A case whose rule run is skipped fails. A passing case of a
  rule that calls an operation a server serves (06.155) is run again with every operation's command line, and passes
  only when both runs find the same. The cases of one
  language and one set of declared packages share a repository: each case's files are written, run and removed in
  turn, and one type service serves them all (started once, told which files changed, never restarted
  between cases); a group of more than 32 cases is split evenly over several such repositories. The repositories run
  on a pool of workers, one per core, the largest first. A case with its own `forge.yaml` or packs runs in a
  repository of its own.

#### In effect here

- **04.86** An enforcement of an active rule is not in effect in a unit, with its reason, when: its role holds no
  files there; its tool is not configured there; its codes are switched off by an active pack; it is a stand-in and the
  tool enforcement is in effect; its extension's pack is not active there; a package of its `typed_by` is not installed there; the
  rule is `off` or not this person's (chapter 07). Status lists each with its reason (chapter 11).

### Policies

#### The policy file

- **04.87** A policy's id is its pack's id, `/`, and its file stem; it holds `description` and at least one of `deny`,
  `ask` and `sandbox`; otherwise refused. `deny` and `ask` hold one case or a list. A case is a call (04.136): a command,
  written alone, or the keys that tell it; or `run`, what Forge's own code decides; or `repeated`, a call made too often.
  A key of another form is refused, naming it.
- **04.136** A call is told the same way wherever a policy names one (`deny`, `ask`, `of`, `reset_by`): by `command`
  (one, or a list: any of them), `tool`, `read`, `edit` and `write`, at least one. A call must be all that is given: with
  `command` and `read`, it is that command and it reads one of these files, a word of it that names one counting; the
  same files read by a tool, or the command on other files, are not it. `read`, `edit` and `write` say together what is
  done to files: one of them is enough. A policy about a command, or about files, has two entries.
- **04.88** A policy is active where its pack is and its `when` holds; `forge.yaml` decides it as a rule (chapter 07).
- **04.89** A project's policies apply in the project (chapter 09, chapter 10); no policy applies at user level.
- **04.90** Every active policy that judges a call decides it on its own; the call's answer is deny when any policy
  decides deny, else ask when any decides ask, else nothing (Claude Code's own permissions decide), whatever the order
  the policies are evaluated in, those that count calls included. The reason is that of the first policy, in id order, whose
  decision is the answer. One function computes this precedence everywhere (chapter 09).
- **04.91** Within a policy, `deny` is judged before `ask`, and each in order; the first case that holds decides. The
  reason the agent reads is what the case `says`, else the policy's description (`package-manager`'s own, 04.114),
  followed by ` Here: <detail>.` when a decider found a detail; it never names a rule id or Forge.
- **04.92** `review` is accepted only on a policy with an `ask`; an ask nobody can answer goes to the reviewer
  (chapter 09) with it.
- **04.133** `let: {<name>: <text>}` names a text used more than once: `{<name>}` in a command or a regular expression of
  the policy stands for it, as written; a named text names no other. A name is lowercase letters, digits and dashes;
  `${name}` is the shell's. In a command, a `{x}` that neither `let` nor a choice explains is refused at load.

#### Files and tools

- **04.94** `via: settings` beside `read`, `edit` and `write`, or beside `tool`, makes each of them an entry under
  `permissions.<decision>` of the settings file of its level (chapter 10): `read: ~/.netrc` is `Read(~/.netrc)`. A `command`,
  or a `tool` with files, is refused there: no rule of Claude Code's says it. Claude
  Code decides it, where Forge's hooks do not run and in its sandbox too, and gives no reason. Where Forge judges it (its
  tests), `Bash(<prefix>:*)` holds for a command line one of whose simple commands, at one of its command positions
  (04.100), starts with the words of `<prefix>`, as the command models read the line; `Bash(<text>)` without `:*`
  holds for the command line equal to `<text>` (surrounding whitespace aside); `Bash` alone holds for every command
  line.
- **04.95** Without `via`, Forge's PreToolUse hook decides, and gives the reason. `tool` names a tool as Claude Code's
  permission rules do (`Tool` or `Tool(specifier)`); the hook decides the file tools (`Read`, `Edit`, `Write`,
  `NotebookEdit`), the searches `Grep`, `Glob`, and the tools of an MCP server a tool file describes (`mcp`, chapter 06),
  whoever set it up: another one without `via: settings` is refused at load. A counted call (04.118) on the tools of a
  server no tool file describes is too. So are a
  file tool with a path, which is written `read`, `edit` or `write`, and a `Grep(…)` or a `Glob(…)` with a path, naming
  the `Read(…)` that covers it (04.96).
- **04.96** An entry on files covers a call by what the call does to the files it names (09 "What a call does").
  `read` covers a call that reads a matching file: Read, and Grep and Glob on the path they search, a file a command
  is redirected from; a `deny` covers a change of it too. `edit` covers a call that changes one: every tool that
  edits a file, a file a command is redirected to or that its model says it writes (06 Formats, `<output>` and `writes`:
  `cp x F`, `curl -o F`, `tee F`, `sed -i s/a/b/ F`), not the name a file takes in a directory it is put in. `write` covers a call that writes the whole file, which Claude
  Code's own rules do not tell apart: Write, a redirection by `>`. `NotebookEdit(…)` covers its own tool. Any other file a
  command names as a word is a call with that `command`'s to judge. A path matches as written or once its symbolic links are
  followed. A rule without a path covers every such call (`Grep` and `Glob` alone: their own tool). Paths are
  gitignore-style (`*`, `?` stop at `/`, `**` crosses), `~/…` under home, `//…` absolute, `**/…` at any depth, anything
  else relative to the project root; `!` takes out; `@<role>` and `@<role>/<glob>`, the files of a role, outside the project those
  its patterns at any depth (`**/…`) hold. A role that is not loaded, and a role or a `!` with `via: settings`, which Claude
  Code does not know, are refused at load. A rule that is neither `Tool` nor `Tool(specifier)`, or whose path pattern does not
  compile, is refused at load.
- **04.97** A tool server's calls are matched on the paths its `path_inputs` name (a path or a list of them; a
  relative one is from the project's root, where the server runs, wherever the session's shell is), for every server a
  pack's tool describes, whoever set it up (09 "Tool kind"): a tool declared under `tools.read` reads them; one under
  `tools.edit` writes them whole when it says a `content`, else changes them. A tool declared as neither may read or
  change the files it names, so `read` or `edit` on one of them covers it; `write` does not, as nothing
  says it writes the whole file. A tool file therefore declares under `tools.read` every tool that only reads or searches
  and takes a path. Claude Code matches no file rule of its settings against a server's tool, so the hook judges every
  entry on files for these calls, `via: settings` or not.

#### Commands

- **04.98** The guard parses the command line into simple commands and matches those, never the raw text; a quoted
  argument, or a heredoc or here-string fed to a command that is not a shell, is one word of that command.
- **04.99** The guard follows what runs: lists, pipelines, subshells, `$(…)`, backticks, `<(…)`, the bodies of `if`,
  `while`, `for`, `case` and functions, and what the command models say runs: wrappers (`xargs`, `env -S`), the
  commands nested in arguments (`<command>... (;|+)` options: `find -exec … ;`), and the text a command interprets, at
  every command position
  (`<shell>` options, `stdin: shell` — heredocs, here-strings and text piped in —, `<shell>...` operands — `eval`), 8
  levels deep. No command name is known to the guard but the shell's own `cd`, `pushd`, `popd`, `echo` and
  declarations (`export`, `declare`, `typeset`, `readonly`, `local`).
- **04.100** Command positions follow the command models' `<command>` operands and options, `does: run` and
  `does: exec` (chapter 06, Formats): `sudo -u bob nice -n 5 npx prisma migrate reset` has positions at `sudo`,
  `nice`, `npx`, `prisma`, and a runner may run a wrapper (`uv run env A=1 prisma migrate reset`); `command -v x` (a `no-op` option) runs nothing.
- **04.101** `cd` and `pushd` move the directory of later commands, a model's `<dir>` option the command's own (before
  its subcommand or after it; past its first operand, only an install's),
  never its redirections', which the shell opens where it is. The directory is the set of those a command may run in,
  as a `cd` may fail or not run: after `cd x &&` and in the body of `if cd x`, where it leads; after `cd x ||`, where
  the shell was; after `cd x` ended by `;` or a newline, or in a branch, a loop or a `case`, both. A background job
  (`&`), a function's body, a subshell and a pipeline's stage are their own shell; nothing follows `exit` and
  `return`. A variable the line set, `$PWD`, `$HOME` and `$CLAUDE_PROJECT_DIR` are read; a
  target with any other `$` expansion, a `` ` `` or a glob, `cd -`, `popd` and a `pushd` without a directory
  (alone, `+1`) leave it unknown, and an absolute target makes it known again. A relative path is placed from each
  directory of the set; from one that is unknown, it may be any file whose path ends with it. A decider
  (04.112–04.115) reads the likeliest one, where every `cd` succeeded: reading each would refuse a right command
  (`cd sub; git checkout -- a.txt` judged on the root's `a.txt` too).
- **04.102** The guard reads each simple command through its command model: its options, subcommand and `does`; a
  command without a model is read by the shell grammar alone.
- **04.103** The longest of a subcommand's `names` that matches selects it; a name of a command ending in `{version}` also matches
  its name followed by a version (`python3.12`, `pip3`), and a policy's entry on the command holds for them too: `pip install`
  holds for `pip3.12 install`.
- **04.104** An option of a kind written in `<>` (`<value>`, `<dir>`: 06 Formats, "Kinds of option") takes the next word;
  `--x=v` (or `-x=v`) is read as `--x` with the value `v` whatever its kind. An option of any other kind
  (`editable`, `no-op`) takes no word, unless it is also listed in a kind that takes one. An option no kind lists
  takes no word. A single-dash word that is not listed is a two-letter option with its value attached (`-Cdir`)
  when that option takes a word; else its letters are one-letter options (`-rf`), unless the model says
  `options_combine: false`, the first that takes a word taking the rest of the word or the next word (`sh -lc 'cmd'`).
- **04.105** A subcommand or command whose `does` is `run` makes the word after its options a command position; one
  whose `does` is `exec` runs a package's binary, and fetches it unless it is installed
  (04.112).
- **04.106** The value of a `<shell>` option is parsed as a nested command line, and so are the operands, joined, with a
  `shell` option (`pnpm exec -c 'a && b'`). A command with `stdin: shell` that is given nothing to run (04.107) parses the
  input it reads (a heredoc, a here-string, the text `echo` or a fed command pipes into it). One whose operands are
  `<shell>...` parses its arguments, joined, as a command line run in the same shell (a `cd` inside moves later commands).
- **04.107** A command with `stdin` reads there what it runs when it is given nothing to run. It is given something by
  the first of its options or operands that says so: a `<shell>`, `<command>` or `inline-program` option, or the first
  operand that is no `<value>`. A `stdin` option, or a `-` there, tells it to read its input, whatever follows
  (`bash -s arg`). `<value>` operands are passed over, options may follow them (`su bob -c 'x'`), a `-` is none of them
  (`su - bob`), and a `<first-operand>` option stands for the first (`runuser -u bob cmd`). The options are its
  subcommand's, when it has one. A command without a model is taken to read its program from stdin.
- **04.108** A line with a syntax error is split by a plain tokenizer and judged the same way; no input makes the
  guard fail.
- **04.109** `run: forge/<decider>` leaves the decision to a decider of the engine, for every command of the line, or
  only the simple commands that `of` tells (calls, each with a `command`).
- **04.110** A command is written as it is typed (Formats, "Commands") and holds when everything it gives holds at one
  command position: its name, its first words in order, its options wherever they stand, attached to their value or
  not, alone or among other letters. A command after a wrapper (a command that only runs the one after it: `sudo`,
  `env`) is looked for at any later command position, whatever stands between: `sudo pip install` holds for
  `sudo -u bob env A=1 /usr/bin/pip install x`. A regular expression over the whole line is not written: `word`
  and `word_or_stdin` look at one word that `command` does not name already, or the input. In them, as in every expression (03.61), `.` does not
  match a newline: one read over the lines of a script argument says `(?s)`.
- **04.134** Which options take a value is what the command model says (04.104), read as the guard reads every command:
  those of its subcommand after it, and the command's own, which may stand anywhere. An option a policy writes with a
  value (`--replicas=0`, `-c=re:…`) takes one too.
- **04.111** Each decider has its decision: `ephemeral-exec` and `package-add` ask, `package-manager` and
  `pre-turn-changes` deny; an entry under the other decision is refused at load.
- **04.112** `ephemeral-exec` finds a launcher that would fetch what it runs: one that `downloads: always`, one given a
  `<package>` option, a spec that is neither a name nor, where the operand is a `<program>`, a path, a module its
  `downloads` match, or a command installed nowhere from the command's directory up to the repository root:
  neither in its ecosystem's environment (a file of `bin` that can be run) nor as a package there
  (its `package_manifest`); a `create` runs the initializer its ecosystem's `create` names; a launcher in an unknown directory
  or a command name expanded at run time holding a launcher is found.
- **04.113** `package-add` finds an install naming a package (`does: install | add | sync | tool-install`); local
  paths, requirements files and editable installs name none, unless what is installed in place has an address
  (`pip install -e git+https://…`); `<package>` options do, a `no-op` option installs nothing.
  A `package-add` case without `of` also judges an edit (09.50) of a manifest, a file a dependency source
  names, at any depth of its unit (03.24): it finds the packages the file declares once edited that it does not
  declare now, and its detail names
  them (`it adds <names>`). An edit whose text afterwards cannot be told before it runs finds none; a shell command
  that edits a manifest is judged by what it runs, not by the file it writes.
- **04.114** `package-manager` finds packages put into the project around its package manager, the value of the fact an
  ecosystem's `manager` names (03): that of each ecosystem the policy's pack declares, or of every ecosystem where its pack declares none:
  where a command adds packages, every command of the fact's ecosystem but that manager's `add`, `sync` and `change`,
  and an environment made in the repository; where they are declared by hand (`declare`), an install naming a package.
  An install aimed elsewhere (an `elsewhere` option, an interpreter, environment or directory outside the repository) passes. The
  reason is what the manager `says` (03.75), with how it adds them.
- **04.115** `pre-turn-changes` finds a `git checkout`/`git restore` whose pathspecs reach a path
  with uncommitted changes at the turn's start (the turn snapshot, untracked paths aside), detail naming it; with no
  turn snapshot or unknowable paths it finds the command with no detail; otherwise it finds nothing.

#### Sandbox

- **04.116** An entry of `sandbox`, a setting's key and its value, is written under `sandbox.<key>` of the settings file of its level
  (chapter 10). Two entries setting one key merge when both values are lists; otherwise the entry of the deeper pack
  wins (the project layer deepest), and two from packs at the same depth setting different values are refused at load.
  No bundled pack sets `enabled`: whether Claude's commands run in Claude Code's sandbox is the person's choice
  (`/sandbox`); a bundled pack's entries say only what its stack needs to work inside one.

#### Repeated calls

- **04.118** `repeated: [{times, of}]` counts, per session and per agent (the main agent and each subagent apart), the
  calls each list `of` holds; a call counts once, in the first list that holds it. A policy has one `repeated`.
- **04.119** A counted call that brings its list's count to `times`, or the sum of all counts to `total`, is decided, and
  every count restarts at 0. No other call is.
- **04.120** A `reset_by` call restarts the counts, even while quiet; a counted call more than 1000 seconds after the
  previous one restarts them before counting: they are no longer in a row.
- **04.121** `times: 1` decides every call of the list (outside of its quiet time).
- **04.122** After deciding a call, the policy is quiet for 120 seconds: calls go through and nothing is counted, as the
  agent was told and may need the call.
- **04.123** The `tool` of a counted call is its name alone, with `*` wildcards. With `read`, `edit` or `write`, only a call
  that does that to a matching file, or may (09.43):
  a path a file tool or a server's tool names (04.97), a word of the matched command that is not a command name nor an
  option, an option's value (attached or not), or a file it is redirected from or to (one that is no simple command,
  `(…) > f`, too); braces are expanded (`a.{b,c}`), and a command's relative path is from each directory it may run in
  (04.101). A file named only when the line runs is not known: a glob's matches (`*.lock`), a loop's
  variable, what a command prints (`find … | xargs rm`). Files made only of roles holding no files here match
  nothing.
- **04.124** A call in no list decides nothing and changes no count.

#### Policy tests

- **04.125** Tests are required, except for a policy made only of `sandbox` entries.
- **04.126** A case is a call as the agent would make it. A text `Tool(<argument>)` calls that tool: for `Bash`
  the argument is a command line (`Bash(rm -rf build/x)`), judged as in 04.94; for a file tool (04.95) a path,
  judged as in 04.96; for any other tool its specifier, compared as written; an argument that is a JSON object is the
  tool's whole input (`Grep({"pattern": "x"})`). Any other text is a command. `{command, files}` runs the
  command from a directory holding `files`, each executable, its repository root;
  the files are what the case is about, never its configuration: a `forge.yaml` among them is not read, and the case
  runs with no `forge.yaml` and no personal file. `{calls: […]}` makes calls in order, each written as a case is; a time
  between two (`31s`) passes before the next. A call of a server's tool written with its
  input is read as in 04.97. `match` means the policy decides the case's call, the last of several.

## Formats

### `rules/<name>.yaml`

| Field | Type | Meaning |
|---|---|---|
| `description` | string, one line | required |
| `scope` | `{language?, files?, content?, key?, equals? \| matches?, outside_repository?, unformatted?}`, at least one | 04.5–04.10, 04.132 |
| `when` | Condition | chapter 03 |
| `severity` | `error` \| `advice` \| `advice-in-turn` | default `error` |
| `enforce` | list of enforcement entries | at least one |
| `fix` | fix | 04.78 |
| `hint` | string, one line | 04.18 |
| `review` | string, one line | 04.20 |
| `replaces` | list of rule or policy ids | 02.20 |
| `tools` | list of tool ids | the tools it is about without running them (a `grep` for a tool's config file): bounded by their span as the tools it runs (06.158). A rule about a tool names it. |
| `tests` | `{match, no_match, fails, deps}` | 04.82, 04.83 |

### `ast-grep`

| Field | Meaning |
|---|---|
| `ast-grep` | `{rule, constraints?, utils?, transform?, where?, typed_by?}`: ast-grep's objects; `where`, map metavariable → type test (below); `typed_by`, list of packages without versions (04.27) |
| `mode` | `no-increase`, `no-decrease` (04.24); left out, no match may be there |
| `fix` | text: what replaces a match (04.135) |
| `stand_in` | `true` (04.42) |

### `grep`, `installs`

| Field | Meaning |
|---|---|
| `grep` | one regex (03.61); with `table`, `{key}` and `{<field>}` |
| `installs` | in place of `grep`, with `records`: `any`, `unlocked` or `packages` (04.40) |
| `mode` | with `grep`: `no-increase`, `no-decrease` (04.24) |
| `records` | a data name: the record syntax (04.38) |
| `after` | with `records`: a regex, matched against the records before (04.39) |
| `table` | a data name: a map of rows (04.33) |
| `rows` | with `table`: map field → value, `null` an empty field (04.34) |
| `unless_key` | with `table`: a group of the pattern (04.36) |

A `where` test, keyed by the metavariable's name without `$` (`M` for `$M`):

| Test | Holds when the metavariable's… |
|---|---|
| `{type: <spec> \| [<spec>]}` | inferred type is one of the specs |
| `{declared: <spec> \| [<spec>]}` | symbol is declared as one of the specs |
| `{deprecated: true}` | symbol is deprecated |

A spec is `{package?, module?, name?}`: each a string or a list (any of them), an absent one matching any; a type the
service reports as unknown matches no spec.

### `tool`

| Field | Meaning |
|---|---|
| `tool` | tool id (chapter 06) |
| `codes` | list of codes, one at least; with `settings`, may be absent (04.43) |
| `settings` | map merged into Forge's tool configuration |
| `options` | `{<code>: <value>}`: options of codes of `codes` (04.127) |

### `check`

```yaml
enforce:
  - files: [.npmrc]
    check:
      - key: min-release-age
        must: {at_least: 3d}
        numbers_are: days
        missing: reported
        says: "{key} is {value}; set {key}={want} (days) or more"
```

| Field | Meaning |
|---|---|
| `check` | the items, at least one |
| the files of the entry | which are checked whole (04.50, 04.57) |
| `settings` | instead of them: `[<file> \| {files, key}]` with at least one table, `{first: [<file> \| {files, key}]}` or a tool id (04.50) |
| `missing_file` | `empty`: a file that exists only before or after the change is compared as one without settings; with a `never` |
| `new_file` | `{setup: <setup id>#<action id>}` (04.54) |
| `says` | the message of the items that have none (04.55) |

An item:

| Field | Taken by | Meaning |
|---|---|---|
| `key` | all | a key path, or a list of them |
| `never` \| `must` | | the test, one of them |
| `says` | all | the message |
| `when` | all | key test: `key`, + `equals`, `matches` (03.38), of the same file: asked only where it holds |
| `entries` | `add`, `remove`, `have_one_of` | how a text is cut: `words`, `lines` (a line's spaces do not count), `commas` (`--name=a,b` is `--name=a` and `--name=b`), a list of cuts made one after the other; or `matches`, the pieces that `only` finds. Left out: a text is one entry |
| `only` | `add`, `remove` | `re:<regex>`, or a list: only the entries one of them matches; `selected`: the codes a tool's config selected, or selects no longer (04.52) |
| `value_at` | every `never` | the key that holds the value where the setting is a map (`{level: error}`) |
| `levels` | `lower` | the levels, lowest first; each a value or a list of them, or `unset` |
| `missing` | every `must` but `be_set` | `reported` \| `allowed` (04.53) |
| `numbers_are` | `at_least` with a duration | what a number alone counts: `days`, `minutes`, `seconds`. Left out, a number is no duration; a text (`3d`) always is one |
| `listed_in` | `matches` | `{files, key, in?}` (04.128) |

| `never` | Finding for |
|---|---|
| `add` | an entry the base did not have |
| `remove` | an entry the base had |
| `change` | a value differing from the base's, or removed, or set |
| `add_or_change` | a value differing from the base's; removing it is fine |
| `lower` | a value on a lower level than the base's |
| `lower_or_remove` | a number smaller than the base's, or gone |
| `raise_or_remove_limit` | a number bigger than the base's, or gone; 0 or less is no limit |
| `turn_off_or_remove` | a value that was on (`true`, `1`, `yes`, `on`) and is no longer |
| `{become: <value>}` | a value that is this one, or one of a list, now and was not at the base |

A value of `become` is a text, a number, `true` or `false`, compared as text without case, or `"re:<regex>"`, a text
the expression matches. A setting that is not there has no value, so removing it never makes it become one.

| `must` | The value |
|---|---|
| `be_set` | is there |
| `{at_least: <duration>}` | is a duration of at least this one (a second or more); a value that is none fails |
| `{at_least: <version>}` | is a version requirement that allows nothing older. `npm@11.10.0`: the program's version; a value `<program>@<version>` that names another program is passed over, a build (`+sha512.…`) left out |
| `{have_one_of: <entry>}` | has this entry, or one of a list |
| `{matches: <regex>}` | is matched by the expression; each match of the key on its own |
| `{be_in_range_of: {files, key, in?}}` | is a version in the range at `key` in that file (04.128), or in each of a list's. A partial version names its line as a version manager reads it (`22` is any 22.x, `v` ignored), and is in a range that holds a release of the line |
| `{same_major_as: [<key path>]}` | is a version requirement whose lowest version has the same major as the one at each of these keys; `each_other`: the matches of the key have the same |

Where a key has several matches, `matches`, `{at_least: <version>}` and `each_other` read all of them, the other tests
the first.
A duration is `3d`, `72h`, `5m`, `90s`, `500ms`, `2w`, `7 days`, `36 hours`, or ISO 8601's `P1W`, `P3D`, `PT72H`.
The bundled release-cooldown rules accept no less than 3 days; their setups write 7.
A version requirement allows from its lowest version (`*` and `<5` from `0.0.0`); a partial version is its first release
(`22` is `22.0.0`), except in `be_in_range_of`. A program's is read in npm's syntax (03.25), any other in Python's
(`>=0.9.17,<1`, `==0.10.*`), then in npm's. A value that is neither is no version: with `at_least`, a finding when
`missing` is `reported` and no other match of the key is one.

Key path: dot-separated names, `*`, `**`, `"re:<regex>"`, `{a,b}`, each with any number of the filters `[k=v]`, `[k!=v]` and
`[k=*]`; `a|b` the first path present; `.` the whole value. `**` is the map it is on and every map below it, at any depth. A
filter keeps the maps where the key path `k` reaches the value `v`, or with `!=` those where it does not, for want of a value
too; filters alone, without a name, are on the value itself (`[state=gone].state`). A name is quoted (`tool."ruff.lint"`) when it is empty, has a space at either end, starts
with `re:`, or holds any of `. | * " [ ] { } , =` or `\`; inside the quotes `\"` is `"`, `\\` is `\` and `\:` is `:`
(`"re\:x"` is the name `re:x`). So is a name in a filter (`["a.b"=x]`). A `"re:<regex>"` keeps its own escapes as they are. Forge writes a key
path this way, so what it writes reads back as the same key. A name met on a list
reads each item's, and a number is the item at that index; `*` on a list is each item. Where one key is meant (the `key` of a table of `settings`, a path of a
setup's `set`, 05.110), a key path is names only. A TOML inline table is a table.

`says` placeholders: `{file}`, `{table}` (the place of the settings in the file, before a key: `tool.ruff.`, `[pytest] `),
`{key}`, and `{1}`… as many as the key has wildcards; and what the test says, any other being refused at load:

| Test | Placeholders |
|---|---|
| `add`, `remove` | `{entry}`, `{entry.<path>}`, `{before}`, `{after}` (`unset` on the side that lacks the entry) |
| every other `never` | `{before}`, `{after}` |
| `be_set`, `have_one_of` | |
| `at_least` | `{value}`; with a duration also `{want}` (the least number, as the setting writes it) and `{duration}` (in words) |
| `matches` | `{value}`; with `listed_in` also `{listed_at}`, the key path that lists the name, the first in the order of `key` |
| `be_in_range_of` | `{value}`, `{range}`, `{range_key}` |
| `same_major_as` | `{name}`, `{value}`, `{major}`, `{with}`, `{with_value}`, `{with_major}` |

### Files: `forbidden`, `needs`, `beside`

```yaml
enforce:
  - files: ["**/models.py"]
    needs: [{files: ["**/migrations/*.py"], change: created}]
    says: "{file} changed without its migration"
```

| Field | Value |
|---|---|
| the file set (04.57) | `files`, `content`, `key` with `equals` or `matches`, `not`, `change`, `ignore`, `attribute` (`name`, `name=value`, `!` before it), `size_over`, `executable: true`, `nearest: {files, content, key, equals, matches, not}` |
| `language`, `says`, `phase` (default `lint`), `base` (`change` \| `branch`) | |
| one of `forbidden` | `true` \| `{beside: {first: [path]}}` |
| `needs` | a list of file sets, or `{any: [file set, …]}` |
| `beside` | `first` or `every: [path]`, with `content`, `names: [step] \| {first: [[step], …]}`, `mention` (beside `names`), `git_ignored: true \| false` |

A path is a template of `{file}`, `{dir}` and `{stem}`, or `{replace: [pattern, text]}` of the file's name. What a message
can say is in 04.60.

### Actions

| Field | Meaning |
|---|---|
| `run` | `<tool>/<operation>`, or `forge/<name>`: an engine function or a `check` code entry (04.71) |
| `args` | with an operation: its arguments |
| `codes` | with an operation: the codes it takes (04.70), a list or `{data: <data>.<key>}`; of a `fix`: 04.68 |
| `only_new` | with an operation, but of a `fix`: `true`: the findings the base did not have (06.83) |
| `new_file` | with `only_new`: `advice`: one about a file the base did not have is advice |
| `with` | with `forge/<name>`: what the code is given |
| `shell` | instead of `run`: a shell command (04.73) |
| `findings` | with `shell`: how what it prints is read (04.74), as an operation's (chapter 06) |
| `in_each` | `file` \| `directory` \| a file or folder (04.75) |
| `timeout` | duration (`settings` above), `1s` to `10m`; absent: `5m` (chapter 08's run policy) |

### `run`, `shell` as an enforcement

| Field | Meaning |
|---|---|
| the action | its fields (Actions), beside the others: the whole action, required |
| the files of the entry | `files`, `language` and what they hold (04.4, 04.57) |
| `says` | the message of a finding without one |
| `phase` | default `lint` |
| `on_files` | action given the run's files; its `timeout`, left out, is the entry's |
| `files_via` | with `on_files`: `{data: <data name>}` (04.129) |
| `when_changed` | globs, `@role` (04.76) |

### `format`

| Field | Meaning |
|---|---|
| `format` | the tool (04.79) |
| the files of the entry, `says` | as above |
| `phase` | default `format` |

Shell placeholders: `{files}`, `{file}`, `{base}`, `{scratch}`, `{state_dir}`, `{role:<name>}`, `{fact:<name>}`,
`{setting.<key>}`, `{op:<tool>/<op>}` (04.73). Exit statuses: 0 pass, 1 findings, 77 skip (04.130).

`data/<name>.yaml` (read by `files_via: {data: <name>}`): `related: [{named: [glob], related: [template]}]`, rules in
order, `named` and `related` each non-empty; templates take `{file}`, `{dir}`, `{stem}`.

### `fix`

| Field | Meaning |
|---|---|
| the action | its fields (Actions), required |

### `tests`

| Field | Meaning |
|---|---|
| `fails` | rules: `[{head?, files, says}]`, cases where the rule's tool fails, and what its failure says (04.83, 06.73) |
| `match`, `no_match` | lists of cases. Rules: `{head?, files}` (a fixture: `files` at least one path → text or `{text, executable: true}`); where the rule's scope is one literal path only, a string (that file's text) (04.83). Policies: a call as a text, `{command, files}`, `{calls}` (04.126) |
| `deps` | list of package, each at one version: `npm:typescript 5.9.3` (04.83) |

### `policies/<name>.yaml`

| Field | Type | Meaning |
|---|---|---|
| `description` | string, one line | required; the reason the agent reads |
| `when` | Condition | |
| `review` | string, one line | 04.92 |
| `let` | `{<name>: <text>}` | 04.133 |
| `deny`, `ask` | a case, or a list | what is refused, what a person is asked about |
| `sandbox` | `{<key>: <value>}`, a key as `filesystem.denyRead` | 04.116 |
| `tests` | `{match, no_match}` | |
| `replaces` | list of rule or policy ids | 02.20 |

| Case | Decides |
|---|---|
| `<command>` | the command, as it is typed |
| a call's keys; `via: settings`; `says` | the call (04.94–04.97, 04.136); its reason (04.91) |
| `run: forge/<decider>`, `of` (calls) | what the decider finds (04.109–04.115) |
| `repeated: [{times, of}]`, `total`, `reset_by` | a call made too often (04.118–04.124) |

| Key of a call | Meaning |
|---|---|
| `command` with `word`, `word_or_stdin`, `without` | one of these commands runs (below) |
| `tool` | one of these tools is called (04.95) |
| `read`, `edit`, `write` | one of these files is read, changed, written whole (04.96, 04.97) |

#### Commands

A command is written as it is typed, with the shell's own signs:

| Written | Holds for |
|---|---|
| `git push` | the command `git` (`/usr/bin/git` too), its first word that is no option being `push`, whatever follows |
| `{fly,flyctl} {apps,volume} rm` | each of the choices, as the shell expands braces (64 words at most); `${HOME}` is no choice |
| `aws * rb`, `python*` | `*` alone: any word there (a command, when first); in a word: any text |
| `docker compose ** down` | `down` somewhere after `compose` |
| `git push {-f,--force}` | one of these options given, wherever it stands: `--force=x`, `-uf`, not `--force-with-lease` |
| `rm {-r,-R} -f` | an option of each group |
| `kubectl scale --replicas=0` | the option given with this value, attached or as the next word; an option of several letters after one dash (`-lock=false`) only attached |
| `kubectl delete re:^(ns\|pv)$`, `git -c=re:^core\.` | a word, or an option's value, matching a regular expression; it runs to the next space (`\s` for one) |
| `HUSKY=* git commit` | the variable set for the command, on it or earlier on the line; `NAME=0`: to that value; alone: set by any command |
| `curl \| {sh,bash}` | its output piped into one of these, when that runs what it reads (04.107); `\| *`: into anything |
| `* > re:\.lock$` | its output redirected into such a file; `\|` comes after it, and one word ends the command after each |

What a shell has no sign for is a key beside `command`:

| Key | Holds when |
|---|---|
| `word` | a word after the command, none of those `command` names, matches this regular expression, options and their values included |
| `word_or_stdin` | the same, or the text fed to the command (a heredoc, a here-string) matches |
| `without` | none of these options is given |

### Example

```yaml
# packs/code/policies/use-serena.yaml  →  policy code/use-serena
description: "Several searches and reads of code in a row: use Serena's code tools … You may make this call again if you still need it."
deny:
  repeated:
    - times: 3
      of: [{tool: Grep}, '{rg,ag}', git grep]
    - times: 3
      of:
        - {tool: Read, read: '@serena-code'}
        - {command: '{cat,head,tail}', read: '@serena-code'}
  total: 4
  reset_by: {tool: mcp__serena__*}

# packs/python/uv/rules/lock-sync.yaml  →  rule python/uv/lock-sync
description: uv.lock matches pyproject.toml; a stale lock is updated with uv lock.
scope: {files: ["**/pyproject.toml", uv.lock]}
enforce:
  - run: forge/lock-sync
    with: {tool: uv}
    phase: codegen
    when_changed: ["**/pyproject.toml"]  # of the workspace's members, which are units of their own
tests:
  match:
    - head: {pyproject.toml: "[project]\nname = \"x\"\nversion = \"0\"\n", uv.lock: "<a lock of that project>"}
      files: {pyproject.toml: "[project]\nname = \"x\"\nversion = \"0\"\ndependencies = [\"attrs==25.3.0\"]\n"}
```
