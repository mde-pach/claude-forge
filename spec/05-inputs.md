## 5. Inputs

### 5.1 Packs and the loader

Packs form a tree: **language first, then package, then sub-package** (`typescript` → `typescript/nextjs` → `typescript/nextjs/react`). The same package can appear under several parents with different rules (`typescript/nextjs/react`, `typescript/astro/react`). Packs not tied to a language are roots of their own (`safety`, `code`, `docs`, `secrets`, `git`, …). §13 lists every built-in pack.

- The built-in packs are the repository's `packs/` directory, embedded in the binary at build time (`include_dir!`) and parsed at run time. The binary's version therefore pins the built-in set.
- Local packs (`.forge/packs/`), local rules (`.forge/rules/`), local capabilities (`.forge/capabilities/`, §20.1), local roles (`.forge/roles/`, §15.4) and local tool adapters (`.forge/adapters/`, §16.2) go through the same loader (§5.6).
- The YAML reader is strict: anchors, aliases, custom tags and duplicate keys are rejected. Scalars follow YAML's core schema.
- Each file is validated against its JSON Schema (`schemas/pack.schema.json`, `rule.schema.json`, `capability.schema.json`, `role.schema.json`, `offer.schema.json`, `forge.schema.json`, generated from the Rust model), then by checks a schema cannot express (§6.3). A file that fails is an error that stops the command, naming the file.
- The content lints (§6.6) do not stop loading. `forge packs lint` reports them; the built-in packs must have none.
- A parsed tree is cached under `<cache>/packs/` (MessagePack), keyed by a hash of its inputs and of the build. Built-in and local trees are cached separately. A missing, stale or corrupt entry is reparsed and rewritten; the cache never changes what is loaded.

### 5.2 Pack directory and `pack.yaml`

```
packs/<path>/                   (or .forge/packs/<path>/)
├── pack.yaml
├── rules/<name>.yaml           rule id: <path>/<name>
├── init/                       optional: templates forge init creates (§3.2)
├── capabilities/<name>.yaml    optional: capability id <path>/<name> (§20)
├── roles/<name>.yaml           optional: file role <name> (§15.4); role names are global
├── adapters/<tool>.yaml        optional: the tool adapter of <tool> (§16.2); tool names are global
├── offers/<name>.yaml          optional: offer id <path>/<name> (§3.5); its other files are the offers' templates
├── builtins/<name>.yaml        optional, built-in packs: builtin data, the lists a builtin reads (§6.4)
├── test-blocks.yaml            optional, built-in packs: ast-grep rules cutting test files into tests (§9.4)
├── import-names.yaml           optional, built-in packs: Python distributions' import names (§10.4)
├── ecosystem.yaml              optional: what detection knows of the pack's ecosystem (§5.3, §5.4)
└── <child>/                    optional child packs (a directory with a pack.yaml)
```

`rules`, `init`, `capabilities`, `roles`, `adapters`, `languages`, `offers` and `builtins` are reserved names (`languages/<name>.yaml`: the languages rules name, §6.1, a built-in pack's only); any other sub-directory must be a child pack. Other files are pack data the loader does not read: `test-blocks.yaml` holds ast-grep rules (YAML documents) with the ids `forge-test` (a test), `forge-test-scope` (what groups tests: a class, a `describe` call) and `forge-test-support` (fixtures, helpers, mocks), each naming its block by what it captures as `$NAME` (a test's title, a class's or a declaration's name, the module a mock replaces; support code without one is named by its first 40 characters); the test-edit comparisons use those of every built-in pack (`python/pytest`'s for Python, `typescript`'s for TypeScript and JavaScript). `import-names.yaml` maps a Python distribution to the modules it provides where they are not its name (`pyyaml: [yaml]`); the unresolved-import notes read those of every built-in pack (§10.4). `ecosystem.yaml` is detection's data (§5.3, §5.4), read before packs are selected: the built-in packs' (listed at build time) and the local packs' (`.forge/packs/**/ecosystem.yaml`). A pack's `id` equals its path in the tree, and each rule's `id` equals `<pack id>/<file name>`. A `context.md` file is refused: a pack's context is its `pack.yaml` `context:` list.

