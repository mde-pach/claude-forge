# 06. Tools

## Definitions

**Tool.** An external program Forge finds or supplies, drives through versioned operations, reads output from,
audits the configuration of, and may run as a server. A tool is one file, `tools/<tool>.yaml`, in the pack of that
tool (chapter 02). Its **tool id** is the file stem. A tool file is made of **sections**: `source`, `releases`, `operations`,
`codes`, `config`, `audit`, `pin`, `language_server`, `mcp`. Each section is optional, but `source` is
required. A file that has no `releases` describes a tool that Forge finds and never asks for its version.

**Command model.** What the guard knows about a command line beyond the shell: its options, its subcommands, and what
each one does. A command model is one file, `commands/<cmd>.yaml`. Its **command name** is the file stem. A command
model is independent of tools. A command can have a model and no tool (`git`, `pip`), a tool and no model, or both
under one id (`uv`, `docker`; 02.33).

**Unit.** As in 03: the repository root or one workspace package. Tools are resolved per unit.

**Source.** An ordered list of **source entries** that says where the executable of a tool comes from. The first
entry that yields an executable wins. There are three kinds of entry:

| Kind | Yields |
|---|---|
| `project` | the project's own install of the tool: an executable in the unit's environment (03.66), or the tool run by that environment's `launch` (03) |
| `pinned` | Forge's pinned release of the tool, from the tool cache |
| `path` | an executable of the tool's name on the **search path** (Forge's exposed path directories, then the machine's `PATH`) |

**Provenance.** A record of where a resolved executable came from. It is kept with the executable and is never worked
out again from the executable's path:

| Provenance | Meaning |
|---|---|
| `repo` | an executable in the unit's environment, inside the repository (`.venv/bin/ruff`) |
| `environment` | an executable in the unit's environment, outside the repository (Poetry's environment in its cache) |
| `launcher` | the project's tool run by its environment's `launch` (`yarn run eslint` under Plug'n'Play) |
| `machine` | an executable on the search path that is not the unit's environment's |
| `pin` | Forge's installed pin, in the tool cache |
| `pin-on-path` | an executable on the search path that reports exactly the pinned version |

**Machine copy.** An executable with provenance `machine`. A machine copy is never the project's: only a `path`
entry yields one.

**Active tool.** A tool of an active pack that is an MCP server the project has (06.141), or a tool
that an active rule calls (an operation of it, a `tool` enforcement of it, or a shell action that runs it).

**Substitute.** Another tool that stands in for a tool in a unit (OpenTofu for Terraform). A substitute applies
when its condition holds. Rules name the tool. The substitute's own tool file drives the run.

**Resolution.** Forge's answer to "which executable runs tool T in unit U, at which version". A resolution is either
a **resolved tool** (the tool id after substitution, the executable, its provenance, its version, the unit's
personal layer if it has one) or an **unavailable** reason. Resolution happens once per tool per unit per run. The
set of resolutions of a run is the run's **tool table**.

**Unavailable.** A typed reason why a tool cannot run in a unit. The reasons are: `no-tool`, `not-installed`,
`pin-missing`, `version-unreadable`, `not-covered`, `no-platform`, `install-failed`. Each reason is rendered as a
note (chapter 11) in one way only.

**Version.** The first `x.y` or `x.y.z` that a tool reports, read as 03.25 reads a version a project writes (a
missing number is 0, a pre-release kept). Versions in pack data (`covers`, `tested`, a release that keys a value) are
exact semver, `MAJOR.MINOR.PATCH[-pre]`; anything else is a load issue
(02.55, 06.144). Versions order as semver orders them: a pre-release sorts below its release.

**Covered releases.** The releases a tool file describes: from `releases.covers` on. **Tested** is the newest release the
tool file has been proven on.

**By release.** A part of a tool file that changes between releases is written `{<release>: value}`: each value holds
from its release to the next one written; `null`, and the releases before the first one written, have none. A value
written alone holds for every release. The words of an operation, the `config` and the `migration` are written so.

**Operation.** A named thing a tool can do (`lint`, `format-check`, `typecheck`). An operation with `formats` is one part of
formatting: `check` the files, `write` them, or, `stdin`, print the bytes it reads on stdin formatted, `{file}` naming the path
they are written at; a tool that declares that one is a **formatter** (06.148). Its **template** is the list of argument words
it is run with, by release; a release without one cannot do it. An **operation call** is a reference from an enforcement (chapter 04) to
a tool's operation together with its arguments: `{tool, op, args}`.

**Refusal.** The typed reason an operation call cannot run: `unavailable` (with its reason), `cannot` (the installed
release has no template for it; the refusal gives the first release that can), or `code-too-new` (an expected code
that the installed release does not have).

**Invocation.** One process run of a resolved tool. It has an executable, arguments, a working directory, stdin, a
constructed environment and a timeout.

**Usage error.** Output in which the tool says that its command line is wrong: an exit status and a line that match
the tool's `usage`. A usage error means that the tool file does not fit the installed release. It is never a
finding.

**Code.** A diagnostic identifier that a tool reports (`S307`, `lint/suspicious/noDoubleEquals`). A **rename** is
an entry of `renamed`: the release that gave a code another name, its old name and its new one.

**Config location.** A place where the project configures a tool: a file of the tool's own, or a key (a table, a
section) of a shared file. Locations are searched from a directory up to the repository root, in the tool's own order.

**Dialect.** How Forge reads and edits one config format structurally (by its syntax tree, never by searching the
text): `toml`, `json` (JSON with comments), `yaml`, `eslint-flat` (ESLint's flat config: an ES module whose default export is the config array).

**Forge's layer.** The file `.forge/tools/<tool>.settings.<extension>`. It is owned by Forge and generated by apply
(chapter 10). It holds the settings of the rules that the project enforces. They reach the tool in one of two ways:
- the tool's config can extend another file (`config.extends`: ruff `extend`, Biome `extends`, tsconfig `extends`, an
  ESLint import whose `forge` the exported config is given to): the project's config extends Forge's layer. The
  **include line** is the edit to the project's config that does it. It is proposed as a setup (chapter 05); once
  accepted, Forge owns that one line, records it as `included`, and `forge remove` takes it out (chapter 10).
- it cannot (ty): Forge switches the codes on in the project's config itself, as **owned keys**.

**Personal layer.** The file `.forge/personal/tools/[<dir>/]<tool>.settings.<extension>`. It holds the settings of the rules that one
person enforces for themselves (chapter 07 `personal`). It is never committed. It includes the project's config, so it
always means "the project's settings plus mine".

**Audit** (the tool-config audit). A check that the project's config of a tool reports a rule's expected code as an
error where the tool applies. Its **audit statuses** are `satisfied`, `unsatisfied`, `skipped` and `unavailable`.
"Audit" means this tool-config audit only.

**Reader.** A declaration that turns an operation's output into findings (chapter 11): which files the operation gets, how
often it runs, what Forge writes for it, what its exit statuses mean, and how each line or JSON item becomes a
finding.

**Installed in the project.** What a unit's package manager has installed, as Forge reads it: a tool is installed
when an executable file named one of the tool's `programs` (default: the tool id) exists in the `bin` directory of
the unit's environment (03.66) of the ecosystem of one of the tool's packages (`package`; a tool without one: of any
ecosystem) (`node_modules/.bin/eslint`, `.venv/bin/ruff`). Forge never installs, syncs or locks to find it. An
installed package's version is read from its manifest (06.15).

**Findings of an operation.** Its declaration of how its output becomes findings (`operations.<op>.findings`): the one
place that says it, for a rule's run, pack code, an audit and a server's answer.

**Summary line.** A line about the whole run, not about one finding (`Found 2 errors.`). It is never a finding.

**Advice.** A finding that never blocks (chapter 11).

**Pin.** The single release of a tool that Forge supplies: the tool file's `pin.version`, with its source.
The source is either a release asset (an `https://` download checked against a sha256 for each platform) or the first of the
tool's `package` (`pypi`, `npm`), which Forge's **installer** for that ecosystem installs.

**Installer.** A pinned tool that installs packages of one ecosystem into a tool directory (uv for `pypi`, Bun for
`npm`). Its tool file says how (`installer`), the runtime it does it on included (uv's managed Python 3.12).

**Tool cache.** The per-user directory of installed pins, shared by every repository (chapter 12 gives its root).

**Install state.** The state of one pin in the tool cache: `absent`, `incomplete`, `installed`, or `failed` (with
its typed error).

**Downloads.** Whether this invocation of Forge may download anything: `allowed` or `forbidden`. It is fixed once per
invocation, by the trigger it runs under (06.96), and held by the invocation's tool table (06.11), which every consumer
asks.

**Path directory.** `<cache>/path/<tool>/`. It holds only the executables that a pin's `linked` names.

**Launcher.** A script in `<cache>/launch/<tool>/`, named as one of the tool's executables, that runs
`forge exec <tool> <name> <words>`: the agent's own call of the tool, run as Forge's rules run it (06.102). A tool is
**exposed** to a session when its launcher directory is on the agent's `PATH`.

**Server.** A long-lived process that runs a tool on Forge's behalf, started by the hidden command
`forge serve` (chapter 11). There are two **server kinds**:
- `types`: the **type service**, one per repository (06.124), which runs the tools' language servers (a tool file's
  `language_server`) for every unit: it answers code questions (chapter 04), the operations they serve, and the LSP
  clients relayed to them (06.133).
- `mcp`: an MCP server that each session of the project gets (Serena), a tool file's `mcp`.

**Supervision.** The one lifecycle that every server follows. Its states are `absent`, `starting`, `ready`,
`failed` and `gave-up`. Each state has one transition function.

**Fingerprint.** A stable hash (sha256) of Forge's version and a server's full configuration. A running server with
another fingerprint is stopped and started again.

**Launch candidate.** One place a server's program, or a file it needs, is looked for: a file of the package the
project has installed, at the versions named, or the same file in Forge's own copy, a tool's pin. Candidates are
ordered, and the first one there is is used.

## Behaviours

### Tool files and command models

- **06.1** A tool's id is its file stem. A tool file that contains an `id`, `name` or `tool` field is refused when it loads.
- **06.2** Two bundled packs that define the same tool id fail the build. Two bundled packs that define the same command
  name also fail the build.
- **06.3** A project pack's `tools/<tool>.yaml` that has a bundled tool's id replaces that tool whole. `forge status` lists
  each replaced tool together with the file that replaces it.
- **06.4** A project pack's tool file that says `pin`, `on_path`, `installer`, `language_server` or `mcp` is refused when it loads:
  `invalid tool: <tool> says `<section>`; Forge downloads and serves only what its bundled packs declare`.
- **06.5** A project pack's tool file whose source has a `pinned` entry is refused unless a bundled tool with the same id
  pins a release: `invalid tool: <tool> pins a release no bundled pack pins`. The pin's version and source are always
  the bundled tool's. A project pack's tool file that replaces a pinned bundled tool keeps the bundled pin: its
  `pinned` entry resolves to it, its `on_path` and `installer` still apply, and a server that runs on it still
  does (06.123). It keeps the bundled `mcp` too: the server is still set up, guarded and known to policies. A replaced
  tool's `language_server` is not kept: Forge gives no server from it (06.139).
- **06.6** Every tool of every pack is known whether or not its pack is active. Activation (chapter 03) decides which rules call a
  tool, not whether the tool exists.
- **06.7** A tool file that does not parse, or that the tool schema refuses, stops every command that loads packs. The
  message names the file and the field.
- **06.8** A project pack's `commands/<cmd>.yaml` that has a bundled command's name replaces that command model whole.
  Otherwise it adds a command.
- **06.9** A command model that names an `ecosystem` refers to one that some pack declares (chapter 03). Otherwise the
  model is refused when it loads. So is a model with a name
  another model answers to, naming both models and the name.
- **06.166** A kind of option, an operand, an `environment` or a `{…}` of a name that is not one of those of Formats is
  refused when the model loads, at its place in the file, and so is an operand where none is read.
- **06.10** A hook on a fresh snapshot loads no pack to decide a call: the snapshot holds the command models and
  everything else the guard and the hooks' decisions read of the packs (09.20). Work that needs the whole plan (the
  checks after an edit and at Stop) loads them.

### Source and resolution

- **06.11** A tool is resolved at most once per (tool, unit) in a run. Every enforcement, pack code, audit and server in that
  run that uses the tool in that unit gets the same resolution.
- **06.12** A version is asked at most once per executable identity: the executable's path and its identity as
  03.65 defines it, and those of the file it resolves to. The answer, a version or none, is kept in `<state>/facts/` (chapter 12) across runs until that
  identity changes.
  The cache keeps the 200 most recently used entries.
