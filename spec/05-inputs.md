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
  - {tool: biome, expects: lint/<group>/<name>, reason: string}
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
```

- `requires` and every `when.packs` must name loaded packs; a local pack may require built-in packs.
- **`tool_off`.** Where the pack is active, no rule's `tool` target with that `tool` and `expects` is audited or demanded (nor its rule's `ast-grep` stand-in). `forge status` lists the rule as `not enforced here: <tool> <expects> switched off by <pack> (<reason>)` and under `Switched off by packs:` (`--json`: `switched_off`, with the rules that asked for it). `forge init` writes the diagnostic as `"off"` in Biome's config (`linter.rules.<group>.<name>`). It is for a diagnostic whose fix is harmful in that framework (NestJS: `useImportType`).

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
- **Ecosystem data.** What detection reads of manifests, locks, workspaces, libraries and package managers is the packs' `ecosystem.yaml`, not Forge's code; Forge holds the evaluators and the format readers (PEP 508 requirements, requirements files, npm ranges, Poetry/Pipenv constraints, a pinned package manager; the lock formats `toml-packages`, `pipfile-lock`, `bun-lock`, `pnpm-lock`, `yarn-lock`, `npm-lock`). Order across packs is a `rank` (lower first); two entries of one kind with one rank are an error (`<file>: another signal of <fact> has this rank`), except that a local pack's entry with a built-in entry's rank replaces it. The ecosystems are declared there too, by id (`ecosystems: {<id>: {description, label, names, manager, installed}}`): `names`, how its package names compare (`exact`, the default; `scoped`, as written, `@scope/*` naming a scope's packages; `pep503`); `label`, how docs name it; `manager`, the fact naming a place's package manager of it; `installed`, how an installed package names itself (`{manifest, format, name, version}`: an adapter's version from it, §16.3). Every `ecosystem` a pack, rule, dependency source, lock, library or publish entry names is a declared id (`invalid rule: ecosystem x is not one the ecosystem data declares (pypi, npm)`). The built-in ones: `pypi` (python: PEP 503 names, `python.pm`) and `npm` (typescript: scoped names, `js.pm`, `package.json`'s `name` and `version`).

```yaml
# packs/typescript/ecosystem.yaml
ecosystems:
  npm:
    description: "JavaScript packages (the npm registry)"
    names: scoped
    manager: js.pm
    installed: {manifest: package.json, format: json, name: name, version: version}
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

  `dependencies` are read in rank order; a file's entries in order, the last declaration of a name winning; across files and sources the first declaration stays, unless the source `replaces` (`forms`: `requirements`, `requirements-file`, `ranges`, `constraints`, `pin`: the package manager pinned, the last found, also a dependency at its version). `locks` resolve versions in rank order, the first lock that has a package winning. `workspaces: {packages, skip, members: [{file, json|toml|yaml: key, exclude, default}]}`, `libraries: [{ecosystem, file, all: [test]}]` (a test: `key` present, `is`, `equals`, `nonempty`, `item_matches`; `files`; `published`; `not`, `any`, `all`), `publish: [{ecosystem, ci, matches, files}]`.
- **Dependencies.** npm: `package.json` `dependencies`, `devDependencies`, `optionalDependencies`, `peerDependencies`, and the package manager it pins (`packageManager`, else `devEngines.packageManager`) as a dependency at that version (`typescript`). PyPI: `pyproject.toml` `[project] dependencies`, `optional-dependencies`, `[dependency-groups]` (`python`), `[tool.uv] dev-dependencies` (`python/uv`), Poetry's dependency tables (`python/poetry`); `requirements*.txt` at the top level and `requirements/*.txt` (`python/pip`); `Pipfile` (`python/pipenv`). Versions are resolved from the root's lock files (npm: `bun.lock`, `pnpm-lock.yaml`, `yarn.lock`, `package-lock.json`; PyPI: `uv.lock`, `poetry.lock`, `pdm.lock`, `Pipfile.lock`: each manager's pack), else the lowest declared version. Ranges use npm semver syntax; a version that cannot be read (`workspace:*`, a URL) satisfies every range.
- **Libraries.** A Python library is a `[project]` with a `name` and a `[build-system]`, no `scripts` or `gui-scripts`, no `manage.py`, no `Private ::` classifier, and evidence of publishing (classifiers, or CI that uploads to PyPI). An npm library is a named, non-private package that exports an API (`exports`, or `main`/`module` with `types`/`typings`/`files`) and is published (`publishConfig`, or CI that publishes to npm). CI evidence is read from `.github/workflows/*.y*ml` and `.gitlab-ci.yml` (`pypa/gh-action-pypi-publish`, `uv|poetry|hatch|flit|pdm publish`, `twine upload`; `npm|pnpm|bun publish`, `yarn [npm] publish`, `changesets/action`, `semantic-release`, `JS-DevTools/npm-publish`) and from `.changeset/config.json` (`release`). The tests are `libraries` of `python` and `typescript`.
- **Sources.** A file counts for `sources_any` when no directory on its path is `.git` or one of the role `non-sources` (§15.4: `vendored`'s, and `.venv`, `.env`, `env`, `build`, `dist`, `.tox`, `.nox`, `.eggs`, `.mypy_cache`), it is not under `.forge/` or `.claude/`, and it is not one of the role `generated-sources` (`python-generated`: protobuf's `*_pb2.py`, `*_pb2_grpc.py` and their stubs). It detects a project by its own source files when it has no packaging file (plain scripts).
- **`forge.yaml`.** `packs.add` activates a pack and its ancestors; `requires` activates the required pack and its ancestors; `packs.remove` deactivates a pack, its whole subtree, and every pack that requires a removed pack. An unknown pack, or a user-level pack in `packs.add`, is a warning.
- **Workspaces.** The workspace packages of a monorepo are the directories holding a `package.json` or `pyproject.toml` (`workspaces.packages`) matched by `pnpm-workspace.yaml` `packages`, `package.json` `workspaces` (array, or `{packages}`), `[tool.uv.workspace] members`, or `lerna.json` `packages` (default `packages/*`), minus `!` patterns and uv's `exclude` (`workspaces.members`). Without a declaration there are none. Directories under `node_modules` (`workspaces.skip`) or with characters outside `[A-Za-z0-9._@+/-]` are not read. The root and each package are judged on their own dependencies, files and facts; versions are never merged across packages. A pack is detected when it is detected at the root or in one package; `files_any` globs match relative to each package, and the root's files are those outside every package.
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
disable:
  - id: <rule-id>           # or a capability id (§20.1)
    reason: string          # required
accept:                     # findings accepted on purpose, any rule's (§10.5)
  - rule: <rule-id>
    file: glob              # the finding's file; file, change or both
    change: string          # the finding's text (with or without its path:line)
    reason: string          # required
files:                      # file roles (§15.4)
  <role>: {add: [glob], set: [glob]}
python:
  untyped-packages: any | source   # installed packages without typing: Any to ty (default), or inferred from their source (§15.2)
docker:
  compose:
    not-dependencies: [service]    # compose services run from an image that no test depends on (docker/compose/tests-use-testcontainers)
```

- A `disable` naming a rule that is not active is a warning; one naming a capability is decided with the capabilities (§20.2).
- `forge.yaml` is an input: `apply` never writes it. It is behind a permission `ask` (§7.2).

### 5.6 Local packs and rules

- `.forge/packs/<id>/` holds local packs, laid out as built-in packs are (§5.2). A local pack's id may not be a built-in pack's id: `pack id "<id>" is a built-in pack's; a local pack needs an id of its own`.
- `.forge/rules/<name>.yaml` holds standalone rules. A local rule whose `id` equals an active pack rule's `id` replaces it entirely. A local rule is kept when its pack is active or is not a known pack at all; one for a known pack that is not active is ignored, with the warning `<file>: pack "<pack>" is not active here; rule <id> is ignored`.
- `.forge/capabilities/<name>.yaml` holds standalone capabilities, which replace and add to the packs' as local rules do (§20.1).
- `.forge/offers/<name>.yaml` holds standalone offers (§3.5), which replace and add to the packs' as local rules do (one for a known pack that is not active is left out); `forge.yaml`'s `disable` turns an offer off by id, as a rule. Their templates are files beside them.
- `.forge/roles/<name>.yaml` holds standalone file roles (§15.4): one adds a role, or replaces the pack role of its name whether that pack is active or not. A local pack's role may not have a built-in role's name.
- A local pack's `ecosystem.yaml` adds to the built-in ecosystem data (§5.3, §5.4): its facts, signals, dependency sources and locks join the built-in ones, and one with a built-in entry's rank replaces it; detection reads it whether the pack is active or not.
- `.forge/adapters/<tool>.yaml` holds the project's tool adapters (§16.2): one adds a tool, or replaces the pack adapter of its name. A local pack's adapter may not have the name of a built-in or another local pack's adapter: `adapter <tool> is also <file>'s; replace an adapter in .forge/adapters/`.
- `.forge/builtins/<name>.yaml` holds the project's builtin data (§6.4): each top-level key replaces the packs' key of that name, whole (Squawk's `blocking`, a package manager's `lock`). A setting a `keys` target asserts (§6.2) is the rule's: a project changes it with a local rule of the same id (§6.1).
- Local packs, rules, capabilities, offers, roles, adapters and builtin data are inputs, behind the permission `ask` on `Edit(.forge/**)` (§7.2). They are validated and linted as built-in ones are, by every command that loads packs.

### Tests

- Strict YAML, schemas, layout, local packs and rules, the cache: `crates/forge-packs/tests/loading.rs`, `crates/forge-packs/tests/schemas.rs`, `crates/forge-packs/src/yaml.rs` (unit).
- Lints: `crates/forge-packs/tests/lints.rs`, `crates/forge-packs/src/lint.rs` (unit).
- Role files in packs and `.forge/roles/`: `crates/forge-packs/tests/roles.rs`.
- Adapter files in packs and `.forge/adapters/`: `crates/forge-packs/tests/adapters.rs`.
- Detection kinds, dependencies, `forge.yaml` add/remove and its warnings, workspaces, libraries and publishing evidence, vendored directories, wildcards never reaching hidden or environment directories: `crates/forge-detect/tests/spec_inputs.rs` (`wildcards_never_reach_hidden_or_environment_directories`), `crates/forge-detect/src/facts.rs` (unit, `wildcards_reach_hidden_and_vendored_directories_only_by_name`); `crates/forge-detect/src/*.rs` (unit); the generator samples in `crates/forge-cli/tests/apply.rs`.
- `forge.yaml` validation, local packs' context, `tool_off`: `crates/forge-cli/tests/spec_cli.rs`.
- `db.url`, `db.host`, `sql.dialect` and `alembic.sqlite`, and one fact computed alone: `crates/forge-detect/src/signals.rs::database_facts`, `::one_fact_on_its_own` (unit).
- `python.pm`, `python.requirements`, `js.pm` and `js.yarn`: `crates/forge-detect/src/signals.rs::python_pm_table`, `::requirements_entries`, `::js_pm_cases`, `::the_package_lock_comes_before_the_root_lock`, `::yarn_lines` (unit); `crates/forge-detect/tests/spec_inputs.rs::package_manager_facts`, `::one_package_manager_pack_follows_js_pm`.
- Ecosystem data: `crates/forge-packs/src/ecosystem.rs` (unit: the built-in facts and values, ranks, a local entry replacing one); `crates/forge-detect/tests/spec_inputs.rs::a_local_pack_adds_and_replaces_ecosystem_data`; `crates/forge-packs/tests/loading.rs::context_is_pack_yaml_only` (a local pack's facts, a local fact); `crates/forge-detect/src/locks.rs::every_named_reader_exists` (unit).
- Context items and `when`: `crates/forge-render/tests/context.rs`, `crates/forge-render/tests/builtin_context.rs`.