```yaml
id: string                  # the pack's path in the tree: ^seg(/seg)*$, seg = ^[a-z][a-z0-9-]*$
description: string
level: user | project       # equal to the parent's level
requires: [pack-id]         # packs it needs, in other branches (the parent is implied)
detect:                     # project level only; any one of these detects the pack (§5.3)
  always: true
  files_any: [glob]
  deps_any: [{ecosystem: <an ecosystem id: pypi, npm>, name: string, version: range}]
  library_any: [pypi | npm]
  content_any: [{files: [glob], pattern: regex}]
  yaml_keys: [key]
  sources_any: [glob]
  facts_any: {<fact>: value | [value]}
tool_off:                   # optional: tool diagnostics the pack switches off where it is active
  - {tool: <a tool whose adapter has switch_off: biome, oxlint>, expects: <a diagnostic, as it names them: lint/<group>/<name>, <plugin>(<rule>)>, reason: string}
context:                    # optional: what the agent reads while the pack is active (§5.4)
  - id: string              # optional; items with the same id are rendered once
    text: string
    when:                   # optional; every condition given must hold
      deps: [{ecosystem, name, version}]
      files: [glob]
      facts: {<fact>: value | [value]}
      packs: [pack-id]
extensions:                 # built-in packs only: the builtins whose code is the pack's (§6.4)
  - {name: string, description: string, data: [name], roles: [role], tools: [tool], rules: [rule-id]}
settings:                   # forge.yaml sections it declares (§5.5): section → shape
  <section>: {properties: {<key>: {type, description, enum, items, minLength, properties}}}
```

- `requires` and every `when.packs` must name loaded packs; a local pack may require built-in packs.
- **`tool_off`.** Where the pack is active, no rule's `tool` target with that `tool` and `expects` is audited or demanded (nor its rule's `ast-grep` stand-in). `forge status` lists the rule as `not enforced here: <tool> <expects> switched off by <pack> (<reason>)` and under `Switched off by packs:` (`--json`: `switched_off`, with the rules that asked for it). `forge init` writes the diagnostic off where the tool's adapter says (`switch_off`, §16.2: Biome's `linter.rules.<group>.<name>` = `"off"` in `biome.json`; oxlint's `rules.<plugin>/<rule>` in `.oxlintrc.json`, which no init template writes). It is for a diagnostic whose fix is harmful in that framework (NestJS: `useImportType`, oxlint's `typescript(consistent-type-imports)`).

### 5.3 Detection

A root pack is active when it is detected; a child pack is active when its parent is active **and** it is detected. Any one detect entry is enough.

| Kind | Detected when |
|---|---|
| `always: true` | Always (a root pack not tied to a language). |
| `files_any` | One of the place's own files matches a glob. |
| `deps_any` | One of the dependencies is declared, in its version range. |
| `library_any` | The project publishes a library to that ecosystem (below). |
| `content_any` | A line of a file matching `files` matches `pattern` (a regular expression with `^`/`$` anchoring lines). A pattern that does not compile rejects the pack. |
| `yaml_keys` | A `.yaml`/`.yml` file's first document is a mapping with all these top-level keys. A file that is not YAML (a template that renders to YAML) does not count. |
| `sources_any` | A source file of the project's own matches a glob (below). |
| `facts_any` | A named fact (§5.4) has one of the values. |

