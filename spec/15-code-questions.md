## 15. Code questions

A rule says **what** it needs to know about the code; Forge decides **how** to find it out. A code question is a question a rule asks in its YAML, answered by one implementation per language. Rules never name the tool that answers: replacing ty or TypeScript's server changes the engine, never a rule.

- A code question never decides on names the project chose (variables, receivers, helpers, parameters). A library's own API names and a tool's literal conventions (`Dockerfile`, `*_TOKEN` keys in `.env`) are allowed, and each file convention can be changed in `forge.yaml` (15.4).
- There is no fallback. A question the types engine cannot answer leaves its matches unconfirmed and gives a note for the person naming the rules it leaves unchecked. It is never taken as a pass, never replaced by a weaker heuristic, and never a finding for the agent.

| Code question | Asked from | Answers |
|---|---|---|
| types | `where: {<VAR>: {type: …}}` on an `ast-grep` target | what the static type of the expression bound to a metavariable is declared as (15.1) |
| declared | `where: {<VAR>: {declared: …}}` | what a name refers to: an imported function, class or module, through aliases and re-exports (15.6) |
| deprecated | `where: {<VAR>: {deprecated: true}}` | whether a name is a use of a declaration marked `@deprecated`; TypeScript only (15.7) |
| files | `@<role>` in `scope.files`, `when_changed`, `config_files`, check commands and a where `module` | the paths of a file role (15.4) |

### 15.1 Types

```yaml
# packs/python/sqlalchemy/rules/no-query-api.yaml
enforce:
  - target: ast-grep
    mode: forbid                    # forbid or advise
    rule: {pattern: "$S.query($$$)"}
    where:
      S: {type: {package: sqlalchemy, name: [Session, scoped_session, AsyncSession, async_scoped_session]}}
```

`where` maps single metavariables of the rule (`S` for `$S`; a name of capitals, digits and `_`) to a condition: `{type: <spec>}`, `{declared: <spec>}`, `{deprecated: true}` or `{not: <condition>}`. A condition's spec may be one spec or a list (it holds when one does). A spec has `package` and/or `module` (a string or a list; at least one: a name alone would be a guess), optionally `name` (a string or a list) and `unknown: match | no-match` (default `no-match`).

When a rule loads, Forge rejects: `where` on a mode other than `forbid` or `advise` (`invalid rule: a where target's mode is forbid or advise`); a spec with neither `package` nor `module`; `deprecated` written other than `deprecated: true`; `deprecated` in a rule whose language's types engine does not answer it (its language table entry's `types.deprecated`, §6.1: Python's deprecations are ty's own `deprecated` rule; `invalid rule: where deprecated is not answered for python by its types engine (ty) (§15.7)`); `needs` without `where` (`invalid rule: needs requires where`).

**Semantics.** For each match, each condition is evaluated on the code its metavariable is bound to; the match stands only when all of them hold.

1. **The expression's type** is what the language's checker infers for exactly that expression, in the file as it is on disk. The types engine shows the server, in memory only, the file with the expression bound to a fresh name (Python `(__forge_tN := (<expr>))`, TypeScript `((__forge_tN = (<expr>)) => __forge_tN)()`), asks `textDocument/typeDefinition` at that name, then shows it the file as it is. Any expression works: a name, an attribute, a call such as `sessionmaker(e)()`, a subscript. Nothing is written to the project.
2. **Declarations.** Each location returned is the declaration of the type or of one member of a union or intersection. Import aliases, re-exports and type aliases are resolved by the checker: a declaration has the name it is declared with (`Session`, never the alias `Db`). An object type literal is named by the type alias that declares it. When TypeScript's servers give no type definition (an intersection, an alias of one), the engine reads the inlay hint of the bound name's type, the type as the checker prints it with each name linked to its declaration, and takes the names at its top level: the type it names, or each member of a union or intersection; never a type argument, an object or function type, or an array.
3. **Supertypes.** Each declaration counts with its supertypes, transitively, at most 64: Python through the server's type hierarchy; TypeScript through the `extends` and `implements` clauses of classes and interfaces, and the types a type alias's body is made of. A project class deriving from `Session` is a `Session`. Assignability is nominal: a compatible type that does not derive from the declaration does not count.
4. **Generics.** Type arguments are ignored: `list[Session]` is `list`.
5. **Where a declaration is** decides its package and module. Python: under `site-packages` or `dist-packages`, the package is the first path segment (`<pkg>-stubs` counts as `<pkg>`) and the module the dotted path without `__init__`; typeshed's `stdlib/` and `stubs/<dist>/` likewise; the standard library's own sources (`lib/python3.X/`) too. TypeScript: under the innermost `node_modules/`, the package is `<name>` or `@scope/name` (`@types/x` counts as `x`) and the module `<package>/<path without extension>`; TypeScript's own `lib.*.d.ts` are package `typescript`, module `typescript/lib/<name>`. A declaration in the project has no package; its module is its path (Python: dotted, without a leading `src.`; TypeScript: without the extension).
6. **A spec holds** when one declaration or supertype has the package (one of the list), the module (equal, or a prefix by whole segments: `.` in Python, `/` in TypeScript) and the name (one of the list) the spec gives. With a union, one member is enough.
7. **Unknown types.** When the checker does not know the type (Python `Any` or `Unknown`; TypeScript `any`, `unknown`, an error: no declaration), a spec does not hold unless it says `unknown: match`. Type conditions therefore rely on typed code, which the typing rules enforce (`python/no-unknown`, `python/no-explicit-any`, `typescript/no-implicit-any`, `typescript/no-explicit-any`).
8. `not` inverts its condition. A metavariable the match did not bind is not evaluated.
9. **Code that is not an expression.** A metavariable bound to code that cannot be bound as an expression (a parameter's or a keyword argument's name, a type) makes the server report a syntax error in the code the binding inserts. Its type cannot be asked: the match is dropped and the person gets the note `not checked: <file>:<line>: $<VAR> is bound to `<code>`, which is not an expression: its type cannot be asked` for the rule. The file's other matches are still answered.