- **06.13** A version whose tool file says `version.cached: false` is asked in the unit's directory, once per run for each
  unit, and never kept across runs (`docker compose version`; rustup's `cargo`, whose release the directory chooses).
- **06.14** A resolution with provenance `launcher` (06.18) asks the version in the unit's directory, once per run for each
  unit, by running the launch with the tool's version arguments, and never keeps it across runs: nothing is written under `<state>/facts/` for it.
- **06.15** A tool whose `version.from` is `package` reads its version from the installed package's manifest. Forge finds
  the manifest by walking up from the executable's real path (every symlink resolved): the first directory holding
  the ecosystem's `package_manifest` file whose `name` key equals the name of one of the tool's packages gives
  the version at its `version` key (`node_modules/.bin/tsc` → `node_modules/typescript/bin/tsc` →
  `node_modules/typescript/package.json`), read as 03.25 reads a version (`1.2` is `1.2.0`). An executable inside the
  unit's installed folder of the package (`node_modules/<name>`, links followed) has the version of the manifest there,
  whatever its `name`: an alias installs another package under that name. No manifest is read for an ecosystem whose
  code says what is installed (03.74). Forge does not run the tool
  to get the version. With no such manifest, or a version it cannot read, the tool resolves to `version-unreadable`
  (06.29); the version a dependency declares never stands in for it.
- **06.16** A `pinned` resolution's version is the pin. Forge never asks a `pin` executable for its version.
- **06.17** A `project` entry yields the tool installed in the project (Definitions), with provenance `repo` when the
  environment's root is inside the repository and `environment` when it is not. The unit's environment is the one
  03.66 finds for the unit; a unit with none uses the nearest unit's above it.
- **06.18** When the unit's manager has a `launch` that applies (03.66), a `project` entry yields that launch
  (`{program}`: the tool's first of `programs`), with provenance `launcher`, for a tool installed in the project, or, when the
  environment has no `bin` directory (Yarn's Plug'n'Play), for a tool a package of which the unit
  declares, in any group. A first word that is a Forge tool (`bun`) runs from that tool's resolution in the unit (the
  one of 06.11), else its pin (06.24) when its sources do not name it, else the entry yields nothing. A launcher that
  leads back to the tool it launches is refused at load (06.151). Any other first word is looked up on
  the search path (06.23) when it runs, not when it resolves.
- **06.19** A `project` entry yields only what 06.17 and 06.18 give. A tool with the source `[project]` and only a
  machine copy available resolves to `not-installed`.
- **06.20** A tool installed in the unit's environment is the project's, whether or not a manifest declares it. A
  unit declares a tool when its manifest or, for a workspace member, its project root's (03) names one of the tool's
  packages in any group; of several, the first it names is the project's. When the `project` entry yields nothing in a unit that declares the tool
  and a later entry resolves it, the resolution carries the note (kind `machine`) `the project declares <tool> but <its environment (<where>) does not
  have it | no environment of it was found>; Forge's <tool> <version> runs instead`, given once per run with the
  first finding or note of a rule that runs the tool in the unit.
- **06.21** A tool that says what it `runs_on` (`[node]`) is never launched (06.18) by a manager whose launch `runs_on`
  another; it runs from the environment's `bin` instead. Under Bun's runtime (`bunfig.toml`
  `run.bun = true`), Playwright runs as `node_modules/.bin/playwright`, not `bun run --bun playwright`.
- **06.22** A `path` entry yields the first executable named one of `programs` (default: the tool id) on the search path, with
  provenance `machine`, or `pin` when it is in Forge's path directory.
- **06.171** One of `programs` that starts with `./` (`./gradlew`) is a file of the repository. A `project` entry yields it, with
  provenance `repo`, before what 06.17 gives: the first that can run, in the unit's directory, then in each directory above.
  Such a tool names `project` in its `source`, or its file is refused when it loads. Any other of `programs` is a name: one with a
  folder in it is refused.
- **06.172** An operation with `program` runs that one of `programs`, beside the one the tool was found by, or in its place in
  a launcher's words. When it is not there, or cannot be executed, the operation does not run: `skipped: <program> is not installed`. One
  that names none runs the program the tool was found by. A name that is not in `programs` is refused when the tool file loads.
- **06.23** The search path is Forge's path directories (06.100), followed by the `PATH` that Forge read once at
  startup without Forge's launcher directories (06.102). Forge never changes its own process environment.
- **06.24** A `pinned` entry yields the installed pin (provenance `pin`). If the pin is absent and downloads are
  `allowed`, it installs the pin first (06.86). If the pin is absent and downloads are `forbidden`, it yields an
  executable on the search path that reports exactly the pinned version (provenance `pin-on-path`). Otherwise it
  yields nothing.
- **06.25** A pinned tool whose search path has a copy that reports a different version resolves to `pin-missing`; its
  note names both versions, in the `pin-missing` text of 06.29.
- **06.26** Substitutes are evaluated once per unit, in order. The first substitute whose `when` condition holds (chapter 03)
  replaces the tool in that unit. When no substitute applies, the tool itself is used.
- **06.27** A resolved tool carries the id that actually runs after substitution (`tofu`). Notes and findings name that
  id. Rules keep naming the tool (`terraform`).
- **06.28** A tool whose `releases.not_covered` is `absent` resolves to `not-covered` when its file does not cover its version. For
  any other tool, a version its file does not cover still resolves, and every operation call on it is refused (06.36).
- **06.29** Each unavailable reason gives exactly one note:

  | Reason | Note kind (chapter 11) | Text |
  |---|---|---|
  | `no-tool` | `forge-failure` | `Forge has no tool <tool>` |
  | `not-installed` | `missing-tool` | `skipped: <label> is not installed (looked in <provenances looked>)` |
  | `pin-missing` | `missing-tool` | `skipped: Forge's <tool> <pin> is not installed<; the <tool> on PATH (<path>) is <version>>` |
  | `version-unreadable` | `missing-tool` | `skipped: the version of <tool> could not be read (<why>)`: the command and the first line it said |
  | `not-covered` | `not-enforced` | `not enforced: no Forge tool file covers <tool> <version> (Forge drives <tool> <oldest> and later)` |
  | `no-platform` | `missing-tool` | `Forge has no pinned <tool> <version> for <platform>; the checks that use it are skipped` |
  | `install-failed` | the install error's kind (06.93) | the install error's text |

  A tool that answers the question of its version (it ends with status 0) and prints none counts as the newest release its file
  was proven on, `tested`: some tools have no version to say. Where its file says something of some releases only (an
  operation's words, the `config`, a code), a note says so: `<tool> prints no version; Forge drives it as <tested>, the newest it
  knows`. One that fails is `version-unreadable`.
- **06.30** An unavailable tool never produces a finding. The enforcement that needs the tool passes, and the note is
  attached to its rule.
- **06.31** A tool's `label` is the name used for it in notes when it is missing (`yarn 2 or later`), and for the MCP
  server it is (`Serena`). It defaults to the
  tool id after substitution.
- **06.32** Resolutions are made per process and never stored: a Forge process started by one of a run's own commands
  resolves again (06.12 keeps that cheap). Project facts are not stored either; each process reads them again
  (chapter 03).

### Versions and operations

- **06.33** `releases.sources` cites, by release, the changelog or release notes read for it. A file that writes them has one
  for every release at which it changes something (an operation's words, the `config`, a `migration`): a change at another
  release is refused when the file loads, at the change. They may be left out, except beside a `migration`, which goes to the
  newest of them (05.107). The order the releases are written in has no meaning.
- **06.34** An operation call takes the operation's template on the resolved version.
- **06.35** An operation call on a covered version its operation has no template for is refused with `cannot`, which
  gives the note `not enforced: <tool> <version> cannot <op> (it needs <tool> <release> or later<, before <release>>)`: the
  first later releases that can, else the last ones that could. A template that
  ends at a release (`8.0.0: null`) says that the tool no longer can, or that Forge does not drive it from there.
- **06.36** An operation call on a version the tool file does not cover is refused, with the `not-covered` note
  of 06.29.
- **06.37** A version newer than `releases.tested` is driven as the newest release the file knows. `forge apply` and
  `forge status` report it (06.42).
- **06.38** An operation's words say what a call gives it, by the placeholders they name: `{1}`…`{N}` (its **parameters**,
  the call's first arguments), `{args}` (the arguments after them), `{file}` or `{files}` (one file, or many) and
  `{base}` (the change's base copy). They name the same ones on every release. `stdin: true` says that the operation
  reads a file on its standard input, which `formats: stdin` says already.

  The template's other placeholders are `{scratch}` (the run's scratch directory, which holds the files the operation
  `prepares`, by name, and the `report` its findings are read from), `{cache}` and `{dir}` (the absolute path of the directory the
  operation runs in). `{args}`, `{files}` and
  `{<name>:<flag>}` (06.150) stand for words, so each is a whole word. A `{{`…`}}` span is literal text (a
  Go template's action), never a placeholder. A template that uses any other placeholder, or that does not take from
  a call what the operation's other templates take, is refused when the file loads, naming the placeholder or the
  operation; so is a placeholder, a pattern, a glob, an operation or a data entry that any other text of a tool file,
  a role, an environment or an ecosystem names and that its place does not have.
- **06.160** An operation's template fixes the form of what it prints: a machine format, or the flags that override
  every presentation setting the project's config can make (mypy's `--no-pretty`, `--hide-column-numbers`, …), so
  its findings are read in the same output whatever the project configures. An operation that reads (not a `fix` or
  `formats` one) never writes: its template also passes the flag that turns off the fixes a config can switch on
  (ruff's `--no-fix` against `fix = true`). A server's answer is read by the same
  `findings` as its command line's output, levels included (06.155).
- **06.161** An operation run over a whole unit reads the files git lists there (03.14), never what git ignores (a
  virtual environment, build output): the tool skips ignored paths itself (ruff, ty, black), its template passes the
  flag that makes it (mypy's `--exclude-gitignore`, isort's `--skip-gitignore`), or it is given
  the rule's files (06.71: flake8, sqlfluff); an operation that reads files and has none is not run.
  Forge keeps no list of directories to leave out.
- **06.148** `formats` says which part an operation has when a rule says `format: <tool>` (chapter 04): `check`, `write` or
  `stdin`. A tool declares at most one operation for each, and the one with `stdin` names `{file}`; otherwise the tool file is
  refused when it loads. Run with bytes on stdin and the path they
  are written at as `{file}`, from the directory of the unit it was resolved in, it prints the bytes as the tool formats them. Exit 0 with output is the formatted bytes; any
  other outcome leaves the bytes as they were (10.13).
- **06.39** The caller's first `N` arguments fill `{1}`…`{N}`. The rest fill `{args}`.
- **06.150** Every template may also use `{environment.<value>}`, a value the probe of the unit's environment gave
  (03.69), whichever ecosystem the tool's own package is of (Pyright, an npm package, checks a Python environment),
  and `{<name>}`, a value the tool's `values` section names. A whole word `{<name>:<flag>}` becomes, for each of the
  value's items, the flag followed by the item, and nothing when there is none (`'{environment.interpreter:--python}'`
  → `--python /…/bin/python`; no environment: no words).
- **06.176** A whole word `{unset.<keys>:<word>}` is the word only where the project's configuration of the tool
  (06.56) in the unit's own directory sets none of the keys (a key path among the tool's settings, chapter 04 Formats):
  what a run is told by default never stands in place of what the project says. mypy's `{unset.files|packages|modules:.}`
  checks the whole unit, or what the project's `files` name.
- **06.177** A file the project's configuration of a tool leaves out is left out when the run names it too: the
  template passes the flag that makes the tool's own excludes hold for the files it is given (ruff's `--force-exclude`,
  isort's `--filter-files`); for a tool that has none, `config.excludes` says the `keys` of its settings that hold them
  and how they are written (`by: regex`, an expression found in the path from the config's directory, a `/` before it and
  after a directory; `by: names`, names or paths with wildcards, separated by commas or lines), and Forge does not give it
  these files. A run whose files are all left out has nothing to read.
- **06.178** The project's configuration of a tool decides, whichever the tool. A tool that finds it by itself is given no
  other. One whose run needs a file of Forge's is given it only where the project has none: a whole word
  `{config|<name>}` is the project's config file (06.56), else the file `<name>` that the operation `prepares`. In
  `{<file>|<name>}`, the project's file is the nearest `<file>` from the unit's directory up (trivy's `.trivyignore`,
  which it looks for only where it runs). Forge's own file stands only for what no project may set aside: gitleaks'.
  What such a configuration says of the output (its format, the file it goes to) is not Forge's run's: the run still
  reads every finding, and writes no report into the project.
- **06.151** Each of a tool's `values` is what a program prints: an operation of a tool (`run: <tool>/<op>`, which takes nothing
  of a call) or the words of a command (`run: [word, …]`, its program looked up on the search path), or a list of these, the
  first that answers, even with no item. It is run once per unit and run, from the unit's directory: each non-empty line is an item. It is
  kept across runs in `<state>/facts/` with the identities of what its `kept_by` names, and run again only when one of them
  changed: the files a glob matches (filled as 06.150; a relative glob is the unit directory's or that of a directory above it,
  `~/` the person's home; each segment matches the names on this machine, hidden ones too, in name order), a variable
  (`$NAME`), or every variable of a prefix (`$POETRY_*`). A provider that is unavailable, fails or takes more than 60 seconds gives no item, with the note (kind
  `machine`) `<tool>: <provider> gave nothing (<why>); <tool> runs without it`, once per run. A tool that leads
  back to itself through the providers of its `values` and the launchers of its environments (06.18),
  followed (its own provider included), is a load issue, bundled and project tool files alike: one check over both
  relations, whose issue is `invalid tool: <tool> leads back to itself: <tool> takes <value> from <tool>, <tool> is launched
  (<ecosystem> <manager>) by <tool>, …`.
- **06.152** A server's `configuration` answers its `workspace/configuration`, by section (it is what tsserver, whose
  protocol has no such question, is configured with), and its `initialization_options` are the protocol's. Their
  strings may name the values of 06.150 (`{environment.<value>}`, `{<value>}`), its `files` and `{personal_layer}`, the
  personal layer an invocation of the tool in the unit gets (06.45): a string becomes its text with each value's items,
  and in a list an item that is only `{<name>}` becomes one item per value item. A string naming a value that has none
  is left out with its key. The rendered values, and the personal layer's text, are part of the server's fingerprint
  (06.121).
- **06.40** An operation call with fewer arguments than the operation's parameters is refused when its enforcement loads (chapter 04).
- **06.41** An operation call that names an operation the tool does not declare is refused when its enforcement loads:
  `invalid rule: <tool> has no operation <op>`.
- **06.158** A tool's **span** is the releases its file covers, from `covers` on. A unit's version of a tool, at plan time, is
  the version its dependency on the tool's `package` resolves to (03.25; of several, the first it declares); a workspace member that does not declare the package has its project root's, as in
  06.20. A unit with neither, or whose version cannot be read, is inside.
  A dependency no lock resolves is inside when its declared range allows a version of the span (`isort>=5` is inside
  a span from 5.7.0), and below a `requires` floor only where it allows no version from it (`requires-python >=3.8` is
  not below 3.0.0).
  Every rule that runs the tool or names it (`tools`), its fix with it, every norm that names it (`tools`), and
  every setup that adds or runs it (`add`, `run`), is inactive in the units outside the span; inactive everywhere, its reason is `the project's <tool> is <version>;
  Forge covers <from> and later`. A tool's `requires` widen it: where a unit's version of a
  dependency it requires (its project root's where a member does not declare it) is in none of the versions `requires` gives, the tool is outside its span, with the reason `the project's <name> is
  <version>; Forge's <tool> needs <name> <versions>` (`needs python >=3.0.0`). Python's floor is the dependency `python` (pypi), read from
  `requires-python`, `python_requires` and the Python classifiers. An item of the pack holding a tool file, or of a
  pack below it, that talks about the tool (its id as a word in a rule's `description` or a norm's text) without
  running it names it in `tools`; the loader refuses it otherwise. Only tools with a `package`, `releases` and a `project` entry count:
  no other span can set an item aside, and Forge's pin runs whatever version of the tool the project declares. What names those rules (a setup's or norm's `rules`
  condition, the tool's config layer, 06.59) follows them.
- **06.159** A tool's config is described per release. Where it changes between releases, `config` is
  written by release; apply writes with the `config` of the release the tool resolves to here, the newest one when the
  file does not cover that release or it is not known. The `files` of a `config` whose release is before
  `releases.covers` are the config files of the releases Forge does not drive: a location search (06.56) looks for them after the tool's own in each directory, and one
  found is the project's config (the tool counts as configured, 06.58, and nothing is created, 06.61), which Forge
  does not attach to: apply writes neither Forge's layer nor an include for that directory, and warns
  `<tool>: <file> is the config of <tool> before <from>, which Forge does not attach its settings to; nothing is
  written to it`. A config Forge does not know is never taken for no config: a tool file lists the config files of
  every release it knows of. Whether the project configures the tool in a directory (06.56, 06.58), asked before
  the release is resolved, counts the config of any release the tool describes, so a config apply created for the
  release here keeps counting.
- **06.42** `forge apply` and `forge status` print one line for each problem with the version of a tool that an active
  rule calls in a unit. The hooks print nothing about this:
  - `<tool>: its version could not be read (<why>)`
  - `no Forge tool file covers <tool> <version> (Forge drives <tool> <oldest> and later): <rule ids> not enforced`
    (06.36's note text, without `not enforced: `)
  - `<tool> <version> is newer than the releases Forge's tool file was proven on (up to <tested>): driven as <tested>`
    (compared by major and minor version)
  - `<tool> <version> cannot <op> (it needs <tool> <release> or later<, before <release>>): <rule ids> not enforced` (the
    refusal's note text, 06.35, without `not enforced: `)

### Invocation and usage errors

- **06.43** Every process run of a tool, whether it comes from an enforcement, an audit, a server or a pack
  extension, goes through one runner. The runner constructs the same environment and applies the same rules for usage
  errors and exit statuses everywhere. A run of an operation a running server answers is asked of it there (06.155).
- **06.44** An invocation runs with `NO_COLOR=1`. Its environment also sets the variables in the tool's `env`, and has not those
  whose value there is `null`. In a value, `{home}` is the folder on this machine of the MCP server the tool is (06.138; any
  other tool is refused at load), and `${NAME}` the variable of that name Forge was started with: a secret is
  written so, never as itself; a `${` that is not one's name, closed, is refused at load. A value naming a variable that is
  not set, or is empty, takes its own away.
  Nothing else in the environment differs from what Forge read at startup, except the search path
  (06.23). A server the tool's file declares, a language server or an MCP server, is started with the same variables.
- **06.45** When the tool declares a personal layer argument (`config.flag`) and a personal layer file applies to
  the invocation's directory (06.66), every invocation appends that argument with the layer's path.
- **06.46** Every tool output that Forge reads has its terminal escape sequences removed first (CSI colours and cursor
  moves, OSC hyperlinks and titles).
- **06.47** An exit status that matches `usage.exit`, together with an output that matches `usage.matches`, is a usage error. The
  pattern is read on the whole output, stdout then stderr: `^` and `$` are the ends of a line, `\A` the start of the output.
  `<line>` below is the line it matched on.
  A usage error gives the `not-enforced` note `skipped: <tool> <version> rejected the command (<tool> <words>): <line>`
  and no finding.
- **06.48** The output of an operation that reads its standard input (`stdin: true`, `formats: stdin`) is never read as a usage error.
- **06.49** A tool that cannot be started gives the `missing-tool` note `skipped: <tool> could not run: <error>`.
- **06.50** A process killed by a signal is the `forge-failure` note `<tool> was killed by signal <n>`, never a
  finding. A process stopped by its timeout outside a rule run (a version query, an audit, a setup's operation, a
  server's start) is the `forge-failure` note `<tool> did not finish within <n> s and was stopped`. In a rule run,
  chapter 08 decides alone: an enforcement stopped by its own `timeout` is the finding of 08.31, one stopped because
  the run's budget ran out first is the skip of 08.29; neither is a note of this behaviour.
- **06.165** Outside a rule run (whose times are chapter 08's), a tool process is stopped after: 30 s for a version
  query (06.12), 20 s for a manager asked where a unit's environment is (03), 60 s for one of a tool's `values` (06.151), 15 minutes for an
  installer (06.89) or a pack test case's install (04.83), and 300 s for every other run (an audit, a setup's
  operation, a formatter, pack code's call outside a rule run, a served operation's answer). In a rule run, pack
  code's call is stopped when its action's time left ends (spec 08 Formats, "Action request"). A server's start is
  waited for the start wait of 06.117, and stopped after it as 06.50 says.
- **06.51** An operation named in a shell enforcement's command as `{op:<tool>/<op>}` (04.73) is expanded to its
  resolved command line, shell-quoted, with no argument; the shell runs it as its own child, so the tool's stdout,
  stderr and exit status reach the shell command unchanged. The operation's `findings` are never read there: the shell
  command's output is read as 04.74 says. An operation declared `served` cannot be named there (refused at load): a
  shell runs a command line, which never asks the server (06.155).

### Codes

- **06.52** `codes` lists the codes each release added, under their name of today: that release is the code's `since`. An audit or an operation call that expects a
  code on an older release is refused with `code-too-new`:
  `<code> needs <tool> ≥ <since>; this project has <version>`. The tool's other codes are still enforced. Forge's
  layer (06.59) leaves out a code the installed release does not have, with its options, since that release refuses
  a config naming it; `forge apply` and `forge status` say once per tool `<tool> <version>: <n> of Forge's codes need
  a newer <tool>, left out of its config: <code> ≥ <since>, …`. A rule whose every enforcement is a tool's codes, all
  newer than a unit's version of the tool (06.158; a declared range that allows `<since>` or later may have the
  code), is inactive there with the reason
  `the project's <tool> is <version>; <code> needs <tool> <since> or later` (06.158).
- **06.53** An audit that is refused with `code-too-new` is `unavailable` with the `code-too-new` text alone: neither
  `forge apply` nor `forge status` shows a configuration snippet for it (no text of the tool's settings, such as the
  key `config.codes` names, to add to the config).
- **06.54** `renamed` gives, for each release that renamed codes, their old names and the new ones. A code is written and read
  under the name the installed release uses, the renames of later releases undone; its options go with it. Forge's layer, audit
  examples and findings use the name the installed release uses, and the finding is
  reported under the code's name of today.
- **06.55** A rule that expects a code which the tool's `codes` does not list loads. Such a code is treated as available
  on every covered release.

### Config: files, dialects, layers

- **06.56** A tool's config location for a directory is the first location, in the tool's order, found in that directory
  or in the nearest directory above it, up to the repository root. A file of the tool's own counts when it exists. A
  shared file counts when it has the location's `key` (a key path, read in the file's format, 03.59: `tool.ruff` in
  `pyproject.toml`, `eslintConfig` in `package.json`; in an INI file, a section's name), or, with `always: true`, when it
  exists. A name with `{a,b}` stands for each of these names, in that order; no other wildcard is read there, since the first
  file found is the config. A shared file without the key is passed over: the search goes on, above it too.
- **06.57** Every consumer of "where does the project configure tool T for directory D" gets the same answer from one
  function: setups, audits, the session's personal layer, and pack extensions.
- **06.58** A tool without `config` is treated as configured wherever it runs; so is a tool whose runs can be
  given Forge's layer (`config.flag`), where the project has no config location for it and that layer is written (06.61).
- **06.59** Forge's layer `.forge/tools/<tool>.settings.<extension>` (the extension of `config.create`, else of the tool's
  first config file) holds the settings of `config.starts_with`, followed by the settings snippets of the active enforcements of every rule that the project enforces (chapter 07). Snippets are merged: tables and objects deeply,
  arrays joined with each item once. Forge writes the layer only through its dialect.
- **06.60** Forge's layer is written, and recorded with its hash, by apply (chapter 10). It is never written by a run or a hook.
  Where the dialect can state settings for some files only (`eslint-flat`), a rule's codes are stated for the files of
  its scope (`scope.files` and the names of its language).
- **06.61** For a tool whose config `extends` another file, the include line is the edit that the dialect makes to the
  project's config in each config location where an active rule's enforcement calls the tool. The path is written from
  the config's directory, with `./` before it at the root. Under `create`, apply creates the file that
  `config.create` names with only the include, in a unit that calls the tool and has no location: for a tool with
  `config.flag`, only where the unit uses the tool itself (it depends on the tool's `package`); for any other tool, where
  it applies (06.105). In a unit that has no location and does not use a tool with `config.flag`, the tool is Forge's: no
  project config is created or edited, Forge's layer holds what the rules need (for a tool whose config extends no file
  too), and Forge's runs, audits and type service there are given it with `config.flag` when no personal layer
  applies. The project's own tools are never displaced: a tool Forge prefers reaches the project only through its move
  (05).
- **06.62** The dialect reports, for each location, one of: `already-included`, `edited`, `created`, or `manual` (with
  the reason it cannot edit structurally, such as an `eslint-flat` module that exports no config). A `manual` result is a `config`
  note that shows the line to add.
- **06.63** Detecting the include and following the includes of a config use the same dialect operation as writing it.
  A path is matched whether it is written with or without `./`.
- **06.149** Taking the include (or an owned key) out of a config is the same dialect's operation, from the recorded
  key path and value alone, for every dialect (`yaml` included): the include path leaves the key's list, or the key
  goes, and the tables or objects it leaves empty go too. Where the dialect's own include turns an earlier text into the
  config exactly (a string the include made a list, a line it appended), that earlier
  text is the result, so the config is back byte for byte (10.61). A config the dialect cannot take it out of is a
  `config` note with what to take out by hand. The config's format is then known by its file's extension alone, so a
  tool Forge writes in the config of (it has `extends` or `codes`) whose `files` or `create` name a file whose extension
  says no dialect, or not the first file's, is refused at load.
- **06.64** For a tool whose config extends no file (no `config.extends`), Forge writes each expected code at its place
  (06.145) in the project's config location, proposed as the include setup, and records each key as `included` (10.31).
  The project's other keys are left untouched.
- **06.65** Where codes are added to a list, a key the project can set may replace that list, and hide what Forge's layer
  adds (ruff's `select` and `extend-select`): for a place whose last key starts with `extend-`, the same key without it. When a location sets it,
  apply names it and the list to use instead:
  `<file>: <key> replaces the settings of <Forge's layer>, which it includes, so the project's rules are not enforced: make it <list>`.
- **06.167** `config.codes` also says which codes a config selects, for the checks that ask it (04.52): `selected_by`,
  the keys that hold them, each a whole code or the start of several (`F`); `all`, the word that selects every one;
  `by_default`, the operation of the tool whose `findings` read the codes selected where these keys hold none, asked about the
  config file that is judged, once of each release; a tool that cannot run says none. `all` or `by_default` without `selected_by` is refused at load.
- **06.145** A tool whose codes rules switch on declares where they go: `config.codes`. Apply writes a code at the first
  place (`on_at`) of the first entry whose `matches` fits it (an entry without it takes any), filled with the code and
  the pattern's named groups: the first level of `config.on_when` there, or, for a place written with `+` at its end (a
  list, ruff's `lint.extend-select+`), the code itself added once. A place without `+` needs `on_when`, and one with it
  `extends`: Forge adds to a list only in its own file. Else the tool file is refused at load, as a place naming what is
  neither the code nor a group of its pattern. In an `eslint-flat` layer a plugin's code is stated only for the files of the project's config entries
  that give the plugin, where the plugin has the rule: ESLint refuses a config stating it anywhere else. It is stated
  under the name the entry gives the plugin: the code's own, or another one when the plugin's `meta.name` is that of the
  code's package, or it is the plugin another entry gives under the code's name; findings keep the rule's code. A
  rule of the plugin that reads types (its `meta.docs.requiresTypeChecking`) ends ESLint on a file without type
  information: it is stated only for the files an entry gives some (`parserOptions.projectService`, `project`,
  `program` or `programs`), less those a later entry takes it from. A code no entry gives a plugin for, or no entry
  gives types for, is not run, and the run says so: `<codes> not enforced: the project's eslint config has no plugin
  <plugin> with it`, or `gives no type information`; a rule left with no other code did not run. A rule whose
  `tool` enforcement switches on codes of a tool without `config.codes` is refused
  when it loads.
- **06.146** A code's options (04.127) go where the `options_at` of the `config.codes` entry that placed the
  code says, filled as its place is (ESLint `rules.{code}.1`, Biome `linter.rules.{group}.{name}.options`). Apply writes the options there as the rule gives them, after the code's
  level; a list index under the level makes the level the list's first item (`[<level>, <options>]`). A rule that
  gives options for a tool none of whose entries has `options_at` is refused when it loads.
- **06.147** Values Forge writes into a config (levels, options, settings) keep their own types
  in the file's dialect: a YAML number or boolean is a TOML or JSON number or boolean, never a quoted string.
- **06.66** A person's personal layer for directory D is the file `.forge/personal/tools/<dir>/<tool>.settings.<extension>` of D's
  nearest config location directory, `<dir>/` left out at the root. Forge's runs, audits and the
  session all use this same lookup.
- **06.67** For a tool whose config extends another file, the personal layer extends the project's config at that
  location, written by the dialect with a path relative to the layer. For another, it is a copy of the project's config
  with the person's codes switched on. Where the project has no location (06.61), Forge's layer stands for the project's
  config. Apply writes it again on every run.
- **06.68** Apply writes a personal layer only while some rule that the person enforces (chapter 07) needs it, and removes the
  layer otherwise.
- **06.69** A tool that declares `config.variable` gets that variable set to the root personal layer's path in the
  agent's session (09.27). A tool that declares only `config.flag` has it given to the agent in the
  SessionStart context (09.27). A tool that declares neither takes no personal layer: its personal rules are a
  `config` note, and they are not enforced.

### Reading output

- **06.70** An operation that says its `findings` (`operations.<op>.findings`) has its output turned into findings. The
  run passes no raw output to the agent. An operation whose output is read as another's names it (`findings: lint`).
- **06.71** An operation that reads files (its template names `{file}` or `{files}`, or it has `copies` or
  `in_each: directory`) is given those the run has for it, else the rule's in the unit; when the call's own arguments
  say what to read (`{args}`), none but those. `reads` keeps of them the ones whose name matches. With none left, it
  does not run, and the rule did not run by it (08.22). It runs once per file (`{file}`), once in each directory of its files
  (`in_each: directory`), else once.
- **06.168** An operation with `in_each: <name>`, a file or a folder (`go.mod`, `app/`; any other text is refused when the tool file loads), checks one project, the one of the directory that holds it, where it
  runs. It runs once in the directory of each project (03.76) the run is about, whether or not that directory is a unit
  (08.72). It is given no files: with `{file}`, `{files}`, `reads` or `copies` the tool
  file is refused when it loads.
- **06.169** `findings: {data: <name>}` reads as the data file `<name>` says, a map of the options of `findings`: `sarif` and `junit`
  are bundled. An option written beside `data` stands for the reader's own; of `fields`, only the fields written do. A tool's
  operation and a rule's shell command say it alike. A data file that reads as `findings` is there for the tools of
  projects: it is not refused when nothing names it (02.38).
- **06.170** `findings.report` names the files that hold a run's output. A name without a `/` (`report.json`, `*.trx`) is in the run's
  `{scratch}`, which it does not name itself. A path is from where the run was made, in the project, `**` any folders: sbt, Maven and Gradle write a file for each
  test class, `**/target/test-reports/*.xml`. Only the files written since the run started are read, each on its own, and their
  findings are added up: a report of an earlier run says nothing. A report named whole that was not written is an empty output;
  a glob may match nothing. One that cannot be read takes nothing from the others: their findings stand, and a `forge-failure`
  note names it, `not checked: <tool>'s report could not be read: <file>: <why>`; where the run is one that could not run (06.73),
  that note says it after what the tool's output does.
- **06.175** A run may have a finding that its output does not name. A file whose copy the run changed or deleted (`copies`), and that no
  finding names, is one, at the file: a tool that only writes says so what it would change. A finding that is none by its level (06.79)
  names its file all the same. A run that failed or could not run (06.73, 06.80)
  has none of these: its copies may be half written. An operation that reads no form of finding
  (`lines`, `gnu`, `json`, `data`) has one, about its run, when it ends with a status of `exits.found`. Its message is `findings.says`, else the
  rule's description; it has no level, and blocks.
- **06.72** A rule's action may take only some codes of an operation (`codes`, chapter 04): the findings of the others
  are left out. Every rule that takes codes of the same run shares it: the operation runs once with the codes of all of
  them, which the files it `prepares` may name (`{code}`). A finding that says the tool could not read the file is taken by
  every rule of the run, whatever its codes, and is reported once (08.50). `findings.unreadable` says which findings these
  are, by the values of their fields (ruff's code `invalid-syntax`, ESLint's message `Parsing error: *`): each field named
  has the value, one of the values, or matches the glob; `""` is a field that was not read. Without it, they are those that
  have no code, when the operation's findings have a `code`.
  A code taken takes those that fall under it, as 06.173 says.
- **06.173** `select` is the words that switch codes on, on the command line of an operation, `{codes}` standing for the codes
  with commas between: `[--only, "{codes}"]`. The `tool` enforcements that name codes of the tool, and the actions that
  take codes of the operation, share one run of it (06.72), told the codes of all of them, each by its name on the
  installed release. A fix is told its rule's alone: those its `codes` names, else those that the rule's `tool` enforcements switch on
  and its actions take of the same tool; never one that a pack switches off (04.47), and with none left it does not run. The words come after the operation's own. No server knows them, so
  the command always runs, and what the project's own configuration selects is another run. Told their codes alone, the tool
  may report one that no rule of the run names: a code may be a group (RuboCop's `Style` is `Style/StringLiterals`, sqlfluff's
  `layout` is `LT01`). A code falls under a group when it goes on after it with a `/`, a `.` or a `:`. It is never dropped, unless a pack switches
  it or its group off (04.47): the rules that name the closest group it falls under have it, else every rule of the run, and it is
  reported once, as 06.72 says of a file that could not be read. An operation whose `prepares` names the codes (06.72) is told them too. A `tool` enforcement runs as
  the rule that runs the tool's operations with `select` for every finding: the first in the unit, else the first of the
  catalog; without one it says `skipped: no rule says how <tool> runs with an operation that takes codes`. It needs no
  configuration of the tool, writes none, takes no `settings`, and is not audited. A `select` that does not name
  `{codes}`, that is in a tool that has `config.codes`, or whose operation reads findings without a `code`, is refused when
  the tool file loads. A code of a tool that has an operation told codes is one word, without a comma, that does not start with `-`: any
  other is refused where a rule names it, or the data it names (04.70) holds it.
- **06.73** `findings.exits` says what the exit status means. `ok`: the tool checked, whatever it found: its output is
  read, and it may contain nothing. `found`: the tool found something; when nothing is read in that case, the tool could
  not run. No status is in both. Any other status means the tool could not run, which gives the `forge-failure` note `not checked: <tool>
  could not run[ on <file>| in <dir>] (exit <status>: <why>)`, `on` for a run on one file, `in` for one in a
  directory. An `ok` output that cannot be read gives `not checked: <tool>'s report could not be read: <why>`. Without
  `exits`, 06.80 holds.
  Its `<why>` is what the tool's output says: the lines the tool's `errors` matches (on stderr, then on stdout; at most 10),
  else the last 5 non-empty lines of stderr, then the last 5 of stdout, joined by ` | `. A rule whose tool a project can make fail has a `fails` case (04.83) checking what that failure says.
  Every failure of a tool's run that Forge reports (an operation without `findings`, a setup's command) reads the same
  way.
- **06.74** Output that a `not_ready` entry of the operation `matches`, on a status that is not `ok`, says that the
  machine or the project is not ready for the tool: it gives the `machine` note `says` and no finding. When an action is several runs (06.71),
  one that could not check, was killed or was stopped (08.31) does not take away what the others found: both are said. A run
  on the base of which a part did not check is not compared with (08.44).
- **06.75** The output (stdout, then stderr; with `findings.within`, only the parts it says, Formats) is
  read against `findings.lines`, a list of forms, in order. A form is tried from the start of each line that is not blank, and may go
  on over the next lines, to the end of the part read; the first that fits takes its lines, which are not read again. `.` stops
  at the end of a line; `\s` and `[^:]` do not, but a `path` or a `name` never holds the end of a line: such a match is none.
  A form's named groups are the finding's fields. With `gnu: true`, a line no pattern takes is a finding when it reads
  `path:line[:column]: message`. The finding's text is `says`: one template of its fields, or
  `{by: <field>, cases: {<value or glob>: <template>}}`, the closest case holding (the value itself, else the glob with the most
  text of its own); without it, the field `message`, else the line. A name in it that is no field read, and a group that nothing reads,
  is refused at load. Seven names of fields and groups are kept for what a finding reads itself: `path`, `line` and `column`, where it is; `dir`,
  the folder a relative `path` starts from (06.77); `code`; `level`, what it weighs (06.79); `message`, its text. A field of another name
  serves `says`, `same_as`, `unreadable` and the paths of the others.
- **06.76** With `findings.json`, the output is a JSON or an XML document. XML is read as the tree JSON is (03.59), from its
  declaration, else from the first line that starts with `<`, to the last line that ends with `>`; it needs the shape of
  `json` as JSON does. It is read in UTF-8: a text that says another encoding and does not read as UTF-8, and elements
  more than 128 deep, are a report that cannot be read. The lines of `findings.lines` are those the tool prints beside its documents (trivy's log
  names the files it cannot parse), and there is no `gnu`. Forge reads the first JSON document in the output (or in the `report` file) that has the
  shape of `json`, trying the first `[` or `{` of the output and then each line that starts with one. `json`
  is a key path (chapter 04 Formats, "Key path") or a list of them, each read: `*` each element of a list or each value of an object. `""` is the
  document itself, as one item. A document has the shape when its first segment holds: `*` a list or an object,
  `<key>` any value at `<key>` (`results.*.messages.*`: an object with `results`), and a condition on it
  (`*[reason=compiler-message]`) one element that meets it. When no document has it and the shape is a list, each line of the
  output that is a JSON document, the others left out, is an element of that list (a tool that prints one document a line);
  a tool that prints none found nothing. `findings.fields` gives each item's fields:
  field name → a key path inside the item (`^<path>` a path inside the object that holds the item:
  the value of the longest leading part of `json` that is not a list, ESLint's `^filePath` for
  `*.messages.*`), `{key}` the key the item was found under: the last one of an object that a `*`, a `"re:"` (its first group when it has one)
  or a `{a,b}` of the path matched, PHPStan's file for `files.*.messages.*`), or a list of paths (the first giving a
  value); a number or a boolean is read as its text. `{<field>}` in a path is what another field of the item is (SARIF's
  `^tool.driver.rules.*[id={code}].defaultConfiguration.level`); a path that names a field without a value gives none, and one
  that names no field, or fields that name one another, are refused at load. Several values of one path are joined with `, `, but a finding is at
  one place, of one level and one code: `dir`, `path`, `line`, `column`, `level` and `code` take the first.
- **06.77** Paths in findings are made relative to the repository: Forge's copy, base and scratch directories are removed,
  then the repository root, then `./`; one that names no file as it is written is tried without `file://` and percent-decoded, in
  every form of output; a path left relative is relative to the finding's field `dir` when it has one (SARIF's
  `originalUriBaseIds`), else to the directory the tool ran in. A path that
  names no file of the repository (absolute elsewhere, or above its root) stays as the tool printed it. This is done
  once, where the output is read: a path from a unit's run is never joined to the unit again. A finding that has a path
  but no line, or the line 0, is about the whole file. One that names no path is about the file of a run on one file; one of a run in a directory
  says that directory.
- **06.78** `findings.counts_from: 0` says that the tool prints lines and columns counted from 0; findings count from 1. A
  server's positions are the protocol's (06.155), whatever it says.
- **06.79** `findings.levels` says what each value of a finding's `level` field does: `blocks` or `advises` (it
  never blocks; 08 says when it is shown); a value may be a glob (`*`: any other). A finding without that field takes
  the run's exit status for its value, else `""`, the value of a finding without a level. A value it does not name is no
  finding. Without `levels`, every finding blocks.
- **06.80** Without `exits`, any status but 0 fails the check: what is read are its findings, and when nothing is, its
  output is the finding (08.47). So does an operation without `findings`, run by a phase enforcement (chapter 08).
- **06.81** An operation that fixes says how its output names a code it fixed (`fixed`, a pattern with the group
  `code`). The note about a file the fix changed names those codes.
- **06.82** `findings.uninstalled` is the form of a message about a module (its group `module`) that is not installed.
  Chapter 08 uses it, with the declared dependencies of the ecosystem of the tool's `package`, to tell a missing
  dependency from an error (08.45).
- **06.83** A rule whose action says `only_new` (chapter 04) takes only the findings the base did not have, wherever they
  are: the same run on the base copy removes those it also had, matched by the fields `findings.same_as` names (`code` and
  `message` without it) and never by line; one that says a file could not be read (06.72), by its file and its message. A field that was not read is the empty text. Each base finding removes at most one
  change finding of equal fields (`[package, code]`: two findings of one package and advisory are one; the
  base's one removes one of them).

### Provisioning

- **06.84** Only a bundled pack's tool file can have a `pin`. The set of pins is fixed when Forge is built.
  Nothing that a repository contains can add a download.
- **06.85** A pin is installed into `<cache>/tools/<tool>/<version>/`. A tool or version name that would leave its
  directory is refused.
- **06.86** Every install holds the lock file `<cache>/tools/<tool>/.<version>.lock`. Once it has the lock it checks the
  install state again, so concurrent processes download and install once.
- **06.87** A release asset is downloaded into a temporary sibling directory, and its sha256 is computed while it streams.
  A mismatch installs nothing, gives the `config` note
  `The downloaded <tool> <version> (<url>) does not match its pinned sha256 <want> (got <got>), so it was not installed`,
  and records the install state `failed`. Nothing is extracted or run before the sha256 matches.
- **06.88** Only the tool's executables (its first of `programs`, and those its pin's `linked` names) are extracted (from
  a `.zip` or a `.tar`, bare or in `.gz`, `.xz` or `.zst`, `.tgz`, `.txz` and `.tzst` being the same; a binary alone, bare or
  compressed so, is taken under the tool's executable name). Every part of a file that was compressed in several is read. A name that
  says another archive (`.tar.bz2`, `.7z`) is refused when the tool file loads. The
  directory is renamed into place, so `<cache>/tools/<tool>/<version>/` exists only when it is complete.
- **06.89** A package pin is installed by the installer for its ecosystem: Forge's own copy, itself provisioned first, or, for a
  tool without a pin (`go`, `gem`), the machine's, found on the search path; without one there,
  `<installer> could not install <tool> <version> (<installer> is not installed on this machine)`. An `installer` in a file
  with neither a `pin` nor the source `path` is refused at load. With `launch`, each of the tool's `programs` that the package has gets a launcher, in `{dir}/bin`,
  so an install that puts one of them there itself fails: `<installer> could not install <tool> <version> (it puts <program> in bin/, …)`. The
  installer runs from the tool directory, with the installer's `args` and `env` (a variable that is `null` is taken away), once its `files` are written there. No project's or person's config for the installer applies.
- **06.91** A package install counts as installed only once its marker is written, and the marker is written last. A
  directory without the marker is `incomplete`. It is removed and installed again when downloads are `allowed`.
- **06.92** An install that leaves no executable gives the `config` note
  `<installer> installed <package> <version> but it has no <program> executable`.
- **06.93** Download errors map to note kinds as follows: network and registry failures are `machine`, a sha256 mismatch
  or a missing executable is `config`, a cache that cannot be written is `forge-failure`, and no asset for the platform
  is `missing-tool`. Every one of them is a note and never fails a check.
- **06.94** A failed install is remembered with its error in the repository's failure memory,
  `<state>/<repo-id>/tools/failures.json` (chapter 12), keyed by tool and version. When downloads are `forbidden`, the
  remembered error is reported without retrying. The next invocation whose downloads are `allowed` tries the install
  again; a success forgets the failure.
- **06.95** Downloads use only `https://`. A redirect can never downgrade to plain HTTP. Certificates use the platform's
  verifier, and `HTTPS_PROXY`, `ALL_PROXY` and `NO_PROXY` are honoured. A download times out after 15 s to connect,
  60 s without data, or 15 minutes in total. A download is at most 512 MiB. A release mirror in Forge's config takes
  every release download (12.54).
- **06.96** An invocation's downloads are the `tool downloads` cell of the run policy of the trigger it runs under
  (08.6, 08.69): `allowed` for `forge check`, `forge apply`, `forge pack test`, `forge serve` and the Stop hook;
  `forbidden` for every other command and hook, the agent's hot path. The server start the SessionStart hook detaches
  is a `forge serve`, so it may download. With `FORGE_NO_DOWNLOAD` set to a non-empty value, downloads are `forbidden`
  whatever the trigger.

- **06.97** When downloads are `forbidden`, no consumer downloads, installs or starts an installer: not resolution, not servers, not
  setups, and not pack extensions.
- **06.98** `forge apply` with `FORGE_NO_DOWNLOAD` set notes
  `Forge's tools were not installed: downloads are turned off (FORGE_NO_DOWNLOAD)`.
- **06.99** `forge apply` installs the pins of every tool that a rule in effect calls (active, and binding everyone or
  this person: one decided `off`, or `personal` and not taken, needs no tool; the lock's `[tools]` lists those of the
  rules binding everyone), of every tool an MCP server it
  sets up (10.32) runs on (the server's tool, and the tools and pins the language servers given to it run or take a file of, 06.123), of every
  tool their `values` come from (06.151), and of every installer they need. It prints `forge: installed <tool> <version>, …` and one note per failure. A failure that is
  shared, that of an installer for the same reason, is noted once.
- **06.100** The executables a pin's `linked` names are linked into `<cache>/path/<tool>/` when the pin is installed;
  anything else at that path (a link, a file) is replaced by the directory. `<cache>/path/` contains nothing else: any
  other entry is removed.
- **06.101** A tool is exposed to a session (chapter 09) only where the project uses it itself. A tool without a pin
  (the project's or the machine's, such as its interpreter) is exposed when an active rule calls one of its
  operations in the session's repository. A pinned tool is exposed where the project configures it: one of its `config.files` is in
  a unit's own directory, with its key (a file in another folder, a test's sample, does not count); a tool that has no `config` and has `path` among its sources, where its pack is active (the
  project's package manager). With `on_path: declared` (a tool that loads plugins, which the pin does not have) neither counts.
  It is exposed too when a unit declares one of its packages as a dependency and its launcher cannot hide
  the copy the project installs: its sources have a `project` entry, or its ecosystem's environments are activated in the
  agent's shell, before the launchers (`activate`, 03.71); a tool that only Forge's rules run (Forge's ruff in a project formatted with
  black, a scanner the project does not configure) is never on the agent's `PATH`. Its launcher directory
  holds one launcher for each of its executables: those its pin links, else its `programs`, else its id. The
  session's `PATH` gets one launcher directory for each exposed tool, in tool id order, before the inherited `PATH`,
  and no empty entry.
- **06.102** A launcher's call resolves the tool in the unit holding the working directory, as a rule's call would
  (06.11–06.29), and runs that executable with the call's words. A call whose words start with an operation's
  leading words (its template's words before the first option or placeholder) gets, right after them, the words of
  each value that template names with a flag (`{<value>:<flag>}`, 06.150), unless the call passes that flag itself.
  The launch is kept for the session plan it was made under (09.18), with the identities of the executable, the unit's
  directory, its environment's directories and the files its `values` are kept by (06.151); a later call runs
  it without planning while they are the same. When Forge cannot run the tool (no repository, the tool unavailable),
  the next executable of that name on the `PATH` outside Forge's launchers runs with the call's words as given; with
  none, the call exits 127.
- **06.103** `forge apply` writes each pin's tool and version into the lock (`[tools]`, chapter 10 Formats); its source and
  its installer's runtime are in the tool files of the Forge the lock pins. `forge status` compares those pins with the
  running Forge's pins. It prints `Tool pins: as this Forge pins them`, or one line for each difference.

### Audit

- **06.104** An audit runs for each `tool` enforcement in effect, only in `forge apply`, `forge status` and
  `forge explain`, at project level. It never runs in a run or a hook. Its results are notes and report lines for the
  person (chapter 11) and never reach the agent.
- **06.105** A rule's tool enforcement (chapter 04) is audited in each unit where the tool applies: the unit has one of the
  tool's config files (`config.files`) at its top, whatever it holds, or it depends on the tool's `package`, or the
  condition `audit.also_when` holds in it (ruff: Python files, and no manifest of another packaging tool). In a monorepo
  the root is audited when it configures the tool, or when it only depends on the tool and no package configures it.
- **06.106** An audit resolves the tool in the unit. When the tool is unavailable, the audit is `skipped`, with the
  reason's text (06.29).
- **06.107** An audit's operation (`audit`) refused with `cannot` or for an uncovered version makes the audit
  `unavailable`. A refusal with `code-too-new` also makes it `unavailable` (06.52).
- **06.108** With `config.codes`, the audit first reads whether the expected code, under the name the tool's release
  gives it (06.54), is on in the config that the tool runs with: printed by an operation (`config.shown_by`), or, where the tool's release has none, read through the dialect from the
  project's config and the files it includes. The file it is asked for is the one the audit judges: the rule's test,
  where 06.109 writes it (its first `match` test, else its first `no_match` one; of a fixture's files, the first in the
  rule's scope), so an override of the config for other paths does not speak for it. What the tool prints is preferred: only the tool knows its overrides and defaults. A
  code is on when its level at its place (`on_at`) is one of `config.on_when`: the levels Forge's runs of the tool block on
  (a warning, for a tool whose warnings they count). A level of `config.as_the_tool_does` leaves the code as the tool has
  it, and says nothing; so do a list of codes and a config that cannot be read whole. A setting of `config.all_off` (a
  linter switched off whole) turns every code off, whatever its level. One printed config serves every rule of the unit whose test is
  written at its place, so the config costs one run of the tool per unit and distinct place, none where it is read. A code that is not on is not tested. If it
  is not on, the audit is `unsatisfied: <code> not on
  at a level that blocks in the config <tool> runs with here: the project's config switches it off, or does not include
  Forge's settings (forge apply says what to change)`.
- **06.109** Each of the rule's `match` and `no_match` tests is handed to the audit's operation: on standard input when it
  reads it (06.48), else as its files, written in the unit. A text is one file, in the directory its rule's test
  names, under a name unique to the audit; a fixture's files are all written, under a directory of its own in the
  deepest directory that holds them. The operation is given those the rule judges (all of them when it judges none): as
  `{file}` or `{files}`, or as the remaining arguments of an operation that takes no files. With `audit.example_config`,
  for a tool that takes its files from a config (tsc), it is given a config file of that text instead, written at the
  unit's top under a name unique to the audit, which names the first of them. What the audits wrote, the directories
  they made included, is removed once every audit has run, so that no tool meets a file as it goes, and when INT, HUP
  or TERM stops the command. Every invocation passes the personal layer when one exists (06.45).
- **06.110** The audit's output is read by the `findings` of its operation (06.75–06.79), which says them, else the tool
  file is refused at load. One that says the tool could not read the test (06.72) makes the audit `skipped`:
  `<tool> could not parse the example: <message>`. JSON output that cannot be read makes it `skipped`: `could not read
  <tool>'s output: <first line>`.
- **06.111** Audit statuses:
  - `satisfied`: every `match` test gets the expected code as an error, and no `no_match` test gets it. A rule of
    settings alone, which names no code, expects any error of its tool (`<expects>` is then `an error`).
  - `unsatisfied: <expects> not reported for: <test>`: a `match` test does not get the code.
  - `unsatisfied: <expects> is only a warning in your <tool> config, and Forge's checks do not block on warnings (e.g. <test>)`:
    a `match` test gets the code only as advice.
  - `unsatisfied: <expects> reported for a no_match test: <test>`: a `no_match` test gets the code.

  Test texts longer than 60 characters are cut to 57 characters followed by `...`. A stricter configuration than
  the rule needs satisfies it.
- **06.112** A rule with no `match` test is audited as `skipped` when no config says whether its codes are on (06.108).
- **06.113** A rule is enforced by its tool when the audit of that tool is `satisfied` in every unit where the tool
  applies. Where it is unsatisfied, the report says the rule is not enforced by the tool, and how (06.111).

### Servers

- **06.114** Every server, whatever its kind, follows one supervision lifecycle:

  | From | Event | To |
  |---|---|---|
  | `absent` | start requested, start lock taken | `starting` |
  | `starting` | ready check passes within the start wait | `ready` (fingerprint) |
  | `starting` | exits, or start wait exceeded | `failed` |
  | `ready` | requested fingerprint differs | stopped → `starting` |
  | `ready` | exits unexpectedly | `starting` (a restart) |
  | any | restarts exceed the restart limit within its window | `gave-up` |
  | `gave-up` | asked for by a session it did not give up in (06.118) | `absent` |
  | `ready` | asked to stop, its last session left, idle limit reached, or its repository or socket is gone | `absent` |

- **06.115** Starters of the same server are serialised by the lock of its supervision record
  (`<state>/<repo-id>/.<server>.supervision.json.lock`, chapter 12), held while the starter changes the record and
  starts the server. The system releases it when its holder exits, so a dead starter never holds it. A server that
  already answers with the wanted fingerprint is used without taking the lock. A holder does everything under the lock
  (its ping, stopping a stale server, the start and its ready check) within one start wait from when it took it, and
  a starter waits for the lock that long and a margin, so it gets the lock and checks again whether another starter
  started the server in the meantime.
- **06.116** A server answering on a socket with another fingerprint is stopped, and a new one is started. A second
  server on a socket where one already answers refuses to start.
- **06.117** Supervision numbers are policy, one table for every server kind:

  | Policy | Value |
  |---|---|
  | start wait | 60 s |
  | restart limit | 5 within 5 min |
  | retry after `failed` | 30 s |
  | idle stop | 30 min without a request or a client; an MCP server also stops with its session |

- **06.118** Each restart and each `gave-up` gives a note (`machine`). A service that ends on its own (06.129) says so in one
  step, under its record's lock: its socket goes and its record is `absent` before its servers stop, so a starter never
  takes its end for a crash. A server that gave up is not started again in that
  session. Another session starts it again: its record names the sessions it gave up in, and a session that registers
  with the type service (06.126) does the same for the language servers it runs. The restarts still count within their
  window, so a server that keeps crashing gives up there at its next crash. A server's notes are part of its state: there is no separate note store, and `forge status` shows them in
  its `servers` section (chapter 11). They are the notes of its supervision record (the newest ten), then those a
  running server gives in its `ping` status (`notes`).
- **06.119** `FORGE_SERVERS=off` switches every server off. No type service, MCP server or language server is
  started by any Forge process, and each one that would have been started is reported `disabled` in `forge status`. The switch is each process's own: it is never written in a
  server's supervision record, so a later process without it starts its servers, and a server that runs is left as it is.
  The servers that would have been started are the plan's: the type service, named `types`, where an active pack's
  tool with a language server runs in some unit; each MCP server the
  project has (10.32), named `mcp-<server>`.
  `forge status` itself never starts a server, with or without `FORGE_SERVERS`.
- **06.120** A server runs the tool it names, resolved through the tool table (06.11), or a launch candidate (06.123),
  under the invocation's downloads (06.96). A server that cannot be resolved stays `failed`, with a note saying why.
- **06.121** A server's fingerprint covers Forge's version, the tool file that declares the server (so its server
  section), the resolved executables and versions, and the configuration that the pack extension computed (chapter 02).
  The type service's covers Forge's version and the repository; each unit it serves has the fingerprint of what its
  servers run with (those, and each server's folder, 06.124), which does not name the unit.
- **06.122** Servers write their logs to `<state>/<repo-id>/<server>.log`. They write nothing in the repository.
- **06.123** Launch candidates are tried in order, each in the project first: it is there when its `package` is installed
  in the unit's environment (03.70) at a version in its range, the package's folder has `file`, and a tool of its
  `runs_on`, when it has some, resolves. When the project has none of them, those of a package that is the tool's own pin, or that says `pinned_by`, are tried in order in
  Forge's copy of the package, the one that tool pins, installed first where downloads are allowed; a `pinned_by` whose tool
  pins no copy of that package is refused at load. `file` is looked for in the package's real folder, its
  links followed, and may lead beside it (`../`), where a package manager puts what the package depends on. It may be a
  glob, each `*` within one name; one that several files match matches none, since which is this machine's is not
  known. When no candidate is there, the note says what is missing: a runtime rather than a file, a file rather
  than another version, and `the project has no typescript package (node_modules/typescript): install the project's
  dependencies` when the package is not installed.

#### The type service

- **06.124** The type service runs once per repository, on `<cache>/types/<repo-id>.sock` (a socket path longer than
  103 bytes is replaced by `$TMPDIR/forge-<16 hex>.sock`). Every request names the unit it is for (`unit`,
  repository-relative; absent: the root). It runs one instance of each server per workspace folder, the server's
  `rootUri`: a server with `opens: repository` opens the repository's directory, so the units share it (a server
  that finds each file's configuration itself, as ruff's does); otherwise it opens the directory of the unit's project
  root (spec 03) when the unit runs in that project's environments, else the unit's own, never a directory above it:
  the members of a workspace with one environment share one instance, and packages with environments of their own
  have one each. Units whose server runs the same command, version, rendered `configuration` and `initialization_options`, layer
  and folder share its instance. The service runs a unit with the configuration a starter hands it in `load` (its
  servers, their configuration and environment, and the files that restart them, 06.128), prepared from the project
  by that starter: the service never reads the project, so a changed configuration reaches it only through the next
  starter's `load`. A `load` whose configuration has another fingerprint than the unit's (its rules, tools or
  environment changed) replaces it: an instance the unit runs differently now starts, and an instance no unit uses any
  more stops; an instance that runs the same is kept. A request naming a unit no `load` handed is answered
  `<unit> is not loaded` (failure `not-loaded`).
- **06.125** The type service starts a unit's servers as soon as the unit is loaded, a server it had started only for
  relayed clients (06.133) included once a loaded unit asks it. A tool's server is the first of its
  `language_server.servers` whose program is a tool, or a file of a package the unit has at a version named: one of
  another version only is passed over, and when none fits the server is `failed` (06.123).
- **06.126** Every starter of the type service (`forge check`, `forge pack test`, `forge serve lsp`, and the one
  SessionStart and the Stop hook launch detached, 09.29) starts it when none answers and `load`s every unit of the plan
  with a file where an active rule asks a code question (chapter 04) or runs an operation a server serves (06.155),
  the run a `tool` enforcement is lent included (04.43), never only some of them: a service restarted after it idled
  or crashed runs every such unit again at its next starter. A plan with no such unit starts no type service at
  `forge check`, `forge pack test`, SessionStart or Stop (only `forge serve lsp` starts it then, 06.133). After an
  edit, the type service is only queried, never started. `forge check`
  registers with the service as a session of its own (`check-<unique name>`), held by the connection that registered it:
  when the connection closes, however the check ends (killed included), the session leaves, so a service no session
  uses stops with the check (06.129).
- **06.127** The type service answers one JSON object per line on each connection, and a connection may carry several
  requests. An unreadable request gets `{"error": "unreadable request: …"}`. A service that stops writes the
  answers to the requests it read before its process ends. Requests are listed in the Formats
  section.
- **06.128** Before each question to a server (a rule's, a code question; a relayed client's request, 06.133, when the
  last look is more than a second old, as a client sends hundreds in a row), the type service looks what changed on
  disk since it last looked, whoever changed it (an edit, a command, a checkout, a person), and tells every running
  server each file by what happened to it: created, edited or deleted (one renamed by case alone is one gone and one
  that came). An LSP server is told in one `workspace/didChangeWatchedFiles`; a document it was shown is shown again as
  it is, or closed when it is gone, and one a client has open stays as the client has it (06.136). One `git status`
  says what differs from HEAD: only those files, and those that differ between two HEADs, are looked at, by what the
  file system says of them (03.65), so no question reads the repository. A link is the file at its own path, changed
  when it leads elsewhere. When `git status` fails, the log says so, and the next look says what changed.
  These restart servers instead, with the configuration their unit's last `load` handed (a configuration the change
  alters reaches the service at the next starter's `load`, 06.124): a changed file of a role marked `type_environment`
  (03.51) of a unit, that unit's; a package that came to or went from a folder the unit's environments (03.66) have
  their packages in, which the folder's own identity says (03.65), that unit's; and what changed being unknown, because
  the last HEAD is gone with its history or there was none and there is one now, all of them.
  Not seen until the servers start again: a file git ignores, other than those packages (a generated module); a package
  installed in a folder that is not, or not yet at the last `load`, an environment of the unit (03.67: one that holds
  nothing the unit declares); the edited target of a link, for what names it by the link's path; a file renamed by case
  alone without git (`mv`); and what changes inside a submodule or another nested repository.
- **06.129** SessionEnd unregisters its session. The last session to leave the type service stops it.
- **06.132** A type service question that times out while its language is loading is `loading`. After an edit this is
  silent. At Stop and in `forge check` it is a note.
- **06.162** A code question is answered file by file. Its asker waits while the answers progress: when a wait ends
  with more files answered than at the previous one, it waits again, until its run's budget; it gives up only when
  nothing was answered meanwhile. A question its asker stopped waiting for is dropped before its next file, so the
  questions after it are not kept waiting behind it.
- **06.163** A code question asks the type of the expression a metavariable binds where the expression is. Where the
  language allows no binding there (Python: a comprehension's first iterable, an annotation), the expression is
  bound to a probe name on a line of its own just before its statement, which the enclosing scope evaluates alike;
  of an unpacked argument (`*f()`), the expression is the one unpacked;
  only a match whose expression can be bound in neither place is `unchecked`. Which bindings fail is read from
  where the syntax errors they add are, at once, never by asking each alone unless an error falls in none.
- **06.164** A file is asked a `type` or `declared` question whose specs all name packages only when it can see one
  of them: it imports the package, a project module that can (followed through its imports), or a module of an
  installed distribution that is or requires (`Requires-Dist`, transitively) one providing it. A file that cannot
  is answered `fails` without its server; a package no installed distribution provides (the standard library's), an
  environment Forge cannot find, or a file it cannot read is asked. A question whose specs all name packages the
  server cannot import where it type-checks the unit (no environment was found, or none of them is installed in it)
  is not asked: its matches are `unchecked` (08.29), with one note per reason, `not checked: <package> cannot be
  imported where Forge type-checks this code (<no environment of it was found | it is not installed in its
  environment>)`, never answered `fails` for a type the server cannot see.
- **06.155** An operation declared with `served` is answered by the tool's language server
  instead of its command line, whatever runs it (a rule, the base of a change, a formatter, pack code, apply, a
  provided value, an audit: each run goes through the one runner, 06.43), when the files it is given are the
  repository's and the running type service has that server for the unit; otherwise its command line runs, and an operation
  without `args`, which only the server can answer, says that it did not check: `not checked: the server of <label> did not
  answer`. It is
  asked of what the command line would read: the files given and the paths among its arguments, from the run's
  directory (a folder: its files; none: the whole project). A served operation takes no option, which no request
  carries (refused at load: a setting is the tool's configuration), and a shell command cannot name it (06.51). The
  texts its `copies` hide are hidden in what the server is shown; only the
  command line runs on copies. `method` is the LSP method:
  `workspace/diagnostic` asks every file's diagnostics, kept for the files and folders asked; `textDocument/diagnostic`
  asks each file's: the files asked, and for a folder or the whole project the files `served.listed_by` names (an
  operation of the tool whose output lines are the files, from the run's directory, or absolute); without it, the files of
  the rule's scope.
  `textDocument/formatting` asks each such file's text as the server formats it (an operation reading stdin: the file
  it names, read as that text): such an operation's output is the formatted text; one that says `findings` has one for
  each file the server would reformat, in path order, with its `path` alone; any other
  writes the files the server would reformat, formatted, and prints nothing. A file asked one by one is shown to the
  server as a document as on disk, and stays shown: each ask
  re-sends the files whose text changed since. Each diagnostic of a file under the run's directory, in path then
  position order, is read by the operation's `findings` as one of the command line's: its fields are `path`, `line` and
  `column` from 1, `level` (LSP's severity: `error`, `warning`, `information`, `hint`), `code` and `message`, its first
  line where the operation reads the lines the command line prints, whole where it reads JSON. The run failed (its status is 1, else 0) when one of them blocks. A `served` of a tool without `language_server`, an operation whose served diagnostics no `findings`
  read, a `listed_by` that is not an operation of the tool,
  and a `listed_by` with `workspace/diagnostic` are refused at load.
- **06.174** `textDocument/diagnostic` takes what a server announces by itself (`textDocument/publishDiagnostics`) as the
  answer, where the server's `initialize` answer has no `diagnosticProvider`: the last announcement for the file since its
  text was shown, of that version when it names one. It is taken, with findings or without, once the server's work has ended
  and it has said nothing for half a second: it may announce first what it has read or found so far. A server that registers `textDocument/diagnostic` after its start
  (`client/registerCapability`) is asked. A server that asks to know of saves is told that the text is the one on disk
  (`textDocument/didSave`). While a server says that it works (`$/progress`), but for what it says of Forge's own question, no
  file is called clean, whether files or the whole repository are asked: its end is waited for, and what was asked meanwhile is
  asked once more. All of this has 5 seconds, less than a question has, and ends when nobody waits for the answer. A server that
  did not settle in that time is waited for no more while it lives: it answers when it is settled already, else the command line
  runs.
- **06.179** `workspace/diagnostic` is asked with the protocol's tokens for partial results and for progress: a server's
  findings are those it streams and those of its answer. A server that says that its work on the question ended and does not
  answer is asked once more: one that only held the question (Pyright, until the next one) answers it then, and from there
  on, while it lives, the end of its work is its answer. No answer in a question's time is none: the command line runs.
- **06.157** A unit has one running server for each tool that has a `language_server`, and it is known by the tool: requests,
  `forge status` and notes name it so. A language's code questions go to the tool of that language whose servers have `code`; its linters each
  run their own.
- **06.156** A served operation's run at the base of a change (chapter 08) asks the same server with each changed file
  shown as the base has it, in memory, then shown as it is on disk again: no copy of the base tree is made. A change
  that adds or deletes a file its tool's server reads (a file of its `language`) runs at a copy of the base tree, since
  a server reads the disk for which files exist; so does a run whose server does not answer.
- **06.143** A server's `code` names the `type-service` code entry (chapter 02) that asks it the language's code
  questions: one declared by the tool's pack or a pack it composes (02.44); naming another kind is refused at load. The
  servers of a tool all have one, or none (refused at load). A server without it is started over LSP and answers
  only the operations it serves (06.155) and the clients relayed to it (06.133); a code question to it fails.

#### LSP clients

- **06.133** `forge serve lsp <language>` relays its stdin and stdout, as an LSP client's, to the type service, which
  it starts (06.115) when none answers. The service relays the client to the root unit's server of the tool an
  MCP server's `languages` gives `<language>` (06.139). A client is served
  whether or not a rule asks for that server: its `relay` hands the service the server's configuration, prepared as a
  unit's (06.124). The service keeps it beside the units', so a later `load` never drops it, and a unit whose server is
  the same shares the instance; one no unit asks starts only when a client is relayed to it. The process ends when its
  client closes its stdin or is gone, without waiting for the service.
- **06.134** A client's `initialize` starts the server when it does not run, and gets the server's `initialize` answer;
  the server was initialized by the service, with what Forge reads of a document as its capabilities, the same for every server, and its entry's `initialization_options` and `configuration`. A
  client's `initialized`, `shutdown`, `exit` and `$/cancelRequest` are not passed on.
- **06.135** A client's requests are sent to the server as the service's own, and each answer, a result or
  the server's error as it wrote it (its code tells a client to ask again), goes back to it with its id. The server's own requests are answered by the service (`workspace/configuration` from its entry's
  `configuration`). Its notifications go to every client that has initialized. A client's messages are taken in turn
  with the service's own questions, so none is answered while the server is shown a change's base (06.156).
- **06.136** The service keeps one text of each document its clients have open: open while any client has it open, a
  change applied, the server shown the whole text. A file it asks of the server itself is shown as on disk (06.155).
- **06.137** A server that stops while clients are relayed to it (it exited, or its type environment changed, 06.128)
  starts again at the next message, is shown the open documents, and sends its notifications to the clients; the
  requests in flight are answered with an error.

#### MCP servers

- **06.138** `forge serve mcp <server>` starts the MCP server the bundled tool `<server>` is (`mcp`): its executable,
  then its `args`, in the repository's folder, with the tool's `env` (06.44). Its own folder on this machine, `{home}`, is
  `<cache>/servers/<tool>/home/`. It
  installs the pin first: `forge serve` runs under `full-report`, whose downloads are `allowed` (06.96). An `mcp` of a
  tool without a pin, or whose pin is a package whose ecosystem's installer has no `run_once`, is refused at load: a machine
  without Forge could not run it (10.32). A pin that is a download is run there by its program's name.
- **06.139** Before each start of the server, `forge serve mcp` writes those of its `files` that are in `{home}`, whole:
  what the server added to one goes. In a file, a line naming `{language}` is written once for each language that holds,
  and one naming `{command}` once for each whose `server` can run here, `{command}` being `forge serve lsp <language>` as a
  JSON list. `{command}` is refused at load in a file of the repository, which is everyone's, and `{name}` in one of
  `{home}`, which every repository shares. A `server` that cannot run, or whose tool the project replaced (06.5), is a note, and the MCP server uses
  its own.
- **06.140** `forge serve mcp` passes lines through between Claude Code and the server. When the server exits during
  the session, it starts it again (06.114), replays the MCP handshake, and answers the calls in flight with an
  error.
- **06.141** The project has an MCP server where the pack of its tool is active and, when it says its `languages`, one of them
  holds. A language of an MCP server holds when its `when` holds in one of the project's units, judged on this
  machine (`installed` is the version the project has, whatever its manifest declares).
- **06.142** What apply writes for an MCP server (its `.mcp.json` entry, `files`) and how hooks treat
  its tools (`tools`) are in 10, 04 (04.97) and 09. `path_inputs` are the inputs naming the files a tool reads or
  changes. `read` lists the tools that read; `edit` maps each tool that edits the file it names to the inputs that
  tell the file's text after the edit: `content`, the whole text; or `old`, the text replaced, `new`, what replaces it,
  `all`, the input that, true, replaces every occurrence, and `if_input`, the values other inputs must have for `old` to
  be the text itself. A tool with none (`{}`), or whose call lacks them, is judged once made (09.50). `content` beside
  `old`, one of `old` and `new` alone, and `all` or `if_input` without them are refused at load.
- **06.144** A tool version a tool file writes (`covers`, `tested`, a release that keys a value) is exact semver
  (`2.16.0`); `2.16` or `v2.16.0` is a load issue (02.55).

## Formats

### `tools/<tool>.yaml`

| Field | Type | Meaning |
|---|---|---|
| `description` | string | One line. |
| `label` | string | Name used in notes for the tool when it is missing, and for its MCP server (06.31). Default: the id after substitution. |
| `source` | list of `project`, `pinned`, `path` | Where the executable comes from, in order (06.17–06.24). Required. |
| `programs` | list | The names its executable can have, tried in order; a pin's executable has the first. `./gradlew` is a file of the repository (06.171). Default: the id. |
| `runs_on` | list of tool | What can run the tool (`[node]`): it is never launched by an environment that runs on another (06.21). |
| `package` | `<ecosystem>:<name>`, or a list | The tool's package, without a version (`npm:@redocly/cli`): a `project` entry uses it (06.18, 06.20), and so do `version.from: package` and the pin. Of several, the project's is the first it has, Forge's the first. |
| `substitutes` | list | Tools that stand in for this one (06.26). |
| `version` | map | How the version is read. |
| `releases` | map | The releases it covers, what was read about them, and the moves between them. Without it, the tool is found and reported, never asked for its version; its operations, if any, are the same on every release (`python`). |
| `operations` | map op → declaration | Required with `releases`. |
| `requires` | list of package | What it works with, each with its versions (chapter 02, Package): `pypi:python >=3.0.0`. A project declaring another version of one puts the tool outside its span (06.158). |
| `preferred` | map tool → `{guide, sources}` | The tool Forge prefers to this one for the same job, and the move to it (05.107). |
| `usage` | map | How it says that its command line is wrong (06.47). Absent: nothing it prints says so. |
| `errors` | regex | The lines that say why it failed (06.73). Absent: the last ones it prints. |
| `env` | map | Variables set for every invocation; `null` takes one away; `${NAME}`, `{home}` (06.44). |
| `codes` | map release → list of codes | The codes each release added, under their name of today (06.52). |
| `renamed` | map release → {old name: new name} | The codes each release renamed (06.54). |
| `config` | map, by release | Where the project configures the tool, and how the settings its rules need are written there (06.159). |
| `audit` | operation or map | How a rule's tool enforcement is audited. |
| `values` | map name → Value, or a list | Values a program prints; of a list, the first that answers (06.151). |
| `pin` | map | The one release Forge installs itself (bundled packs only). |
| `on_path` | `declared` | The pinned tool is on the agent's `PATH` only where the project declares it, for a tool that loads plugins, which the pin does not have (06.101; bundled packs only). |
| `installer` | map | For a tool that installs packages: how it installs one that Forge pins (06.89; bundled packs only). |
| `language_server` | map | The language server the type service runs for it (06.125; bundled packs only). |
| `mcp` | map | The MCP server it is (06.138; bundled packs only). |

```yaml
# packs/python/tools/ruff.yaml (excerpt)
source: [project, pinned]
package: pypi:ruff
```

**Substitute.** `{tool, when}` (a condition, 03).

**`version`.**

| Field | Default | Meaning |
|---|---|---|
| `from` | `output` | `output`: the first `x.y[.z]` printed on stdout or stderr. `package`: the installed package's manifest (06.15). |
| `args` | `[--version]` | Words that print the version (`from: output`). |
| `cached` | `true` | `false`: asked once per run (06.13). |

**`releases`.**

| Field | Meaning |
|---|---|
| `covers` | The oldest release Forge drives. Required. |
| `not_covered` | `absent`: a version outside them counts as if the tool were not there (`not-covered`, 06.28). Without it, the tool is found and its operations are refused. |
| `tested` | The newest release the file was proven on (06.37). Required. |
| `sources` | map release → text: the changelog or release notes read for each release something changes at (06.33). Required beside `migration`. |
| `migration` | `{guide, sources}`, by release: the move from there to the newest release of `sources` (05.107). |

```yaml
# packs/typescript/tools/eslint.yaml (excerpt)
releases:
  covers: 9.0.0
  tested: 10.13.0
  sources:
    0.0.0: "eslint.org/docs/v8.x/use/configure/configuration-files: ..."
    9.0.0: "eslint CHANGELOG.md v9.0.0: flat config is default (#17748)"
    10.0.0: "eslint CHANGELOG.md v10.0.0: remove eslintrc support (#20037); ..."
operations:
  lint: {args: [--max-warnings=0, --ignore-pattern, .forge/, "{args}"]}
```

**Operation declaration.**

| Field | Default | Meaning |
|---|---|---|
| `args` | | Its words, by release (06.38). Left out only beside `served`, where the server alone can answer (06.155). |
| `stdin` | none | `true`: it reads a file on its standard input. Never read as a usage error. `formats: stdin` says so already. |
| `formats` | none | `check`, `write` or `stdin`: its part when a rule says `format: <tool>` (06.148). |
| `program` | the one the tool was found by | Which of `programs` it runs (06.172). |
| `select` | none | The words that switch codes on, after its own: `[--only, "{codes}"]` (06.173). |
| `reads` | every file | Names (globs) of the files it reads, of those it is given (06.71). |
| `in_each` | none | It runs once in each `file` or `directory` of its files (06.71), or in each directory that holds this file or folder (`go.mod`, `app/`): the tool checks one project a run, the one it runs in, and never enters another below (06.168). |
| `prepares` | none | map name → the file of that name in `{scratch}`, written before the run: a text (a line naming `{code}` is written once per code, 06.72) or `{data: <data>.<key>}` (an entry of `data/<data>.yaml`, which must exist) |
| `copies` | none | `true`: it runs from a directory that holds only Forge's copies of its files, so no ignore file or config beside them is read; `{hide: [text]}`: each such text is replaced by as many `x` in the copies. A copy that the run changed is a finding when no other names it (06.175). |
| `not_ready` | none | `[{matches, says}]` (06.74). |
| `findings` | none | How its output becomes findings (below), or the name of the operation of this tool whose findings they are (06.70). |
| `fixed` | none | The form of a line naming a code it fixed: its group `code` (06.81). |
| `served` | none | `method` (an LSP method: `workspace/diagnostic`, `textDocument/diagnostic`, `textDocument/formatting`), `listed_by?` (an operation listing a whole run's files, for a file-by-file ask): the tool's server answers it (06.155). |

`{state_dir}` is the calling rule's state directory (04.131), for any operation.

**`findings`.** Read from `lines` and `gnu`, or from `json` and `fields`, with the `lines` beside the document.

| Field | Default | Meaning |
|---|---|---|
| `within` | all of it | The part of the output that is read, in whole lines: `from` is the line it starts with, and every such line starts one. It ends with the line `through` matches, before the line `until` matches (each: else with the output), or with the line that closes what its first line opens (`balance: "()"`); with `from` alone it is that one line. |
| `lines` | none | A form of a finding in a text, or a list of them (06.75). |
| `data` | none | A reader kept in a data file, by its name; what is written beside it stands for its own (06.169). |
| `gnu` | `false` | `true`: `path:line[:column]: message` is one too (06.75). |
| `json` | none | The key path, or paths, of each finding in a JSON output, one document or one a line (06.76). |
| `fields` | none | map field → key path or paths in it, or `{key}` (06.76). |
| `says` | the field `message` | Its text: a template of its fields, or `{by, cases}` (06.75). |
| `unreadable` | the findings without a code | map field → value, glob or a list of them: the findings that say the tool could not read the file (06.72). |
| `levels` | every finding blocks | map value of `level`, or exit status → `blocks` \| `advises` (06.79). |
| `exits` | any but 0 fails the check | `{ok: [int], found?: [int]}` (06.73, 06.80). |
| `same_as` | `[code, message]` | The fields that say two findings are one (06.83). |
| `counts_from` | `1` | `0`: the tool counts lines and columns from 0 (06.78). |
| `report` | its output | The files that hold the output, read instead: a name or a glob in `{scratch}`, a path with a `/` in the project (06.170). |
| `uninstalled` | none | The form of a message about a module that is not installed: its group `module` (06.82). |

```yaml
# packs/python/tools/ty.yaml (excerpt)
operations:
  typecheck:
    # a warning is advice, and an info (a hint of the server) is no finding
    args:
      [check, --output-format, concise, "{environment.interpreter:--python}",
       "{import_folders:--extra-search-path}", "{args}"]
    served: {method: workspace/diagnostic}
    findings:
      lines:
        - '^(?P<path>[^\s:][^:]*):(?P<line>[0-9]+):(?P<column>[0-9]+): (?P<level>error|warning|info)\[(?P<code>[a-z0-9-]+)\] (?P<message>.*)$'
      levels: {error: blocks, warning: advises}
      exits: {ok: [0], found: [1]}
      uninstalled: "Cannot resolve imported module `(?P<module>[^.`][^`]*)`"
```

**`usage`.** `{exit: [int], matches: <regex>}` (03.61).

**`config`.**

| Field | Meaning |
|---|---|
| `files` | The config files, in the tool's search order: a name, or `{files, key, always?}` for a part of a shared file; `{a,b}` in a name stands for each (06.56). |
| `create` | The file created in a unit that uses the tool and has none. Absent: none is created (06.61). |
| `extends` | The key of the tool's settings that names the file they extend, with `+` at its end when it holds a list (`extends+`); `true`: the config is a module, which imports it. Absent: the codes are written in the project's config itself (06.64). |
| `starts_with` | The settings Forge's layer starts with (06.59). |
| `codes` | One entry or a list of `{matches?, on_at, options_at?, selected_by?, all?, by_default?}` (06.145): the pattern of the codes it is about, the place or places where one is switched on, the place of its options (06.146), the codes a config selects (06.167). |
| `on_when` | The level or levels at which a code blocks in Forge's runs; Forge writes the first (06.108, 06.145). |
| `as_the_tool_does` | The levels that leave a code as the tool has it. `null` among them: what `shown_by` prints does not state every code that is on (06.108). |
| `all_off` | `{<key path>: <value>}`: the settings that switch every code off (06.108). |
| `shown_by` | The operation that prints the config the tool runs with for `{file}`: as JSON, or, when it says its `findings`, the codes that are on, each the `code` of one (06.108). |
| `flag` | The option that gives the tool a config file (06.45, 06.61). |
| `excludes` | `{keys: [<key path>, …], by: regex\|names}`: the settings that leave files out, for a tool with no flag that applies them to the files it is given (06.177). |
| `variable` | The environment variable that gives it one (06.69). |

A place in `codes` is a key path (chapter 04 Formats) of plain names, from the tool's own settings. A name may hold
`{code}`, the code, or `{<group>}`, a named group of `matches`; one that holds `.` is quoted
(`rules."{plugin}.{name}"`).

```yaml
# packs/python/tools/ruff.yaml (excerpt)
config:
  files: [.ruff.toml, ruff.toml, {files: pyproject.toml, key: tool.ruff}]
  create: ruff.toml
  extends: extend
  codes:
    on_at: lint.extend-select+
    selected_by: [lint.select|select, lint.extend-select|extend-select]
    all: ALL
    by_default: defaults
  shown_by: settings
  flag: --config
```

**`audit`.** The operation run on each test, whose `findings` read it (06.110), or:

| Field | Meaning |
|---|---|
| `op` | That operation. |
| `also_when` | A condition (03): where the tool applies besides the units with one of its config files or its package (06.105). |
| `example_config` | `{<file>: <text>}`, one entry: the config file written to name a test (06.109). |

**Value.** `{run: <tool>/<op> | [word], kept_by?: [glob | $VARIABLE | $PREFIX_*]}` (06.151): each non-empty line it prints is one
item. The tool and its operation are checked when the file loads, like an operation call (06.40, 06.41).

```yaml
# packs/python/tools/ty.yaml (excerpt)
values:
  import_folders:
    run: pep660-static/folders
    kept_by: ['{environment.packages}/*.pth', '{environment.packages}/__editable__*']
```

**`pin`.** Its own release, a download for each platform (`url` with `assets`), or, without them, the tool's `package`.

| Field | Meaning |
|---|---|
| `version` | The release. Required. |
| `url` | An `https://` directory ending in `/`. `{version}` is the release. |
| `assets` | `{<platform>: {file, sha256}}`: the download for each platform, `file` under `url` (`{version}` too). Platforms: `Linux-x86_64`, `Linux-aarch64`, `Darwin-arm64`, `Darwin-x86_64`, plus optional `-musl` keys. |
| `linked` | Executables linked into `<cache>/path/<tool>/`, which the tools Forge starts find by name (06.100). |

sha256 values are 64 lowercase hex digits.

```yaml
# packs/python/uv/tools/uv.yaml (excerpt)
pin:
  version: "0.12.17"
  url: https://github.com/astral-sh/uv/releases/download/{version}/
  assets:
    Darwin-arm64: {file: uv-aarch64-apple-darwin.tar.gz, sha256: …}
  linked: [uv, uvx]
```

**`installer`.** How the tool installs one package that Forge pins, away from the project's settings (06.89).
Placeholders: see Placeholders below.

| Field | Meaning |
|---|---|
| `ecosystem` | The packages it installs: `pypi`, `npm`. Required. |
| `args` | Its words to install one package. Required. |
| `env` | Variables set for it; `null` takes away one of the person's or the project's environment. |
| `files` | Files written in the install directory before it runs, by name. |
| `program` | Where it puts the package's executable. Required. |
| `launch` | The words that run that executable, when it does not run by itself. |
| `run_once` | The words that run a package's executable where Forge is not installed, its arguments following (10.32). |

**`language_server`.** A server a project's tool file cannot declare (06.4).

| Field | Meaning |
|---|---|
| `language` | The language, or languages, whose files it reads, each shown to it under the name the ecosystem of the language gives it in the protocol (`languages.<name>.ids`, chapter 03); `"*"`: every file. Required. |
| `servers` | The servers it can be by name, in order: the first whose program is of a version the project has (06.125). Notes name it by the tool's `label`. Required. |
| `tests` | The project that tests of rules asking it run in: `deps`, packages every case has, each at one version (`npm:typescript 5.9.3`); `files`, `{<path>: <text>}`. A case's own packages and files come first. |

Each of `servers`:

| Field | Meaning |
|---|---|
| `code` | The `type-service` code that asks it the language's code questions (06.143). |
| `run` | What runs: a tool's id, or launch candidates. Absent: the tool itself. |
| `args` | Its arguments. |
| `files` | `{<name>: launch candidates}`: files its `args`, `configuration` and `initialization_options` name (`{<name>}`). |
| `opens` | The folder it opens: `unit` (the default) or `repository` (06.124). |
| `configuration` | Its settings, by section (06.152). |
| `initialization_options` | The protocol's `initializationOptions` (06.152). |

**Launch candidates.** One, or a list tried in order (06.123): `{package: <package>, file, runs_on?, pinned_by?}`.
`file` is in the package's folder and may be a glob; `runs_on` lists the tools that can run it, absent when it runs by
itself; `pinned_by` is the tool whose pin is Forge's copy of the package, for a project that has none, left out when it is
this tool's own.

```yaml
# packs/typescript/tools/tsc.yaml (excerpt)
language_server:
  language: typescript
  servers:
    tsserver:
      code: tsserver
      run: {package: npm:typescript <7.0.0-0, file: lib/tsserver.js, runs_on: [node, bun]}
```

**`mcp`.** Its name in `.mcp.json` and in `forge serve mcp` is the tool's id; notes name it by the tool's `label`.

| Field | Meaning |
|---|---|
| `args` | Its arguments. It starts in the repository's folder. |
| `languages` | Absent: it is set up wherever its pack is active. `{<id>: {when, server?}}`: the languages it can read, by the id it gives them; `when`, where the project has it (06.141); `server`, the tool whose `language_server` Forge gives it (06.139), absent: its own. |
| `files` | `{<path>: <text>}`: its files, in the repository (10.33) or in its own folder on this machine (`{home}/<path>`, 06.139). |
| `state` | The folders it writes in the repository while it runs (10.33). |
| `tools` | Its tools as the agent sees them (06.142): `path_inputs`, `read`, `edit`, `refused: [{tools, says}]`. |

### Placeholders

Every placeholder a tool file may write, by where it is written. In an operation template anything else in braces
is refused at load (06.38).

| Where | Placeholder | Filled with |
|---|---|---|
| operation template (`operations.<op>.args`) | `{1}`…`{N}` | the call's first `N` arguments |
| | `{args}` | the call's remaining arguments |
| | `{file}`, `{files}` | the change's file or files |
| | `{base}` | the change's base copy |
| | `{scratch}`, `{cache}`, `{dir}` | the run's scratch directory (what it `prepares`, its `report`) and cache directory, the directory the operation runs in (absolute) (06.38) |
| | `{state_dir}` | the calling rule's state directory (04.131) |
| | `{environment.<value>}`, `{<value>}`, and as a whole word `{<name>:<flag>}` | the tool's values in the unit (06.150) |
| | `{unset.<keys>:<word>}`, a whole word | the word, unless the project's configuration sets one of the keys (06.176) |
| | `{config\|<name>}`, `{<file>\|<name>}`, a whole word | the project's file, else the prepared one (06.178) |
| `pin` (`url`, `assets.*.file`) | `{version}` | the pin |
| `installer` (`args`, `env`, `files`, `program`) | `{dir}` | the pin's install directory |
| | `{tools}` | the installer's shared cache and runtimes (`<cache>/tools/.shared/<installer>/`) |
| | `{package}`, `{version}`, `{program}` | the package, the pin, the name of the package's executable |
| `installer.launch` | `{installer}` | the installer's executable |
| | `{dir}` | the pin's install directory |
| | `{path}` | where the package's executable was installed |
| `config.codes[].on_at`, `options_at` | `{code}`, the named groups of the entry's `matches` | the code and its parts (06.145, 06.146) |
| `audit.example_config` | `{unique}` (in the file's name), `{file}` (in its text) | a name no other file has, the test's file (06.109) |
| operation `prepares.<name>` | `{code}` | a code the call takes: a line naming it is written once per code |
| operation `findings.says` | a field its findings are read with | the finding's field (06.75) |
| operation `not_ready[].says` | `{tool}`, `{file}`, `{dir}`, `{why}` | the tool, the file of a run on one file, the run's directory, why it failed (06.73) |
| `installer.run_once` | `{package}`, `{version}`, `{program}` | the package, the pin, the name of its executable (10.32) |
| `language_server.servers[]` `args`, `configuration`, `initialization_options` | `{<name>}`, the values of 06.150, `{personal_layer}` | the server's `files` and the tool's values (06.152) |
| `env` | `{home}` | the folder on this machine of the MCP server the tool is (06.44); `${NAME}` is the machine's variable |
| `mcp.files` | `{name}`, `{languages}` | the repository's name and the languages that hold, as JSON (10.32) |
| | `{language}`, `{command}` | a language that holds, and the command of Forge's language server for it as JSON: their line is written once for each (06.139) |

### Type service requests

| `op` | Fields | Answer |
|---|---|---|
| `ping` | | `status`: pid, root, `unit` (repository-relative), fingerprint, running servers with versions, by tool, those that failed and why, those that load, session count, notes (06.118); without `unit`, the service's own fingerprint and all its servers |
| `load` | `config`: the unit's configuration, as its starter prepared it | `status` of the unit, replaced when its fingerprint was another (06.124) |
| `register`, `unregister` | `session`; `register` also `held: true` (the session leaves when this connection closes, 06.126) | `status`; `stopping: true` when the last session left |
| `types` | `tool`, `matches` | `verdicts`: `holds` \| `fails` \| `unchecked`, with `why` |
| `diagnostics` | `tool`, `files` (path, base copy) | `diagnostics`: the errors that the change added |
| `served` | `tool` (06.157), `asked`: `ask` (the LSP method; absent: `workspace/diagnostic`), `files` (repository-relative or absolute), `overlay` (path, text) | `served`: each file (absolute) with its LSP diagnostics, or asked its formatting its formatted text where it differs, the overlay's files read as their texts (06.155, 06.156) |
| `restart` | | servers stop; the next question starts them |
| `stop` | | answered once the servers have exited |
| `relay` | `language` (a language of an MCP server, 06.133), `config`: the configuration of its server, as the client's starter prepared it (06.133) | nothing; then the connection carries `Content-Length` framed LSP messages both ways (06.133) |

Every request may name its `unit` (06.124; absent: the root). An answer that fails has `error` (for the person) and `failure`, its kind: `unreadable` (06.127),
`failed` (the tool's server failed or did not start), `no-server` (the unit has none of that tool), `not-loaded` (no starter handed the service the unit, 06.124: the next starter loads it), `stopping`.

### `commands/<cmd>.yaml`

| Field | Meaning |
|---|---|
| `names` | Other command names that share this model (`bash`, `zsh` for `sh`). `{version}` at the end stands for digits and dots: `python{version}` is `python3.12`. |
| `ecosystem` | The ecosystem whose packages it installs or runs (chapter 03): its manager owns them, its environment is where they are. |
| `environment` | Which environment it installs into: `its-folder`, the one its own file is in when it is run by a path; `$NAME`, the one that variable names. |
| `local` | Argument prefixes that name a local package (`file:`, `link:`). |
| `does` | What it does. Beside `subcommands`, what it does alone: with no word after it, and only options listed here (`yarn --immutable`, `yarn --cwd web`). |
| `downloads` | For `does: exec` and `create`: `always`, or the modules it downloads (`['npm:*']`; it then runs modules, and any other is a local one). Left out, it downloads what is not installed. |
| `options` | Its options by kind; beside `subcommands`, those before the subcommand. They may start with `+` when one listed does (`+o`). |
| `options_combine` | `false`: letters after one dash are one option (`node -pe`). Left out, each is an option (`-yp` is `-y -p`). |
| `operands` | What the words after its options are, in order. Beside `subcommands`, `[<command>]` says that a word that is no subcommand is the project's binary of that name (`yarn eslint`). The words of an install are its packages; `[<value>]` says that they are none (`go mod download <module>`, `npm ci`). |
| `stdin` | What it reads on its input when it is given no program: a `program` in its own language, or a `shell` command line. |
| `subcommands` | `[{names, does?, downloads?, options?, options_anywhere?, operands?, stdin?}]`: `names` of one or more words (`tool run`); `options_anywhere`: its options may stand after its first operand too, up to `--` (`npm exec biome --package=x`); the others as above. |

**`does`.** `install`, `add`, `sync`, `change`, `tool-install`, `venv`, `run`, `exec`, `create`, `read` (it only
reads the files it names, but for those an `<output>` names, or with a `writes` option or a nested command). A `sync`
that names packages adds them (`bun install zod`), but where `operands` says that its words are none.

**Kinds of option.** One in `<>` takes the next word or `=value`; a bare one takes none.

| Kind | Meaning |
|---|---|
| `<value>` | Its word says nothing more (`--registry x`). |
| `<first-operand>` | It takes the first operand's place: what is after it is read as if that operand had been given (`grep -e x file`, `runuser -u bob cmd`). |
| `<dir>` | The directory the command runs in (`git -C`). |
| `<requirements>` | A requirements file (`pip -r`). |
| `<package>` | A package it fetches (`npx -p`, `uv tool install --with`). |
| `<interpreter>` | The interpreter of the environment it installs into. |
| `<command>` | The command it runs, with the words after it (`python -m`). |
| `<shell>` | A command line it runs (`sh -c`); where the operands are a `<command>`, the words after it belong to that line (`env -S`). |
| `shell` | The operands are a command line it runs (`pnpm exec -c 'a && b'`). |
| `<paths-file>` | A file listing paths (`--pathspec-from-file`). |
| `<output>` | A file the command writes (`git diff --output`). |
| `<editable>`, `editable` | It installs a local package in place: the one it takes (`pip -e x`), or the one named (`uv add --editable`). One given by its address (`-e git+https://…`) is a package like another (04.113). |
| `<elsewhere>`, `elsewhere` | It aims the command at another environment than the project's (`pip --target`, `npm -g`). |
| `inline-program` | The program is given inline, not in a file (`python -c`). |
| `no-op` | The command does nothing (`--dry-run`, `command -v`). |
| `writes` | It changes the files its operands name (`sed -i`). |
| `locked` | It takes the lock as it is (`--frozen-lockfile`). |
| `stdin` | An interpreter reads its program from its input (`sh -s`). |
| `<command>... (;\|+)` | The words after it, up to one of those in the parentheses, are a command it runs (`find -exec`). |

**Operands.** `<value>` (a word that says nothing more; the only one followed by any other), `<command>` (from here on,
another command), `<program>` (a file to run; a path there is a local one; a `<path>...` may follow), `<path>...` (files),
`<output>` (the files it writes, `tee a b`; after `<path>...`, the last of several, or each other's name below it when it is a directory, `cp a b`, not read
when an `<output>` option names it; after a text, the word starting with it, `of=<output>`), `<shell>...` (a command
line, its words joined: `eval`).