- **What detection reads.** The file list is git's: tracked files and untracked files that are not ignored (`git ls-files --cached --others --exclude-standard`), so ignored directories never count. A glob's wildcards (`*`, `**`, `?`) behave as a shell's (`ls *`): they never step into a hidden directory (a name starting with `.`: `.forge/`, `.claude/`, `.devcontainer/`) nor into installed dependencies, an environment or someone else's code left unignored (a directory whose name followed by `/` matches the role `vendored`, §15.4: `node_modules`, `venv`, `virtualenv`, `site-packages`, `dist-packages`, `vendor`, `vendored`, `_vendor`, `third_party`, `third-party`, `__pycache__`, `*.egg-info`), and never name a hidden file. A glob reaches one only by naming it as a segment of its own: `.github/workflows/*.yml` reaches `.github/`, `.env.*` reaches `.env.local`, while `**/compose*.yaml` reaches neither `.forge/rules/compose-ports.yaml` nor `venv/lib/…/compose.yaml`, and `**/Dockerfile` does not reach `.devcontainer/Dockerfile`. `build/`, `dist/` and `env/` stay reachable: they can hold the project's own config (`build/package/Dockerfile`). This holds for `files_any`, `content_any`, `yaml_keys` and `sources_any`, and for the `files` of a context item's or a capability's `when`. A copy in the outside mirror (`_outside/<absolute path>`, §8.6) is judged by its file name alone: the rules follow the agent wherever it writes, a hidden directory included (`/tmp/.x/probe.py`). `content_any` and `yaml_keys` read file contents only for packs that use them, and only files of at most 1 MiB.
- **Ecosystem data.** What detection reads of manifests, locks, workspaces, libraries and package managers is the packs' `ecosystem.yaml`, not Forge's code; Forge holds the evaluators. The formats that need real parsing are code of the pack that declares the ecosystem (`crates/forge-ecosystems/src/<pack>/`), named in its declaration (`code`, below): python's forms `requirements` (PEP 508), `requirements-file` (pip's) and `constraints` (Poetry's and Pipenv's), and its lock readers `toml-packages` (uv, Poetry, PDM) and `pipfile-lock`; typescript's forms `ranges` (npm) and `pin` (a pinned package manager), and its lock readers `npm-lock`, `pnpm-lock`, `yarn-lock` and `bun-lock`; each pack's types code (`types`, what asks its language's types server, §15.2: python's `ty`, typescript's `typescript`) and python's `modules` code `python-modules` (the modules a distribution provides, §10.4). Forge's build indexes the declarations (a declared name without its code does not build), and detection calls the code by name: it loads no pack, so the hooks' budgets hold. An ecosystem, a local pack's too, names only built-in code (`ecosystem x: code.locks names y, which no built-in pack's code is (§5.3)`); a dependency source's `form` and a lock's `reader` are its ecosystem's (`reader "y" is not one of npm's (code.locks: …)`). Order across packs is a `rank` (lower first); two entries of one kind with one rank are an error (`<file>: another signal of <fact> has this rank`), except that a local pack's entry with a built-in entry's rank replaces it. The ecosystems are declared there too, by id (`ecosystems: {<id>: {description, label, names, manager, installed, code, environment, run_pinned, install}}`): `names`, how its package names compare: its `code.names` by name (none: as written; typescript's `scoped`, as written, `@scope/*` naming a scope's packages; python's `pep503`), applied by detection to what the code reads; `label`, how docs name it; `manager`, the fact naming a place's package manager of it; `installed`, how an installed package names itself (`{manifest, format, name, version}`: an adapter's version from it, §16.3; an offer's installed version, `<environment dir>/<name>/<manifest>`); `code`, its pack's code by name (`forms: {<name>: {description, shape}}`, `locks`, `prepare`, `types`, `modules` and `names`: `{<name>: description}`), a form's `shape` saying what it reads (`list`, `table` of name → specifier, `text`, `pin`) for what reads manifests without its code (the sections of a manifest that list dependencies, §6.4); `environment`, the project's environment of it (`{label, rank, dir, bin, marker, variable, runtime, base}`: its executables in `<dir>/<bin>` of a package, looked in by `rank`; a directory holding `marker` is one whatever its name; `variable`, an active one outside the place; `runtime: {exe, version, packages}`, its interpreter, the version assumed when the environment does not say and where its packages are, for the types engine, §15.2; `base: {as: link | packages, prepare}`, how a copy of the project takes it, §10.1); `run_pinned`, how a pinned tool of it runs without Forge's tool cache (§17); `install`, what installs an example project's dependencies (`forge test --engine`, §3), with a tool Forge provisions. `launchers: [{rank, ecosystem, lock | manager, alone, declared, run}]` say how a place's tools run (§16.3): where one of a launcher's `lock` files is, the place's tools are its ecosystem's only, an installed one run through its `run` (`bun run --bun <tool>`), and with `alone` never the root's; a `manager` launcher runs a tool the place or the root declares in `declared` and the environment lacks, where the ecosystem's manager fact has that value (`uv run -q --frozen <tool>`). Every `ecosystem` a pack, rule, dependency source, lock, library or publish entry names is a declared id (`invalid rule: ecosystem x is not one the ecosystem data declares (pypi, npm)`). The built-in ones: `pypi` (python: PEP 503 names, `python.pm`) and `npm` (typescript: scoped names, `js.pm`, `package.json`'s `name` and `version`).

```yaml
# packs/python/ecosystem.yaml
ecosystems:
  pypi:
    description: "Python packages"
    label: PyPI
    names: pep503
    manager: python.pm
    code:                            # crates/forge-ecosystems/src/python
      forms:
        requirements: {description: "PEP 508 requirement strings", shape: list}
        requirements-file: {description: "a requirements file's lines", shape: text}
        constraints: {description: "name → a Poetry or Pipenv constraint", shape: table}
      locks:
        toml-packages: "`[[package]]` tables with name and version (uv, Poetry, PDM)"
        pipfile-lock: "Pipfile.lock's `default` and `develop`"
      prepare:
        python-paths: "a copy's linked virtual environments: PYTHONPATH, no project module from the working tree"
    environment:
      label: Python
      rank: 20                       # node_modules/.bin (typescript: rank 10) first
      dir: .venv
      bin: bin
      marker: pyvenv.cfg
      variable: VIRTUAL_ENV
      runtime: {exe: python, version: "3.12", packages: "lib/python{version}/site-packages"}
      base: {as: link, prepare: python-paths}
    run_pinned: [uvx, -q, --from, "{package}=={version}", "{tool}"]
    install: [uv, sync, --quiet]
```

```yaml
# packs/python/uv/ecosystem.yaml
launchers:
  - {rank: 20, ecosystem: pypi, lock: [uv.lock], alone: true}
  - {rank: 30, ecosystem: pypi, manager: uv, declared: pyproject.toml, run: [uv, run, -q, --frozen, "{tool}"]}
  - {rank: 40, ecosystem: pypi, manager: pyproject, declared: pyproject.toml, run: [uv, run, -q, --isolated, "{tool}"]}
```

```yaml
# packs/python/poetry/ecosystem.yaml
signals:
  python.pm:
    - {rank: 20, value: poetry, in: [package, root], any: [{file: poetry.lock}]}
    - {rank: 50, value: poetry, any: [{declares: poetry}]}
dependencies:
  - rank: 30
    name: poetry
    ecosystem: pypi
    files: pyproject.toml            # globs over the package's files; a plain name is read from disk
    format: toml                     # toml | json | text
    strict: true                     # at the root, a file that does not parse is an error
    read:
      - {key: tool.poetry.dependencies, form: constraints, skip: [python]}
      - {key: "tool.poetry.group.*.dependencies", form: constraints, skip: [python]}
locks:
  - {rank: 20, ecosystem: pypi, lock: poetry.lock, reader: toml-packages}
```

  `dependencies` are read in rank order; a file's entries in order, the last declaration of a name winning; across files and sources the first declaration stays, unless the source `replaces` (each entry read by its `form`, one of the source's ecosystem's `code.forms`; a `pin` form's package manager pinned, the last found, is also a dependency at its version). `locks` resolve versions in rank order, the first lock that has a package winning. `workspaces: {packages, skip, members: [{file, json|toml|yaml: key, exclude, default}]}`, `libraries: [{ecosystem, file, all: [test]}]` (a test: `key` present, `is`, `equals`, `nonempty`, `item_matches`; `files`; `published`; `not`, `any`, `all`), `publish: [{ecosystem, ci, matches, files}]`.
