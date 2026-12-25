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
- **Fact**: a named value per unit (`python.pm = uv`), declared in an `ecosystem.yaml`.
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
- **Engine data**: the data names (chapter 02) the engine itself reads: `locks`, `config-formats`,
  `hook-managers` and `test-blocks`; packs give their entries, the engine names no entry.

## Behaviours

### Conditions

- **03.1** A condition is a mapping of atoms, or `all: [condition]`, `any: [condition]`, `not: condition`; a mapping with several keys holds when each holds.
- **03.2** An absent `when` holds.
- **03.3** A condition is evaluated in one unit at a time; an item whose site is judged per unit applies in the units where its condition holds, and holding in the root unit means every unit, except for a condition naming a `unit` atom (it says what kind of unit it holds in) or a `facts` atom (a fact has its own value in each unit; `in` says where else it is looked for, 03.37): it applies in exactly the units where it holds.
- **03.4** Truth combines as Kleene logic: `all` is false if a child is false, else unknown if a child is unknown; `any` is true if a child is true, else unknown if a child is unknown; `not` swaps true and false and keeps unknown.
- **03.5** A run atom judged at plan time is `unknown` and reads nothing from the machine.
- **03.6** A condition at a plan-time site containing a run atom, or a fact atom naming a machine fact, is rejected at load with the site and the atom named.
- **03.7** An atom a site does not allow is rejected at load with the site named.
- **03.8** A fact atom naming a value the fact cannot take (neither its `otherwise` nor a signal's value) is rejected; so
  is a manager (`managers`, a lock's or an environment's `manager`) that is no value of its ecosystem's manager fact.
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
- **03.18** These glob rules hold at every site that matches repository files: atoms, roles, scopes, setups and runs.

### Units

- **03.19** The units are the root and every workspace package: directories named by a workspace declaration of a project root (`workspaces.members`), and, under a root that declares none, each directory holding a manifest an ecosystem lists in `workspaces.packages`.
- **03.20** Under a project root that declares a workspace, a directory it does not name is not a unit.
- **03.21** A directory under a `workspaces.skip` name, a hidden or vendored directory, or one whose path has characters outside `[A-Za-z0-9._@+/-]` is not a unit.
- **03.22** Each unit is judged on its own files, dependencies and facts; versions are never merged across units.
- **03.23** A unit's dependency versions are resolved from the locks of its project root.

### Dependencies

- **03.24** A unit's dependencies are read from its dependency sources in rank order; within a file the last declaration of a name wins; across sources the first stays, unless the later source has `replaces: true`.
- **03.25** A version is resolved from the project root's locks (those git does not ignore, 03.14) in rank order, the first lock holding the package winning. Without one, a dependency is the range its declaration allows, in every ecosystem and for the language too (`requires-python`, Python classifiers from the lowest to the highest named): a `dep` condition's version range holds only where every version the declaration allows is in it (`mypy>=1.10` is not in `<2.0.0`; `mypy>=1.10,<2` is), and an exact declaration is its version. Where a version is shown, it is the lock's, the exact one, or the declared range. A version a manifest or a lock writes is read leniently: an optional leading `v`, a missing number as 0 (`22` is `22.0.0`), its pre-release kept, what follows dropped (`1.2.3+build` is `1.2.3`). A Python manifest's or lock's version is read as PEP 440 writes it: its first three release numbers, a pre-release `aN`, `bN`, `rcN` (and the spellings PEP 440 normalises to them) as `alpha.N`, `beta.N`, `rc.N`, a development release `.devN` as `0.dev.N` (which semver orders below `alpha`, as PEP 440 does), a post-release or local version as its release (`2.0.0rc1` is `2.0.0-rc.1`, `0.6.0.post1` is `0.6.0`); a version with an epoch cannot be read. Versions order as semver orders them: a pre-release sorts below its release (`2.0.0-rc.1` is not in `>=2.0.0`, and is in `>=1.9`). A declaration's lowest version is its specifier's (`*` and `<5` allow `0.0.0`).
- **03.26** A version that cannot be read (`workspace:*`, a URL), declared or locked, satisfies every range; where it
  is shown it is `an unreadable version`.
- **03.27** Package names are compared as the ecosystem's `names` code normalises them.
- **03.28** A manifest of a `strict` source that does not parse at the root unit is an error for every command that plans.
- **03.72** Any other manifest that does not parse, a file a condition's `key`, a role's source or a workspace
  declaration reads that does not, a lock its reader refuses and a dependency entry that cannot be read
  declare nothing, and each file gives one `config` note, `<file>: <error>`, which `forge status` shows.

### Facts

- **03.30** A fact's value in a unit is the value of its first signal, by rank, whose `when` holds there, else its `otherwise`.
- **03.31** A signal's `when` may name other facts; a cycle between facts is rejected.
- **03.32** A machine fact is `unknown` at plan time and computed at run time on this machine.
- **03.33** A repo fact has the same value at plan time and at run time on the same files.
- **03.34** `forge status` and `forge explain` mark a machine fact's value `(this machine)`.
- **03.35** Signals, dependency sources and locks of all `ecosystem.yaml`s are ordered by `rank`. Ranks are unique per fact for signals and per ecosystem for dependency sources and locks: two such entries with one rank are rejected, except a project pack's entry, which replaces the bundled entry of its rank.
- **03.36** A signal with `source` gives the first package that dependency source declares in the unit (or the places `in` names) that is one of the fact's values.

### Where a condition looks

- **03.37** `in` says where a condition's `files`, `key`, `dep`, `installed` and `facts` are looked for, in order: `unit` (the unit,
  the default), `project` (its project root) and `repository` (the root unit). A fact looked for in the repository is
  the root unit's value: whether the repository publishes what it holds is said once, for every unit.