**Stubs.** A library whose types the checker sees only through a stub package (`django-stubs`, `celery-types`) is named in the target's `needs: [{ecosystem, name}]`. Where the rule applies and the project does not declare that package, `forge status` reports the target `not enforced here: the types engine needs <package> installed to see the types this rule checks (add it as a development dependency)`.

**Where it runs.** The checker (§10) runs a rule's ast-grep target, keeps the matches it would report, and asks the types engine about those whose rule has `where` (one `types` request per language, all matches at once). It keeps the matches the types engine confirms (`holds`) and drops the others (`fails`, `unchecked`). After an edit it asks only an engine already running (100 ms to answer a ping, 300 ms for the question); `forge check` and Stop start it when none runs and wait up to 60 s for the answer.

### 15.2 Engines

Each engine is pack data: its adapter's `types_engine` section (§16; a built-in adapter's only), which the daemon runs generically, one slot per engine name (the language table's `types.engine`, §6.1, one a built-in adapter's `types_engine` serves), and its pack's types code, which asks the server (`code`: an ecosystem's `code.types`, §5.3, in `crates/forge-ecosystems/src/<pack>/types.rs`). The section gives `engine`, `code`, `label` (the notes' "the <label> types engine"), `server` (its name until it answers), `preload` (load one file of each project in the background once started), `watch` (the extensions of the changed files it is told of; none: all), `package` (`{ecosystem, name, missing, absent}`: the project's package it runs, found from the root up as the ecosystem's `environment` and `installed` say: the one whose manifest names it, so a package installed under an alias is found by its own name (TypeScript 7's migration installs `typescript` as an alias of `@typescript/typescript6` and the compiler as `"@typescript/native": "npm:typescript@7"`: the compiler is the project's TypeScript), else the folder of that name; when neither the root nor a directory above it has it, the newest version installed in a workspace package (a project below the repository's root: `clients/apps/web`, §5.3); `missing`, the note when the root has it not installed; `absent`, the error when the server cannot start without it), `runtimes` (the first on the PATH runs a `script`), `servers` (the first whose `version: {min, max}` holds for the package's major: its `name`, `run`, the first that is there of `pinned` (Forge's pinned copy of the adapter's tool), `native` (an executable under a `node_modules` of the package's directory or above it, `{platform}` and `{arch}` named by `platforms` and `arches`) and `script` (a script of the package on the runtime), `missing` (why none is, `{version}`), `args`, `protocol` (`lsp`, whose framing, handshake and documents the engine keeps, with the client's `capabilities` and each `configuration` section's answer, `"{settings}"` being what the pack's code configured; or the code's own: `tsserver`, configured with `configure`), `languages` (a document's language id by its extension, `*` any other), `deprecated` (the codes of its diagnostics that mark a deprecated use, for the code that reads them: tsc's servers' 6385 and 6387)) and `examples` (the project of a rule's type-checked examples, §11.4). What the code keeps: ty's settings, the probe of the packages without typing, the bound expressions, the type hierarchy and how a declaration's file gives its package and module; tsserver's protocol, the declaration scanner, the deprecated diagnostics (by the server's `deprecated` codes) and a change's importers.

| Language | Server | Version | Environment |
|---|---|---|---|
| Python | `ty server` | Forge's pinned ty (§17) | the project's virtual environment: `$VIRTUAL_ENV` when it holds `bin/python`, else `.venv` |
| TypeScript | the project's own TypeScript (the installed package named `typescript`, under its name or an alias, resolved from the root upwards): 7 and later, its language server (`tsc --lsp --stdio`, the native compiler `@typescript/typescript-<platform>-<arch>/lib/tsc`, else `bin/tsc` on a JavaScript runtime); 5 and 6, its `lib/tsserver.js` on a JavaScript runtime | the project's | the project's `tsconfig.json` files and `node_modules` |

- The JavaScript runtime is `node` on `PATH`, else `bun`. TypeScript 5 or 6 without one does not start: `TypeScript <version> needs a JavaScript runtime for tsserver, and none is configured`.
- Where the project does not configure ty, the servers' inline configuration sets the levels the active rules' `tool: ty` targets expect (`rules`, §11.1).
- A Python environment, when found, is given to `ty server` as its active environment (`pythonExtension.activeEnvironment`: the interpreter and its prefix), so ty never takes the Python first on `PATH`.
- A project without `node_modules/typescript` at its root gets the note `the TypeScript types engine needs the project's TypeScript installed (node_modules/typescript); the rules that ask for types are not checked`. A missing ty gets `the Python types engine needs ty: <why>; the rules that ask for types are not checked`.
- **Installed packages without typing are Any.** ty infers the types of an installed package that ships no typing (PEP 561: no `py.typed`, no `.pyi`, no `<name>-stubs` installed) from its source, which rejects correct code on libraries with runtime magic. When ty is one executable and the environment is found, Forge lists the environment's untyped modules (a package, a module, or a namespace package by portion such as `google.cloud`; the first site directory holding a name wins) and leaves out the modules ty resolves without the environment (the standard library stubs ty bundles, the project's own code: asked from the pinned ty with a probe file and an empty environment). The questions' server gets that list, less the packages the active rules' `where` conditions name, as `analysis.replace-imports-with-any` (`<name>` and `<name>.**`) in its inline configuration; a rule must see the declarations of the package it asks about. The edit-time diagnostics (15.5) come from a second `ty server` that gets the whole list, as `ty check` would. Nothing is written into the project's configuration. A list that cannot be computed is a note: `the packages without typing could not be listed (<why>); ty checks them as it infers them`.
- `forge.yaml` `python: {untyped-packages: any | source}` chooses: `any` (the default) gives the types engine the list above; `source` lists nothing (the probe does not run), so both of the types engine's servers infer those packages from their source. It never changes `ty check`.