- **Dependencies.** npm: `package.json` `dependencies`, `devDependencies`, `optionalDependencies`, `peerDependencies`, and the package manager it pins (`packageManager`, else `devEngines.packageManager`) as a dependency at that version (`typescript`). PyPI: `pyproject.toml` `[project] dependencies`, `optional-dependencies`, `[dependency-groups]` (`python`), `[tool.uv] dev-dependencies` (`python/uv`), Poetry's dependency tables (`python/poetry`); `requirements*.txt` at the top level and `requirements/*.txt` (`python/pip`); `Pipfile` (`python/pipenv`). Versions are resolved from the lock files of the package's project root (§ Workspaces below; npm: `bun.lock`, `pnpm-lock.yaml`, `yarn.lock`, `package-lock.json`; PyPI: `uv.lock`, `poetry.lock`, `pdm.lock`, `Pipfile.lock`: each manager's pack), else the lowest declared version. Ranges use npm semver syntax; a version that cannot be read (`workspace:*`, a URL) satisfies every range.
- **Libraries.** A Python library is a `[project]` with a `name` and a `[build-system]`, no `scripts` or `gui-scripts`, no `manage.py`, no `Private ::` classifier, and evidence of publishing (classifiers, or CI that uploads to PyPI). An npm library is a named, non-private package that exports an API (`exports`, or `main`/`module` with `types`/`typings`/`files`) and is published (`publishConfig`, or CI that publishes to npm). CI evidence is read from `.github/workflows/*.y*ml` and `.gitlab-ci.yml` (`pypa/gh-action-pypi-publish`, `uv|poetry|hatch|flit|pdm publish`, `twine upload`; `npm|pnpm|bun publish`, `yarn [npm] publish`, `changesets/action`, `semantic-release`, `JS-DevTools/npm-publish`) and from `.changeset/config.json` (`release`). The tests are `libraries` of `python` and `typescript`.
- **Sources.** A file counts for `sources_any` when no directory on its path is `.git` or one of the role `non-sources` (§15.4: `vendored`'s, and `.venv`, `.env`, `env`, `build`, `dist`, `.tox`, `.nox`, `.eggs`, `.mypy_cache`), it is not under `.forge/` or `.claude/`, and it is not one of the role `generated-sources` (`python-generated`: protobuf's `*_pb2.py`, `*_pb2_grpc.py` and their stubs). It detects a project by its own source files when it has no packaging file (plain scripts).
- **`forge.yaml`.** `packs.add` activates a pack and its ancestors; `requires` activates the required pack and its ancestors; `packs.remove` deactivates a pack, its whole subtree, and every pack that requires a removed pack. An unknown pack, or a user-level pack in `packs.add`, is a warning.
- **Workspaces.** The workspace packages of a monorepo are the directories holding a `package.json` or `pyproject.toml` (`workspaces.packages`) matched by `pnpm-workspace.yaml` `packages`, `package.json` `workspaces` (array, or `{packages}`), `[tool.uv.workspace] members`, or `lerna.json` `packages` (default `packages/*`), minus `!` patterns and uv's `exclude` (`workspaces.members`). A declaration is read relative to its project's root: the repository's root, and each project of its own below it. Under a root that declares no workspace, each directory holding a `package.json` or `pyproject.toml` is a project of its own (a monorepo of projects side by side: Polar's `server/`, a uv project, and `clients/`, a pnpm workspace whose `pnpm-workspace.yaml` names `apps/*`): it is a package, and its own declaration names the packages under it; under a root that declares one, a directory it does not name is not a package. Directories under `node_modules` (`workspaces.skip`), a hidden or a vendored directory (the role `vendored`), or with characters outside `[A-Za-z0-9._@+/-]` are not read. The root and each package are judged on their own dependencies, files and facts; versions are never merged across packages. A package's project root is what its signals' `in: root` reads, and its versions are resolved from that root's locks (`clients/pnpm-lock.yaml` for `clients/apps/web`); its tools are looked for from its directory up to the repository's root (`clients/node_modules/.bin`). Test: `crates/forge-detect/tests/spec_inputs.rs::projects_below_the_root_are_found`. A pack is detected when it is detected at the root or in one package; `files_any` globs match relative to each package, and the root's files are those outside every package.
- **Where rules apply.** A pack detected only in some workspace packages (not at the root, not added in `forge.yaml`, not required) applies to those packages: its ast-grep and grep rules are scoped to them, and its rules file gets `paths:` frontmatter (§7.1). Its guard, permission and sandbox entries apply to the whole repository. A check runs at the root when its pack is detected there and the root configures the audited tools it needs, else in each package that has its pack and configures them; `forge status` shows `(in <dirs>)`.

