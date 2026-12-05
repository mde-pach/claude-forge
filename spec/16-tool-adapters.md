## 16. Tool adapters

Packs drive external tools, and tools change between releases: options, output formats, rule codes, what an exit status means. A rule that hard-codes one command line breaks on another release, or turns the tool's usage error into a false finding. So a rule says **what** it needs from a tool, and the tool's **adapter** says how the installed release does it, or that it cannot.

### 16.1 What a rule says

- A check command names an operation of a tool, never its command line: `forge_do <tool> <operation> [arguments]` (`forge_do ruff lint {files}`, `forge_do ruff format-check .`). The arguments are the rule's own (paths, `{files}`, `{file}`), never the tool's options.
- A check command that runs an adapted tool itself is rejected when its pack or local rule loads: `invalid rule: run <tool> as "forge_do <tool> <operation>" (§16: its adapter knows how each release does it)`. Text inside single quotes is data and does not count. A package manager or runtime whose other uses are not adapted says which commands count as running it (`direct`): `bun` counts only as `bun install`, `add`, `remove`, `test` and the other package-manager commands, so `bun --no-install -e` stays allowed. The loader reads the adapted tools (the built-in packs' adapters with ranges) and their `direct` patterns from the adapter files themselves (16.2) when Forge is built, so adding an adapter adds its check.
- A `tool` target names the diagnostic code it expects (`expects: S307`), as the tool's current release names it (§11).

### 16.2 Adapter data files

Each adapter is one file, `<pack>/adapters/<tool>.yaml` of the pack that owns the tool (the most specific one: `python/pytest/adapters/pytest.yaml`; a tool of several ecosystems in the most general, `code/adapters/ast-grep.yaml`), parsed with the packs' strict YAML loader (§5) when a command first needs it. Its header comment says where each version boundary is documented. Every adapter is available whatever packs are active. Three sources, one registry:

- the built-in packs' adapters, embedded in the binary. Forge's build lists them with what the loader and the registry read unparsed (`direct`, `runner`, `named`, `run_by`, whether it has ranges, an `audit`, a `session_path`, a `pick`, a `types_engine`, whether it is a tool), and their `commands` (§9.7), so a hook parses only the adapters it runs. Two built-in packs adapting one tool fail the build.
- a local pack's `adapters/<tool>.yaml` (`.forge/packs/<id>/adapters/`): a tool no built-in or other local pack adapts, else `adapter <tool> is also <file>'s; replace an adapter in .forge/adapters/`.
- the project's `.forge/adapters/<tool>.yaml`: adds a tool, or replaces the pack adapter of its name, whole.

A local adapter pins nothing of its own: it has no `provision` section (`invalid adapter: <tool> has a provision section; Forge downloads only what its built-in packs pin (§17)`, even a copy of the built-in adapter's), and its `pinned`, `fallback` and a `pinned` runner are the built-in adapter's, else `invalid adapter: <tool> pins a release Forge does not (§17: …)`. What Forge downloads is the built-in adapters' `provision`, indexed at build time: nothing a repository holds can add to it. A local adapter is validated against the adapter schema (`schemas/adapter.schema.json`, generated from the loader's types) before its fields are read; the built-in ones are, by the test suite. A file named after another tool, one that does not parse, or one the schema refuses stops the commands that load packs, naming the file; `forge_do` leaves it a Forge failure note and runs nothing. Fields:

- `tool`: the tool's name, equal to the file name.
- `verified`: the newest release the adapter is proven on (required with ranges).
- `runner`: where the tool comes from. `project` (the default): the project's own install, in the ecosystems' environments (§5.3: `node_modules/.bin`, then `.venv/bin`, by their `rank`; in a workspace package, then the root's), as their `launchers` say: where `bun.lock` is, only node_modules', run with `bun run --bun <tool>` (a tool whose adapter says `node: true`, Playwright's runner, with the launcher's `node_run`: `bun run <tool>`, on Node's runtime, as under bun's it exits 0 having run nothing); where `uv.lock` is, only the `.venv`'s, never the root's. Then the project's environment of the adapter's `environment` (below). A tool of that environment the project declares (a dependency, optional or in a group, in pyproject.toml) and the environment does not have (pytest, ruff, alembic, sqlfluff, `lint-imports` declared as its package `import-linter`) runs through the ecosystem's `manager` launcher for the place's package manager (`python.pm`, §5; python/uv's): `uv run -q --frozen <tool>` where the project uses uv (its environment, its lock as it is: a check never rewrites `uv.lock`), `uv run -q --isolated <tool>` where its pyproject.toml names no package manager (a temporary environment with the project and its dev group, no lock written, so the project is not switched to uv); with another package manager it is not run, and a tool the project does not declare is left to the adapter's `fallback` (Forge's own release), as uv could not run it. Its version is asked each time (the version cache goes by executable, here the launcher's). `path`: the executable on `PATH` (Terraform, Helm, kubectl, Docker, the package managers). `pinned`: Forge's pinned release from its tool cache (§17).
- `pinned`: Forge's pin. The version is the pin; it is never asked of the binary.
- `provision`: where Forge's pinned copy comes from (§17), a built-in adapter's only; an adapter with `pinned` or `fallback` has one (a test). `version` (default: `pinned`, else `fallback`; given with them, the same), then one source: `release: {url, files, assets}` (`url` an `https://` directory ending in `/`; `files`, the executables kept from the archive, the first the one run, default the tool; `assets` by platform key, each `{file, sha256}`, the four platforms of §17.2 at least; `{version}` in `url` and `file` is the version) or `package: {from, name, binary, sha256}` (`from` `pypi` or `npm`, installed by the pinned tool that `installs` that ecosystem; `binary` default the tool; `sha256` by platform, for a package that repackages an upstream binary). `path`: the executables linked into Forge's PATH directory (§17.6): a release's files, or a package's executable (its `binary`, by default its name). `installs` (uv, Bun): how the tool installs a package of its `ecosystem` into a tool directory: `args` run from that directory, `env`, `unset`, a `manifest` (`{file, text}`) written first, the `bin` it leaves, `launch` (the words of a launcher `bin/<binary>` runs, when the package's executable is a script its runtime runs) and the `runtime` it installs the packages on (`{name, version}`, pinned in `forge.lock`); in their texts `{dir}`, `{tools}`, `{name}`, `{package}`, `{version}`, `{binary}`, `{runtime}`, `{installer}`, `{bin}`. Checked when the adapter is parsed: sha256s are 64 lowercase hex digits, `path` names release files, a package of an ecosystem is the adapter's `packages` entry of it.
- `fallback`: for a project tool, the pinned release Forge runs where the project does not install the tool, with the project's config (ruff, §11.1): a copy found outside the repository (on `PATH`, in an active virtualenv) is the machine's, maybe older than the config, so Forge runs its own release; one in the repository (`.venv`, `node_modules`) or a declared one run through uv is the project's.
- `version_args`: the arguments that print the version (default `--version`). The version is the first `x.y` or `x.y.z` the tool prints on stdout or stderr. With a `packages` entry of an ecosystem that says how an installed package names itself (`ecosystem.yaml`'s `installed`, §5.3: npm's `package.json`, `name`, `version`), the version is read from that manifest instead, found by walking up from the executable's real path (`packages: {npm: knip}`). A version is kept per executable (its path, size and modification time) and asked again when the executable changes; `plugin: true` says it is a CLI plugin's (`docker compose version`), which is installed, upgraded or removed without the executable changing, so it is asked on each run.
- `pick`: the tool is one of several, and the adapter of the project's one drives the check. Rules name the first; `pick` lists the others, each with its conditions, and the first whose conditions all hold drives the check, else the tool itself: `files`, the repository has a file these git pathspecs match (tracked, or untracked and not ignored), and with `contains`, one whose text has it; `missing`, that tool is not on `PATH`. Terraform's: `tofu` where a `*.tofu` file, or a `*.terraform.lock.hcl` naming `registry.opentofu.org/`, is there; kustomize's: `kubectl` (its embedded `kubectl kustomize`) where `kustomize` is not on `PATH`.
- `usage`: how the tool says its command line is wrong: the exit statuses and a POSIX extended regular expression matched on each line of its output (stdout and stderr, colour codes removed). `null` when the tool has no usage signature distinct from its findings.
- `direct`: how a check command that runs the tool itself is recognised (§16.1), when it is not just the tool's name.
- `ranges`: consecutive version ranges, oldest first, without gaps: `from` inclusive, `to` exclusive, the last one open. Each cites its `source` (the changelog or release notes) and gives, for every operation, the arguments after the tool's name, or `null`: this range cannot. The caller's arguments replace the words `{1}`, `{2}`, … by rank and `{args}` (the others); without `{args}` they follow the adapter's words. An operation with a reader (16.5) places its files and Forge's own with its reader's placeholders instead (`{files}`, `{file}`, `{config}`, …).
- `codes`: for a tool with rule codes, the operation that lists the installed release's rules (when the tool has one; Biome has none), and the history of each code Forge's rules expect: the release it is stable from (`since`), and the codes and names the same rule had. The checker reads only `since` (§16.3); the listing operation is not run.
- `environment: pypi`: the tool is found in the project's environment of that ecosystem (its `environment`, §5.3: the active one, `$VIRTUAL_ENV`, its `dir`, `.venv`, then `PATH` by `path_names`, default its name), and run through the ecosystem's launcher as above when the project declares its package. `packages`: its package by ecosystem id (`lint-imports`: `{pypi: import-linter}`, `knip`: `{npm: knip}`); for a pinned tool, its package of an ecosystem with a `run_pinned` is what that runs when Forge's tool cache is not given (PyPI's: the machine's `uvx -q --from <package>==<version> <tool>`, §17).
- `named`: how a check command names it (§8, the tools a check needs): `word` (the default), or `command`, only where a command starts (after `;`, `&`, `|`, `(`, `then`, `do`, `else`, `forge_do`), for a name others take as an argument (`npm` in `--type npm`), or `forge-do`, only as `forge_do <tool>`, for a name common words or other commands have (a local adapter of a tool called `build`): its name is never a shell function of the check's (§6). `run_by`: the calls that run it without naming it (`forge_lock npm`; bun's `forge_do redocly`: Forge's pinned npm tools run through bun).
- `label`: how a missing tool is named to the person (`yarn 2 or later`; default: its name, or its pick's). `present: covered`: it counts as installed only when a range covers its version (Yarn 1 is another tool); default `found`.
- `config`: where a project configures the tool, looked for from the directory up to the repository root as the tool does: `places`, in the tool's order, the first that holds being the project's: each a `file` (the tool's own, `ruff.toml`: it holds whenever it exists), or its INI `section` or TOML `table` in a shared file (`pyproject.toml`'s `tool.ruff`), `always` (the file is the config without it) and `ends_search` (that file without the table ends the search, as ty reads): ruff's `.ruff.toml`, `ruff.toml`, `pyproject.toml`'s `tool.ruff`; pytest's `pytest.ini` and `.pytest.ini` (`[pytest]`, always), `pyproject.toml`'s `tool.pytest`, `tox.ini`'s `[pytest]`, `setup.cfg`'s `[tool:pytest]`. A keys target's `config` (§6.2) and `forge apply`'s pytest setup (§3.5) read them. `unprefixed`: the tool's own files name its tables without the shared file's prefix, so an audit's snippet shown for one drops it. A tool without `config` is configured wherever it is.
- `forge_config`: how the project rules' settings reach the tool (§11.1). `format` (`toml`, `json`, `eslint-flat`: the tool's config and its rules' snippets), `table` (TOML: the snippets' table holding the tool's settings, `tool.ruff`), `base` (what Forge's file starts with), then either `include` (`file`, the name of Forge's file below `.forge/tools/`; `key`, the key of the project's config that names it, `extend`, `extends`, none for an ESLint flat config's import and spread; `list`, the key holds a list; `dot`, the path is written `./…`) or `owned` (for a tool that includes no other file: the `table` of the project's config Forge writes each expected code into, at `level`: ty's `rules`, `"error"`); `replaces` (keys of the project's config that replace what the included file sets, each with the key that adds instead: ruff's `lint.select` → `lint.extend-select`; apply names the change); `create` (the project config Forge creates where the tool is used and configured nowhere); `local_arg` (the option Forge's runs pass with this person's file of their own rules' settings, `.forge/local/tools/<file>`: ruff `--config`, ty `--config-file`, Biome `--config-path`, oxlint and ESLint `-c`; none: the tool takes no local layer, tsc, whose project config is its own argument) and `local_env` (the variable the tool reads that path from, set in the agent's session: `TY_CONFIG_FILE`, `BIOME_CONFIG_PATH`).
- `audit`: the audit of a `tool` target (§11): `op`, `example` (`stdin`, `file`, `files`, or `config: {file, text}`: the example written as one file and named by a config Forge writes beside it, `file` its name (`{stem}` a name of the example's own), `text` its content (`{file}` the example's path): tsc's tsconfig extending the project's), `report` (`codes-json`, `biome-json`, `eslint-json`, `gitlab`, `error-lines`: the output readers are Forge's), `unsatisfied` (the reason it gives), `places` (where the tool applies, §11.1), `effective` (how the config the tool runs with says a code is on, §11.2: `op`, the operation that prints it, `{args}` an empty file of the rule's scope, else Forge reads the project's config and the files its `forge_config.include` key names; `text: {after, until, code}` for a printed list of codes; `at`, each `{code, pointers}`: a code's form and the JSON pointers of its level, `{group}`s filled from the form's named groups; `on`, the levels that block). Only a tool with one can be a `tool` target's.
- `types_engine`: the types engine server this tool is (§15.2: ty's for `python`, tsc's, the project's own TypeScript, for `typescript`), a built-in adapter's only: `engine`, its pack's types `code`, `label`, `server`, `preload`, `watch`, `package`, `runtimes`, `servers` (each with its `version`, `run`, `args`, `protocol`, `languages`, `capabilities`, `configuration`, `configure`) and the `examples` project (§11.4). A server that runs `pinned` runs the adapter's pin, which `forge apply` installs when a rule asks for types.
- `lsp`: how Forge's language-server hub runs the tool for an MCP server's language (§17.8), a built-in adapter's only: `languages` (the MCP server's language ids); `server`, a server of the adapter's own `types_engine` by name, run as the types engine runs it (Forge's pinned tool and its `args`: ty's `ty server`, described once); or `run` and `init` (templates: `{<name>}` the first of `paths.<name>`'s `candidates` that is there: a repository file under a `version` condition (`project`, a `*` matching one directory), Forge's pinned tool's executable or a `file` of its install directory (`tool`), a `program` on the PATH; else the first error installing a tool, else its `missing`).
- `session_path: {facts: {<fact>: [value]}}`: Forge's copy of the tool is put on the agent's PATH at session start where every fact of the repository root has one of the values (§8.2, §17.6); the facts are the built-in ones (§5.4). uv's: `{python.pm: [uv, pyproject, none]}`.
- `ranges` may be absent: a tool Forge finds and reports but drives no operation of (`python`, run by name in check commands). `forge_do` has no adapter for it.
- `commands`: the grammar of the tool's commands, by command name, which the guard reads (§9.7): their options, what their subcommands do (install, add, run, launch, read), the binaries a launcher resolves, the project's package manager a fact names. An adapter with only `commands` (no `ranges`, no `environment`) is a command Forge neither runs nor finds (`git`, `pip`, `coreutils`): it is no tool of the registry (the check commands' tools, the provisioning, the tables below). Forge's build indexes the built-in adapters' commands; a command two adapters declare fails the build, or a local pack's load.
- `mcp`: the tool is an MCP server every session of a project gets (§17.8), a built-in adapter's only, with a `provision: package`: its `.mcp.json` name and label, the languages it serves, its files, how it starts (with and without Forge), its home and the settings Forge writes there, its index and probe, the arguments naming a file, what each of its tools is (`read`, `edit`, `own`, `refused`, `other`), what each edit does to its file, the plugins it conflicts with. Serena's is the one built-in.
- `findings`: by operation, how its output becomes a check's findings (16.5).
- `diagnostics`: how its output names files and failures where a check reads it as diagnostics rather than through a reader (16.5): `lines` (the forms of a line naming a file, a location, a file's block, a failing test), `excerpt` (what a failed run's excerpt shows first) `unresolved` (an unresolved import's line: `pattern` with a group `module`, the `ecosystem` whose declared dependencies may provide it, the `relative` prefix of a module that never is one, §10.4: ty's) and `fixes` (a fix run's summary, from a line matching `start` to an empty line: a line matching `file` names the file, group `path`, the lines matching `code` below it the codes it fixed, group `code`; the note on a file the fix changed names them: ruff's `--show-fixes`).
- `switch_off`: how a pack switches one of its diagnostics off (`tool_off`, §5.2): the name's form (`expects`, a regular expression), the init templates it is written in (`files`), the key path (`path`, `{1}`, `{2}` … the name's parts split at `/`, or the groups of `expects` when it has some) and the `value`. Biome's: `lint/<group>/<name>` → `linter.rules.<group>.<name>` = `"off"` in `biome.json`/`biome.jsonc`; oxlint's: `<plugin>(<rule>)` (the plugins whose code and config name agree) → `rules.<plugin>/<rule>` = `"off"` in `.oxlintrc.json`. A pack's `tool_off` naming a tool without one, or a name of another form, is refused when the packs load.
- `engine`: the operations (`ops`) the repository's running types engine of `lang` settles for a change in the tool's place (§15.8), without starting the tool: the changed files named like `files` (`*.ts`) go to the engine; a changed file named like `whole` (`tsconfig*.json`, `*.d.ts`, `package.json`) reaches the whole project and the tool runs. `line` prints each diagnostic as the tool would (`{path}`, `{line}`, `{column}`, `{code}`, `{message}`), so the check reads the engine's answer as the tool's output.

### 16.3 Selection and notes

`forge_do <tool> <operation> [arguments]` takes the adapter (after its `pick`), finds the tool, reads its version, and takes the range covering that version. Versions compare by their first three numbers. The range's arguments run in the check's directory; once the tool exits, its stdout and stderr are passed on and its exit status is the command's. When the adapter's `engine` covers the operation, `forge_do` first asks the engine (§15.8); the tool runs when it cannot answer.

When it cannot run the operation, `forge_do` exits 0 and leaves a note for the person (§10), tied to the rule. It is never a finding:

| Case | Note kind | Text |
|---|---|---|
| No adapter for the tool | Forge failure | `Forge has no adapter for <tool>` |
| The local adapters do not load | Forge failure | `<file>: <why>` |
| The tool is not installed | missing tool | `skipped: <tool> is not installed` |
| Its version could not be read | missing tool | `skipped: the version of <tool> could not be read` |
| It could not start | missing tool | `skipped: <tool> could not run: <error>` |
| Its range cannot do the operation | not enforced | `not enforced: <tool> <version> cannot <operation> (it needs <tool> <first release that can> or later)` |
| No range covers its version | not enforced | `not enforced: no Forge adapter covers <tool> <version> (Forge drives <tool> <oldest covered> and later)` |
| It rejected the command line (usage error) | not enforced | `skipped: <tool> <version> rejected the command (<tool> <arguments>): <its error line>` |

- A usage error is recognised only for an operation that does not read stdin: the output of a `*-stdin` operation is never read as one.
- Notes never reach the agent. `forge check` prints them after the findings; the hooks record them for `forge status` (§8, §10).
- A release newer than `verified` is driven as the newest range says, and reported (below): a new release neither switches a rule off nor passes unnoticed.

**Versions are facts.** The version of a project or `PATH` tool is asked once per executable and kept in Forge's state (`<state>/facts/tool-versions.json`, §4) until the executable changes: its path, modification time and size, and those of the file it resolves to. The file keeps the 200 most recently used entries, each with the time it was last used (refreshed at most once an hour, so a cache hit rarely writes); a file in another format is an empty cache.

**Report for the person.** `forge apply` (`forge: tool versions (what they cannot do is not enforced):`) and `forge status` (`Tool versions:`; `--json`: `tool_versions`) print one line per finding about the installed tools the active checks run through `forge_do`. SessionStart prints nothing of it: it is the person's to fix.

- `<tool>: its version could not be read`
- `<tool> <version>: no Forge adapter covers it (Forge drives <tool> <oldest> and later): <rule ids> not enforced`
- `<tool> <version> is newer than the releases Forge's adapter was proven on (up to <verified>): driven as <verified>` (compared by major and minor version)
- `<tool> <version> cannot <operation> (it needs <tool> <release> or later): <rule id> not enforced`

**Builtins that run a tool.** A builtin that runs a tool itself (`forge_condor`, `forge_import_linter`, and those that read through an adapter's `findings`: `forge_tflint`, `forge_squawk_alembic`, 16.5) asks the same adapters for the operation, so the cases above are notes for it too. `forge_condor` (`python/no-dead-code`) runs Forge's pinned condor from the tree's root, so that condor reads the project's `[tool.condor]` / `[tool.vulture]`, with Forge's excludes (`.git`, nested worktrees, `.forge`, and the roles `installed-dependencies` and `python-environments`, §15.4: environments, `node_modules`) anchored at the tree and added to the project's, and `.` only when that config names no paths. Every finding in a changed file counts; when it reports something in another file, it runs a second time on a copy of the base holding only `*.py`, `*.pyi` and `pyproject.toml`, and only what the change left unused there counts. A file condor cannot parse in one of the two runs but not the other is a note (`not checked`), since their findings cannot be compared. When the run also has the `python/lint` check and the adapters can run `ruff lint`, condor's unused imports are dropped: ruff's F401 reports them (on the added lines), and the agent reads one finding, not two. A method, and a class nested in a class's body (read from the source's indentation), is advice unless its name is private: a framework calls the methods its base classes declare and reads nested classes (`get_queryset`, Django's `class Meta`), which condor cannot see.

**The project's whole-project tools.** Where the project set them up itself (their config, §13: `typescript/knip`, `typescript/dependency-cruiser`, `python/import-linter`, `code/jscpd`), their rules run the project's own knip, dependency-cruiser, jscpd (`forge_do knip unused`, `forge_do depcruise cruise-json`, `forge_do jscpd duplicates-json`: their adapters' readers, §16.5) and `lint-imports` (`forge_import_linter`), with the project's config, and read their machine-readable report (knip's codeclimate report, dependency-cruiser's JSON result, jscpd's JSON report, import-linter's text report with `COLUMNS` set so a chain is not wrapped). Forge pins none of them and writes no config of theirs: a project without the tool installed gets the `skipped` note and the check passes. They run only in the check stages (Stop, pre-commit, CI): their checks have no `{files}` form, so never after an edit. Each reports on the whole project, so its findings are attributed to the change where they are read (§10.4, §16.5 `attribute`, `forge_check::builtins::whole`): a finding in or about a file the change touched counts (an import of a touched file, a cycle or an import chain through one, the other copy of a duplicate); knip and dependency-cruiser, whose findings can land in a file the change did not touch (an export or a file it left unused, a module it left an orphan), run a second time on the base tree, and only what that run did not report counts. An import chain or a duplicate the change made always holds a module or a copy it touched, so jscpd runs once, and import-linter too unless the report has an entry that names no import (below). What fails follows the project's config: knip's issue types at `error` and dependency-cruiser's rules of `error` severity fail, those at `warn` are advice at Stop, once per turn; every broken import-linter contract chain fails; jscpd's duplicates are advice, and fail when the config fails jscpd on them (`threshold` exceeded, or `exitCode`: jscpd then exits 1). An import-linter entry that names no import (an `acyclic_siblings` contract's package dependency, `.orders -> .billing (1 import)`) cannot be placed in a file: it counts when the change edited the contracts, in CI's full run, and otherwise when `lint-imports` run on the base tree did not report that dependency (compared without its import count); a base tree that cannot be made leaves a `not checked` note. `lint-imports` is a Python tool whose PyPI package is `import-linter`: a project that declares that package without installing it runs it through uv as §16.2 says.

**Codes.** The audit of a `tool` target (§11) whose expected code has a history, on a project tool older than the code's `since`, is `unavailable`: `<code> needs <tool> ≥ <since>; this project has <version>`. It prints no snippet: a code the release does not know would break the project's config. The other codes of the same tool stay enforced.

### 16.4 Adapters

The tables below are generated from the data files: `crates/forge-check/tests/spec_adapters.rs` renders them and fails when this section differs. After an adapter change, regenerate them:

```sh
FORGE_BLESS=1 cargo test -p forge-check --test spec_adapters
```

"Runs" is the runner (§16.2). In the operation tables, "cannot" is a `null` operation.

<!-- generated:adapters -->
<!-- Generated from packs/**/adapters/*.yaml by crates/forge-check/tests/spec_adapters.rs; do not edit. Regenerate: FORGE_BLESS=1 cargo test -p forge-check --test spec_adapters -->

| Tool | Pack | Runs | Version read from | Proven up to | Usage error | Pick |
|---|---|---|---|---|---|---|
| [actionlint](#actionlint) | `github-actions` | Forge's pin `1.7.12` | the pin | `1.7.12` | exit 2, a line matching `^(flag provided but not defined: \|invalid (boolean )?value )` |  |
| [alembic](#alembic) | `python/sqlalchemy/alembic` | the project's own | `alembic --version` | `1.20.1` | exit 2, a line matching `^[^ ]+: error: (unrecognized arguments\|argument \|the following arguments are required)` |  |
| [ast-grep](#ast-grep) | `code` | Forge's pin `0.45.3` | the pin | `0.45.3` | exit 2, a line matching `^For more information, try .--help.` |  |
| [astro](#astro) | `typescript/astro` | the project's own | `astro --version` | `7.4.2` | none (no signature distinct from findings) |  |
| [better-auth](#better-auth) | `typescript/better-auth` | the project's own | `better-auth --version` | `1.7.14` | exit 1, a line matching `^error: (unknown option\|unknown command\|too many arguments\|option .* argument missing\|missing required argument)` |  |
| [biome](#biome) | `typescript` | the project's own | `biome --version` | `2.6.3` | exit 1, a line matching `^(flags/invalid\|Error: )` |  |
| [bun](#bun) | `typescript/bun` | `PATH` | `bun --version` | `1.4.4` | exit 1, a line matching `^error: bun [a-z]+ has no .* flag` |  |
| [condor](#condor) | `python` | Forge's pin `0.3.0` | the pin | `0.3.0` | exit 2, a line matching `^condor: error: ` |  |
| [depcruise](#depcruise) | `typescript/dependency-cruiser` | the project's own | `dependency-cruiser`'s `package.json` | `18.7.2` | exit 1, a line matching `^error: (unknown option\|too many arguments\|option .* argument missing\|missing required argument)` |  |
| [docker](#docker) | `docker/compose` | `PATH` | `docker compose version` | `5.6.1` | exit 1 or 16, a line matching `^unknown (shorthand )?flag: \|^invalid argument .+ flag\|^flag needs an argument` |  |
| [editorconfig-checker](#editorconfig-checker) | `git` | Forge's pin `4.0.2` | the pin | `4.0.2` | exit 2, a line matching `^(flag provided but not defined: \|invalid (boolean )?value )` |  |
| [eslint](#eslint) | `typescript/eslint` | the project's own | `eslint --version` | `10.13.0` | exit 2, a line matching `^Invalid (option .--\|value for option )` |  |
| [gitleaks](#gitleaks) | `secrets` | Forge's pin `8.30.1` | the pin | `8.30.1` | exit 126, a line matching `^Error: unknown (shorthand )?flag` |  |
| [graphql-codegen](#graphql-codegen) | `typescript/graphql-codegen` | the project's own | `@graphql-codegen/cli`'s `package.json` | `7.4.6` | none (no signature distinct from findings) |  |
| [hadolint](#hadolint) | `docker` | Forge's pin `2.15.1` | the pin | `2.15.1` | exit 1, a line matching `^(Invalid (option\|argument) \|option -.*: cannot parse value )` |  |
| [helm](#helm) | `kubernetes/helm` | `PATH` | `helm version --short` | `4.3.1` | exit 1, a line matching `^Error: (unknown (shorthand )?flag\|invalid argument .+ flag\|flag needs an argument)` |  |
| [jest](#jest) | `typescript/jest` | the project's own | `jest --version` | `30.5.2` | exit 1, a line matching `Unrecognized CLI Parameter` |  |
| [jscpd](#jscpd) | `code/jscpd` | the project's own | `jscpd`'s `package.json` | `5.4.3` | exit 1 or 2, a line matching `^error: (unknown option\|unexpected argument) ` |  |
| [knip](#knip) | `typescript/knip` | the project's own | `knip`'s `package.json` | `6.45.1` | exit 1, a line matching `^Unknown option '` |  |
| [kube-linter](#kube-linter) | `kubernetes` | Forge's pin `0.8.3` | the pin | `0.8.3` | exit 1, a line matching `^Error: (unknown (shorthand )?flag\|unknown command\|invalid argument\|invalid format)` |  |
| [kubeconform](#kubeconform) | `kubernetes` | Forge's pin `0.8.0` | the pin | `0.8.0` | exit 1, a line matching `^(flag provided but not defined: \|invalid (boolean )?value \|.outputFormat. must be )` |  |
| [kubectl](#kubectl) | `kubernetes` | `PATH` | `kubectl version --client` | `1.37.2` | exit 1, a line matching `^[Ee]rror: (unknown (shorthand )?flag\|invalid argument .+ flag\|flag needs an argument\|specify one path to kustomization)` |  |
| [kustomize](#kustomize) | `kubernetes/kustomize` | `PATH` | `kustomize version` | `5.8.3` | exit 1, a line matching `^[Ee]rror: (unknown (shorthand )?flag\|invalid argument .+ flag\|flag needs an argument\|specify one path to kustomization)` | `kubectl` where `kustomize` is not on `PATH` |
| [lint-imports](#lint-imports) | `python/import-linter` | the project's own | `lint-imports --version` | `2.16` | exit 2, a line matching `^Try .[^ ]+ (-h\|--help). for help` |  |
| [lockfile-lint](#lockfile-lint) | `typescript/npm` | Forge's pin `5.1.0` | the pin | `5.1.0` | exit 1, a line matching `^Missing required argument` |  |
| [mikro-orm](#mikro-orm) | `typescript/mikro-orm` | the project's own | `mikro-orm --version` | `7.2.5` | exit 1, a line matching `^Unknown arguments?: ` |  |
| [ngc](#ngc) | `typescript/angular` | the project's own | `@angular/compiler-cli`'s `package.json` | `22.2.3` | exit 1, a line matching `error.* TS(5023\|5025): .*Unknown compiler option .--\|error.* TS6044: ` |  |
| [node](#node) | `typescript` | `PATH` | `node --version` | `24.3.0` | none (no signature distinct from findings) |  |
| [npm](#npm) | `typescript/npm` | `PATH` | `npm --version` | `12.2.1` | exit 1, a line matching `^(npm (error\|ERR!) code EUNKNOWNCONFIG\|Unknown command: )` |  |
| [oasdiff](#oasdiff) | `openapi` | Forge's pin `1.33.0` | the pin | `1.33.0` | exit 100, a line matching `^Error: (unknown (shorthand )?flag\|unknown command\|invalid argument)` |  |
| [osv-scanner](#osv-scanner) | `supply-chain` | Forge's pin `2.7.0` | the pin | `2.7.0` | exit 127, a line matching `^Incorrect Usage: ` |  |
| [oxlint](#oxlint) | `typescript/oxlint` | the project's own | `oxlint --version` | `1.90.0` | exit 1, a line matching `^Error: ` |  |
| [playwright](#playwright) | `typescript/playwright` | the project's own | `playwright --version` | `1.64.1` | exit 1, a line matching `^error: unknown option ` |  |
| [pnpm](#pnpm) | `typescript/pnpm` | `PATH` | `pnpm --version` | `12.16.1` | exit 1 or 2, a line matching `(ERROR[^A-Za-z]{1,8}Unknown options?: \|^For more information, try .--help.)` |  |
| [prettier](#prettier) | `typescript/prettier` | the project's own | `prettier --version` | `3.9.10` | exit 1 or 2, a line matching `^\[error\] Invalid --[a-zA-Z-]+ value` |  |
| [prisma](#prisma) | `typescript/prisma` | the project's own | `prisma`'s `package.json` | `7.10.1` | exit 1, a line matching `^(! )?unknown or unexpected option: ` |  |
| [pytest](#pytest) | `python/pytest` | the project's own | `pytest --version` | `9.2.0` | exit 4, a line matching `^(ERROR\|UsageError): usage: ` |  |
| [redocly](#redocly) | `openapi` | Forge's pin `2.62.1` | the pin | `2.62.1` | exit 1, a line matching `^(Unknown arguments?\|Invalid values?):` |  |
| [ruff](#ruff) | `python` | Forge's pin `0.17.1` where the project does not configure it, else the project's own | `ruff --version` | `0.17.3` | exit 2, a line matching `^For more information, try .--help.` |  |
| [spectral](#spectral) | `openapi` | Forge's pin `6.17.0` | the pin | `6.17.0` | exit 1, a line matching `^(Unknown arguments?\|Invalid values?):` |  |
| [sqlfluff](#sqlfluff) | `sql` | the project's own | `sqlfluff --version` | `4.4.0` | exit 2, a line matching `^Try .[^ ]+ [a-z-]+ (-h\|--help). for help` |  |
| [squawk](#squawk) | `sql` | Forge's pin `2.70.0` | the pin | `2.70.0` | exit 2, a line matching `^For more information, try .--help.` |  |
| [terraform](#terraform) | `terraform` | `PATH` | `terraform --version` | `1.17.0` | exit 1, a line matching `flag provided but not defined: \|invalid ([a-z]+ )?value .+ for (flag )?-` | `tofu` where a file matching `*.tofu`; `tofu` where a file matching `*.terraform.lock.hcl` has `registry.opentofu.org/` |
| [tflint](#tflint) | `terraform` | Forge's pin `0.64.0` | the pin | `0.64.0` | exit 1, a line matching `^Failed to parse CLI options; ` |  |
| [tofu](#tofu) | `terraform` | `PATH` | `tofu --version` | `1.13.2` | exit 1, a line matching `flag provided but not defined: \|invalid ([a-z]+ )?value .+ for (flag )?-` |  |
| [trivy](#trivy) | `terraform` | Forge's pin `0.75.0` | the pin | `0.75.0` | exit 1, a line matching `FATAL[[:space:]]+Fatal error[[:space:]]+(unknown (shorthand )?flag\|unknown command\|flag error)` |  |
| [tsc](#tsc) | `typescript` | the project's own | `tsc --version` | `7.0.2` | exit 1, a line matching `^error TS(5023\|5025\|6044\|6046): ` |  |
| [ty](#ty) | `python` | Forge's pin `0.0.86` | the pin | `0.0.86` | exit 2, a line matching `^For more information, try .--help.` |  |
| [typeorm](#typeorm) | `typescript/typeorm` | the project's own | `typeorm version` | `1.1.2` | exit 1, a line matching `^(Unknown arguments?\|Missing required arguments?): ` |  |
| [typeorm-ts-node-commonjs](#typeorm-ts-node-commonjs) | `typescript/typeorm` | the project's own | `typeorm-ts-node-commonjs version` | `1.1.2` | exit 1, a line matching `^(Unknown arguments?\|Missing required arguments?): ` |  |
| [typeorm-ts-node-esm](#typeorm-ts-node-esm) | `typescript/typeorm` | the project's own | `typeorm-ts-node-esm version` | `1.1.2` | exit 1, a line matching `^(Unknown arguments?\|Missing required arguments?): ` |  |
| [uv](#uv) | `python` | `PATH` | `uv --version` | `0.13.6` | exit 2, a line matching `^For more information, try .--help.` |  |
| [vitest](#vitest) | `typescript/vitest` | the project's own | `vitest --version` | `5.0.5` | exit 1, a line matching `^CACError: Unknown option ` |  |
| [vue-tsc](#vue-tsc) | `typescript/vue` | the project's own | `vue-tsc`'s `package.json` | `3.3.13` | exit 1, a line matching `^error TS(5023\|5025\|5072\|5073\|6044\|6046): ` |  |
| [wrangler](#wrangler) | `typescript/cloudflare-workers` | the project's own | `wrangler --version` | `4.155.0` | exit 1, a line matching `ERROR.*Unknown arguments?: ` |  |
| [yarn](#yarn) | `typescript/yarn` | `PATH` | `yarn --version` | `4.18.1` | exit 1, a line matching `(Unknown Syntax Error\|Usage Error)` |  |
| [zizmor](#zizmor) | `github-actions` | Forge's pin `1.30.1` | the pin | `1.30.1` | exit 2, a line matching `^For more information, try .--help.` |  |

57 adapters. Found and reported without an operation: `python` (`python`). Only commands' grammars for the guard (§9.7): `aws` (`safety`), `az` (`azure`), `bat` (`code`), `cdk` (`typescript/aws-cdk`), `conda` (`python`), `coreutils` (`code`), `deno` (`typescript`), `docker-compose` (`docker/compose`), `doctl` (`safety`), `drizzle-kit` (`typescript/drizzle`), `flyctl` (`safety`), `gcloud` (`safety`), `git` (`git`), `grep` (`code`), `hatch` (`python`), `mysql` (`sql`), `pdm` (`python/pdm`), `pip` (`python/pip`), `pipenv` (`python/pipenv`), `pipx` (`python`), `pixi` (`python`), `podman` (`docker`), `poetry` (`python/poetry`), `psql` (`sql`), `pulumi` (`typescript/pulumi`), `railway` (`safety`), `redis-cli` (`safety`), `rg` (`code`), `rye` (`python`), `sed` (`code`), `shell` (`code`). Only where Forge's pinned copy comes from (`provision`, §17): `serena` (`code`), `tflint-ruleset-aws` (`terraform`), `tflint-ruleset-azurerm` (`terraform`), `tflint-ruleset-google` (`terraform`), `typescript` (`typescript`), `typescript-language-server` (`typescript`), `typescript-native` (`typescript`).

#### actionlint

| Operation | 1.7.12 – |
|---|---|
| `lint` | `-shellcheck= -pyflakes= -no-color -format {{range.}}{{.Filepath}}:{{.Line}}:{{.Column}}:{{"\x20"}}{{.Kind}}:{{"\x20"}}{{.Message}}\n{{end}} -config-file {config} {files}` |

- 1.7.12 –: actionlint 1.7.12: https://github.com/rhysd/actionlint/releases/tag/v1.7.12; https://github.com/rhysd/actionlint/blob/v1.7.12/docs/usage.md (Exit status)

#### alembic

| Operation | 1.5.0 – 1.9.0 | 1.9.0 – |
|---|---|---|
| `heads` | `heads` | `heads` |
| `migrations-check` | cannot | `check` |
| `upgrade-sql` | `upgrade {args} --sql` | `upgrade {args} --sql` |

- 1.5.0 – 1.9.0: alembic 1.5.0 sdist alembic/config.py (--version option; not in the changelog); changelog.rst 1.9.0 #724 (alembic check)
- 1.9.0 –: alembic.sqlalchemy.org/en/latest/changelog.html 1.9.0, feature commands #724: Added new Alembic command alembic check

#### ast-grep

| Operation | 0.45.3 – |
|---|---|
| `scan` | `scan --json=stream -c` |
| `scan-meta` | `scan --json=stream --include-metadata -c` |

- 0.45.3 –: ast-grep 0.45.3: https://github.com/ast-grep/ast-grep/releases/tag/0.45.3; ast-grep scan --help

#### astro

| Operation | 1.0.0 – |
|---|---|
| `check` | `check` |

- 1.0.0 –: withastro/astro packages/astro/CHANGELOG-v1.md 1.0.0; CHANGELOG-v3.md 3.0.0 (#8188: astro check needs @astrojs/check and typescript)

#### better-auth

| Operation | 1.0.0 – 1.7.6 | 1.7.6 – |
|---|---|---|
| `schema-check` | cannot | `check schema --config {args}` |

- 1.0.0 – 1.7.6: @better-auth/cli 1.x and auth 1.5.0-1.7.5 have no `check` command; github.com/better-auth/better-auth/releases/tag/v1.7.6 (auth: Added read-only `check` and `check schema` commands, #11314)
- 1.7.6 –: github.com/better-auth/better-auth/releases/tag/v1.7.6, `auth` Features: `check` and `check schema` commands (#11314)

#### biome

| Operation | 1.1.0 – 1.7.0 | 1.7.0 – 1.8.0 | 1.8.0 – 1.9.0 | 1.9.0 – |
|---|---|---|---|---|
| `ci` | `ci --colors=off --max-diagnostics=200` | `ci --colors=off --max-diagnostics=200` | `ci --colors=off --max-diagnostics=200` | `ci --colors=off --max-diagnostics=none` |
| `fix` | `check --colors=off --apply --no-errors-on-unmatched` | `check --colors=off --apply --no-errors-on-unmatched` | `check --colors=off --write --no-errors-on-unmatched` | `check --colors=off --write --no-errors-on-unmatched` |
| `format-stdin` | `format --stdin-file-path {args}` | `format --stdin-file-path {args}` | `format --stdin-file-path {args}` | `format --stdin-file-path {args}` |
| `lint` | `lint --colors=off --max-diagnostics=200` | `lint --colors=off --max-diagnostics=200` | `lint --colors=off --max-diagnostics=200` | `lint --colors=off --max-diagnostics=none` |
| `lint-json` | cannot | `lint --reporter=json --max-diagnostics=50` | `lint --reporter=json --max-diagnostics=50` | `lint --reporter=json --max-diagnostics=50` |

- 1.1.0 – 1.7.0: CHANGELOG_v1.md 1.1.0 (`// biome-ignore`); 1.7.0 (`--reporter=json`)
- 1.7.0 – 1.8.0: CHANGELOG_v1.md 1.7.0: `--reporter=json` and `--reporter=json-pretty`
- 1.8.0 – 1.9.0: CHANGELOG_v1.md 1.8.0: new options `--write`, `--fix` and `--unsafe` (`--apply` deprecated, removed in 2.0.0)
- 1.9.0 –: CHANGELOG_v1.md v1.9.0: `--max-diagnostics` accepts `none`
- Codes: the history of 7 codes Forge's rules expect (§16.3).
- The project rules' settings (§11.1): Forge's `.forge/tools/biome.settings.json`, in the project config's `extends`; created as `biome.json` where there is none.

#### bun

| Operation | 1.0.0 – 1.0.16 | 1.0.16 – 1.1.43 | 1.1.43 – |
|---|---|---|---|
| `lock` | cannot | cannot | `install --lockfile-only --ignore-scripts` |
| `lock-check` | cannot | cannot | `install --frozen-lockfile --lockfile-only` |
| `test-files` | cannot | `test` | `test` |
| `text-lock` | cannot | cannot | `install --save-text-lockfile --frozen-lockfile --lockfile-only` |

- 1.0.0 – 1.0.16: bun 1.0.0–1.0.15 binaries: bun test ./file runs 0 files, exit 0 (release notes silent; fixed in 1.0.16, bun.sh/blog/bun-v1.0.16)
- 1.0.16 – 1.1.43: bun 1.0.16 binary (bun test ./file runs it); bun.com/blog/bun-v1.1.43 (--lockfile-only is new: before, bun install installs)
- 1.1.43 –: bun.com/blog/bun-v1.1.43 (bun install --lockfile-only, #16143); bun.com/blog/bun-v1.4.4 (unknown flags are errors in package-manager commands)
- A check command runs it itself (§16.1) when it matches ``(^\|[;&\|`!{]\|\$\(\|\b(?:then\|do\|else\|exec\|time)\s)\s*bun\s+(?:install\|i\|add\|a\|remove\|rm\|update\|upgrade\|outdated\|link\|unlink\|pm\|test\|ci\|audit\|publish\|patch\|patch-commit\|why\|info)(?=$\|[\s;&\|)`])``.

#### condor

| Operation | 0.3.0 – |
|---|---|
| `dead-code` | `--format json` |

- 0.3.0 –: condor 0.3.0 (same JSON, kinds and exit codes as 0.2.0): condor --help; https://mde-pach.github.io/condor/ (exit codes); CHANGELOG.md

#### depcruise

| Operation | 16.0.0 – |
|---|---|
| `cruise-json` | `--output-type json {files} --config` |

- 16.0.0 –: dependency-cruiser 16.0.0, 16.10.4, 17.0.0, 17.3.10, 18.7.2 (same JSON violations); 16.10 runs on Node.js 24

#### docker

| Operation | 2.0.0 – 2.24.7 | 2.24.7 – 2.35.0 | 2.35.0 – |
|---|---|---|---|
| `validate` | cannot | `compose config --quiet --no-interpolate` | `compose config --quiet --no-interpolate --no-env-resolution` |

- 2.0.0 – 2.24.7: github.com/docker/compose/releases/tag/v2.24.7: restore support for config --no-interpolate (#11556)
- 2.24.7 – 2.35.0: github.com/docker/compose/releases/tag/v2.24.7 (#11556); v2.35.0 (#12665: --no-env-resolution)
- 2.35.0 –: github.com/docker/compose/releases/tag/v2.35.0: Introduce config --no-env-resolution (#12665)

#### editorconfig-checker

| Operation | 4.0.2 – |
|---|---|
| `lint` | `-no-color -format gcc -config {config} {files}` |

- 4.0.2 –: editorconfig-checker 4.0.2: https://github.com/editorconfig-checker/editorconfig-checker/releases/tag/v4.0.2; editorconfig-checker -help

#### eslint

| Operation | 9.0.0 – |
|---|---|
| `lint` | `--max-warnings=0` |
| `lint-files` | `--max-warnings=0 --no-warn-ignored --no-error-on-unmatched-pattern` |
| `lint-json` | `--format json --no-warn-ignored` |
| `settings` | `--print-config {args}` |

- 9.0.0 –: eslint CHANGELOG.md v9.0.0: flat config is default (#17748); v10.0.0: remove eslintrc support (#20037)
- The project rules' settings (§11.1): Forge's `.forge/tools/eslint.config.mjs`, imported and spread by the project's config; created as `eslint.config.mjs` where there is none.

#### gitleaks

| Operation | 8.30.1 – |
|---|---|
| `scan` | `dir --no-banner --no-color --redact -l error --ignore-gitleaks-allow --exit-code 0 --report-format template -c {config} -i {scratch} --report-template {template} --report-path {report} .` |

- 8.30.1 –: gitleaks 8.30.1: https://github.com/gitleaks/gitleaks/releases/tag/v8.30.1; cmd/root.go (exit 126 on an unknown flag); gitleaks dir --help

#### graphql-codegen

| Operation | 2.0.0 – 2.11.0 | 2.11.0 – |
|---|---|---|
| `codegen-check` | cannot | `--check` |

- 2.0.0 – 2.11.0: packages/graphql-codegen-cli/CHANGELOG.md 2.11.0 (fd6be805b): `--check` added; before, it is ignored and the outputs are written
- 2.11.0 –: packages/graphql-codegen-cli/CHANGELOG.md 2.11.0 (fd6be805b): dry-run mode with `--check`

#### hadolint

| Operation | 2.15.1 – |
|---|---|
| `lint` | `--disable-ignore-pragma --no-fail --no-color -f tty -c {config} {files}` |

- 2.15.1 –: hadolint 2.15.1: https://github.com/hadolint/hadolint/releases/tag/v2.15.1; hadolint --help

#### helm

| Operation | 3.0.0 – |
|---|---|
| `lint` | `lint --strict` |
| `template` | `template forge` |

- 3.0.0 –: github.com/helm/helm/releases/tag/v3.0.0 (template NAME CHART; -n is --namespace); v4.0.0 release notes (no change to lint/template invocations, verified)

#### jest

| Operation | 20.0.0 – |
|---|---|
| `test` | `` |
| `test-changed` | `--onlyChanged` |

- 20.0.0 –: jestjs.io/docs/cli (--onlyChanged); verified 20.0.4 to 30.5.2

#### jscpd

| Operation | 3.0.0 – |
|---|---|
| `duplicates-json` | `--reporters json --silent --output {report}` |

- 3.0.0 –: jscpd 3.0.0, 3.5.10, 4.0.0, 4.3.0, 5.0.4, 5.4.3: the same json report (--reporters json --output)

#### knip

| Operation | 5.0.0 – 5.46.0 | 5.46.0 – |
|---|---|---|
| `unused` | cannot | `--reporter codeclimate --no-progress` |

- 5.0.0 – 5.46.0: knip 5.46.0 dist/reporters/codeclimate.js (the codeclimate reporter is new; 5.45.0 cannot load it)
- 5.46.0 –: knip 5.46.0 dist/reporters/codeclimate.js (severity major/minor from the issue type's rule); 6.0.0 prefixes descriptions

#### kube-linter

| Operation | 0.8.3 – |
|---|---|
| `lint` | `lint --format plain --with-color=false --config {config} {files}` |

- 0.8.3 –: kube-linter 0.8.3: https://github.com/stackrox/kube-linter/releases/tag/v0.8.3; kube-linter lint --help

#### kubeconform

| Operation | 0.8.0 – |
|---|---|
| `validate` | `-strict -output json -schema-location default -schema-location https://raw.githubusercontent.com/datreeio/CRDs-catalog/main/{{.Group}}/{{.ResourceKind}}_{{.ResourceAPIVersion}}.json -cache` |

- 0.8.0 –: kubeconform 0.8.0: https://github.com/yannh/kubeconform/releases/tag/v0.8.0; kubeconform -h

#### kubectl

| Operation | 1.21.0 – |
|---|---|
| `build` | `kustomize` |

- 1.21.0 –: kubernetes CHANGELOG/CHANGELOG-1.21.md, Kustomize Updates in Kubectl (v2.0.3 -> v4.0.5, #98946); CHANGELOG-1.14.md #73033 (kubectl kustomize)

#### kustomize

| Operation | 4.0.0 – |
|---|---|
| `build` | `build` |

- 4.0.0 –: kubernetes CHANGELOG-1.21 (Kustomize Updates in Kubectl: v2.0.3 -> v4.0.5); github.com/kubernetes-sigs/kustomize/releases/tag/kustomize%2Fv5.0.0

#### lint-imports

| Operation | 2.11 – |
|---|---|
| `lint` | `--no-cache` |

- 2.11 –: import-linter docs/release_notes.md 2.11 (--version); verified 2.11 and 2.16

#### lockfile-lint

| Operation | 5.1.0 – |
|---|---|
| `lint` | `--type npm --allowed-hosts npm --validate-https --validate-integrity --path {file}` |

- 5.1.0 –: lockfile-lint 5.1.0: https://www.npmjs.com/package/lockfile-lint/v/5.1.0; lockfile-lint --help

#### mikro-orm

| Operation | 5.0.0 – 5.7.11 | 5.7.11 – |
|---|---|---|
| `migrate` | `migration:up` | `migration:up` |
| `migrations-check` | cannot | `migration:check` |

- 5.0.0 – 5.7.11: CHANGELOG.md 5.7.11: cli: expose missing `migration:check` command (#4388)
- 5.7.11 –: CHANGELOG.md 5.7.11: cli: expose missing `migration:check` command (#4388)

#### ngc

| Operation | 9.0.0 – |
|---|---|
| `typecheck` | `-p {args} --noEmit` |

- 9.0.0 –: angular CHANGELOG_ARCHIVE.md 9.0.0: Angular now compiles with Ivy by default (#32219)

#### node

| Operation | 12.2.0 – |
|---|---|
| `eval` | `-e` |

- 12.2.0 –: Node CHANGELOG v12.2.0: module.createRequire (#27405)

#### npm

| Operation | 8.0.0 – 10.5.1 | 10.5.1 – |
|---|---|---|
| `lock` | `install --package-lock-only --ignore-scripts --no-audit --no-fund` | `install --package-lock-only --ignore-scripts --no-audit --no-fund` |
| `lock-check` | `ls --package-lock-only --all` | `ci --dry-run --ignore-scripts --no-audit --no-fund` |

- 8.0.0 – 10.5.1: npm CHANGELOG v8.4.1 (fix(ci): lock file validation, #4363); release/v10 CHANGELOG v10.5.1 (added check for dry-run, #7274): before 10.5.1 ci --dry-run deletes node_modules
- 10.5.1 –: release/v10 CHANGELOG v10.5.1 (added check for dry-run, #7274); CHANGELOG 12.0.0-pre.1 (#9276: unknown flags are errors)
- A check command runs it itself (§16.1) when it matches ``(^\|[;&\|`!{]\|\$\(\|\b(?:then\|do\|else\|exec\|time)\s)\s*npm(?=$\|[\s;&\|)`])``.

#### oasdiff

| Operation | 1.33.0 – |
|---|---|
| `diff` | `breaking {base}/{file} {file} --fail-on ERR --format singleline` |

- 1.33.0 –: oasdiff 1.33.0: https://github.com/oasdiff/oasdiff/releases/tag/v1.33.0; internal/errors.go (exit codes 100-107)

#### osv-scanner

| Operation | 2.7.0 – |
|---|---|
| `scan` | `scan source --format markdown --config {config} -L {file}` |

- 2.7.0 –: osv-scanner 2.7.0: https://github.com/google/osv-scanner/releases/tag/v2.7.0; https://github.com/google/osv-scanner/blob/v2.7.0/docs/output.md (Return Codes)

#### oxlint

| Operation | 1.11.2 – 1.63.0 | 1.63.0 – |
|---|---|---|
| `lint` | `--type-aware --deny-warnings --format unix` | `--type-aware --deny-warnings --format unix` |
| `lint-json` | cannot | `--type-aware --format json` |
| `settings` | cannot | `--print-config` |

- 1.11.2 – 1.63.0: oxc apps/oxlint/CHANGELOG.md 1.11.0 (#12485 `--type-aware`); 1.11.2 (#12984 error when tsgolint cannot spawn)
- 1.63.0 –: oxc apps/oxlint/CHANGELOG.md 1.63.0: Remove eslint prefixes from plugin names in diagnostics (#21806)
- Codes: the history of 6 codes Forge's rules expect (§16.3).
- The project rules' settings (§11.1): Forge's `.forge/tools/oxlintrc.json`, in the project config's `extends`; created as `.oxlintrc.json` where there is none.

#### playwright

| Operation | 1.12.0 – |
|---|---|
| `test` | `test --reporter=line` |

- 1.12.0 –: github.com/microsoft/playwright/releases/tag/v1.12.0: Introducing Playwright Test (`npx playwright test`, #6816)

#### pnpm

| Operation | 8.0.0 – 8.6.12 | 8.6.12 – |
|---|---|---|
| `lock` | `install --lockfile-only --ignore-scripts` | `install --lockfile-only --ignore-scripts` |
| `lock-check` | cannot | `install --frozen-lockfile --lockfile-only` |

- 8.0.0 – 8.6.12: pnpm/CHANGELOG.md 8.6.12 (#6913: --frozen-lockfile --lockfile-only fails on a stale lock); 7.4.1 (#4951)
- 8.6.12 –: pnpm/CHANGELOG.md 8.6.12 (#6913)
- A check command runs it itself (§16.1) when it matches ``(^\|[;&\|`!{]\|\$\(\|\b(?:then\|do\|else\|exec\|time)\s)\s*pnpm(?=$\|[\s;&\|)`])``.

#### prettier

| Operation | 2.1.0 – |
|---|---|
| `format` | `--write --ignore-unknown` |
| `format-check` | `--check` |
| `format-stdin` | `--stdin-filepath {args}` |

- 2.1.0 –: prettier CHANGELOG.md 2.1.0 / prettier.io/blog/2020/08/24/2.1.0.html: `--ignore-unknown` (#8829)

#### prisma

| Operation | 4.0.0 – 7.0.0 | 7.0.0 – |
|---|---|---|
| `migrations-check` | cannot | `migrate diff --from-migrations prisma/migrations --to-schema prisma/schema.prisma --exit-code` |
| `validate` | `validate` | `validate` |

- 4.0.0 – 7.0.0: github.com/prisma/prisma/releases/tag/7.0.0: Removal of `prisma migrate` flags (`--to-schema-datamodel` -> `--to-schema`); shadowDatabaseUrl moved to the config file
- 7.0.0 –: github.com/prisma/prisma/releases/tag/7.0.0: `--[from/to]-schema`; `datasource.shadowDatabaseUrl` in prisma.config.ts

#### pytest

| Operation | 7.0.0 – |
|---|---|
| `test` | `-q` |
| `test-changed` | `-q --testmon` |
| `test-files` | `-q` |

- 7.0.0 –: docs.pytest.org/en/stable/changelog.html pytest 7.0.0 (#8246: --version writes to stdout)

#### redocly

| Operation | 2.62.1 – |
|---|---|
| `lint` | `lint --format=github-actions {files}` |

- 2.62.1 –: @redocly/cli 2.62.1: https://github.com/Redocly/redocly-cli/releases/tag/%40redocly%2Fcli%402.62.1; redocly lint --help

#### ruff

| Operation | 0.1.4 – 0.2.0 | 0.2.0 – 0.16.0 | 0.16.0 – |
|---|---|---|---|
| `fix` | `check --fix --fixable I,UP --show-fixes --output-format text` | `check --fix --fixable I,UP --show-fixes --output-format concise` | `check --fix --fixable I,UP --show-fixes --output-format concise` |
| `format` | `format` | `format` | `format` |
| `format-check` | `format --check` | `format --check` | `format --check --output-format concise` |
| `format-stdin` | `format --stdin-filename {args} -` | `format --stdin-filename {args} -` | `format --stdin-filename {args} -` |
| `lint` | `check --output-format text` | `check --output-format concise` | `check --output-format concise` |
| `lint-json` | `check --output-format json` | `check --output-format json` | `check --output-format json` |
| `lint-json-stdin` | `check --no-cache --no-fix --output-format json --stdin-filename {args} -` | `check --no-cache --no-fix --output-format json --stdin-filename {args} -` | `check --no-cache --no-fix --output-format json --stdin-filename {args} -` |
| `rules` | `rule --all --output-format json` | `rule --all --output-format json` | `rule --all --output-format json` |
| `settings` | `check --show-settings {args}` | `check --show-settings {args}` | `check --show-settings {args}` |
| `settings-warnings` | cannot | `check --exit-zero --no-cache` | `check --exit-zero --no-cache` |

- 0.1.4 – 0.2.0: changelogs/0.1.x.md 0.1.4 (#8203); changelogs/0.2.x.md 0.2.0 Deprecations
- 0.2.0 – 0.16.0: changelogs/0.2.x.md 0.2.0 (concise output format; settings moved under lint)
- 0.16.0 –: ruff format --check on 0.15.0 and 0.16.0 (the formatter's diagnostics output)
- Codes: the history of 116 codes Forge's rules expect (§16.3); `rules` lists the release's rules.
- The project rules' settings (§11.1): Forge's `.forge/tools/ruff.toml`, in the project config's `extend`; created as `ruff.toml` where there is none.

#### spectral

| Operation | 6.17.0 – |
|---|---|
| `lint` | `lint --format text --fail-severity error --ruleset {1} {files}` |

- 6.17.0 –: @stoplight/spectral-cli 6.17.0: https://github.com/stoplightio/spectral/releases/tag/%40stoplight%2Fspectral-cli%406.17.0; spectral lint --help

#### sqlfluff

| Operation | 1.3.0 – 3.0.0 | 3.0.0 – 3.0.1 | 3.0.1 – |
|---|---|---|---|
| `lint` | `lint --format github-annotation-native --nocolor {files}` | cannot | `lint --format github-annotation-native --nocolor {files}` |

- 1.3.0 – 3.0.0: CHANGELOG.md 1.3.0: Consistent return codes (#3608)
- 3.0.0 – 3.0.1: CHANGELOG.md 3.0.1: hotfix for the CLI exit codes broken in 3.0.0 (#5676)
- 3.0.1 –: CHANGELOG.md 3.0.1 (#5676); 3.2.3 groups per file (#6312)

#### squawk

| Operation | 2.70.0 – |
|---|---|
| `lint` | `--reporter gcc -c {config} {files}` |

- 2.70.0 –: squawk 2.70.0: https://github.com/sbdchd/squawk/releases/tag/v2.70.0; squawk --help

#### terraform

| Operation | 1.0.0 – 1.3.0 | 1.3.0 – |
|---|---|---|
| `format` | cannot | `fmt` |
| `format-check` | `fmt -check -recursive` | `fmt -check -recursive` |
| `validate` | `validate -no-color` | `validate -no-color` |

- 1.0.0 – 1.3.0: developer.hashicorp.com/terraform/language/v1-compatibility-promises (1.x); hashicorp/terraform v1.3/CHANGELOG.md 1.3.0 (fmt accepts multiple target paths, #28191)
- 1.3.0 –: hashicorp/terraform v1.3/CHANGELOG.md 1.3.0 ENHANCEMENTS: terraform fmt now accepts multiple target paths (#28191)

#### tflint

| Operation | 0.64.0 – |
|---|---|
| `lint` | `--format compact --force --chdir {1} --config {2}` |

- 0.64.0 –: tflint 0.64.0: https://github.com/terraform-linters/tflint/releases/tag/v0.64.0; tflint --help (--force: return zero exit status even if issues found)

#### tofu

| Operation | 1.6.0 – |
|---|---|
| `format` | `fmt` |
| `format-check` | `fmt -check -recursive` |
| `validate` | `validate -no-color` |

- 1.6.0 –: github.com/opentofu/opentofu/releases/tag/v1.6.0 (first stable release); v1.6/CHANGELOG.md

#### trivy

| Operation | 0.75.0 – |
|---|---|
| `scan` | `config --quiet --misconfig-scanners terraform --severity HIGH,CRITICAL --skip-check-update --format template --cache-dir {cache} --ignorefile {ignore} --template @{template} .` |

- 0.75.0 –: trivy 0.75.0: https://github.com/aquasecurity/trivy/releases/tag/v0.75.0; trivy config --help

#### tsc

| Operation | 4.0.2 – |
|---|---|
| `typecheck` | `--noEmit -p {args} --pretty false` |
| `typecheck-incremental` | `--noEmit -p tsconfig.json --pretty false --incremental --tsBuildInfoFile {args}` |

- 4.0.2 –: TypeScript 4.0 release notes: `--incremental` with `--noEmit` (typescriptlang.org/docs/handbook/release-notes/typescript-4-0.html)
- The project rules' settings (§11.1): Forge's `.forge/tools/tsconfig.json`, in the project config's `extends`; created as `tsconfig.json` where there is none.

#### ty

| Operation | 0.0.86 – |
|---|---|
| `typecheck` | `check --output-format concise` |
| `typecheck-gitlab` | `check --output-format gitlab` |

- 0.0.86 –: ty 0.0.86: ty check --help
- The project rules' settings (§11.1): Forge's keys in the project config's `rules` table; created as `ty.toml` where there is none.

#### typeorm

| Operation | 0.3.0 – |
|---|---|
| `migrate` | `migration:run -d {1}` |
| `migrations-check` | `migration:generate -d {1} {scratch}/typeorm-check --check` |

- 0.3.0 –: CHANGELOG.md 0.3.0: CLI commands take a data source file (-d); 0.2.32 (#7275): migration:generate --check

#### typeorm-ts-node-commonjs

| Operation | 0.3.2 – |
|---|---|
| `migrate` | `migration:run -d {1}` |
| `migrations-check` | `migration:generate -d {1} {scratch}/typeorm-check --check` |

- 0.3.2 –: npm typeorm@0.3.2 package.json bin (first with typeorm-ts-node-*); CHANGELOG.md 0.3.0 (-d)

#### typeorm-ts-node-esm

| Operation | 0.3.2 – |
|---|---|
| `migrate` | `migration:run -d {1}` |
| `migrations-check` | `migration:generate -d {1} {scratch}/typeorm-check --check` |

- 0.3.2 –: npm typeorm@0.3.2 package.json bin (first with typeorm-ts-node-*); CHANGELOG.md 0.3.0 (-d)

#### uv

| Operation | 0.3.0 – 0.4.5 | 0.4.5 – 0.5.8 | 0.5.8 – |
|---|---|---|---|
| `build-wheel` | cannot | `build --wheel --quiet -o` | `build --wheel --quiet -o` |
| `lock` | `lock --quiet` | `lock --quiet` | `lock --quiet` |
| `lock-check` | `lock --locked` | `lock --locked` | `lock --check` |
| `run-python` | `run --no-project --quiet python -I -c` | `run --no-project --quiet python -I -c` | `run --no-project --quiet python -I -c` |

- 0.3.0 – 0.4.5: uv changelogs/0.3.x.md 0.3.0 (projects stable); changelogs/0.4.x.md 0.4.5 (uv build, #6895)
- 0.4.5 – 0.5.8: uv changelogs/0.4.x.md 0.4.5 (Implement uv build, #6895; uv run reflects the exit code)
- 0.5.8 –: uv changelogs/0.5.x.md 0.5.8 (--locked/--frozen reframed as --check for uv lock); changelogs/0.8.x.md 0.8.0 (#14167: stale lock exits 1)
- A check command runs it itself (§16.1) when it matches ``(^\|[;&\|`!{]\|\$\(\|\b(?:then\|do\|else\|exec\|time)\s)\s*uv(?=$\|[\s;&\|)`])``.

#### vitest

| Operation | 0.8.4 – |
|---|---|
| `test` | `run` |
| `test-changed` | `run --changed` |
| `test-files` | `run` |

- 0.8.4 –: github.com/vitest-dev/vitest/releases/tag/v0.8.4: run tests depending on changed files (#1078)

#### vue-tsc

| Operation | 1.0.0 – |
|---|---|
| `typecheck` | `--noEmit` |
| `typecheck-build` | `--build` |

- 1.0.0 –: vuejs/language-tools changelogs/CHANGELOG-v1.md 1.0.0 (first stable); CHANGELOG.md 3.0.0: unchanged tsc command line

#### wrangler

| Operation | 3.0.0 – 4.59.0 | 4.59.0 – |
|---|---|---|
| `codegen-check` | cannot | `types {args} --check` |

- 3.0.0 – 4.59.0: packages/wrangler/CHANGELOG.md 4.59.0 (#11852): `--check` added to `wrangler types`
- 4.59.0 –: packages/wrangler/CHANGELOG.md 4.59.0 (#11852): Add `--check` flag to `wrangler types` command

#### yarn

| Operation | 2.0.0 – 2.4.0 | 2.4.0 – 3.0.0 | 3.0.0 – |
|---|---|---|---|
| `lock` | cannot | cannot | `install --mode=update-lockfile` |
| `lock-check` | cannot | `install --immutable --skip-builds` | `install --immutable --mode=skip-build` |

- 2.0.0 – 2.4.0: yarnpkg/berry CHANGELOG.md 2.4.0 (--skip-builds is new: before, an immutable install runs build scripts)
- 2.4.0 – 3.0.0: yarnpkg/berry CHANGELOG.md 2.4.0 (new --skip-builds option on yarn install)
- 3.0.0 –: yarnpkg/berry CHANGELOG.md 3.0.0 (--skip-builds renamed into --mode=skip-build; --mode=update-lockfile); @yarnpkg/cli-dist 3.0.0 and 4.12.0 binaries
- A check command runs it itself (§16.1) when it matches ``(^\|[;&\|`!{]\|\$\(\|\b(?:then\|do\|else\|exec\|time)\s)\s*yarn(?=$\|[\s;&\|)`])``.

#### zizmor

| Operation | 1.30.1 – |
|---|---|
| `lint` | `--offline --no-progress --no-ignores --format github {files}` |

- 1.30.1 –: zizmor 1.30.1: https://github.com/zizmorcore/zizmor/releases/tag/v1.30.1; https://docs.zizmor.sh/usage/#exit-codes
<!-- /generated:adapters -->

### 16.5 Reading findings

An operation whose output is a check's findings declares how to read it: the adapter's `findings.<operation>`. A rule then calls `forge_do <tool> <operation> [arguments]` and nothing else: which files, what Forge writes for the run, how often the tool runs, what its exit statuses mean, how each line becomes a finding, which codes count. The engine knows none of it; the adapter is pack data a project replaces (`.forge/adapters/<tool>.yaml`, validated against `schemas/adapter.schema.json` when it loads; the built-in ones by the test suite).

```yaml
# packs/docker/adapters/hadolint.yaml (excerpt)
ranges:
  - from: "2.15.1"
    ops:
      "lint": "--disable-ignore-pragma --no-fail --no-color -f tty -c {config} {files}"
findings:
  lint:
    args: codes            # forge_do hadolint lint DL3006 DL3007: the codes kept
    files: scope           # the check's files, else every file of the rule's scope
    role: "@dockerfile"
    writes:
      config: {file: hadolint.yaml, text: "ignored: []\n"}
    shared: true           # one run per check run, for every docker rule
    read:
      - pattern: '^(?P<path>\S+):(?P<line>[0-9]+):(?P<column>[0-9]+) (?P<message>.*)$'
        says: "this Dockerfile does not parse (column {column}: {message}); fix its syntax"
        once: true
      - pattern: '^(?P<path>\S+):(?P<line>[0-9]+) (?P<code>[A-Z]+[0-9]+) [a-z]+: (?P<message>.*)$'
        says: "{code}: {message}"
```

**Arguments and files.**

- The caller's first arguments fill the operation's `{1}`, `{2}`, …; the others are files (`args: files`, the default) or the codes whose findings are kept (`args: codes`). Before a `--` they are codes and after it files, whatever `args` says.
- `files`: the files when the caller gives none: `given` (the default: none, nothing runs), `scope` (the check's files; else, with `--all` or when only a `when_changed` file changed, every tracked file in the rule's scope), `change` (the check's files; every file in the rule's scope with `--all`; none when only a `when_changed` file changed), `none` (the run takes no file and runs once), `top` (the project's top-level directories and its root's files matching `names`, of the files git sees, hidden ones left out: what a tool that takes paths scans of a project, never `.git` or an ignored `node_modules`; it runs once).
- Then only the files that exist, of `role`, whose name matches one of `names` (globs), and, with `unformatted`, that no active `format` check covers (a formatter owns them).
- `requires`: it runs only where one of these file tests holds (`{exists: [...]}`, or `{files: [...], line: <regex>}`): where the project configures the tool.
- `all`: with `--all` and no file, these arguments in place of the files (sqlfluff's `.`).

**Runs.**

- `each`: `run` (the default: once, the files at `{files}`), `file` (once per file, at `{file}`), `dir` (once per directory of the files, from it: `{dir}`; the paths it prints are relative to it, and a finding without a path names it, `<dir>: <message>`).
- `writes`: the files Forge writes for the run, each at `{<name>}`: `file` (its name: some tools read a config by its extension) and one of `text` (a line holding `{code}` is written once per code the caller gave), `data` (a builtin data entry, `<name>.<key>`, §6.4: a project replaces it in `.forge/builtins/`), `blocks` (the top-level blocks `keep` of the project's YAML `files`). `{scratch}` is an empty directory of the run's.
- `copies`: the run reads copies of its files in a directory of Forge's, from which it runs (a builtin may give the copies' text: SQL it rendered); `neutralise` replaces each text by another of the same length first (`squawk-ignore` → `squawk-IGNORE`: the project's inline suppressions do not apply).
- `base`: a copy of the repository as it was before the change: `{files}` (git pathspecs) the changed files' base copies and the other files matching them (`{}`: the changed files alone), or `{tree: true}` the whole tree with the project's installed dependencies (§10.1 step 4's base tree, made only when a run needs it). `{base}` is its path: a reader whose words name it runs only on a change (never with `--all`), and a per-file run is skipped for a file the base did not have. `attribute.rerun` (below) runs the tool on it.
- `report`: the tool writes its report to `{report}`, read in place of its output; a name (`report: jscpd-report.json`): `{report}` is a directory, in which the tool writes the file of that name.
- `cannot: [{names, says}]`: with `each: file`, a file whose name matches the globs `names` is not run: the note `says` (`{file}` its path) for the person (osv-scanner and a binary `bun.lockb`).
- `{cache}`: a directory of Forge's cache for the tool, kept between runs (trivy's checks).
- `shared`: one run per check run for the same command line; the next check of the run reads the kept output. A pattern's `once` finding is then reported by the first check that reads it.
- `first: {op, says}`: an operation run first with the same arguments, which must exit 0 (the migrations run before their check); otherwise the note `says` (an environment note) and nothing else.

**Exit statuses and notes.** `exit.ok` (default `[0]`): it ran; its output is read and may hold nothing. `exit.found`: it found something; when nothing is read, it could not run. Any other status: it could not run, a Forge failure note `fails` (default `<tool> could not run ({why})`, `{why}` its last line, on stderr else stdout, `{status}` its exit status; `fails_on: environment` makes it an environment note: osv-scanner without api.osv.dev). `skips`: output that, on a status not `ok`, says the tool cannot judge here (`terraform init`): an environment note `says` for the person, no finding. Every case of §16.3 (not installed, a release that cannot, a usage error) is a note as for any operation.

**Lines.** Each line of the output (stdout then stderr, colour codes removed) is matched against `read`'s patterns in order, the first that matches taking it; `format: annotations` reads GitHub annotations instead (`::error file=…,line=…,title=…::message`: the fields `level`, `path`, `line`, `column`, `code`, `message` and every `key=value`), the patterns matching their message. A pattern's named groups are fields: `path`, `line`, `column`, `code`, `level`, `message`, any other.

- `says`: the finding's text with its fields, `{tool}` (the tool that ran, after its pick), `{file}`, `{dir}`, `{1}`… (default `{message}`). `output`: the finding carries the run's output, one indented line each.
- `start`: the line begins a finding, closed by the next `start` or `end` line or the output's end; `adds`: the line only adds the fields the pending finding lacks (its location, an expected value); `end`: it closes the pending finding.
- `unmatched`: a non-blank line no pattern matches is a finding without a location.
- A path is made the repository's: Forge's directories (the copies, the base, the run's scratch) and the repository's own are taken off, then `./`. A finding with a path and no line is about the whole file (line 0). `on_file`: a finding of a per-file run whose line names no path is about the run's file. `zero_based`: the tool counts lines and columns from 0.
- `sets: {<field>: <text>}`: the fields a pattern gives when it matches, texts of the fields and its groups (`sets: {why: " ({c})"}`).
- `severity: {field, error, advice}`: what a finding's level (the field `field`, default `level`; `status` is the run's exit status) makes of it: one of `error` fails the check, one of `advice` is advice (given at Stop, once per turn, when nothing fails; neither the commit-time check nor CI reports it), any other is no finding (`*`: any level). Without it every finding is an error. Redocly's: `{error: [error]}` (its errors, not its warnings); knip's: `{error: [major, critical, blocker], advice: [minor]}`; jscpd's: `{field: status, error: ["1"], advice: ["0"]}` (jscpd exits 1 when the project's config fails it on its duplicates).

**JSON.** `format: json` reads one JSON document: the first in the output (or the report) that begins at its first `[` or `{`, or at a line beginning with one, and has the shape of `json.items`. `json.items` is the path to its findings and `json.fields` each finding's fields, in order: a path is keys separated by `.`, `name[]` (or `[]` alone) each element of a list, `*` each value of an object (`summary.violations[]`, `[].messages[]`, `summary.ruleSetUsed.*[]`). A field is a path, a list of paths (the first that gives a value), or `{at, join, except, quoted, lookup}`: `at` its paths; a path giving several values makes a list field (a cycle's members), joined by `join` in a text; `except: <field>`: empty when its value is that field's (a module's own path); `quoted: <field>`: the line of the finding's file (`path`) that first holds that field's text in quotes (an import's specifier); `lookup: {list, by, is, take}`: the key `take` of the entry of `list` (a path from the document's root) whose key `by` is this finding's field `is` (a rule's comment). Values are made the repository's as paths are. Then `read`'s patterns match each finding's `on` text (its fields as `{name}`; default `{message}`): an `adds` pattern adds the fields it captures or `sets` that the finding lacks, and the first other pattern that matches gives its `says`; a finding no pattern takes is none. A JSON finding without a line has no line (not line 0).

```yaml
# packs/typescript/dependency-cruiser/adapters/depcruise.yaml (excerpt)
findings:
  cruise-json:
    files: top
    names: ["*.js", "*.cjs", "*.mjs", "*.jsx", "*.ts", "*.cts", "*.mts", "*.tsx", "*.vue", "*.svelte"]
    requires:
      - exists: [.dependency-cruiser.json, .dependency-cruiser.js, .dependency-cruiser.cjs, .dependency-cruiser.mjs]
    format: json
    json:
      items: "summary.violations[]"
      fields:
        path: from
        to: {at: [to], except: path}
        rule: rule.name
        level: rule.severity
        type: type
        through: {at: ["cycle[].name", "cycle[]", "via[].name", "via[]"], join: " -> "}
        specifier: unresolvedTo
        line: {quoted: specifier}
        comment: {lookup: {list: "summary.ruleSetUsed.*[]", by: name, is: rule, take: comment}}
    severity: {error: [error], advice: [warn]}
    base: {tree: true}
    attribute:
      key: "{rule}\t{type}\t{to}\t{through}"
      about: [to, through]
      rerun: true
    read:
      - {on: "{comment}", pattern: '^\s*(?P<c>\S.*?)\.?\s*$', adds: true, sets: {why: " ({c})"}}
      - on: "{type}"
        pattern: '^cycle$'
        says: "is in an import cycle ({path} -> {through}), which the project's dependency-cruiser rule `{rule}`{why} forbids: break the cycle. …"
      # … imports {to}; -> {to} breaks …; breaks …
```

**Whole-project tools.** A tool that reports on the whole project (knip, dependency-cruiser, jscpd, osv-scanner on a lock file, trivy on a directory) declares which of its findings are the change's (§10.4): `attribute`.

- A finding in or about a file the change touched counts, old or new: its `path`, or a file one of the fields `about` names (a cycle's members, the other copy of a duplicate; a list field gives each).
- `rerun`: the same run again on the base copy (`base`, from its root: the files of `{files}` it has; a file or directory it does not have had nothing), made only when a finding is in no touched file; of the others, those that run did not have count, matched by their file and `key` (a text of their fields, never their line, which edits above it move), as many as there are more of them now. What is left of the base in a file the change deleted or renamed is matched by `key` alone, so moved code does not bring its findings along. A base that cannot be made or run leaves the findings of the touched files, with the environment note `its findings in other files could not be compared with the base: <why>; only those in the changed files count`.
- `touched: false`: a finding in a touched file counts only when new too (a lock file's advisory its base copy already had, under another version, is not the change's).
- `no_base: advice` (with `rerun`): the findings of a file or directory the base did not have, having nothing to compare with, are advice, never blocking (osv-scanner: a lock file the change adds); without it they are the change's. By stage (§10.7): after an edit, nothing (the reader runs at Stop); at Stop (`--turn`), advice the agent reads once per finding and turn; at commit (`--changed`), advice the person reads every time, the commit going through (exit 0); in CI (`--since`), not reported; with `--all` there is no base, so nothing is compared. Test: `crates/forge-check/tests/spec_readers.rs::a_file_without_a_base_gives_advice`.
- `all: false`: having no change to attribute to with `--all` (osv-scanner, trivy), its findings there are advice (§10.10); otherwise every finding counts there. Without a base otherwise (a first commit) it does not run.
- `swap: {path: other, line: other_line, …}`: a finding about two places whose own file is not touched and whose `other` is is read from the other side, these fields trading values (jscpd's duplicate, at the copy the change wrote).
- The findings that count are the change's: the checker takes them as they are (`FORGE_ATTRIBUTED`, §6.4), and advice is given at Stop once per turn (`forge_check::builtins::whole::settled`).

```yaml
# packs/supply-chain/adapters/osv-scanner.yaml (excerpt)
findings:
  scan:
    files: change
    each: file
    cannot: [{names: ["*.lockb"], says: "{file} is binary, so osv-scanner cannot read it (…)"}]
    on_file: true
    base: {}
    attribute: {key: "{package}\t{id}", rerun: true, touched: false, all: false, no_base: advice}
```

**What is kept.** The codes the caller gave and those of `keep` (a builtin data list, `<name>.<key>`: Squawk's blocking rules) keep only their findings; a finding without a code is kept whatever they are. `own_files`: only the findings on the check's own files (`change`), the run having read the others as their context (kube-linter's neighbouring objects). A finding read twice is reported once. `hint`: a line the agent reads after each finding, a finding equal to one of the rule's accepted changes, with or without it, being dropped.

Every tool output Forge reads (a reader's lines, diagnostics, a failure's excerpt, a usage error) is read without its terminal escape sequences: colours and cursor moves (CSI) and hyperlinks and titles (OSC, Biome's `]8;;<url>` links), `forge_core::text::strip_ansi`; an adapter still turns colour off where the tool has a flag for it (`biome ci --colors=off`), so its text reaches no one with them.

**Diagnostics.** A check that runs a tool's operation without a reader (a lint, typecheck or format stage, a test run, §10.4) has its output read as diagnostics: which files a failure names, its locations, and the excerpt of a failed run. The engine knows one form of location, `path:line[:column]` (after an optional `--> `); every other form is the adapter's `diagnostics`, and a check's output is read with every adapter's (a command may run any tool; the built-in adapters' come from the build's index, unparsed). `lines`: the forms of a line that names a file, each a regular expression on the line without colour codes, from its start, whose group `path` is the file:

- a plain one: the line names that file (`Would reformat: <path>`); `error`: the line is an error whatever its words (Prettier's `[warn] <path>`); its finding is placed at the file, its text the rest of the line, else the form's `message` (`This file is not formatted as Prettier writes it.`, `This file is not formatted as ruff formats it.`), else the line;
- `location`: the match is a location (groups `path`, `line`, `column`), the text after it the diagnostic's (`<path>(<line>,<column>)`), as after `path:line:column`: findings are placed there, and a typecheck's are compared with the base by it;
- `header`: a line naming a file alone, its diagnostics the indented lines below it that match `pattern`, each reported as `<path>:<line>` (ESLint's `stylish`); any other line that is not indented ends it;
- `test`: a failing test's file, only made a repository path in a workspace package's run (`FAIL  <file>`, `FAILED <file>::<test>`).

`messages`: the diagnostics whose message is below their own line (Biome's `<path>:<line>:<column> <category>  FIXABLE  ━━━`, then `  × <message>`, the code frame and `i` hints): a line whose end matches `heading` (the noise, removed) heads a block of the blank and indented lines below it, up to the next such line; the first of them matching `text` (group `text`) is the message. The output is read with each such diagnostic as one line, `<its line>: <message>` (`src/sum.ts:5:3 lint/suspicious/noDoubleEquals: Using == may be unsafe…`), its block dropped, before anything else reads it; the agent reads `src/sum.ts:5 lint/suspicious/noDoubleEquals: Using == may be unsafe…`. Test: `crates/forge-check/tests/spec_check.rs::located_lines_are_findings_whatever_comes_first`.

`messages[].info`: a block line saying the block is a notice, not a diagnostic (Biome's `  i The configuration schema version does not match…`, in a block with no `×` or `!` line): the block is dropped, no finding. `totals`: the lines a run prints about the whole run, not one finding (ruff's `Found 2 errors.` and `[*] 1 fixable with…`, Biome's `Checked 2 files in 7ms.`, tsc's `Found 3 errors in 2 files.`, bun's `error: "tsc" exited with code 2`): dropped from the findings, not added to the last one (a run that printed only such lines keeps them, as one finding). Test: `crates/forge-check/src/diagnostics.rs::biome_notices_and_totals_are_no_findings`.

In a workspace package's run, the relative path each form's `path` names is made the repository's. `excerpt`: what a failed run's excerpt (§10.4) shows first: the lines matching `summary` (`=== 2 failed ===`), then each failure's (`failures`, the first form that matches taking a line): `section` begins a failure (the counts of `most`, at most that many such lines per failure, start again), `block` opens a block of lines up to one matching `until` (or a summary line), of which the first and those matching `keep` are shown, `lines` at most, lines matching `skip` passed over, then the first matching `frame` and not `frame_not`. With none of these, the lines that say an error are shown first.

```yaml
# packs/typescript/vitest/adapters/vitest.yaml (excerpt)
diagnostics:
  lines:
    - {pattern: '^\s*FAIL +(\|[^|]*\| )?(?P<path>[^\s]+\.[A-Za-z]+)( |::|$)', test: true}
  excerpt:
    summary: ['^ *Test Files .*failed', '^ *Tests .*failed']
    failures:
      - pattern: '^ *FAIL  '
        block: {until: '⎯', skip: '^ *[0-9]*\||^ *$', lines: 5, keep: 'Error|Caused by|[Ee]xpected|Received|^ *[-+] |→', frame: '❯', frame_not: node_modules}
```

**Extensions that read a tool.** An extension that prepares a run itself (`forge_tflint`, which provisions the rulesets; `forge_squawk_alembic`, which renders the SQL) reads it through the same readers (`forge_check::builtins::read_op`) and gets each finding's fields; the arguments, the files Forge writes, the line patterns and the messages are the adapter's.

### Tests

- §16.1: `crates/forge-check/tests/spec_adapters.rs::a_check_running_an_adapted_tool_itself_is_rejected`, `crates/forge-packs/tests/loading.rs::target_kind_checks`.
- §16.2 sources: `crates/forge-packs/tests/adapters.rs` (the built-in adapters and the build's index of them, a local pack's adapter, a project adapter replacing a pack's, duplicates, pins, tool targets naming an audited adapter), `crates/forge-check/tests/spec_adapters.rs` (`a_local_packs_adapter_drives_forge_do`, `a_project_adapter_replaces_the_packs`, `local_adapters_that_cannot_load_are_a_note`); the registry: `crates/forge-detect/src/tools.rs` (unit), `crates/forge-check/src/tools.rs` (unit), `crates/forge-check/src/own_config.rs` (unit).
- §16.2: `crates/forge-check/src/adapters.rs (unit)` (`every_adapter_loads`, `ranges_and_ops`, `args_by_rank`, `versions`, `version_facts_drop_the_least_recently_used`), `crates/forge-check/tests/spec_adapters.rs::ranges_are_consecutive_and_name_every_operation`, `::caller_arguments_by_rank`.
- §16.3: `crates/forge-check/tests/spec_adapters.rs` (`a_release_newer_than_proven_is_driven_as_the_newest_range`, `a_release_that_cannot_is_not_enforced_and_passes`, `a_usage_error_is_a_note_never_a_finding`, `an_absent_tool_is_skipped_with_a_note`), `crates/forge-cli/tests/check.rs::forge_do_drives_a_fake_tool_and_notes_what_it_cannot`. The `Tool versions` report lines: (no test of their text: `forge status` with stand-in tools is not covered here). The version facts cache: (no test).
- §16.4: `crates/forge-check/tests/spec_adapters.rs::spec_16_tables_are_generated_from_the_adapters`.
- §16.5: `crates/forge-check/tests/spec_readers.rs` (codes and files, exit statuses and notes, written files, blocks and hints, annotations, copies and lines from 0, per-directory runs and skips, the base copy, shared runs, `requires` and `first`, the check's own files, roles and unmatched lines; `whole_project_json_findings_are_attributed_to_the_change`, `whole_project_advice`, `whole_project_findings_against_the_base_tree`, `a_pair_is_reported_at_its_touched_side`, `top_level_paths_and_files_it_cannot_read`, `new_since_the_base_in_the_touched_file`), `crates/forge-check/src/readers.rs` (unit: annotations), `crates/forge-check/src/jsonread.rs` (unit: paths, lists, lookups, the document after other output); `diagnostics`: `crates/forge-check/src/diagnostics.rs` (unit: `attributes_by_file`, `excerpt_keeps_failures_first`, `locations_and_prefixes`, `the_forms_are_the_adapters`), `crates/forge-packs/tests/adapters.rs::every_built_in_adapter_validates_against_the_adapter_schema` (the patterns and their groups, `forge_packs::diagnostics::Diagnostics::check`); the schema: `crates/forge-packs/tests/adapters.rs` (`every_built_in_adapter_validates_against_the_adapter_schema`, `a_reader_is_checked_when_it_loads`); the built-in readers: their rules' examples, with stand-ins of the tools (`crates/forge-extensions/tests/infra_{examples,edges}.rs`: hadolint, zizmor, actionlint, kube-linter, oasdiff, terraform validate, redocly, trivy (`::trivy_findings_are_marked_as_the_changes`, `::comparisons_with_the_base_do_nothing_with_all`); `crates/forge-extensions/tests/data_examples.rs`: Squawk through `forge_squawk_role` and `forge_drizzle_squawk`) and with the real pinned tools (`forge test --builtin`).
- Each adapter against real releases of its tool: (no test: the TypeScript Forge's opt-in release matrix was not ported; adapters are proven by the pack examples on the tools installed where the tests run, `crates/forge-cli/tests/check.rs::check_examples`). condor: `crates/forge-extensions/tests/data_condor.rs` runs `python/no-dead-code`'s examples on a stand-in (`tests/fake_condor.py`), and on the pinned cndr with `FORGE_REAL_CONDOR=1` (opt-in: it downloads through uvx); `::unused_imports_are_left_to_ruff_when_it_lints`; nesting and what blocks: `crates/forge-extensions/src/python/condor.rs` (unit). knip, dependency-cruiser, import-linter and jscpd: `crates/forge-extensions/tests/code_project_tools.rs` runs their rules' examples (the first three through their readers) with the real tools installed in `FORGE_TEST_PROJECT_TOOLS` (opt-in), and without them checks each is skipped with a missing-tool note; import-linter's report parsing: `crates/forge-extensions/src/python/import_linter/contracts.rs` (unit); attribution: `crates/forge-check/src/builtins/whole.rs` (unit). osv-scanner and trivy: their rules' examples on the pinned tools (`forge test --builtin`).