### 15.3 The daemon

- **One daemon per repository**, `forge engine serve --config <file>`, on the Unix socket `<cache>/engine/<repo-id>.sock`. A socket path longer than 103 bytes is replaced by `$TMPDIR/forge-<16 hex digits>.sock` (or `/tmp/…`). Its configuration is `<state>/<repo-id>/engine.json`, written atomically by the process that starts it; it logs to `<state>/<repo-id>/engine.log`. The servers of the configured languages start at once, so the first question finds them ready.
- **Start.** `forge check` and Stop start it when no daemon answers and an active rule has a `where` condition (the only questions they ask it); SessionStart starts `forge engine start --root <root> --session <id>` in a detached process (its own process group, no stdio) when an active rule type-checks or asks types, `FORGE_ENGINE` is not `off`, and no start is under way; that process starts the daemon for the languages of the active rules with a `where` condition and of the active `typecheck` stages of a Python or TypeScript rule (whose edit-time diagnostics, 15.5, the engine gives), and registers the session. A language that is only type-checked and cannot have its engine (no ty, no project TypeScript) gives no note: its check stage still runs and says what it misses. Starters are serialised by a lock directory `<socket>.lock` holding the starter's pid; a lock whose pid is dead is taken over, and a starter that gets the lock first checks whether another one started it meanwhile. A start waits at most 60 s. Each configuration has a `want`: a hash of Forge's version and the engine configuration (each engine's section, the pinned tool's command, the package's layout, the runtime, and what its code configured: the environment, the untyped lists, the rules' levels). A daemon answering with another `want` is stopped and a new one started. A second daemon on a socket where one answers refuses to start.
- **Protocol.** One JSON object per line each way; a connection may carry several requests. Requests are `{"op": …}`:

| `op` | Fields | Answer |
|---|---|---|
| `ping` | | `status`: pid, root, want, the running servers (`ty 0.0.86`, `tsc 7.0.2`, `tsserver 5.9.3`), the languages whose server failed and why, the languages still loading, the number of sessions |
| `register` / `unregister` | `session` | `status` / `stopping`: true when the last session left |
| `changed` | `paths` (repository-relative) | nothing; a dependency or configuration file restarts the servers (below) |
| `types` | `lang`, `matches` (file, rule, line, bindings with byte offsets and text, `where`) | `verdicts`: per match `holds`, `fails` or `unchecked` with `why` |
| `diagnostics` | `lang`, `files` (path and base copy), `warnings` | `diagnostics`: those the change added (15.5) |
| `check` | `lang`, `files` (the changed files: path and base copy) | `diagnostics`: the errors of the changed files and those the change caused in the files importing them (15.8); `error` when the types engine cannot settle it |
| `restart` | | the servers stop; the next question starts them |
| `stop` | | answered once the servers have exited |

  An unreadable line gets `{"error": "unreadable request: …"}`. Pings, registrations and notifications are answered at once; questions one at a time, in order. A failed answer is `{"error": "<server> <why>"}`. A server that failed to start is tried again after 30 s; one that died is started again by the next question.
- **What the server sees.** The file a question names is read from disk and sent when it differs from what the server has. UserPromptSubmit sends `changed` with the uncommitted files and those changed between the previous turn's HEAD and the current one. A changed file of the role `type-environment` (15.4: `uv.lock`, `poetry.lock`, `pdm.lock`, `Pipfile.lock`, `pyproject.toml`, `ty.toml`, `package.json`, `bun.lock`, `bun.lockb`, `package-lock.json`, `pnpm-lock.yaml`, `yarn.lock` or `tsconfig*.json`, in any directory) restarts the servers instead; its patterns are the configuration's `restart` and part of its `want`. Nothing is written in the repository.
- **Loading.** TypeScript loads the project's tsconfig projects in the background once started (one tracked source file under each `tsconfig.json`), questions first. A question that times out while its language is loading is `Loading`: after an edit it is silent (the Stop check asks again); at Stop and in `forge check` it is a note.
- **End.** SessionEnd unregisters its session; the last session to leave stops the daemon. It also exits after 1800 s without a request, and within 10 s of its repository directory disappearing or its socket being replaced by another daemon's.

### 15.4 File roles

Rules name the files they are about by **role**: `scope.files: ["@python-tests"]`, `"!@alembic-migrations"`, `when_changed: ["@compose"]`, `forge_role @<role> <path>` in a check command, `module: "@wrangler-types"` in a where spec. A role is pack data: its defaults and how the tool's own configuration changes them are a role file; `forge.yaml` changes them again:

```yaml
files:
  python-tests: {add: ["integration/**/check_*.py"]}   # added to the defaults or the tool's config
  env-files: {set: [".env", ".env.local"]}             # replaces the defaults and the tool's config
```

- **Role files.** `packs/<pack>/roles/<name>.yaml` (§5.2), validated against `schemas/role.schema.json`. A role's `name` equals its file name. Names are global, not prefixed by the pack: every pack's roles are known whether the pack is active or not, and a rule may name a role of another pack. Two packs defining one name is an error (`role "<name>" is also defined in <file>; role names are global`). `.forge/roles/<name>.yaml` adds a role or replaces the pack role of its name (§5.6). A role whose `default` names an unknown role is an error.