### 5.4 Facts and context items

Facts are named values read from the repository's files. Each place (the root, each workspace package) has its own. A fact is ecosystem data (§5.3): an `ecosystem.yaml` declares it (`facts: {<name>: {description, otherwise}}`) and packs give it signals; its value is the first signal that holds, by rank, else `otherwise`. Its values (what `detect.facts_any`, `when.facts` and an adapter's `session_path` may name) are `otherwise` and its signals' values. A local pack may declare facts and add signals; its packs, capabilities and rules are checked against the repository's facts.

Most facts read committed files and are the same on every machine. A signal may also read the environment (`env:`) or a file git ignores (`.env`): the database facts do, so their values are this machine's. Those are named only by a rule's `when.facts` (§6.1), which is judged when the rule runs and never changes the plan, the lock or the rules files; `detect.facts_any`, a context item's `when.facts` and a capability's `when` are judged when the repository is planned: the built-in packs name only facts that read committed files there, since a machine's fact would make the rules files differ between machines.

A project overrides a fact with a local pack's `ecosystem.yaml` (§5.6): a signal of a lower rank decides first, one with a built-in signal's rank replaces it, and one without `any` always holds:

```yaml
# .forge/packs/acme/ecosystem.yaml (with .forge/packs/acme/pack.yaml)
signals:
  sql.dialect:
    - {rank: 1, value: postgresql}        # our migrations target Postgres, whatever the URL says
```

```yaml
signals:
  js.yarn:
    - rank: 10
      value: berry
      facts: {js.pm: yarn}           # facts declared before this one hold
      in: [package, root]            # where the conditions look, in order (default: package)
      any:                           # one holds (none: always)
        - {file: .yarnrc.yml}        # the file exists; with toml|json|yaml: <key> ("": it parses) and is: string|list|table|null, the key is there; with regex, its text matches
        - {pin: yarn, version: ">=2"}   # the first place pinning yarn pins a version in range
    - {rank: 20, value: classic, facts: {js.pm: yarn}}
  js.pm:
    - {rank: 10, pinned: true, in: [package, root]}   # the pinned manager, when it is a value of the fact
```