- **03.38** `content` and `git_ignored` stand beside `files`; `file`, `is`, `equals` and `matches` beside `key`; `in`
  beside exactly one of `files`, `key`, `dep`, `installed` and `facts`. One written without what it speaks of is refused at load, and
  so is a condition's `files` entry starting with `/`: `in: repository` says it.
- **03.73** A package is written in one notation, `<ecosystem>:<name> <versions>` (chapter 02 Formats): each package of
  a `dep` has its own versions. A dependency source's name stands for the ecosystem where only what that source
  declares counts, at its declared version. One that does not parse, or names no loaded ecosystem or source, is refused.
- **03.74** `installed` asks this machine, not the project's files: a package is installed where the unit's environment
  has it (03.70, 06.15), at the version it is installed at, whatever a manifest or a lock says. Not installed, or at a
  version that cannot be read, it does not hold.
- **03.75** `managers` says how packages are put into a project, by the value of its ecosystem's manager fact (03.8). A
  project pack's entry replaces the bundled one of its name whole; two of one origin are refused. `declare` stands
  without `add`, `requirements` and `sync`: packages are declared by hand only where no command adds them.

### Languages

- **03.39** A file is of every language whose `files` globs match its name; a wildcard matches a hidden name too
  (`*.yml` takes `.gitlab-ci.yml`). Where one of its languages serves (its `test-blocks`, 03.63), the most specific
  that has it is taken: the one whose `parses` lists the file's extension, then the one with fewer `files` globs, then
  by name (`a.tsx` is `tsx` before `typescript`).
- **03.40** A file is parsed with the grammar of the language whose `parses` lists its extension.
- **03.41** A language's `grammar` names a grammar the running Forge is built with; another is rejected.
- **03.42** A language names at most one tool serving its types (chapter 06).

### File roles