```yaml
# packs/python/pytest/roles/python-tests.yaml
name: python-tests
description: pytest test files                       # one line
default: ["**/test_*.py", "**/*_test.py", "**/conftest.py"]   # may be empty; may hold @role and !@role
config: [part]                                       # optional: patterns from the tool's own config
part_of: [role]                                      # optional: roles its files also belong to
```

- **Parts.** A role whose `part_of` names another is one of its parts: the other role's effective patterns are its own, then each part's (in name order), then forge.yaml's `add`; its `set` replaces them all. So several packs contribute to one role: `installed-dependencies` (`code`) holds `node-modules` (`typescript`) and `python-venv` (`python`). A part changed in forge.yaml changes the role too. `part_of` naming an unknown role is an error (`role <name>: part_of names unknown file role <other>`); a part that is part of itself, through others, is a cycle.
- **Effective patterns** are computed when rules are selected (`forge apply`, `forge check`, the hooks' cached selection): the patterns of the role's config parts that apply, in order, each with its source; when none applies (or the role has no `config`, or there is no repository), its `default` (source `forge default`). `forge.yaml` `set` replaces them, `add` appends to them (source `forge.yaml`). `forge status` prints a `Files:` section: each role an active rule names, its patterns with where each comes from (`forge default`, the config file, `forge.yaml`), `; matches no file here` for a role no file matches, and what the tool's config said that Forge could not use (`--json`: `files`). The lock records each role's patterns (`[roles]`, §12); a changed role is drift: `files @<role> changed since the last apply: <patterns>`.
- **In rules.** `@<role>` in a glob list stands for the role's patterns, its exclusions included; `!@<role>` excludes its files, and a role with exclusions cannot be negated. A role a rule names that no pack and no `.forge/roles/` file defines rejects the rule when it loads (`invalid rule: unknown file role @<name> (§15.4)`). A rule whose file selection is only roles without a pattern is not enforced and never runs on other files. A where `module` naming a role stands for the modules of the role's files (Python: dotted, without `src.`; TypeScript: the path without its extension); such a role must list files, not globs. In a check command a role is an unquoted `@<role>` word; quoted text (`grep -q '@apply'`) is the command's own.
- **The tool's config** is read only as data (INI, TOML, JSON, YAML, text), never evaluated: a code config gives only what a `text` or `regex` source reads in its text (drizzle.config's `out` and `schema`, at the start of a line); the others (`vitest.config.*`, `playwright.config.*`, `prisma.config.ts`) give nothing. What a config says that is not a repository path (an Alembic package resource `pkg:dir`, a Flyway `classpath:` location) is a note shown under the role.
- `forge.yaml` naming an unknown role (`forge.yaml: files: unknown file role "<name>" (known: …)`), and a cycle between roles, are errors.
- Patterns are globs: `**` spans directories, `*` and `?` one segment, `[0-9]` and `[!x]` one character, `{a,b}` alternatives.

**Config parts.** Forge knows no tool: a part says where to read and what to make of it.

| Part key | Meaning |
|---|---|
| `from: [source]` | the first source found is read; its file is the patterns' source. No `from` and no `nearest`: a static part, source `forge default`, that always applies |
| `values: {name: value}` | values read from the source, `{name}` in `patterns` |
| `patterns: [template]` | `{name}` is replaced by the value; a list value gives one pattern per item, the first value in the template outermost; an empty path segment collapses (`"{dir}/**"` with `dir` "" is `**`). `{x}` that is not a value of the part is text (`*.{ts,tsx}`) |
| `when: [name]` | the part applies only when one of these values was read non-empty (before its `default`) |
| `unless: [name]` | the part does not apply when one of these values' keys is in the source |
| `otherwise: [glob]` | the patterns (source `forge default`) when the part does not apply |
| `each: {files, matches?, values, when?, patterns}` | reads each file in turn: `files` are templates of the part's values, globs over the repository's files (an entry without wildcards names one file), `matches` a regular expression the path must match; each file's text is the source of `values`, and gives patterns whose source is that file |
| `nearest: {file, skip, json, equals}` | every file named `file` outside `skip` directories is a manifest; one whose JSON key `json` equals `equals` selects its directory: each template with `{dir}` is given for it, and negated for each manifest below it that does not. Templates without `{dir}` are given once; the source is `file` |

A part applies when its source is found, no value with `invalid: fail` failed, `when` and `unless` allow it, and every value its templates use is present (or defaulted). An applying part may give no pattern.

| Source | Found when | Read as |
|---|---|---|
| `{file, ini: <section>}` | the file has the section (`even_empty: true`: the file exists) | the section's keys (continuation lines joined with a space) |
| `{file, toml: <key>}`, `{file, json: <key>}`, `{file, yaml: <key>}` | the dotted key is present (`is: string \| list \| table`: and is of that kind; `.`: the whole document); a list of keys: one of them is a table | its value; a list of keys: the tables merged in order, later keys winning |
| `{file, text: true}` | the file exists | its text |
| `{file, regex: <re>}` | the regular expression matches the text | the first match's group 1 |
| `{exists: <path>}` | the path exists | the path |

A value reads its part's source, or its own (`from: source`). Then, in order:

| Value key | Meaning |
|---|---|
| `key` | dotted key in the source: `*` is every entry, `a\|b` the first of them present. None: the source itself. A boolean or a number reads as its text (`false`) |
| `regex: re \| [re, …]` | in the text: group 1 of every match of the first, then within each the first match of each next one |
| `list: true` | an array's strings, or a string split by `split` (default: whitespace); otherwise the first string |
| `split: {sep \| by, map, other, default, in}` | the separator (`whitespace`: any run of it), or the one `map` gives for the source's `by` key (`default` when absent, `other` when not in `map`); with `in`, only for those source files |
| `skip_empty: true` | items are trimmed; blank ones are dropped |
| `extract: re` | each item becomes what group 1 captured at each match in it (`["./a.ts", './b.ts']` → `./a.ts`, `./b.ts`) |
| `matches: re` | an item must match, else it is invalid |
| `strip_prefix: s` | an item must start with `s`, which is removed, else it is invalid |
| `module_path: true` | `a.b` → `a/b` |
| `here: s` | a path starting with `s` (a config format's word for the directory paths start from: alembic's `%(here)s`) has it removed, with the separator after it |
| `path: repo \| file` | a path in the repository, relative to it or to the source file's directory (`./x/` → `x`); an absolute path, a drive or one leaving the repository is invalid (an interpolation the format leaves unresolved is the role's `matches` to refuse) |
| `dirname_if: re` | a path matching it becomes its directory |
| `nonempty: true` | an empty item is dropped |
| `default: s \| [s]` | the value when absent or an empty list |
| `invalid: drop \| fail` | an invalid item is dropped (the default), or the part does not apply |
| `note: template` | the note an invalid item gives: `{source}`, `{value}` (the item as read, JSON), `{raw}` (the whole value as read, JSON); with `fail`, once |

```yaml
# packs/python/sqlalchemy/alembic/roles/alembic-migrations.yaml
config:
  - from: [{file: alembic.ini, ini: alembic}, {file: pyproject.toml, toml: tool.alembic}]
    values:
      versions:
        key: version_locations
        list: true
        split: {by: path_separator|version_path_separator, default: space, map: {space: whitespace, os: whitespace, colon: ":", semicolon: ";", newline: "\n"}, other: ",", in: [alembic.ini]}
        path: repo
        invalid: fail
        note: "{source}: version_locations {raw} is not a path in the repository"
    patterns: ["{versions}/**"]
  - from: [{file: alembic.ini, ini: alembic}, {file: pyproject.toml, toml: tool.alembic}]
    values:
      versions: {key: version_locations}
      script: {key: script_location, matches: '^(?s:%\(here\)s.*|[^:]*)$', path: repo, invalid: fail, note: "…"}
    unless: [versions]
    patterns: ["{script}/versions/**"]
```

**Roles Forge uses itself.** Some lists the engine needs are roles, so packs define them and a project changes them in forge.yaml: `installed-dependencies` (never part of a change, never checked after an edit: §8.6, §10.1), `test-files` (a deleted one fails: §10.3), `formatter-configs` (§10.2), `tool-caches` (left out of the base tree: §10.4), `type-environment` (restarts the types engine: 15.3), `packaging-files` (key the hooks' cache: §8.3; matched against the names at the root), `vendored` and `non-sources` (what detection's globs and `sources_any` skip: §5.3; a directory is theirs when its name followed by `/` matches; detection reads the built-in packs' definitions, not the project's), `generated-sources` (generated modules `sources_any` skips: §5.3, by path, the built-in definitions), `python-environments` (with `installed-dependencies`, what `forge_condor` skips: §16). Forge's, git's and Claude Code's own directories (`.forge/`, `.git`, `.claude/`, `.claude/worktrees/`) are not roles.

The built-in roles:

| Role | Pack | Defaults | From the tool's config |
|---|---|---|---|
| `adr` | `docs` | `docs/adr/**`, `doc/adr/**`, `docs/decisions/**` | adr-tools `.adr-dir` + `/**` |
| `alembic-migrations` | `python/sqlalchemy/alembic` | `alembic/versions/**`, `migrations/versions/**` | `alembic.ini` `[alembic]` (else `pyproject.toml` `[tool.alembic]`): `version_locations` + `/**` (split as `path_separator` says), else `script_location` + `/versions/**` |
| `angular-tsconfig` | `typescript/angular` | `**/tsconfig.app.json` | `angular.json`: each project's `architect` (or `targets`) `build.options.tsConfig` |
| `better-auth-config` | `typescript/better-auth` | the auth CLI's search paths: `{,src/,app/}{,lib/server/,server/auth/,server/,auth/,lib/,utils/}{auth,auth/index}{.ts,.tsx,.js,.jsx,.server.js,.server.ts}` | — |
| `build-artifacts` | `code` | `**/node_modules/**`, `**/__pycache__/**`, `**/*.pyc`, `**/.next/**`, `**/.nuxt/**`, `**/.svelte-kit/**`, `**/.turbo/**`, `**/.coverage`, `**/.DS_Store` | — |
| `compose` | `docker/compose` | `**/compose*.yaml`, `**/compose*.yml`, `**/docker-compose*.yaml`, `**/docker-compose*.yml` | — |
| `django-migrations` | `python/django` | `**/migrations/[0-9]*.py` | — |
| `django-settings` | `python/django` | `**/settings.py`, `**/settings/*.py` | pytest-django `DJANGO_SETTINGS_MODULE` in the pytest options (`a.b` → `a/b.py`, `a/b/*.py`) |
| `django-templates` | `python/django` | `**/templates/**/*.html`, `**/templates/**/*.txt` | — |
| `credential-files` | `secrets` | `**/*.p12`, `**/*.pfx`, `**/*.jks`, `**/*.keystore`, `**/*.key`, `**/id_rsa`, `**/id_ecdsa`, `**/id_ed25519`, `**/.pypirc`, `**/.netrc`, `**/.git-credentials` | — |
| `dockerfile` | `docker` | `**/Dockerfile`, `**/Dockerfile.*`, `**/*.Dockerfile`, `**/Containerfile`, `!**/*.dockerignore` | — |
| `docs` | `docs` | `**/docs/**/*.{md,mdx,rst}`, `**/doc/**/*.{md,mdx,rst}`, `**/README*` | — |
| `changesets` | `release` | none | with `.changeset/config.json`: `.changeset/*.md`, not `.changeset/README.md` |
| `chart-testing-charts` | `kubernetes/helm` | none | `ct.yaml` (else `ct.yml`): each `chart-dirs` + `/**` (default `charts/**`); none when `check-version-increment` is `false` |
| `drizzle-migrations` | `typescript/drizzle` | `drizzle/**` | `drizzle.config.{ts,mts,cts,js,mjs,cjs,json}`'s `out` (read from its text, default `drizzle`) + `/**` |
| `drizzle-schema` | `typescript/drizzle` | none | `drizzle.config.*`'s `schema` (read from its text: a path or a list of them; a database schema name is left out): each, and each + `/**` |
| `e2e-tests` | `typescript` | `e2e/**`, `tests/e2e/**` | — (code config) |
| `env-files` | `code` | `**/.env`, `**/.env.*`, `!@env-template` | — |
| `env-template` | `code` | `**/.env.example`, `**/.env.sample`, `**/.env.template`, `**/.env.dist`, and a variant's: `**/.env.*.example`, `**/.env.*.sample`, `**/.env.*.template`, `**/.env.*.dist` | — |
| `helm-charts` | `kubernetes/helm` | `**/Chart.yaml` (a chart is the directory holding one) | — |
| `helm-templates` | `kubernetes/helm` | `**/templates/**` (below a chart's directory: manifests only once rendered) | — |
| `esm-modules` | `typescript` | `**/*.mts`, `**/*.mjs` | plus `<dir>/**/*.{ts,tsx,js,jsx}` for each `package.json` with `"type": "module"`, less those under a nested `package.json` without it (`nearest`) |
| `formatter-configs` | `code` | `.editorconfig`; parts: `python-formatter-configs`, `js-formatter-configs` | — |
| `generated-clients` | `typescript/prisma` | none | each `generator` block's `output` in the Prisma schema (`package.json` `prisma.schema`, a file or the `.prisma` files of a directory; else `prisma/schema.prisma`, `schema.prisma`), relative to it, + `/**` |
| `generated-sources` | `code` | none; part: `python-generated` | — |
| `gunicorn-config` | `python` | `**/gunicorn.conf.py` | — |
| `installed-dependencies` | `code` | none; parts: `node-modules`, `python-venv` | — |
| `js-formatter-configs` | `typescript` | `biome.json`, `biome.jsonc`, `.prettierrc`, `.prettierrc.{json,yaml,yml,toml}`, `prettier.config.js`, `prettier.config.mjs`, `package.json`, `dprint.json`; part of `formatter-configs` | — |
| `js-packaging-files` | `typescript` | `package.json`, `bun.lock`, `bun.lockb`, `pnpm-lock.yaml`, `pnpm-workspace.yaml`, `.yarnrc.yml`, `yarn.lock`, `package-lock.json`, `npm-shrinkwrap.json`; part of `packaging-files` | — |
| `js-test-files` | `typescript` | `*.test.*`, `*.spec.*`, `*/__tests__/*`, `e2e/*`; part of `test-files` | — |
| `js-test-setup` | `typescript` | the test runners' setup files by their usual names: `{vitest,jest}[.*].setup[.*].{ts,mts,cts,tsx,js,mjs,cjs}`, `{setupTests,setup-tests,globalSetup,global-setup}[.*].<ext>`, `setup[.*].<ext>` under a `test`, `tests`, `__tests__` or `spec` directory (`docker/compose/tests-use-testcontainers`) | — |
| `js-tool-caches` | `typescript` | `**/.nyc_output`, `**/.vite`, `**/.vitest`, `**/.turbo`, `**/.eslintcache`, `**/*.tsbuildinfo`; part of `tool-caches` | — |
| `js-type-environment` | `typescript` | `**/package.json`, `**/bun.lock`, `**/bun.lockb`, `**/package-lock.json`, `**/pnpm-lock.yaml`, `**/yarn.lock`, `**/tsconfig*.json`; part of `type-environment` | — |
| `lockfiles` | `code` | `uv.lock`, `bun.lock`, `bun.lockb`, `package-lock.json`, `pnpm-lock.yaml`, `yarn.lock` | — |
| `nextjs-public-endpoints` | `typescript/nextjs` | none: set it in `forge.yaml` (Server Action files and route handlers that need no session, such as a newsletter sign-up) | — |
| `node-modules` | `typescript` | `**/node_modules/**`; part of `installed-dependencies`, `vendored` | — |
| `non-sources` | `code` | `@vendored`, `**/build/**`, `**/dist/**`; part: `python-non-sources` | — |
| `packaging-files` | `code` | none; parts: `python-packaging-files`, `js-packaging-files` | — |
| `prisma-migration-sql` | `typescript/prisma` | `prisma/migrations/**/migration.sql` (within `prisma-migrations`) | `package.json` `prisma.schema` (its directory) + `/migrations/**/migration.sql` |
| `prisma-migrations` | `typescript/prisma` | `prisma/migrations/**` | `package.json` `prisma.schema` (its directory) + `/migrations/**` |
| `procfile` | `code` | `Procfile`, `Procfile.*` | — |
| `prose` | `docs` | `**/*.md`, `**/*.mdx`, `**/*.rst`, `**/*.markdown`, `**/*.adoc`, `docs/**`, `doc/**`, `README*`, `CHANGELOG*`, `**/README*`, `**/CHANGELOG*` (grep targets never read them, §6.2) | — |
| `python-environments` | `python` | `**/.venv/**`, `**/venv/**`, `**/.tox/**`, `**/.nox/**`, `**/site-packages/**` | — |
| `python-formatter-configs` | `python` | `pyproject.toml`, `ruff.toml`, `.ruff.toml`; part of `formatter-configs` | — |
| `python-generated` | `python` | `**/*_pb2.py`, `**/*_pb2.pyi`, `**/*_pb2_grpc.py`, `**/*_pb2_grpc.pyi`; part of `generated-sources` | — |
| `python-non-sources` | `python` | `**/.venv/**`, `**/.env/**`, `**/env/**`, `**/.tox/**`, `**/.nox/**`, `**/.eggs/**`, `**/.mypy_cache/**`; part of `non-sources` | — |
| `python-packaging-files` | `python` | `uv.lock`, `uv.toml`, `poetry.lock`, `pdm.lock`, `Pipfile`, `Pipfile.lock`, `pyproject.toml`, `setup.py`, `setup.cfg`, `requirements*`; part of `packaging-files` | — |
| `python-test-files` | `python/pytest` | `test_*.py`, `*/test_*.py`, `*_test.py`, `*/conftest.py`, `conftest.py`; part of `test-files` | — |
| `python-tests` | `python/pytest` | `**/test_*.py`, `**/*_test.py`, `**/conftest.py` | pytest `testpaths` × `python_files` (default `test_*.py`, `*_test.py`), plus `**/conftest.py`; the options come from the first of `pytest.ini` `[pytest]` (even empty), `pyproject.toml` `[tool.pytest]` / `[tool.pytest.ini_options]`, `tox.ini` `[pytest]`, `setup.cfg` `[tool:pytest]` |
| `python-tool-caches` | `python` | `**/__pycache__`, `**/.pytest_cache`, `**/.mypy_cache`, `**/.ruff_cache`, `**/.hypothesis`, `**/.coverage`, `**/.coverage.*`, `**/coverage`, `**/htmlcov`; part of `tool-caches` | — |
| `python-type-environment` | `python` | `**/uv.lock`, `**/poetry.lock`, `**/pdm.lock`, `**/Pipfile.lock`, `**/pyproject.toml`, `**/ty.toml`; part of `type-environment` | — |
| `python-vendored` | `python` | `**/venv/**`, `**/virtualenv/**`, `**/site-packages/**`, `**/dist-packages/**`, `**/__pycache__/**`, `**/*.egg-info/**`; part of `vendored` | — |
| `python-venv` | `python` | `**/.venv/**`; part of `installed-dependencies` | — |
| `sql-migrations` | `sql` | `db/migration/**/*.sql` (Flyway), `supabase/migrations/*.sql`, `db/migrations/*.sql` | Flyway `flyway.locations` `filesystem:` directories + `/**/*.sql` (`flyway.conf`, `conf/flyway.conf`, else `flyway.toml`) replace Flyway's default; with `sqitch.plan`, `deploy/**/*.sql` under `sqitch.conf` `core.top_dir`; with `atlas.hcl`, each `dir = "file://…"` + `/*.sql` (default `migrations/*.sql`) |
| `test-files` | `code` | `tests/*`; parts: `python-test-files`, `js-test-files` | — |
| `towncrier-fragments` | `release` | none | `towncrier.toml` (else `pyproject.toml`) `[tool.towncrier] directory` + `/**` |
| `tool-caches` | `code` | none; parts: `python-tool-caches`, `js-tool-caches` | — |
| `ts-tests` | `typescript` | `**/*.{test,spec}.{ts,tsx,mts,cts,js,jsx,mjs,cjs}`, `**/__tests__/**` | — (code config) |
| `type-environment` | `code` | none; parts: `python-type-environment`, `js-type-environment` | — |
| `typeorm-datasource` | `typescript/typeorm` | none: set it in `forge.yaml` | — (code config) |
| `vendored` | `code` | `**/vendor/**`, `**/vendored/**`, `**/_vendor/**`, `**/third_party/**`, `**/third-party/**`; parts: `node-modules`, `python-vendored` | — |
| `wrangler-config` | `typescript/cloudflare-workers` | `**/wrangler.toml`, `**/wrangler.json`, `**/wrangler.jsonc` | — |
| `wrangler-types` | `typescript/cloudflare-workers` | `worker-configuration.d.ts` | — (a CLI argument) |

### 15.5 The edit-time typecheck

The asyncRewake PostToolUse hook (§8) asks a running daemon for the `diagnostics` of the edited files of each type-checked language, with no base copy: every error of an edited file counts, old or new (a warning too with `warnings`); the protocol still takes a base copy, and then counts only what the file has more of than it. The hook then exits 2 with `The edited files have type errors:` and one `<path>:<line>:<column>: <severity>[<code>] <message>` line per diagnostic, at most 20, then `(<n> more)`. No engine running, no error, or an engine still loading: it is silent and the Stop check covers the typecheck.

### 15.6 Declared names

```yaml
# packs/python/numpy/rules/no-allow-pickle.yaml
    where:
      F: {declared: {package: numpy, name: load}}
```

`{declared: <spec>}` holds when the name or attribute the metavariable is bound to **refers to** a declaration the spec describes (15.1 rules 5 and 6, the same fields): for functions, decorators, classes and modules used by name, where `type` would describe the value.

1. The expression must end with a name: a name (`load`) or an attribute (`np.load`); its last name is asked. Any other expression (a call, a subscript) is unknown.
2. The declaration is what the checker answers to `textDocument/definition` at that name, in the file as it is on disk. The checker resolves import aliases, namespace imports and re-exports, the project's included. Overloads give one declaration each. No supertypes are added.
3. A module (`import numpy as np`, `$F` bound to `np`) is declared by its file, its name the module's last segment (Python).
4. **Unknown.** A name with no definition (an attribute of `Any`), one whose definition stops at an import the checker could not resolve, and an expression that does not end with a name are unknown: the spec does not hold unless it says `unknown: match`.
5. A name bound to a project variable refers to that variable (`run = np.load`, then `run(…)`): the declaration is the project's, whatever its value.

A rule may mix `type` and `declared` conditions on different metavariables.

### 15.7 Deprecated uses

```yaml
# packs/typescript/rules/no-deprecated.yaml
    where:
      N: {deprecated: true}
```

`{deprecated: true}` holds when the name the metavariable is bound to is a use of a declaration marked `@deprecated`, as the project's TypeScript reports it:

1. **Uses the checker reports**: suggestion diagnostics `6385` and `6387` (a reference, a property access, the overload a call resolves to, a type, an import). The name holds when its range overlaps one. tsserver answers `suggestionDiagnosticsSync`; `tsc --lsp` answers `textDocument/diagnostic`.
2. **Object literal keys**, which TypeScript checks but never reports: a name in a key's position holds when the server documents the property as deprecated (tsserver's `quickinfo` kind modifiers; the language server's hover, which renders the tag as `*@deprecated*`) and its definition is not the name itself.
3. A declaration is never a use.

Only TypeScript's types engine answers it; Python's deprecations are ty's own `deprecated` rule (`python/no-deprecated`).

### 15.8 The change's typecheck

A check whose tool's adapter has an `engine` for its operation (§16.2: tsc's `typecheck-incremental`, run by `typescript/typecheck`) asks the repository's running daemon instead of starting the tool, when it checks a change (`--changed`, Stop, not `--all`), outside a workspace package, and no changed file reaches the whole project (`whole`) or was deleted (its importers can no longer be named). The daemon answers `check` with the server already loaded for the session:

