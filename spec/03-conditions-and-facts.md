# 03. Conditions and project facts

## Definitions

- **Condition**: the one `when:` expression, a tree of `all`, `any` and `not` over atoms.
- **Atom**: a leaf of a condition that tests one thing about a unit, the plan or the machine.
- **Site**: a place a condition is written (pack `when`, rule `when`, …), which fixes its evaluation time and the atoms it may use.
- **Evaluation time**: when a condition is judged: **plan time** (while planning: `forge apply`, `forge status`, the session plan) or **run time** (each time a run, chapter 08, judges a change).
- **Plan atom**: an atom judged from the repository's tracked and untracked files and the plan.
- **Run atom**: an atom that reads the machine (environment variables, files git ignores); judged only at run time.
- **Truth**: a condition's result: `true`, `false`, or `unknown` (it depends on a run atom and is judged at plan time).
- **Reason tree**: the record of an evaluation: each node's truth and, for each atom, the unit and what was observed.
- **Project facts**: what Forge reads from the repository, and marked as such, from the machine, to decide what applies where.
- **Repository files**: the files git lists as tracked, plus untracked files git does not ignore.
- **Unit**: the root of the repository or one workspace package; conditions and facts are judged per unit.
- **Root unit**: the unit of the repository's root; its own files are the repository files outside every other unit.
- **Workspace package**: a directory below the root that a workspace declaration names, or a project of its own beside others (behaviour 03.19).
- **Project root** (of a unit): the unit whose workspace declaration names it, or the unit itself.
- **Ecosystem**: a package world (`pypi`, `npm`) with its naming, manifests, locks and environment, declared in an `ecosystem.yaml`.
- **Dependency**: a package a unit's manifest declares, with the version resolved from a lock, else the lowest the declaration allows.
- **Dependency source**: an `ecosystem.yaml` entry saying which manifest keys declare dependencies.
- **Fact**: a named value per unit (`python.pm = uv`), declared in an `ecosystem.yaml` with its value when no signal holds.
- **Signal**: a ranked way to set a fact to a value when its condition holds.
- **Repo fact**: a fact none of whose signals uses a run atom or names a machine fact.
- **Machine fact**: a fact one of whose signals uses a run atom or names a machine fact; its value is this machine's.
- **Language**: a named set of source files with a grammar, declared in an `ecosystem.yaml` (`python`, `typescript`).
- **File role**: a named set of repository files (`python-tests`), defined by a role file and changed by tool configs and `forge.yaml`.
- **Effective patterns**: a role's patterns after its tool-config parts, its part roles and `forge.yaml` are applied.
- **Umbrella role**: a role other roles declare themselves part of with `part_of`.
- **Role marker**: a field of a role file (`prose: true`, `excluded: true`, …) that the engine reads; the engine never reads a role's name (03.51).
- **Hidden directory**: a directory whose name starts with `.`.
- **Vendored directory**: a directory a path inside which matches the effective patterns of a role marked `vendored`.
- **Engine data**: the data names (chapter 02) the engine itself reads: `config-formats`, `hook-managers` and
  `test-blocks`; packs give their entries, the engine names no entry.

## Behaviours

### Conditions