Other conditions: `file` may list several files (one of them), and a name ending with `/` is a directory that exists; `files: [glob]` (the package's own files; with `regex`, one whose text matches), `declares: <source>` (the named dependency source declares a dependency there), `env: <VARIABLE>` (the variable is set and not empty; with `regex`, its value matches; `in` does not apply). The built-in facts:

**`python.pm`** (`python`; signals of `python/uv`, `python/poetry`, `python/pdm`, `python/pipenv`, `python/pip`), first match wins:

| Files | Fact |
|---|---|
| `uv.lock` (here or at the root) | `uv` |
| `poetry.lock` (here or at the root) | `poetry` |
| `pdm.lock` (here or at the root) | `pdm` |
| `Pipfile.lock` or `Pipfile` | `pipenv` |
| `pyproject.toml` whose `[tool.poetry]` declares dependencies | `poetry` |
| `uv.toml`, or a `[tool.uv]` table in `pyproject.toml` (here or at the root) | `uv` |
| `pyproject.toml` with a `[project]` table or `[dependency-groups]` | `pyproject` |
| `requirements*.txt` or `requirements/*.txt` (no pyproject, or one holding only tool config) | `pip` |
| `setup.py` or `setup.cfg` | `pip` |
| none of these (plain scripts, or no Python) | `none` |

uv is the package manager only once it has left its mark (`uv.lock`, or its settings): a `pyproject.toml` that only declares the project is any installer's (`pip install -e .`), and its packs and rules are not uv's.

**`python.requirements`** (`python/pip`): how the place's requirements files (`requirements*.txt`, `requirements/*.txt`) write their package entries: `pinned` when each file with an entry pins every one to an exact version (`name==1.2.3`; URL and VCS references count as pinned; options, includes and comments are not entries), `unpinned` when an entry is a bare name or a range, `none` when there is no entry.

**`js.pm`** (`typescript`; signals of `typescript/npm`, `typescript/pnpm`, `typescript/yarn`, `typescript/bun`): the package manager pinned by `packageManager` or `devEngines.packageManager` (the package's, then the root's); else the lock file (`bun.lock`/`bun.lockb` → `bun`, `pnpm-lock.yaml` → `pnpm`, `yarn.lock` → `yarn`, `package-lock.json`/`npm-shrinkwrap.json` → `npm`, in this order; the package's directory, then the root); else the package manager's config (`pnpm-workspace.yaml` → `pnpm`, `.yarnrc.yml` → `yarn`); else `npm` when there is a `package.json`; else `none`. The package-manager packs (`typescript/npm`, `typescript/pnpm`, `typescript/yarn`, `typescript/bun`) are detected by it, so exactly one is active.

**`js.yarn`** (`typescript`; signals of `typescript/yarn`): where `js.pm` is `yarn`, `berry` (Yarn 2 and later: a `.yarnrc.yml` in the package's directory or the root, or a pinned Yarn 2 or later), else `classic`; `none` for another package manager. `typescript/yarn` is detected by `js.yarn: berry`: Yarn 1 projects have no package-manager pack.

**`db.url`** (`sql`; signals of `python/sqlalchemy/alembic`): the kind of database the project's database URL names, from the first source that sets one: `DATABASE_URL` in the environment, else in `.env` (the place's, else the root's; `export` and quotes allowed), else `sqlalchemy.url` in `alembic.ini`. `postgresql` (`postgres://`, `postgresql://`, with a `+driver` too), `mysql` (`mysql…`, `mariadb…`), `sqlite`, `other` (any other URL), `none` (no source sets one). This machine's.

**`db.host`** (`sql`; signals of `python/sqlalchemy/alembic`): whether the host of that URL is on this machine: `local` for `localhost`, `127.0.0.1`, `::1`, no host, or a Unix socket (`host=/…`, `%2F…`), an empty `sqlalchemy.url` included; `remote` for another; `none` without a URL. This machine's.

**`sql.dialect`** (`sql`; signals of `typescript/drizzle`): the SQL dialect the project's migrations target, from the first migration tool whose config says so: a `supabase/migrations/` directory (`postgresql`); Flyway's `flyway.url` (`flyway.conf`, `conf/flyway.conf`) or `url` (`flyway.toml`) naming `jdbc:postgresql:` (`postgresql`), else `other` where Flyway is configured; Sqitch's `engine = pg` (`postgresql`), else `other` with a `sqitch.plan`; Atlas's `url` or `dev` naming Postgres (`postgresql`), else `other` with an `atlas.hcl`; drizzle.config's `dialect` (`postgresql`, `sqlite` for `sqlite` and `turso`, `mysql`), else `other` with a drizzle.config; else `db.url`'s (`postgresql`, `mysql`, `sqlite`, `other`); else `none`. This machine's where `db.url` decides.

**`alembic.sqlite`** (`python/sqlalchemy/alembic`): `yes` when the project's Alembic migrations also run on SQLite: `alembic/env.py` sets `render_as_batch=True` on a line that is not a comment, or `alembic.ini`'s `sqlalchemy.url` is a `sqlite` URL (the place's, else the root's); else `no`.

**Context items.** Each active pack's `context` items are rendered into its rules file (§7.1), in pack-id order:

- An item without `when` is rendered wherever its pack is active, so its text must hold for every project the pack is detected in.
- An item with `when` is rendered when one of its `when.packs` is active (if given) and, in one place the pack applies to, every other condition holds: each `deps` entry declared in range, a file matching one of `files`, each `facts` entry equal to one of its values. A pack applies to the root and the packages it was detected in; a pack detected nowhere (added, required) is judged at the root alone.
- An item whose `id` an earlier pack already rendered is left out: shared norms are written once (the `code` pack holds the norms the language packs share).
- At user level there are no facts: only items without conditions, or with `packs` alone, can hold.
- Context states norms, as facts about the project. It never claims that a tool enforces them (the `enforcement-claim` lint, §6.6), never names Forge's internals, and never enforces anything: enforcement is done by checks and hooks.

### 5.5 `forge.yaml`

```yaml
forge: "0.5"                # required: ^\d+\.\d+$
packs:
  add: [pack-id]
  remove: [pack-id]
enforce:                    # who each rule is enforced for (below)
  <pack-id or id>: project | local | {off: reason}   # a rule's, capability's or offer's id
accept:                     # findings accepted on purpose, any rule's (§10.5)
  - rule: <rule-id>
    file: glob              # the finding's file; file, change or both
    change: string          # the finding's text (with or without its path:line)
    reason: string          # required
files:                      # file roles (§15.4)
  <role>: {add: [glob], set: [glob]}
python:                     # the python pack's section
  untyped-packages: any | source   # installed packages without typing: Any to ty (default), or inferred from their source (§15.2)
docker:                     # the docker/compose pack's section
  compose:
    not-dependencies: [service]    # compose services run from an image that no test depends on (docker/compose/tests-use-testcontainers)
```

- Every other key is a section a pack declares in its `pack.yaml` (`settings: {<section>: <shape>}`): the shape a small JSON Schema (`type`: `object`, `array`, `string`, `boolean`, `integer`; `description`, `enum`, `properties`, `items`, `minLength`; an object, one with `properties`, takes no other key). A section is accepted whether its pack is active or not, as `forge.yaml`'s own keys are. The built-in packs' sections (`python`, the python pack's; `docker`, docker/compose's) are indexed at build time and in the published schema (`schemas/forge.schema.json`); a local pack's section is checked against its shape when `forge.yaml` loads (`invalid project: /<section>/<key> …`). No pack declares one of `forge.yaml`'s own keys (`settings: files is one of forge.yaml's own keys`), two built-in packs one section (the build fails), or a local pack a built-in pack's section (`settings: python is the python pack's section`). The code that reads a section is its pack's.
- An `enforce` entry naming no pack, rule, capability or offer Forge knows is a warning; one naming something not active here says nothing.
- `forge.yaml` is an input: `apply` writes it only to record the person's answers about who rules are enforced for (below), in its `enforce` block, and nothing else. It is behind a permission `ask` (§7.2).
- An empty `forge.yaml` (nothing, or only comments) is as if there were none, and a key left empty (`accept:` with its entries removed) as if it were absent. Test: `crates/forge-packs/tests/loading.rs::project_config`.

**Who a rule is enforced for.** Each active rule takes one decision, whatever enforces it:

| Decision | Binds | Recorded in | Enforced by |
|---|---|---|---|
| `project` | everyone on the repository | `forge.yaml` (committed) | every person's hooks, the pre-commit hook, CI |
| `local` | each person who takes it | `forge.yaml` says the project leaves it to each person; `.forge/local/forge.yaml` (never committed) says this person takes it | that person's hooks and pre-commit hook; never CI |
| `{off: <reason>}` | everyone | `forge.yaml` | nothing |

- An entry names a pack or an id; the most specific entry decides (the rule's own, else its nearest pack's: `python` decides `python/django`'s rules that have none of their own). An active rule with no entry is **undecided**: it is enforced for the project, as the packs propose, and `forge status` lists it until someone decides.
- `off` turns the convention off, not what runs it: a tool rule's settings are no longer required, while the tool keeps running for every other setting that is on, and Forge never switches a setting off in the tool.
- `.forge/local/forge.yaml` (`enforce: {<pack or id>: local}`, `local` only: `invalid local config: … only \`local\` is decided here`) is read with `forge.yaml`. It takes what the project leaves to each person or turns off; it turns nothing off, so a project rule stays enforced for everyone. A rule enforced for this person only is listed `(just me)` by `forge status` and stays out of everything the project shares: the lock's `[rules]` (§12) and the shared settings entries (§7.2). The directory holds a `.gitignore` of `*`, written by `apply`.
- An offer changes the project's files (§3.5): it is asked only when it is enforced for the project (decided `project`, or undecided). A capability is active unless it is off here (§20.2).
- `forge apply` asks at the terminal about the undecided rules, a pack at a time (a child pack before its parent), and on request a pack's rules one by one: `Enforce them? [p]roject / [l]ocal (just me) / [o]ff / [c]hoose per rule`; `o` asks the reason. It records each answer in `forge.yaml`'s `enforce` block (created when absent; one written another way is not rewritten, the entries are printed to add) and a `local` one also in `.forge/local/forge.yaml`, then plans again. With `--yes`, `--dry-run` or no terminal nothing is asked. Tests: `crates/forge-cli/src/project/decisions.rs` (unit: where the answers are recorded), `crates/forge-cli/tests/spec_cli.rs::a_rule_left_to_each_person_is_enforced_for_those_who_take_it`.

### 5.6 Local packs and rules

- `.forge/packs/<id>/` holds local packs, laid out as built-in packs are (§5.2). A local pack's id may not be a built-in pack's id: `pack id "<id>" is a built-in pack's; a local pack needs an id of its own`.
- `.forge/rules/<name>.yaml` holds standalone rules. A local rule whose `id` equals an active pack rule's `id` replaces it entirely. A local rule is kept when its pack is active or is not a known pack at all; one for a known pack that is not active is ignored, with the warning `<file>: pack "<pack>" is not active here; rule <id> is ignored`.
- `.forge/capabilities/<name>.yaml` holds standalone capabilities, which replace and add to the packs' as local rules do (§20.1).
- `.forge/offers/<name>.yaml` holds standalone offers (§3.5), which replace and add to the packs' as local rules do (one for a known pack that is not active is left out); `forge.yaml`'s `enforce` turns an offer off by id, as a rule. Their templates are files beside them.
- `.forge/roles/<name>.yaml` holds standalone file roles (§15.4): one adds a role, or replaces the pack role of its name whether that pack is active or not. A local pack's role may not have a built-in role's name.
- A local pack's `ecosystem.yaml` adds to the built-in ecosystem data (§5.3, §5.4): its facts, signals, dependency sources and locks join the built-in ones, and one with a built-in entry's rank replaces it; detection reads it whether the pack is active or not.
- `.forge/adapters/<tool>.yaml` holds the project's tool adapters (§16.2): one adds a tool, or replaces the pack adapter of its name. A local pack's adapter may not have the name of a built-in or another local pack's adapter: `adapter <tool> is also <file>'s; replace an adapter in .forge/adapters/`.
- `.forge/builtins/<name>.yaml` holds the project's builtin data (§6.4): each top-level key replaces the packs' key of that name, whole (Squawk's `blocking`, a package manager's `lock`). A setting a `keys` target asserts (§6.2) is the rule's: a project changes it with a local rule of the same id (§6.1).
- Local packs, rules, capabilities, offers, roles, adapters and builtin data are inputs, behind the permission `ask` on `Edit(.forge/**)` (§7.2). They are validated and linted as built-in ones are, by every command that loads packs.

### Tests

- Strict YAML, schemas, layout, local packs and rules, the cache: `crates/forge-packs/tests/loading.rs`, `crates/forge-packs/tests/schemas.rs`, `crates/forge-packs/src/yaml.rs` (unit).
- forge.yaml's packs' sections: `crates/forge-packs/tests/loading.rs::forge_yaml_sections_are_the_packs`, `crates/forge-packs/src/settings.rs` (unit: `shapes_are_schemas`, `built_in_sections_are_the_packs`).
- Lints: `crates/forge-packs/tests/lints.rs`, `crates/forge-packs/src/lint.rs` (unit).
- Role files in packs and `.forge/roles/`: `crates/forge-packs/tests/roles.rs`.
- Adapter files in packs and `.forge/adapters/`: `crates/forge-packs/tests/adapters.rs`.
- Detection kinds, dependencies, `forge.yaml` add/remove and its warnings, workspaces, libraries and publishing evidence, vendored directories, wildcards never reaching hidden or environment directories: `crates/forge-detect/tests/spec_inputs.rs` (`wildcards_never_reach_hidden_or_environment_directories`), `crates/forge-detect/src/facts.rs` (unit, `wildcards_reach_hidden_and_vendored_directories_only_by_name`); `crates/forge-detect/src/*.rs` (unit); the generator samples in `crates/forge-cli/tests/apply.rs`.
- `forge.yaml` validation, local packs' context, `tool_off`: `crates/forge-cli/tests/spec_cli.rs`.
- `db.url`, `db.host`, `sql.dialect` and `alembic.sqlite`, and one fact computed alone: `crates/forge-detect/src/signals.rs::database_facts`, `::one_fact_on_its_own` (unit).
- `python.pm`, `python.requirements`, `js.pm` and `js.yarn`: `crates/forge-detect/src/signals.rs::python_pm_table`, `::requirements_entries`, `::js_pm_cases`, `::the_package_lock_comes_before_the_root_lock`, `::yarn_lines` (unit); `crates/forge-detect/tests/spec_inputs.rs::package_manager_facts`, `::one_package_manager_pack_follows_js_pm`.
- Ecosystem data: `crates/forge-packs/src/ecosystem.rs` (unit: the built-in facts and values, ranks, a local entry replacing one); `crates/forge-detect/tests/spec_inputs.rs::a_local_pack_adds_and_replaces_ecosystem_data`; `crates/forge-packs/tests/loading.rs::context_is_pack_yaml_only` (a local pack's facts, a local fact); `crates/forge-ecosystems/src/lib.rs::every_declaration_has_its_code` (unit), `crates/forge-ecosystems/src/{python,typescript}/mod.rs` (unit: the forms and lock readers), `crates/forge-detect/src/locks.rs::locks_resolve_in_rank_order_with_the_ecosystems_names`, `crates/forge-detect/src/deps.rs` (unit: the forms through the data).
- Context items and `when`: `crates/forge-render/tests/context.rs`, `crates/forge-render/tests/builtin_context.rs`.