1. it syncs the changed files and names their importers, transitively, through tsserver's `fileReferences` (inside the repository, outside `node_modules`);
2. the changed files' errors count, old or new (§10's touched files);
3. an importer's error counts when the importer did not have it with the changed files as they were: the server is shown the base texts, the importers' errors are read again, and the current texts come back.

The check prints the answer as the tool would (the adapter's `line`) and marks its result attributed, so no base-tree run follows. The tool runs instead when no daemon answers, or the daemon declines: a changed file with `declare global` or `declare module`, more than 300 importers, or a server without `fileReferences` (TypeScript 7's native server). On a warm session it takes tens of milliseconds where tsc takes most of a second.

### Tests

- 15.1 schema and failure rules: `crates/forge-ecosystems/tests/spec_engine.rs` (`where_conditions_are_checked_when_rules_load`, `judge_drops_what_it_cannot_confirm_and_says_so`, `a_project_without_its_typescript_is_unchecked_never_passed`), `crates/forge-engine/src/spec.rs` (unit: `where` parses; module prefixes by whole segments; `unknown: match`), `crates/forge-engine/src/lib.rs` (unit: failures are notes). Semantics on real servers: `crates/forge-ecosystems/tests/engine_servers.rs` (`python_engine` with ty and SQLAlchemy: aliases, `sessionmaker()`, subclasses, `Any`, `not`, a keyword name unchecked; `typescript_5_engine`, `typescript_6_engine`, `typescript_7_engine`: intersections, `Map` look-alikes, declared names, deprecated uses), each skipped with a printed reason when uv or bun is missing; `crates/forge-engine/src/python.rs`, `tsscan.rs` (unit: bindings).
- 15.2: `crates/forge-ecosystems/tests/engine_servers.rs` (the server per TypeScript major). `crates/forge-check/tests/engine_config.rs` (`untyped-packages`: `any` and the default list the environment's untyped package, `source` lists nothing; a fake ty). (no test: the list against a real ty; `crates/forge-helpers/src/untyped.rs` has a unit test of a site's modules.)
- 15.3: `crates/forge-check/tests/engine_config.rs` (a typecheck alone gets an engine, no note when it cannot; `restart` is the role `type-environment`), `crates/forge-cli/tests/engine_typecheck.rs` (a session whose only typed rule is a typecheck gets an engine whose edit-time typecheck reports the added error; skipped without uvx), `crates/forge-ecosystems/tests/engine_daemon.rs` (a server that cannot start is a note; sessions and idle exit; another `want` replaces the daemon), `crates/forge-ecosystems/tests/spec_engine.rs` (`a_dependency_file_change_restarts_the_servers_and_a_source_change_does_not`, `the_restart_files_are_the_configurations`, `one_daemon_per_socket`, `json_lines_several_requests_per_connection`, `the_daemon_exits_when_its_repository_disappears`), `crates/forge-engine/src/lib.rs` (unit: long socket paths).
- 15.4: `crates/forge-detect/tests/spec_roles.rs` (every built-in role's config, each part, source and value key of the config vocabulary, `forge.yaml` add and set, parts (`a_role_holds_the_roles_part_of_it_and_forge_yaml_changes_either`), unknown roles and cycles, roles in rules, empty roles, quoted `@` words, where modules, unknown roles at load), `crates/forge-packs/tests/roles.rs` (the built-in roles and their packs, names equal to files, one name in two packs, invalid role files, a local role replacing a pack's, a local rule naming a local role, `part_of`), `crates/forge-check/tests/spec_check.rs::excluded_paths_and_deleted_tests_are_roles_a_project_changes`, `crates/forge-hooks/src/rules.rs` (unit: the hooks' cache key follows `packaging-files`), `crates/forge-detect/src/roles.rs` (unit; `code_configs_yaml_and_extracted_items`: a code config read from its text, a YAML source, a boolean gate, `extract`), `crates/forge-packs/src/roles.rs` (unit). (no test: the `Files:` section of `forge status` and role drift in `forge diff`.)
- 15.5: `crates/forge-ecosystems/tests/engine_servers.rs` (`python_engine`: only the error the edit added), `crates/forge-engine/src/diag.rs` (unit). The hook's output: §8's tests.
- 15.6, 15.7: `crates/forge-ecosystems/tests/engine_servers.rs` (declared and deprecated cases per language).