- **03.43** A role's effective patterns are, in order: its tool-config parts that apply (each in order), else its `files`; then each role that is `part_of` it, by name; then `forge.yaml`'s `roles.<role>.add` (07.34); `roles.<role>.set` replaces them all.
- **03.62** A role's own globs (`files`, a part's `otherwise`) are relative to the unit holding the file: a repository file is of the role when the glob matches its path within the deepest unit holding it. Patterns read from a tool's configuration and `forge.yaml`'s `roles` are repository paths. Vendored directories are found before units (03.19), so the roles marked `vendored` are matched from the repository root.
- **03.44** `part_of` is the only way roles compose: a role's patterns never name another role; a pattern starting with `@` is rejected.
- **03.45** A `part_of` naming an unknown role, or a cycle through `part_of`, is rejected.
- **03.46** A role's tool config is read as data (INI, TOML, JSON, YAML, text); a code config gives only what its text, through steps, gives.
- **03.47** A config value that is not a repository path (absolute, leaving the repository, a package resource) is dropped, or makes its part not apply when the value says `invalid: fail`, and shows its note under the role.
- **03.48** Roles are computed once per command from the packs, the project layer, the tool configs and `forge.yaml`; every site uses the same effective patterns, and reads each file's roles from one index.
- **03.64** A file's roles depend only on its path, the roles' effective patterns, the units and the vendored directories. The index is kept between commands under those inputs: while they are unchanged a command matches only the files listed since, drops the deleted ones, and answers exactly as matching every file would.
- **03.65** What Forge observed of a repository file (its text's hash, and the first line each pattern matches) is kept between commands under the file's identity: its size, modification and change times, inode and mode. A file whose identity changed is read again, and its answers stand when its bytes did not change; a file modified within two seconds of when the memory was written is checked by its bytes. Every answer is the one reading the file now would give.
- **03.49** A role is defined whether its pack is active or not; an item may name any loaded role.
- **03.50** `forge status` lists each role an active item names, with each pattern's source (`default`, the config file, `forge.yaml`) and `matches no file here` for a role with no file.
- **03.51** The engine names no role; it reads only these role markers, listed in the `marks` of any number of role files: `vendored` (vendored directories, 03.15), `excluded` (never part of a change, 08.5), `tests` (test files: the engine function `test-edits`, 04.72), `prose` (not read by `grep`, 04.32), `tool_cache` (left out of a base tree copy, 08.44), `type_environment` (a change restarts the type service, 06.128) and `packaging` (a change rebuilds the session plan, 09.20). A mark outside this closed list is rejected.
- **03.52** Files under a `.forge/`, `.git/` or `.claude/` directory, at any depth, are never project sources and are
  not roles.

### Environments

- **03.66** A unit's environment of an ecosystem is found once per run by the first `environments` entry for that
  ecosystem whose `manager` is the value of the ecosystem's manager fact in the unit and whose `when` holds in the
  unit or a unit above it (none: the ecosystem's own `environment.find`). Its ways are tried in order; the first that
  finds a path gives the environment. When none does, an entry with `otherwise: default` tries the ecosystem's
  `environment.find`, and one with `otherwise: none` (the default) finds no environment.
- **03.67** A `var` way finds the directory its variable names, in the environment Forge read at startup; a relative
  value is taken against the unit's directory, then each unit's above it, the first existing one. A `dir` way finds
  the directory `path` in the unit, else in the nearest unit above it, holding `holds` when one is named: that file
  or folder, or for a pattern an entry it matches (a hidden one only where the pattern writes its `.`); a `path`
  with `*`, `?`, `[` or `{` is a pattern of folder names (hidden ones too), each match tried in name order. A `file` way
  finds the path written on the first line of the file `path` of the unit or a unit above it (relative to that
  file's directory). An `ask` way runs `run` in the unit's directory and finds the path on the first line it prints;
  a failure, an empty output, a missing program or a path that does not exist finds nothing. Where the ecosystem's
  `environment` says `holds_project: true`, a path its own `find` gives is taken only where the unit's project, or a
  package the unit declares, is installed in it (by the ecosystem's `modules` code, in the package directories the
  probe gives: a distribution installed from the unit's directory or one above it, or one of the unit's declared
  dependencies); otherwise the next path is tried. A manager entry's ways are not checked.
- **03.68** An `ask` answer is kept across runs in `<state>/facts/` with the identities of its `inputs` (the `files`
  of the unit and the units above it, the `machine` files, the values of the `vars`); it is run again only when one
  of them changed. Forge never runs a manager's install, sync or lock command to find an environment.
- **03.69** The ecosystem's `probe` (a `probe` code entry) turns the path found into the environment's root and its
  values (the python pack's: the interpreter, its package directories and its `major.minor` version, asked of the
  interpreter itself and kept by the interpreter's identity, as 06.12); without a probe, or where it answers nothing,
  a directory found is the root, with no values, and a file found is no environment. The
  environment's tools are in `<root>/<bin>`; an entry's `launch` (with `{tool}`) runs the unit's project tools
  instead (06.18).
- **03.70** An environment found is the one every reader of the project's environment uses in that run: tool
  resolution (06.17), the type service's settings (06.121), installed versions (08.45), base copies (08.44), tool
  templates (`{environment.<value>}`, 06.39) and providers (06.150). `forge status` names, per unit and ecosystem,
  where it is and the way that found it, or `no environment found`.
- **03.71** An `environment` with `activate: {var, holds}` can be activated in the agent's shell (09.114): an
  environment found whose root holds the file `holds` (`pyvenv.cfg`), with its `bin` directory. Activating it puts
  `<root>/<bin>` first on `PATH` and sets `var` (`VIRTUAL_ENV`) to its root. Any other environment found (a conda
  prefix) is never activated.

### `ecosystem.yaml`

- **03.53** An ecosystem id is declared once; a reference to an undeclared ecosystem is rejected.
- **03.54** An ecosystem's code names (`names`, `modules`, a form, a reader, a prepare) resolve to code entries of its declaring pack or a pack it composes; a project pack's ecosystem (which declares no code, 02.42) may name any bundled code entry of the right kind, whether or not the project pack composes the pack that declares it (02.44).
- **03.55** A dependency source's `form` is a `form` code entry; a lock's `reader` is a `lock-reader` code entry. Both resolve like every code reference (02.44).

### Data the engine reads

- **03.56** The engine reads four data names, the engine data: `locks`, `config-formats`,
  `hook-managers` and `test-blocks` (Formats); any pack may give their keys, each key once (02.37), and
  `.forge/data/` overrides a key (02.31). The engine reads no other data name of its own accord; every other data
  name is read only by the item that names it.
- **03.57** `locks` holds, per package manager (its key is a value of an ecosystem's `manager` fact), the
  command that creates and updates its lock, said to the agent, how it runs a package's command and the rule that
  keeps its lock in sync; its lock files, their order and their manifest are the ecosystem's `locks`. The engine
  functions `lock-sync` and `lock-updated` (04.72) read both, and texts name the data's entries as
  `{locks[<fact>].<key>}` (04.64).
- **03.58** A language's `comments` are the prefixes that start a line that is only a comment; a file takes those of
  its first language (03.39) that has some. `compare: {comments: true}` (04.57) and `related`'s
  `comments: true` (04.63) read it; a file of no such language has no comment lines.
- **03.59** `config-formats` maps a file name, or `*.<extension>`, to a `keys` format (04.49); a `keys` place without
  `format` and a condition's `key` take their file name's format, else its extension's, else they are refused at
  load.
- **03.60** `hook-managers` holds, per hook manager, its `rank`, how it is found (`detect`) and the form of Forge's
  block in its file; apply's commit check uses the first manager found by rank (10.40).
- **03.63** `test-blocks` holds, per language (its key is a language of chapter 03's `languages`), the ast-grep rules
  that find a test file's blocks: `forge-test` (a test), `forge-test-scope` (a scope around tests) and
  `forge-test-support` (test support code), each block named by what `$NAME` captures; the engine function
  `test-edits` (04.72) reads it, and a language without an entry has no test blocks.

### Regular expressions

- **03.61** Every regular expression a pack or `forge.yaml` writes (atoms, signals, grep patterns, ast-grep `regex`,
  key paths, findings, command matchers) is in the Rust `regex` syntax, with look-around and backreferences
  (`fancy-regex`). POSIX bracket classes are not written: `\s` for `[[:space:]]`, `[A-Za-z0-9]` for `[[:alnum:]]`;
  inside a class, `[` and a leading `]` are escaped. A shell enforcement's own `grep`/`sed` text is the shell's, not
  Forge's. `.` does not match a newline unless the expression says `(?s)`. A match that passes the engine's backtracking limit counts as no match.

## Formats

### Condition

Combinators: `all: [Condition]`, `any: [Condition]`, `not: Condition`. A mapping with several keys is their `all`.

| Atom | Value | Time | Holds in a unit when |
|---|---|---|---|
| `files` | list of glob and `@role` | plan | A file of the unit matches the list, `!` taking out: `["**/*.py", "!@non-sources"]`; a glob ending in `/` matches a directory holding a file. |
| + `content` | regex, or `{data: <data>.<key>}` | plan | … and a line of a matching file of at most 1 MiB matches the pattern (`^`, `$` anchor lines), written here or held by the data entry. |
| + `git_ignored` | `true` | run | … on this machine, whether git ignores the file or not; `files` are then paths without wildcards. |
| `key` + `file` | key path, file name | plan | `file` parses, as `config-formats` says of its name (03.59), and holds the key path (chapter 04 Formats; `""`: the file parses). |
| + `is`, `equals`, `matches` | kind, value, regex | plan | … of kind `is` (`string`, `list`, `table`, `bool`, `number`, `null`), equal to `equals` (a number by its value, whichever format writes it: `1.0` is `1`), or with an item matching `matches`. |
| `dep` | package (chapter 02), or a list | plan | One of the packages is a dependency of the unit, in its own range; `*`: any package. After a dependency source's name: one that source declares, at its declared version. |
| `facts` | map fact → value \| [value] | the facts' | Each fact has one of its values in the unit. |
| `packs` | pack ids | plan | One of the packs is active in the unit. |
| `rules` | rule ids | plan | One of the rules is active in the unit and decided `project` or undecided (05.68); allowed only at the sites Sites names. |
| `configured` | tool ids | plan | The project configures one of the tools for the unit: a config location of it (06.56) is found in the unit's directory or one above it; Forge's own layer does not count. Allowed only where `rules` is. |
| `env` | map variable → regex | run | Each variable is set, not empty, and its value matches (`.`: any value). |
| `unit` | `root` \| `project` \| `member`, or a list | plan | The unit is one of these: the root unit, a workspace package that is its own project root, a workspace package a project root's declaration names. |
| `environment` | ecosystem id | run | The unit's environment of that ecosystem is found on this machine (03.66). Not allowed in a signal's or an environment entry's `when`. |
| `installed` | package of an ecosystem (chapter 02), or a list | run | One of the packages is installed in the unit's environment on this machine, in its own range (03.74). Not allowed where `environment` is not. |
| + `in` | `unit` \| `project` \| `repository`, or a list | | Beside `files`, `key`, `dep`, `installed` or `facts`: the places looked in, in order (03.37); default `unit`. |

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
| `on_path_when` (06.101) | plan | run atoms |
| rule `when` | run | — |
| enforcement `when` (04.76) | run | — |
| substitute `when` (06.26) | run | — |
| MCP language `when` (06.141) | run | — |
| signal `when` | run | `packs` |
| environment entry `when` (03.66) | run | `packs` |

`rules` and `configured` are allowed only at the norm, setup and setup action sites. No other condition site exists.

### `ecosystem.yaml`

| Field | Type | Required | Meaning |
|---|---|---|---|
| `ecosystems` | map id → Ecosystem | no | The ecosystems this pack declares. |
| `managers` | map manager → Manager | no | How packages are put into a project, by the value of its ecosystem's manager fact (03.75). |
| `facts` | map name → `{description, otherwise}` | no | Facts this pack declares; `otherwise` is the value when no signal holds. |
| `signals` | map fact → list of Signal | no | Ways to set facts (any pack's facts). |
| `dependencies` | list of Dependency source | no | Manifest keys that declare dependencies. |
| `locks` | list of Lock | no | The package managers' lock files. |
| `environments` | list of Environment entry | no | How each package manager's environment is found and its tools run (03.66). |
| `workspaces` | Workspaces | no | How units are found. |
| `languages` | map name → Language | no | Languages this pack declares. |

Ecosystem:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `description` | string | yes | One line. |
| `label` | string | no | How outputs name it (`PyPI`). |
| `names` | `names` code name | no | How package names compare; absent: as written. |
| `modules` | `modules` code name | no | What an environment's package directories hold (03.67). |
| `write_deps` | `write-deps` code name | no | Writes a rule test project's manifest declaring its `tests.deps` (04.83). |
| `import_names` | map distribution → [module] | no | The modules of a distribution whose module is not its name (08.45). |
| `manager` | fact name | no | The fact naming a unit's package manager of this ecosystem. |
| `create` | map form → package | no | The package a project initializer is, by the form of the name given: `{name}`, `@{scope}` and `@{scope}/{name}`, all three (`npm create vite` runs `create-vite`: 04.112). |
| `installed` | `{manifest, format, name, version}` | no | How an installed package names itself and its version. |
| `environment` | Environment | no | The project's installed environment (chapter 06). |
| `install` | `{run: [string], into: path}` | no | What installs a test project's dependencies (`run`, its first word a tool Forge pins) and the directory it makes the environment in (04.83), where the guard looks for an installed program too (04.112). |

Manager:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `ecosystem` | ecosystem id | yes | The ecosystem whose packages it manages. |
| `says` | string | yes | Why another way is refused (04.114); `{other}` is the command that was called. |
| `add` | string | no | The command that adds packages (`uv add`). |
| `requirements` | string | no | The option of `add` that takes a requirements file (`-r`). |
| `sync` | string | no | The command that installs the project (`uv sync`). |
| `declare` | string | no | How packages are declared where no command adds them: `{packages}`, each in backquotes, `{names}`, as words of a command. |

Environment: `find` (list of Way: the ecosystem's own lookup, 03.66), `holds_project` (boolean, default false:
03.67), `bin` (its executables' directory under the root), `probe` (a `probe` code name, 03.69), `activate: {var, holds}` (03.71), `base: {as: link | packages, prepare: <prepare code name>}`.

Way (one key): `var: {name}`, `dir: {path, holds?: file name}`, `file: {path}`,
`ask: {run: [string], inputs?: {files?: [path], machine?: [path], vars?: [name]}}` (a `machine` path may start
with `~` or `{config_dir}`, the machine's per-user configuration directory; a `vars` name ending in `*` names every
variable it starts) (03.67).

Signal:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `rank` | integer | yes | Lower decides first. |
| `value` | string | one of `value`, `source` | The value set when `when` holds. |
| `source` | dependency source name | one of `value`, `source` | The value is a package that source declares (behaviour 03.36). |
| `in` | `unit` \| `project` \| `repository`, or a list | no | For `source`: where it is read (03.37). |
| `when` | Condition | no | Absent: always holds. |

Dependency source:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `rank` | integer | yes | Reading order. |
| `name` | string | no | The name `dep` atoms and signals use. |
| `ecosystem` | ecosystem id | yes | The ecosystem of what it declares. |
| `files` | glob \| [glob] | yes | The unit's manifests; a name without wildcards is read from disk. |
| `format` | `toml` \| `json` \| `jsonc` \| `yaml` \| `ini` \| `kv-lines` \| `text` | yes | How the file parses (one data format for every file Forge reads as data: `text` is the whole file as one string; `kv-lines` maps each key to its text, quotes dropped, a key set more than once or as `key[]` to a list). |
| `strict` | bool | no | At the root unit, a file that does not parse is an error. |
| `replaces` | bool | no | Its declarations replace earlier sources' of the same name. |
| `read` | list of `{key, form, skip?: [name]}` | yes | Keys (`*` any entry) and the `form` code reading each; `skip` names left out. |

Lock:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `rank` | integer | yes | Reading order, and the order `lock-updated` looks for a manifest's lock in. |
| `ecosystem` | ecosystem id | yes | The ecosystem of what it locks. |
| `manager` | string | yes | The package manager that writes it: a value of the ecosystem's manager fact (03.8). |
| `lock` | file name | yes | The file, at the project root. |
| `creates` | `true` | no | The one its manager creates where there is none. |
| `manifest` | file name | yes | The manifest it derives from. |
| `reader` | `lock-reader` code name | no | Reads its versions (03.25); absent: none is read from it (`bun.lockb`). |

Environment entry: `ecosystem`, `manager` (a value of the ecosystem's manager fact, 03.8), `when` (Condition),
`find` (list of Way), `otherwise` (`default` \| `none`; default `none`), `launch` (list of string with `{tool}`:
how the unit's project tools run, 06.18), `runtime` (the runtime `launch` runs tools on; a tool whose `project`
source names another runtime is never launched with it, 06.21).

Workspaces:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `packages` | list of file name | no | Manifests that make a directory a workspace package. |
| `skip` | list of directory name | no | Directories never read for units. |
| `members` | list of `{file, format, key, exclude?: bool, default?: [glob]}` | no | Where a project root's declaration lists its packages (globs); `exclude` entries remove; `default` when the key is absent. |

Language:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `description` | string | yes | One line. |
| `files` | list of glob | yes | File names of the language. |
| `comments` | list of string | no | What starts a line that is only a comment (03.58). |
| `grammar` | grammar name | no | The grammar its sources parse with. |
| `parses` | list of extension | no | Extensions parsed with that grammar. |
| `example` | extension | no | The extension of a test case's file. |
| `ecosystem` | ecosystem id | no | Its packages' ecosystem. |
| `types` | tool id | no | The tool serving its types (chapter 06); its operations say which files it checks after an edit. |

### `roles/<name>.yaml`

| Field | Type | Required | Meaning |
|---|---|---|---|
| `description` | string | yes | One line. |
| `files` | list of glob | no | Default patterns (`!glob` excludes); absent: none. |
| `config` | list of Part | no | Patterns read from a tool's configuration. |
| `part_of` | list of role | no | Umbrella roles whose patterns include this role's. |
| `marks` | list of `vendored`, `excluded`, `tests`, `prose`, `tool_cache`, `type_environment`, `packaging` | no | The role markers (03.51). |

Part:

| Field | Type | Meaning |
|---|---|---|
| `from` | list of Source | The first source found is read; absent (with no `nearest`): the part always applies, source `default`. |
| `values` | map name → Value | Values read, used as `{name}` in `patterns`. |
| `patterns` | list of template | `{name}` replaced by the value, a name `values`, `each.values` or `nearest` (`{dir}`) of the part gives, checked at load; a list value gives one pattern per item; an empty segment collapses. |
| `needs` | list of value name | Applies only when one of these values was read non-empty. |
| `otherwise` | list of glob | Patterns (source `default`) when the part does not apply. |
| `each` | `{files, matches?, values, needs?, patterns}` | Reads each matching file in turn as the source. |
| `nearest` | `{file, skip, format, key, equals}` | Each `file` manifest whose `key` equals `equals` gives `{dir}`; manifests below that do not are excluded. |

Source: `{file, format?, key?: key | [key], is?, even_empty?, steps?}` (the file as its `format`, absent: text, at its `key`, absent: the whole document; several keys: the tables found, merged; `even_empty`: a missing key reads as an empty table; `steps`: its items through them, not found when none is left), `{exists: path}`.

Value: `key` (a key path, chapter 04 Formats; a wildcard path gives the list of what it reaches), `from` (its own Source), `steps`, `path: repo | file`, `nonempty`, `default`, `invalid: drop | fail`, `note` (template with `{source}`, `{value}`, `{raw}`), applied in that order. A value's items are a list's strings, else the value itself; an empty one is not read.

Step: `{capture: regex}` (each match's first group, else the whole match, is an item; an item with no match is dropped), `{replace: [regex, text]}` (every match replaced; `$1` names a group), `{keep: regex}` (an item that does not match is invalid).

Glob syntax everywhere: `**` spans directories, `*` and `?` one segment, `[0-9]` and `[!x]` one character, `{a,b}` alternatives, a leading `!` excludes. A text holding `*`, `?`, `[` or `{` is a pattern; any other is a literal path. A glob ending in `/` matches a directory holding the file. A list of globs (and `@role`s where a list takes them) matches a path when one entry without `!` matches it and no `!` entry does, whatever their order. A glob that does not compile, or an `@role` naming no loaded role, is a load issue wherever it is written. A glob of repository files never matches a hidden name (a segment starting with `.`) through a wildcard: only a pattern writing the `.` does (03.15); globs of names (03.39) and of this machine's paths (03.67, 06.123, 06.151) match hidden names too.

Repository paths: a path relative to a directory is joined to it with its `./` and empty segments dropped and `..` taken, never ending in `/`; an absolute path, or one leaving the repository, is no repository path. A directory holds every path at or below it (the repository root holds every path), and a path equal to a unit's directory is of that unit: a path's unit is the deepest unit at or above it.

### Engine data (`data/locks.yaml`, `data/config-formats.yaml`, `data/hook-managers.yaml`, `data/test-blocks.yaml`)

`locks.<manager>`:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `install` | string | yes | The command that creates and updates the lock, said to the agent. |
| `exec` | string | no | How it runs a package's command (`{locks[js.pm].exec}`). |
| `kept_by` | rule id | no | The rule that keeps its lock in sync, so `lock-updated` leaves it to that rule. |

`test-blocks.<language>`: a list of ast-grep rule objects (`id` one of `forge-test`, `forge-test-scope`,
`forge-test-support`; `rule`, with `constraints` and `utils`), compiled for the language's grammar (04.22).

`config-formats.<file name | *.<extension>>`: one of `jsonc`, `json`, `yaml`, `toml`, `ini`, `kv-lines`, `text`.

`hook-managers.<manager>`:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `rank` | integer | yes | Lower is looked for first. |
| `detect` | list of path | yes | Files or directories at the root that show the manager is used. |
| `file` | path | no | The file Forge's block goes in, when not one of `detect`. |
| `block` | `shell` \| `{yaml: {map \| list, key?, entry \| item, unless?}}` | yes | Forge's block: shell lines, or a YAML entry under the map path `map` at `key`, or an item appended to the list `list`; `{check}` is the commit check's command; not added where one of `unless` is present. |