- **03.1** A condition is a mapping of atoms, or `all: [condition]`, `any: [condition]`, `not: condition`; a mapping with several keys holds when each holds.
- **03.2** An absent `when` holds.
- **03.3** A condition is evaluated in one unit at a time; an item whose site is judged per unit applies in the units where its condition holds, and holding in the root unit means every unit, except for a condition naming a `unit` atom (it says what kind of unit it holds in) or a `facts` atom (a fact has its own value in each unit; `in` says where else it is looked for, 03.37): it applies in exactly the units where it holds.
- **03.4** Truth combines as Kleene logic: `all` is false if a child is false, else unknown if a child is unknown; `any` is true if a child is true, else unknown if a child is unknown; `not` swaps true and false and keeps unknown.
- **03.5** A run atom judged at plan time is `unknown` and reads nothing from the machine.
- **03.6** A condition at a plan-time site containing a run atom, or a fact atom naming a machine fact, is rejected at load with the site and the atom named.
- **03.7** An atom a site does not allow is rejected at load with the site named.
- **03.8** A fact atom naming a value the fact cannot take (neither its value in `facts` nor a signal's value) is rejected;
  so is a manager (`managers`) that is no value of its ecosystem's manager fact.
- **03.9** A rule's `when` judged at plan time to `false` in a unit makes the rule inactive there; `unknown` keeps it active there with its run atoms left to judge.
- **03.10** A run evaluates a rule's remaining run atoms; a `false` result skips the rule for that run (04.12).
- **03.11** `forge status` shows, for each inactive pack and each inactive item, the failing branch of its reason tree in one line (`needs next >=15 (services/web has 14.2)`).
- **03.12** `forge explain <id>` prints the whole reason tree of the pack's or item's condition, per unit, each atom with what it observed.
- **03.13** A deferred condition is shown as `judged when it runs: <atoms>`.

### Repository files

- **03.14** Repository files are read once per command from git: tracked files and untracked files that are not ignored.
  A condition's `key`, a role's source and a workspace declaration read repository files only; a dependency source's
  file named without wildcards is read from disk, listed or not. A lock git ignores is not read, nor is one missing
  where git would ignore it: two people's could differ, and the shared files with them. No rule judges it (04.72).
- **03.15** A glob wildcard (`*`, `**`, `?`, `[…]`, `{a,b}`) never matches into a hidden directory, a vendored directory, or a hidden file name.
- **03.16** A glob reaches a hidden or vendored path only by naming its segment literally (`.github/workflows/*.yml` reaches `.github/`; `**/compose*.yaml` does not reach `.forge/rules/compose.yaml`).
- **03.17** `build/`, `dist/` and `env/` are reachable by wildcards unless a role marked `vendored` matches them.
- **03.18** These glob rules hold at every site that matches repository files: atoms, roles, scopes, file sets
  (04.57), setups and runs (`when_changed`).

### Units

- **03.19** The units are the root and every workspace package: directories named by a workspace declaration of a project root (`workspaces.members`), and, under a root that declares none, each directory holding a manifest an ecosystem lists in `workspaces.units`: a file, whose name can be a glob (`*.cabal`), or a folder (`cue.mod/`); any other text is refused at load. A declaration lists its members at a `key`, or on the `lines` of a text, whose group `path` is a member's directory or a glob; `.` is the root itself, and a list.
- **03.20** Under a project root that declares a workspace, a directory it does not name is not a unit.
- **03.76** A project of a manifest (`Cargo.toml`) is a directory holding one, unless it is a member of the workspace
  that such a project above it declares (`workspaces.members` of the pack listing the manifest, or of a pack under it). A directory the
  workspace excludes or does not name is a project of its own, though it is no unit (03.20). 03.21 holds for projects too.
- **03.21** A directory under a `workspaces.skip` name, a hidden or vendored directory, or one whose path has characters outside `[A-Za-z0-9._@+/-]` is not a unit.
- **03.22** Each unit is judged on its own files, dependencies and facts; versions are never merged across units.
- **03.23** A unit's dependency versions are resolved from the locks of its project root.

### Dependencies

- **03.24** A unit's dependencies are read from its dependency sources in rank order; within a file the last declaration of a name whose version is read wins, else the last; across sources the first, so a source whose declarations win over another's has the lower rank. A declaration has the version its own text gives, or the one of the entry it refers to (03.77): what its project root declares of the same package never stands for a version that is not there or cannot be read (03.26).
- **03.25** A version is resolved from the project root's locks (those git does not ignore, 03.14) in their order (03.55), the first lock holding the package winning; of several versions it holds, the first the declaration allows, else the first. Without one, a dependency is the range its declaration allows, in every ecosystem and for the language too (`requires-python`, Python classifiers from the lowest to the highest named): a `dep` condition's version range holds only where every version the declaration allows is in it (`mypy>=1.10` is not in `<2.0.0`; `mypy>=1.10,<2` is), and an exact declaration is its version. A dependency declared under an alias (`"left": "npm:other@^6.0.2"`) has the range written after the package it names, and the version the lock or the installed copy gives of that package. Where a version is shown, it is the lock's, the exact one, or the declared range. What an ecosystem writes is read as 03.78 says. A version, a manifest's or a lock's, may have a leading `v`; its pre-release is kept, and its build is not compared (`1.2.3+build` is `1.2.3`). A Python manifest's or lock's version is read as PEP 440 writes it: its first three release numbers, a pre-release `aN`, `bN`, `rcN` (and the spellings PEP 440 normalises to them) as `alpha.N`, `beta.N`, `rc.N`, a development release `.devN` as `0.dev.N` (which semver orders below `alpha`, as PEP 440 does), a post-release or local version as its release (`2.0.0rc1` is `2.0.0-rc.1`, `0.6.0.post1` is `0.6.0`); a version with an epoch cannot be read. Versions order as semver orders them: a pre-release sorts below its release (`2.0.0-rc.1` is not in `>=2.0.0`, and is in `>=1.9`). A declaration's lowest version is its specifier's (`*` and `<5` allow `0.0.0`).
- **03.26** A version that cannot be read (`workspace:*`, a URL), declared or locked, satisfies every range; where it
  is shown it is `an unreadable version`.
- **03.27** Package names are compared as the ecosystem's `names` code (03.54) normalises them, else as they are written.
- **03.28** A manifest that makes a directory a package (`workspaces.units`) and that a dependency source reads is an
  error for every command that plans when it does not parse at the root unit: without it Forge would judge another
  project than the one there is.
- **03.72** Any other manifest that does not parse, a file a condition, a role's source or a workspace
  declaration reads by its keys that does not and a lock that does not parse declare nothing, and each file gives one `config` note, `<file>: <error>`, which `forge status` shows.

### Facts

- **03.30** A fact's value in a unit is the value of its first signal, by rank, whose `when` holds there, else the value `facts` gives it.
- **03.31** A signal's `when` may name other facts; a cycle between facts is rejected.
- **03.32** A machine fact is `unknown` at plan time and computed at run time on this machine.
- **03.33** A repo fact has the same value at plan time and at run time on the same files.
- **03.34** `forge status` and `forge explain` mark a machine fact's value `(this machine)`.
- **03.35** Signals and dependency sources of all `ecosystem.yaml`s are ordered by `rank`. Ranks are unique per fact for
  signals and per ecosystem for dependency sources: two such entries with one rank are rejected, except a project
  pack's entry, which replaces the bundled entry of its rank.

### Where a condition looks

- **03.37** `in` says where a condition's `files`, `dep`, `installed` and `facts` are looked for, in order: `unit` (the unit,
  the default), `project` (its project root), `workspace` (every member of its project root's workspace) and `repository` (the root unit). A fact looked for in the repository is
  the root unit's value: whether the repository publishes what it holds is said once, for every unit.
- **03.38** `content`, `key` and `on_disk` stand beside `files`, `equals` and `matches` beside `key`, `in` beside
  exactly one of `files`, `dep`, `installed` and `facts`. One written without what it speaks of is refused at load, and
  so is a condition's `files` entry starting with `/`: `in: repository` says it. `content` and `key` are what a *file test*
  asks of one file: its text holds the expression, and a value it has at one of the keys passes. Both beside each
  other are asked of the same file. `matches` reads the text of the value, or of an entry of its list, or a key of its
  table; a number and a boolean have one (`version: 2` is `2`, `on: true` is `true`; a number is read as YAML reads
  it, so `1.10` is `1.1`: a file that means the text quotes it), `null` has none. `equals` compares the value itself: `2` is not `"2"`. A role's `nearest` writes the same test (03.44).
- **03.73** A package is written in one notation, `<ecosystem>:<name> <versions>` (chapter 02 Formats): each package of
  a `dep` has its own versions. A dependency source's name stands for the ecosystem where only what that source
  declares counts, at its declared version. One that does not parse, or names no loaded ecosystem or source, is refused.
- **03.74** `installed` asks this machine, not the project's files: a package is installed where the unit's environment
  has it (03.70), at the version it is installed at, whatever a manifest or a lock says. Where the ecosystem's code
  says what an environment holds (`modules`, 03.54), it alone answers, by the package's normalised name (03.27);
  without such code, the environment's `package_manifest` does: the files that list what is installed, read as a lock is,
  each version through `ranges` (03.78), or the manifest in the package's folder (06.15). Not installed, or at a
  version that cannot be read, it does not hold.
- **03.75** `managers` says how packages are put into a project, by the value of its ecosystem's manager fact (03.8), which
  is the name of its command. The command file of that name (chapter 06) says which of its subcommands adds packages, what
  option of it takes a requirements file and which installs the project: the first that does (`does: add`, `does: sync`),
  by the first of its names. A manager whose name no command file has says none. A
  project pack's entry replaces the bundled one of its name whole, its locks and its environment with it; two of one
  origin are refused. `declare` is refused where the command adds packages: they are declared by hand only where no
  command adds them.
- **03.77** `read` says where a file writes its packages, in a dependency source and in a manager's lock alike; each of
  its entries is read in turn. `key` gives the values that are packages, one each (chapter 04 Formats, "Key path");
  without `key` the file is read as a text, whatever its name. `fields` says where a value holds the package's `name` and
  `version`, by default its own keys of these names: a path or a list of paths, the first that gives a text or a number
  being read; `.` is the value itself and `{key}` the key it was found under, as in 06.76, `{path}` the path of the file and
  `{stem}` its name without its extension. `lines` are the forms of a line that
  names a package by its groups `name` and `version`, read in the file's text or in each value of `key` that is a text (another
  value names none): of each line, every match of the first form that matches; a form with a `\n` reads the line after
  too. `within` keeps only the lines of some parts (Formats, "Step"). `package` is the name where no one field holds it: a
  text, which can be made of other fields and groups (`{group}:{artifact}`). A match without a name is no package. A value of `fields` that is a list says one package several ways (Poetry's, by Python): its first
  item is read. An entry that is named nowhere is no package; one without a version, in a manifest, cannot be read (03.26), and
  in a lock resolves nothing. `toolchain` marks what names the language or the package manager: no registry has it and
  no lock holds it, so the rules on new dependencies and on stale locks (04.72) leave it out. Where these words cannot say
  a format clearly, `read_by` names the pack's code reading each value of `key` (pnpm's lock, `key: .`), and nothing
  else of `key` stands beside it.
  `refers` is for a package that leaves what it says to an entry elsewhere (Cargo's `foo.workspace = true`, `"react":
  "catalog:"`, `version.ref`): where the value has `by` (itself when left out), and `matches`, if given, matches that text,
  the entry stands in place of what holds `by`, and is read by the same `fields`: its name, its version. Of a line, `by` is
  one of its groups, and what the entry says is added to the line's. The entry is at `key`, or is the match of `lines`, in the
  project root's `files`, or in the same file without `files`; `{key}` there is the key the package was found under,
  as written, and `{<group>}` a named group of `matches` or of the line. The first reference that leads to an entry counts;
  with none, the package has the name written here and no version. A text judged alone (what an edit adds, 04.111) is not followed to the root.
  Refused at load: a `read` that is an empty list, `{key}` where a path of `key` has no wildcard, a field or a group that
  nothing of a package is made of.
- **03.78** An ecosystem writes versions and ranges its own way. `ranges` are steps (chapter 04 Formats, "Step"; `capture`, which gives several
  texts, is refused) that make one, a manifest's or a lock's, a range of npm's, which chapter 06 reads (Versions and ranges): an alias's `npm:other@^6.0.2` becomes
  `^6.0.2`. What is no such range once they are done cannot be read (03.26): a range Forge does not understand is
  never read as another. Steps cannot say every notation (PEP 440's `~=` and pre-releases): the ecosystem's `versions` code
  (03.54) reads it then, in manifests and in locks, and `ranges` is refused beside it.

### Languages

- **03.39** A file is of every language whose `files` globs match its name; a wildcard matches a hidden name too
  (`*.yml` takes `.gitlab-ci.yml`). Where one of its languages serves (its `test-blocks`, 03.63), the most specific
  that has it is taken: the one whose `parses` lists the file's extension, then the one with fewer `files` globs, then
  by name (`a.tsx` is `tsx` before `typescript`).
- **03.40** A file is parsed with the grammar of the language whose `parses` lists its extension. The first of `parses` is
  the language's usual extension: the one of a file Forge writes for a rule's test case that names none.
- **03.41** A language's `grammar` names a grammar the running Forge is built with; another is rejected.
- **03.42** A language names at most one tool serving its types (chapter 06).

### File roles

- **03.43** A role's effective patterns are, in order: its config parts that count (each in order), else its `files`; then each role that is `part_of` it, by name; then `forge.yaml`'s `roles.<role>.add` (07.34); `roles.<role>.set` replaces them all.
- **03.62** A role's own globs (`files`) are relative to the unit holding the file: a repository file is of the role when the glob matches its path within the deepest unit holding it. Patterns read from a tool's configuration and `forge.yaml`'s `roles` are repository paths. Vendored directories are found before units (03.19), so the roles marked `vendored` are matched from the repository root.
- **03.44** `part_of` is the only way roles compose: a role's patterns never name another role; a pattern starting with `@` is rejected.
- **03.45** A `part_of` naming an unknown role, or a cycle through `part_of`, is rejected.
- **03.46** A role's tool config is read as data, by its keys in the format of its name (03.59), or as its text through steps: a code config gives only what its text gives. Of the sources a part names under `first`, the first one with a file that holds what is asked is read, and no other. A source of several files reads each on its own: one that lacks a value gives none of the part's patterns, and the others give theirs.
- **03.79** A part counts when each value its patterns name was read, or has a `default`. A part's `nearest` counts when a manifest passes its test: the directory of each that does, down to the next manifest of the name, whether that one passes or not. A manifest below that passes selects its own directory in turn.
- **03.47** An item a value's steps or its `path` refuse (a path that is absolute, leaves the repository or is a package resource) is left out, or makes its part not count when the value says `invalid: fail`. Forge says which file wrote it and why, under the role and the roles it is part of, where a pattern names the value.
- **03.48** Roles are computed once per command from the packs, the project layer, the tool configs and `forge.yaml`; every site uses the same effective patterns, and reads each file's roles from one index.
- **03.64** A file's roles depend only on its path, the roles' effective patterns, the units and the vendored directories. The index is kept between commands under those inputs: while they are unchanged a command matches only the files listed since, drops the deleted ones, and answers exactly as matching every file would.
- **03.65** What Forge observed of a repository file (its text's hash, and the first line at which each expression a condition looks for is found) is kept between commands under the file's identity: its size, modification and change times, inode and mode. A file whose identity changed is read again, and its answers stand when its bytes did not change; a file modified within two seconds of when the memory was written is checked by its bytes. Every answer is the one reading the file now would give.
- **03.49** A role is defined whether its pack is active or not; an item may name any loaded role.
- **03.50** `forge status` lists each role an active item names, with each pattern's source (`default`, the config file, `forge.yaml`) and `matches no file here` for a role with no file.
- **03.51** The engine names no role; it reads only these role markers, listed in the `marks` of any number of role files: `vendored` (vendored directories, 03.15), `excluded` (never part of a change, 08.5), `tests` (test files: the engine function `test-edits`, 04.72), `prose` (not read by `grep`, 04.32), `tool_cache` (left out of a base tree copy, 08.44), `type_environment` (a change restarts the type service, 06.128), `packaging` (a change rebuilds the session plan, 09.20) and `locks` (every manager's `locks`, 03.55, are files of the role too, at any depth, beside those it lists). A mark outside this closed list is rejected.
- **03.52** Files under a `.forge/`, `.git/` or `.claude/` directory, at any depth, are never project sources and are
  not roles.

### Environments

- **03.66** A unit's environment of an ecosystem is found once per run, by the `environment` of its manager (the
  `managers` entry named by the ecosystem's manager fact in the unit) where its `when` holds in the unit or a unit
  above it. The ways of its `find` are tried in order; the first that finds a path gives the environment, and none
  does when none finds one. `default` is the ecosystem's own lookup (`ecosystems.<id>.environment.find`), one
  more way of a manager; in an ecosystem's own `find` it is rejected. The own lookup is also what a manager
  without a `find`, a `when` that does not hold and a unit without a manager get.
- **03.67** `$NAME` finds the directory that variable names, in the environment Forge read at startup; a relative
  value is taken against the unit's directory, then each unit's above it, the first existing one. `dir` finds that
  directory in the unit, else in the nearest unit above it, or with `~/` in the home directory; one with `*`, `?`, `[` or `{` is a pattern of folder names
  (hidden ones too), each match tried in name order. `path_in` finds the path written on the first line of that file
  of the unit or a unit above it (relative to the file's directory). `run` runs the words of a command in the unit's directory
  and finds the path it prints; a failure, an empty output, several lines (they do not say which is the environment),
  a missing program or a path that does not exist finds nothing. Whatever way finds a path, a manager's own included,
  it is an environment only where its root (03.69) holds what the ecosystem's `holds` says one does: one of these
  files or folders, or for a pattern an entry it matches (a hidden one only where the pattern writes its `.`);
  otherwise the next path is tried. A global Python holds neither `pyvenv.cfg` nor `conda-meta`, so it is never a
  project's environment. Where the ecosystem's code says what an environment holds (`modules`, 03.54), a path its own
  lookup gives is taken only where the unit's project, or a package the unit declares, is installed in it (in the
  package directories the probe gives: a distribution installed from the unit's directory or one above it, or one of
  the unit's declared dependencies); otherwise the next path is tried. What a manager's own ways find needs no package
  installed in it.
- **03.68** What a `run` answers is kept across runs in `<state>/facts/` until something it is `kept_by` changes: a file
  (`poetry.toml`: of the unit and of each unit above it), a file of the machine (starting with `~`, `/` or
  `{config_dir}`, its per-user configuration directory), the files a glob matches, a variable (`$VIRTUAL_ENV`) or every variable starting with a
  prefix (`$POETRY_*`): the same words as a tool's `values` (06.151). An operation of a tool is refused here: an environment
  is found before any tool is. Forge never runs a manager's install, sync or lock command to find an environment, nor asks a
  question the manager answers by making one (`pdm info --python`): looking for an environment leaves the project as
  it was.
- **03.69** The ecosystem's `probe` code (03.54) turns the path found into the environment's root and its values (the
  python pack's: the interpreter, its package directories and its `major.minor` version, asked of the interpreter
  itself and kept by the interpreter's identity, as 06.12); without a probe, or where it answers nothing, a directory
  found is the root, with no values, and a file found is no environment: the next path is tried. The environment's
  tools are in `<root>/<bin>`, where the ecosystem has a `bin`; a manager's `launch` (with `{program}`) runs the unit's project tools instead (06.18).
- **03.70** An environment found is the one every reader of the project's environment uses in that run: tool
  resolution (06.17), the type service's settings (06.121), installed versions (08.45), base copies (08.44), tool
  templates (`{environment.<value>}`, 06.150) and `values` (06.151). `forge status` names, per unit and ecosystem,
  where it is and the way that found it, or `no environment found`.
- **03.71** An ecosystem's `environment` with `activate: {<file>: $NAME}` can be activated in the agent's shell (09.114): an
  environment found whose root holds the file (`pyvenv.cfg`), with its `bin` directory. Activating it puts
  `<root>/<bin>` first on `PATH` and sets the variable (`$VIRTUAL_ENV`) to its root. Any other environment found (a conda
  prefix) is never activated.

### `ecosystem.yaml`

- **03.53** An ecosystem id is declared once; a reference to an undeclared ecosystem is rejected.
- **03.54** An ecosystem's `code` names its own code, one name for every kind it has: `names`, `versions`, `modules`,
  `probe` and `prepare` (chapter 02 code kinds). It and a `form` resolve to code entries of the
  declaring pack or a pack it composes; a project pack's ecosystem (which declares no code, 02.42) may name any bundled
  code entry of the right kind, whether or not the project pack composes the pack that declares it (02.44). A `code`
  no entry of these kinds has is rejected.
- **03.55** A `read_by`, in a dependency source's `read` or a lock's, is a `form` code entry, which resolves like every
  code reference (02.44). A manager's `locks` derive from its `manifest`, and are rejected
  without it; one that says an `ecosystem` holds packages of that one, not of its manager's. The locks of an ecosystem are
  read manager by manager, in the order the signals of its manager fact give
  the managers (the ones no signal gives last, by name), and within a manager in the order they are written, those a glob
  matches by name; so are
  they looked in for a manifest's lock (`lock-updated`, 04.72).

### Data the engine reads

- **03.56** The engine reads three data names, the engine data: `config-formats`, `hook-managers` and `test-blocks`
  (Formats); any pack may give their keys, each key once (02.37), and `.forge/data/` overrides a key (02.31). The
  engine reads no other data name of its own accord; every other data name is read only by the item that names it.
- **03.57** A manager's `made_by`, on one of its `locks`, is the command that creates and updates that lock, the one it
  writes where a project has none; `exec` is how it runs a package's command. Both are said to the agent: by the engine
  functions `lock-sync` and `lock-updated` (04.72), and by a text as `{managers[<fact>].<key>}` (04.64).
- **03.58** A language's `comments` are the prefixes that start a line that is only a comment; a file takes those of
  its first language (03.39) that has some. `ignore: [comments]` (04.57) and `names` (04.63) leave
  those lines out; a file of no such language has no comment lines.
- **03.59** `config-formats` maps a file name, `*` in it standing for any text, to its format (TOML, JSON, JSONC, YAML, dotted
  YAML, INI, `key=value` lines, Java's properties, XML, text). XML is read, never written, as a tree: an attribute is `@name`, an
  element's own text `#text`, and the elements of one name in another are always a list, whatever their number; the root is under
  its name, names are without their prefix (`Project.ItemGroup.*.PackageReference.*.@Include`). A file whose settings a rule checks
  or reads (04.50), a file a condition or a `nearest` reads by its keys, a dependency source's `files`, a workspace declaration's `files`, a file whose
  keys a role reads (Formats, Source) and an environment's `package_manifest` take their file name's format, else that of
  the longest pattern it matches, else they are refused at load. The files of one dependency source have one format; a source whose
  `read` names no key reads their whole text, whatever they are named, and one that reads both a key and the whole
  text is rejected.
- **03.60** `hook-managers` holds, per hook manager, its `rank`, how it is found (`files`), the form of Forge's
  block in its file and what makes it not read one (`not`); apply's commit check uses the first manager found by rank (10.40).
- **03.63** `test-blocks` holds, per language (its key is a language of chapter 03's `languages`), the ast-grep rules
  that find a test file's blocks: `test` (a test), `group` (what groups tests) and
  `support` (code tests rely on), each block named by what `$NAME` captures; the engine function
  `test-edits` (04.72) reads it, and a language without an entry has no test blocks.

### Regular expressions

- **03.61** Every regular expression a pack or `forge.yaml` writes (atoms, signals, grep patterns, ast-grep `regex`,
  key paths, findings, command matchers) is in the Rust `regex` syntax, with look-around and backreferences
  (`fancy-regex`). POSIX bracket classes are not written: `\s` for `[[:space:]]`, `[A-Za-z0-9]` for `[[:alnum:]]`;
  inside a class, `[` and a leading `]` are escaped. A shell enforcement's own `grep`/`sed` text is the shell's, not
  Forge's. An expression is read on the whole of a text: `^` and `$` are the
  ends of a line, whether it ends in `\n` or `\r\n`, and `.` does not match a newline unless the expression says
  `(?s)`; `\s` and a negated class (`[^#]`) do. A match that passes the engine's backtracking limit counts as no match.

## Formats

### Condition

Combinators: `all: [Condition]`, `any: [Condition]`, `not: Condition`. A mapping with several keys is their `all`.

| Atom | Value | Time | Holds in a unit when |
|---|---|---|---|
| `files` | list of glob and `@role` | plan | A file of the unit matches the list, `!` taking out: `["**/*.py", "!@non-sources"]`; a glob ending in `/` matches a directory holding a file. |
| + `content` | regex, `{data: <data>.<key>}` or `{first_lines: n, matches: regex}` | plan | … and the text of a matching file of at most 1 MiB holds the expression, written here, held by the data entry, or looked for in the first n lines. |
| + `on_disk` | `true` | run | … on this machine, whether git ignores the file or not; `files` are then paths without wildcards. |
| + `key` | key path, or a list | plan | … and a matching file parses, as `config-formats` says of its name (03.59), and holds a value at one of the key paths (chapter 04 Formats; `.`: the file parses). |
| + `equals`, `matches` | value, regex | plan | … one of those values equals `equals` (a number by its value, whichever format writes it: `1.0` is `1`; `null` is a value), and its text, an item of its list or a key of its table matches `matches`. |
| `dep` | package (chapter 02), or a list | plan | One of the packages is a dependency of the unit, in its own range; `*`: any package. After a dependency source's name: one that source declares, at its declared version. |
| `facts` | map fact → value \| [value] | the facts' | Each fact has one of its values in the unit. |
| `packs` | pack ids | plan | One of the packs is active in the unit. |
| `rules` | rule ids | plan | One of the rules is active in the unit and decided `project` or undecided (05.68); allowed only at the sites Sites names. |
| `configured` | tool ids | plan | The project configures one of the tools for the unit: a config location of it (06.56) is found in the unit's directory or one above it; Forge's own layer does not count. |
| `env` | map variable → regex | run | Each variable is set, not empty, and its value matches (`.`: any value). |
| `unit` | `root` \| `project` \| `member`, or a list | plan | The unit is one of these: the root unit, a workspace package that is its own project root, a workspace package a project root's declaration names. |
| `environment` | ecosystem id | run | The unit's environment of that ecosystem is found on this machine (03.66). Not allowed in the `when` of a signal or of a manager's `environment`. |
| `installed` | package of an ecosystem (chapter 02), or a list | run | One of the packages is installed in the unit's environment on this machine, in its own range (03.74). Not allowed where `environment` is not. |
| + `in` | `unit` \| `project` \| `workspace` \| `repository`, or a list | | Beside `files`, `dep`, `installed` or `facts`: the places looked in, in order (03.37); default `unit`. |

A list of one may be written without its brackets.

### Sites

| Site | Time | Atoms not allowed |
|---|---|---|
| `pack.yaml` `when` | plan | run atoms |
| norm `when` | plan | run atoms |
| capability `when` | plan | run atoms |
| catalogue `when` | plan | run atoms |
| policy `when` | plan | run atoms |
| setup `when` | run (apply, 05.67) | — |
| setup action `when` (05) | run (apply, 05.67) | — |
| audit `also_when` (06.105) | plan | run atoms |
| rule `when` | run | — |
| enforcement `when` (04.76) | run | — |
| substitute `when` (06.26) | run | — |
| MCP language `when` (06.141) | run | — |
| signal `when` | run | `packs`, `configured` |
| a manager's `environment.when` (03.66) | run | `packs`, `configured` |

`rules` is allowed only at the norm, setup and setup action sites. No other condition site exists.

### `ecosystem.yaml`

| Field | Type | Required | Meaning |
|---|---|---|---|
| `ecosystems` | map id → Ecosystem | no | The ecosystems this pack declares. |
| `managers` | map manager → Manager | no | The package managers, each by the value of its ecosystem's manager fact that names it (03.75). |
| `facts` | map name → string | no | Facts this pack declares, each with its value when no signal holds. |
| `signals` | map fact → list of Signal | no | Ways to set facts (any pack's facts). |
| `dependencies` | list of Dependency source | no | Manifest keys that declare dependencies. |
| `workspaces` | Workspaces | no | How units are found. |
| `languages` | map name → Language | no | Languages this pack declares. |

Ecosystem:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `code` | code name | no | The ecosystem's own code, of every kind it has (03.54): `names` (how package names compare), `versions` (what a version or a range allows, 03.78), `modules` (what an environment's package directories hold, 03.67), `probe` (what an environment says of itself, 03.69) and `prepare` (readies an environment linked into a copy of the project, 08.44). |
| `ranges` | list of Step | no | What makes a version or a range one of npm's (03.78); absent: it is one. |
| `manager` | fact name | no | The fact naming a unit's package manager of this ecosystem. |
| `environment` | Environment | no | The project's installed environment (chapter 06). |
| `test_manifest` | `{file, start, add}` | no | How a rule test's project declares a package of `tests.deps` (04.83): the manifest `file`, its text `start` where the case writes none, and `add`, a line at its end or keys to set, a list of one item adding it to a list there; `{name}` and `{version}` are the package's, in keys and values. |
| `test_install` | `<tool>/<operation>` | no | The operation that installs a rule test's project into `environment.folder` (04.83), of a tool Forge pins; it needs that folder. |
| `create` | map form → package | no | The package a project initializer is, by the form of the name given: `{name}`, `@{scope}` and `@{scope}/{name}`, all three (`npm create vite` runs `create-vite`: 04.112). |
| `import_names` | map distribution → [module] | no | The modules of a distribution whose module is not its name (08.45). |

Environment:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `find` | list of Way | no | The ecosystem's own lookup (03.66). |
| `holds` | list of path | no | What makes a folder an environment: it holds one of them (03.67); absent: any folder is one. |
| `folder` | directory name | no | The folder installing a project's packages fills, in the project (`.venv`, `node_modules`): where a unit's packages are looked for in the directories above it too (a hoisted install, 08.45), where `test_install` installs (04.83), and where the guard looks for an installed program (04.112). |
| `bin` | directory | no | Its executables' directory, under its root; absent: it has none. |
| `package_manifest` | file name, or `{files, read}` | no | What says the version of an installed package: the file it carries in its directory, whose keys `name` and `version` are the package's (06.15); or `files` of the environment, a glob or a list, and how packages are read in them (`read`, a Read or a list; 03.74). |
| `activate` | `{<file name>: $NAME}` | no | How it is activated in the agent's shell (03.71); absent: never. |

Way (03.67), one of: `$NAME`; `{dir: path}`; `{path_in: file}`; `{run: [string], kept_by?: [string]}`
(what `kept_by` names: 03.68); `default`, in a manager's `find` (03.66).

Manager:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `ecosystem` | ecosystem id | yes | The ecosystem whose packages it manages. |
| `says` | string | yes | Why another way is refused (04.114); `{other}` is the command that was called. |
| `exec` | string | no | How it runs a package's command (`npx`), said to the agent (03.57). |
| `declare` | string | no | How packages are declared where no command adds them: `{packages}`, each in backquotes, `{names}`, as words of a command. |
| `manifest` | file name, glob or a list | with `locks` | The manifest its locks derive from. |
| `locks` | list of `{file, ecosystem?, made_by?, read?}` | no | Its lock files, at the project root, the one read first at the top (03.55): `file`, its name, a glob or a list, the first the one a missing lock is said by; `ecosystem`, that of the packages it holds, the manager's by default; `made_by`, the command that creates and updates it, on the one it creates where there is none (03.57); `read`, a Read or a list, where it writes the versions it resolves (03.25), absent: none is read from it (`bun.lockb`). |
| `environment` | `{when?, find?, launch?, runs_on?}` | no | Where it puts a project's environment and how it runs the tools there (03.66): `when`, a Condition; `find`, a list of Way; `launch`, a list of string with `{program}`, how the unit's project tools run (06.18); `runs_on`, the tool `launch` runs them on (a tool that `runs_on` others only is never launched with it, 06.21), rejected without `launch`. |

Signal:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `rank` | integer | yes | Lower decides first. |
| `value` | string | yes | The value set when `when` holds. |
| `when` | Condition | yes | Where it holds. |

Dependency source:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `rank` | integer | yes | Reading order; the lowest declaring a package gives its version (03.24). |
| `name` | string | no | The name `dep` atoms use. |
| `ecosystem` | ecosystem id | yes | The ecosystem of what it declares. |
| `files` | glob \| [glob] | yes | The unit's manifests, each parsed as `config-formats` says of its name (03.59); a name without wildcards is read from disk. |
| `read` | Read \| [Read] | yes | Where they write their packages. |

Read (03.77), of a dependency source and of a lock:

| Field | Type | Default | Meaning |
|---|---|---|---|
| `key` | key path \| [key path] | the file's text | The packages, one value each. |
| `fields` | map name → path or a list | `{name: name, version: version}` | Where a value holds them: `.` itself, `{key}` its key, `{path}` the file's path, `{stem}` its name without extension; any other name is a part of `package`. |
| `lines` | regex \| [regex] | none | The forms of a line naming a package: groups `name`, `version`, and the parts of `package` and `refers`. |
| `refers` | `{by?, matches?, files?, key \| lines}`, or a list | none | The entry that says what this one leaves to it: `by` a path in the value, or a group of the line; `matches` a regex of its text; `files` the project root's, absent: the same file; `key` a key path with `{key}` and the groups of `matches`, or `lines` a regex with them. |
| `within` | a Part of the text (Step) | every line | The parts whose lines `lines` reads. |
| `package` | string | none | The name, where no one field holds it: a text, with `{<field>}`. |
| `toolchain` | `true` | no | It is the language or the package manager. |
| `read_by` | `form` code name | none | The code reading each value instead. |

Workspaces:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `units` | list of file name | no | Manifests that make a directory a workspace package; at the root one must parse (03.28). |
| `skip` | list of directory name | no | Directories never read for units. |
| `members` | list of `{files, key \| lines, within?, exclude?: true, default?: [glob]}` | no | Where a project root's declaration lists its packages (directories or globs): at `key`, the files parsed as `config-formats` says of their names (03.59), or on `lines` of a text, or of the parts `within`, whose group is `path`; `exclude` entries remove; `default` when none is listed. |

Language:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `files` | list of glob | yes | File names of the language. |
| `ids` | map extension → name | no | The name the language server protocol gives a file, by its extension, for one that is not the language's own name; a file with an extension written here is read by the language's server too, whatever `files` says (06 `language_server`). |
| `comments` | list of string | no | What starts a line that is only a comment (03.58). |
| `grammar` | grammar name | no | The grammar its sources parse with. |
| `parses` | list of extension | no | Extensions parsed with that grammar, the usual one first (03.40). |
| `ecosystem` | ecosystem id | no | Its packages' ecosystem. |
| `types` | tool id | no | The tool serving its types (chapter 06); its operations say which files it checks after an edit. |

### `roles/<name>.yaml`

| Field | Type | Required | Meaning |
|---|---|---|---|
| `description` | string | yes | One line. |
| `files` | list of glob | no | Where the files are when no part of `config` counts (`!glob` excludes); absent: nowhere. |
| `config` | list of Part | no | Where a tool's configuration says they are: each part that counts (03.79), in order. |
| `part_of` | list of role | no | Umbrella roles whose patterns include this role's. |
| `marks` | list of `vendored`, `excluded`, `tests`, `prose`, `tool_cache`, `type_environment`, `packaging`, `locks` | no | The role markers (03.51). |

Part, with at most one of `from` and `nearest`; with neither, its patterns always count, source `default`:

| Field | Type | Meaning |
|---|---|---|
| `from` | Source \| `{first: [Source]}` | What is read, or the first of several that is there (03.46). |
| `nearest` | `{files, content?, key?, equals?, matches?, not?}` | Every file of the name, or of one of the names, that passes the file test (03.38) and none of the tests of `not`, one or a list: `{dir}` is its directory (03.79). |
| `values` | map name → Value | What is taken from `from`, by name. |
| `patterns` | list of template | The files: `{name}` is a value of the part, or `{dir}`, checked at load; a value of several items gives one pattern for each; an empty segment collapses. |

Source: `<file>`, or `{files, key?, steps?}`: `files`, a path from the repository's root or a glob, or a list; `key`, a key path or a list, each of them (absent: the whole file); `steps`, what the items found there go through. A file that is not there, has nothing at the keys or nothing left after the steps is no source. A file is read as `config-formats` says of its name (03.59) where the source or a value of it has a `key`, and as its text otherwise, whatever its name: `drizzle.config.json` read through `steps` is a text.

Value: `key` (a key path or a list, each of them; absent: what the source gives), `steps`, `path: repo | file` (it is a path, from the repository's root or from the file it is read in), `default` (one item or a list: what it is when nothing is found or all that was is refused), `invalid: drop | fail` (03.47). A value's items are a list's strings, else the value itself; an empty one is not read.

Step: `{capture: regex}` (each match's first group is an item, or the whole match when the expression has no group; a match the group takes no part in gives none, and an item with no match is dropped), `{replace: [regex, text]}` (every match replaced; `$1` names a group), `{keep: regex}` (an item that does not match is refused), or a Part of the text: `{from: regex}`, that one line, or `{from: regex, until | through: regex}` or `{from: regex, balance: '()'}`, in whole lines, up to and without the line `until` matches, with the line `through` matches, which can be the first, or to the line that closes what the first opens; without such a line, to the end of the text. Each part found is an item.

Glob syntax everywhere: `**` spans directories, `*` and `?` one segment, `[0-9]` and `[!x]` one character, `{a,b}` alternatives, a leading `!` excludes. A text holding `*`, `?`, `[` or `{` is a pattern; any other is a literal path. A glob ending in `/` matches a directory holding the file. A list of globs (and `@role`s where a list takes them) matches a path when one entry without `!` matches it and no `!` entry does, whatever their order. A glob that does not compile, or an `@role` naming no loaded role, is a load issue wherever it is written. A glob of repository files never matches a hidden name (a segment starting with `.`) through a wildcard: only a pattern writing the `.` does (03.15); globs of names (03.39) and of this machine's paths (03.67, 06.123, 06.151) match hidden names too.

Repository paths: a path relative to a directory is joined to it with its `./` and empty segments dropped and `..` taken, never ending in `/`; an absolute path, or one leaving the repository, is no repository path. A directory holds every path at or below it (the repository root holds every path), and a path equal to a unit's directory is of that unit: a path's unit is the deepest unit at or above it.

### Engine data (`data/config-formats.yaml`, `data/hook-managers.yaml`, `data/test-blocks.yaml`)

`test-blocks.<language>`: `test`, `group` and `support`, each an ast-grep rule object (`rule`, with `constraints` and
`utils`), compiled for the language's grammar (04.22).

`config-formats.<file name, * any text>`: one of `jsonc`, `json`, `yaml`, `dotted-yaml`, `toml`, `ini`, `kv-lines`,
`properties`, `text` (`text` is the whole file as one string; `kv-lines` maps each key to its text, quotes dropped, a key
set more than once or as `key[]` to a list; `properties` is Java's: a name ends at `=`, `:` or a blank, `\` escapes and
goes on below, the last of a name's values counts). In `dotted-yaml` and `properties` the dots of a name join levels:
`a.b: 1` is `b` in `a`, and a name with both a value and levels below keeps the value under the empty name.

`hook-managers.<manager>`:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `rank` | integer | yes | Lower is looked for first. |
| `files` | list of path | yes | Files or directories at the root that show the manager is used. |
| `file` | path | no | The file Forge's block goes in, when not one of `files`. |
| `block` | `shell` \| `{<key path>: <text>}` | yes | Forge's block: shell lines, or the YAML text at that key path, added to the list there when the path ends in `+` (`repos+`); `{check}` is the commit check's command. |
| `not` | `{content}` or `{key, equals?, matches?}`, or a list of them | no | A file that holds one of these is left alone: its manager would not read the block. |
