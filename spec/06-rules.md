## 6. Rules

A rule is one YAML file: `rules/<name>.yaml` in a pack (built-in or local, §5), or `.forge/rules/<name>.yaml` in the repository. The file format is defined by the Rust model in `forge-packs` (`model.rs`); `schemas/rule.schema.json` is generated from it. Loading reads it with the strict YAML loader (§5: no anchors, aliases or tags; duplicate keys refused), validates it against the schema, then runs the checks of §6.3. A file that fails any of them refuses the whole load with its path and the reason.

### 6.1 Rule file

```yaml
id: <pack-id>/<name>           # equal to the pack's id and the file name; stable, never reused
description: string            # one line: the norm and its reason; what the agent reads when the rule fires
scope:
  language: <a language the packs declare> | any   # python, typescript, tsx, yaml
  files: [glob]                # optional; "!" before an exclusion; @role names a file role (§15.4)
enforce: [target]              # at least one, see §6.2
examples:                      # optional, see §6.5
  match: [example]
  no_match: [example]
  deps: [{ecosystem: pypi | npm, name, version}]   # the packages the examples' project declares
review: string                 # optional, one line: the question a reviewer answers for an ask (§9)
when:                          # optional: where the rule applies (deps and/or facts)
  deps: [{ecosystem, name, version}]               # every one declared, in its range
  facts: {<fact>: value | [value]}                 # every fact at one of its values, on this machine (§5.4)
  note: string                                     # optional, with facts: a skipped check's note
deprecated:                    # optional
  replaced_by: <rule-id>
history:                       # optional: a condition on the session's recent tool calls, see §6.2
after_edit:                    # optional: keeps a derived file in sync after an edit (§8.7)
  changed: [glob]              # the edit changed one of these (repository paths)
  exists: [path]               # optional: each is there (a lock the project has)
  unless_added: <manifest>     # optional: not when the edit gave it a dependency name
  check: [argv]                # in sync when it succeeds
  run: [argv]                  # else run; its success adds `says`
  says: string                 # one line
notes:                         # optional: what apply and status say on one system (§7.2)
  - {os: macos | linux, says: string}
```

- `id` is `<pack-id>/<name>`, where `<name>` is the file name without `.yaml`. A rule in a pack whose id does not match is refused.
- `description` and `review` are single lines (no newline, no tab).
- A local rule whose `id` equals a pack rule's replaces it entirely. A local rule of a pack that exists but is not active is ignored, with a warning. A local rule whose pack does not exist applies.
- `when.deps`: the rule applies only where every listed dependency is declared in its range, read as detection reads dependencies (§5): at the root for a pack that applies to the whole repository, else in the workspace packages where its pack was detected. A rule its gate leaves out is listed by `forge status` as gated, with what it needs. Each dependency in `when.deps` and `examples.deps` has a `version`.
- `when.facts`: the rule runs only where every named fact (§5.4) has one of its values, in one of the places it applies to (the root, or the workspace packages of `when.deps`). It is judged when the rule runs, on this machine, never when the repository is planned: a fact may read the environment or an ignored file (`db.url` reads `DATABASE_URL` and `.env`), so the rule stays in the plan, the lock and the rules files on every machine, and the checker leaves it out where its facts do not hold. Only the facts a gate names are computed, from the files and variables their signals name, once per place and check run, and only when one of the rule's targets is about to run (a file in its scope changed, its check is due): the hooks' cached plan holds none, so an edited `.env` counts from the next run. A target left out says nothing, except a check that was due when the rule gives `note`: `skipped: <note>` (§10.3). `forge status` lists the active rules their facts leave out here under `Left out here (facts on this machine):`, `<id>: <fact> is <value> (it needs <values>)` (`gated_here` in `--json`), and `forge explain` says `Left out here: <fact> is <value> on this machine; the rule needs <values>.` Each fact and value is one the ecosystem data declares: a built-in rule's against the built-in data, a local rule's against the repository's (`invalid rule: when: unknown fact …`). A project changes a fact for its rules with a local pack's signal (§5.4).

```yaml
# packs/python/sqlalchemy/alembic/rules/check.yaml
when: {facts: {db.host: local}, note: no local database}
# packs/sql/rules/migration-lint.yaml: Squawk lints Postgres only
when: {facts: {sql.dialect: postgresql}}
```
- `deprecated`: the rule is not enforced; `forge status` lists it with its replacement.
- `notes`: while the rule is active at project level, `forge apply` and `forge status` say each note whose `os` is the system Claude Code's sandbox runs on here (`testcontainers/sandbox-docker` on Linux: no sandbox setting reaches the containers' ports).
- A rule `forge.yaml` disables (`disable: [{id, reason}]`) is not enforced; `forge status` lists it with the reason. Disabling a rule that is not active here is a warning.

**Scope.** `scope.language` picks the files a `grep` or `check` target covers and the ast-grep parser. Languages are pack data: a built-in pack's `languages/<name>.yaml` (`schemas/language.schema.json`), indexed when Forge is built so a hook reads them without parsing a pack. Loading refuses a rule naming a language no pack declares (`invalid rule: scope.language x is not a language the packs declare (…)`) and a local pack with a `languages/` directory (languages are built-in pack data, as pins are, §17.2). `any` is no language: every file, no parser. A language file gives:

- `name`, `description`; `files`: the files of its grep and check targets (globs);
- `grammar`: the ast-grep grammar its ast-grep targets parse with, one Forge links (`python`, `typescript`, `tsx`, `yaml`: the binary parses only these), and `parses`: the extensions of the files parsed with it (an extension two grammars parse is a build error);
- `example`: the extension of an example file (§6.5; `any`: `.txt`);
- `ecosystem`: the ecosystem whose packages its code imports (§5.3): the examples' `deps` of it are installed;
- `modules`: how a `where` module is written from a file path (§15.4): `strip` (a regular expression) removed, then a trailing `/<index>`, a leading `<root>/` (of `roots`), `/` replaced by `separator`; without it, the path as it is;
- `types`: what the types engine answers for it (§15): its `engine` slot (`python`, `typescript`), `says` (how docs name it: `ty`), `edits` (the extensions whose edit runs the edit-time type check, §15.5) and `deprecated` (`where deprecated` is answered, §15.7).

The built-in languages:

| `language` | Pack | Files (grep, check) | ast-grep parser (files) | Types engine |
|---|---|---|---|---|
| `python` | python | `*.py`, `*.pyi` | Python (`.py`, `.py3`, `.pyi`, `.bzl`, `.bazel`) | ty (`.py`, `.pyi`) |
| `typescript` | typescript | `*.ts`, `*.tsx`, `*.mts`, `*.cts`, `*.js`, `*.jsx`, `*.mjs`, `*.cjs` | Tsx (`.ts`, `.mts`, `.cts`) | the project's TypeScript (`.ts`, `.mts`, `.cts`), with `deprecated` |
| `tsx` | typescript | `*.tsx`, `*.jsx` | Tsx (`.tsx`) | the project's TypeScript (`.tsx`), with `deprecated` |
| `yaml` | code | `*.yaml`, `*.yml` | Yaml (`.yaml`, `.yml`) | none |
| `any` | — | every file | none: an ast-grep target needs a concrete language | none |

```yaml
# packs/python/languages/python.yaml
name: python
description: "Python sources and stubs"
files: ["*.py", "*.pyi"]
grammar: python
parses: [py, py3, pyi, bzl, bazel]
example: py
ecosystem: pypi
modules: {strip: '\.pyi?$', index: __init__, roots: [src], separator: "."}
types: {engine: python, says: ty, edits: [py, pyi]}
```

`scope.paths` says where a rule applies at all: a finding about a file whose path matches none of its globs (or one of its `!` exclusions) is not the rule's, whatever the target. A glob starting with `/` is anchored at the repository's root (as in `.gitignore`) and matches only the repository's own files, never one the agent wrote outside it (§8.6); another glob matches an outside file by its absolute path. The rules about what a repository holds (the `git` pack's, a committed dotenv or credential file) have `paths: ["/**"]`. Without `paths`, a rule applies wherever its targets look.

`scope.scratch: true` says the rule also judges the agent's scratch files, the ones it writes in the session's temporary directories (§8.6); without it, a rule leaves them alone. A scratch script is worth only the result it produces, so a rule is set to judge it when every finding it reports is a wrong result produced silently or an error hidden from the run: a coroutine never awaited, `Decimal(0.1)`, a `return` in `finally`, a condition always true (`if obj.method:`, an async call tested as a value), a suppression comment, a bidirectional character. A rule whose pattern is only sometimes a bug (a closure over a loop variable, a mutable default, `zip` without `strict=`, an `except` that continues) stays a norm of the project's code; so does one whose error the run shows anyway (an exception), and one about the code as a product (style, annotations, logging, secrets in a file nobody commits). A tool's diagnostics come from the one check that runs it (`python/lint` runs ruff): on scratch files that check still runs, and reports only the diagnostics a scratch rule's `tool` target `expects` (a finding's first word, `B012`); where the project does not configure the tool, Forge's own configuration is built from the scratch rules alone.

A file is in a rule's scope when it matches one of `scope.files` (or there are none), matches none of its `!` exclusions, and has one of the language's extensions. Globs are matched against repository-relative paths: `*` matches any run of characters, `/` included; `**/` matches zero or more directories; `?`, `[…]` and `{a,b}` (nesting allowed) are supported. An ast-grep target is limited by `scope.files` only; its parser decides which files it reads. For a pack detected only in some workspace packages, `scope.files` are relative to each of those packages (§5).

### 6.2 Targets

Each `enforce` entry has a `target` kind and the fields of that kind. Unknown fields are refused.

| Target | Fields | What enforces it |
|---|---|---|
| `tool` | `tool`: a tool whose adapter audits (§16.2 `audit`; built in: `biome`, `ruff`, `ty`, `tsc`, `eslint`, `oxlint`), `expects` (the diagnostic: a ruff code, a Biome rule `lint/<group>/<name>`, a ty rule, a tsc option, an ESLint rule, an oxlint diagnostic `<plugin>(<rule>)`), `snippet` (the config to add when the audit is unsatisfied) | the project's own tool and config, audited (§11) |
| `ast-grep` | `mode`, `rule` (ast-grep's rule object), `constraints`, `utils` (passed to ast-grep as written), `where` (optional: code questions on metavariables, answered by the types engine, §15), `needs` (optional, with `where`: packages the types engine needs installed) | the checker, with ast-grep linked in (§10) |
| `grep` | `mode`, `pattern` (a POSIX extended regular expression, one line), `ignore_case` (optional); or `table` and `patterns`; `records`, `key`, `after`, `installs` (below) | the checker, line by line, or record by record (§10) |
| `check` | see below | the checker runs the command (§10) |
| `keys` | see below: config files, key paths, an operation each | the checker, against the change's base (§10.5) |
| `pair` | see below: files changed together, or a file and its companion | the checker, against the change's base (§10.4) |
| `immutable` | see below: files the base had that stay as they were | the checker, against the change's base (§10.4) |
| `forbidden` | see below: files that do not belong in the change | the checker, its findings attributed by file (§10.4) |
| `related` | see below: names a file declares that its related files name | the checker, against the change's base (§10.4) |
| `guard` | `decision: deny \| ask`, `command` and/or `check`, `reason` (optional), `once` (optional, below) | the PreToolUse hook on Bash commands (§9) |
| `permission` | `decision: deny \| ask`, `rule` (a Claude Code permission rule, `Tool` or `Tool(specifier)`), `via` (optional: `settings`, the default, or `hook`), `reason` (optional, `via: hook` only: replaces the description), `once` (optional, `via: hook` only, below) | `via: settings`: an entry in the settings file's `permissions.<decision>` (§7), which holds even where Forge does not run, and gives the agent no reason. `via: hook`: the PreToolUse hook, on file tools only (§9.6), which gives the agent the reason |
| `sandbox` | `path` (a dotted key under `sandbox`), `value`, optional `os` (`macos` or `linux`: only where Claude Code's sandbox runs on that system) | an entry under `sandbox`: in `~/.claude/settings.json` at user level, in `.claude/settings.local.json` at project level (§7.2) |

`ast-grep`, `grep`, `check`, `keys` and the file targets (`pair`, `immutable`, `forbidden`, `related`) are project level only. A target used at the wrong level is skipped with a warning. A rule has at most one `ast-grep` target.

**Modes** (`ast-grep` and `grep`):

- `forbid`: a match in a file the change touched fails, at any line of it, whether the change brought it or the file already had it (§10.3, §10.4); with `--all`, a match in any file fails.
- `no-increase`: the changed files, deleted ones included, with more matches in all than in the base fail (§10.3).
- `no-decrease`: the changed files, deleted ones included, with fewer matches in all than in the base fail (§10.3).
- `advise`: a match in a file the edit touched, at any line of it, is reported as advice after the edit (§10.8). Stop, the commit-time check and CI do not run it.

The agent reads a match as `<path>:<line> <description>`; an `advise` match as `<path>:<line> Advice: <description>`. The `Advice: ` prefix comes from the mode: a description does not write it.

`grep` targets are for text ast-grep does not parse: configuration, comments. Counts are matching lines per file. A grep target never reads documentation or prose files unless it says `prose: true` (a conflict marker is wrong wherever it is) (the role `prose`, §15.4, of the docs pack: `*.md`, `*.mdx`, `*.rst`, `*.markdown`, `*.adoc`, `docs/**`, `doc/**`, `README*`, `CHANGELOG*`, at any depth), whatever its scope.

**Table-expanded grep.** A grep target can render its patterns from a table of its pack instead of writing one `pattern`: `table` names a tab-separated file beside the pack's `pack.yaml` (beside the rule for a rule in `.forge/rules/`), whose header is the comment line holding a tab (`#id<TAB>provider<TAB>…`) and whose rows are the other lines that are not empty or comments; `patterns` lists what it renders. Each entry has a `pattern` (an ERE; `{<column>}` is the row's cell, as a literal), optionally `rows` (the rows it is rendered for, one pattern each, by their cells: `value`, `!value`, or a list of values; without it the entry is one pattern and names no column), `says` (its finding: `{<column>}` the row's cell, `{<n>}` the pattern's group `n`; by default the rule's description) and `unless` (`{group, column, rows}`: a match whose group `n` is the `column` cell of one of these rows is not a finding, an allowlist). A line gives one finding per distinct `says`. The engine knows cells, row tests and placeholders; which rows, the patterns and the findings are the rule's. The table is read when the rule loads (it is part of the rule file's hash, §12); an unknown column, a row whose cell count is not the header's, or a placeholder in an entry without `rows` refuses the rule. A target has a `pattern` or `patterns`, not both.

```yaml
# packs/ai-models/rules/deprecated-model-ids.yaml (models.tsv: id, provider, status, retires, replacement, …)
enforce:
  - target: grep
    mode: advise
    table: models.tsv
    patterns:
      - rows: {status: deprecated, retires: "!-"}
        pattern: '["''`]((anthropic|openai)[:/])?{id}["''`]'
        says: "{id} retires {retires}; use {replacement}"
      - pattern: '["''`]((anthropic|openai)[:/])?(claude-(opus|sonnet|haiku|fable|mythos)-[0-9][0-9-]*-20[0-9]{6})["''`]'
        unless: {group: 3, column: id, rows: {provider: anthropic}}
        says: "{3} is not a published Claude model id; use its alias (e.g. claude-opus-5-5)"
```

Tests: `crates/forge-packs/src/table.rs` (unit), `crates/forge-check/src/grep.rs` (unit: `a_table_renders_patterns_with_their_findings`).

**Records.** A grep target with `records: <name>` reads logical records instead of lines, as the builtin data `records` describes that syntax (§6.4: `dockerfile`, the docker pack's): a line `continued` matches goes on with the next (what it matched dropped, the lines joined by a space), a line `comment` matches is left out (inside a record too; blank lines between records are skipped), `head` is a record's start, its group 1 the record's key (any case), the rest its body, which the patterns read; a record whose key is `stage` starts a stage. `key` keeps the records of these keys; `after: {key, pattern}` only those after a record of its stage whose key is one of these and whose body `pattern` matches. A finding is at the line where the match starts, or where its group `at` does (a `patterns` entry's), and `{key}` in its `says` is the record's key. Instead of a pattern, `installs` reads the body's commands as the guard does (§9.1) and asks each through the adapters' command grammars (§9.7): `which: any`, the first install of the project's dependencies of the record (`sync`: a `sync`, or an `add`; `requirements`: one taking a requirements file), `which: unlocked`, each that does not take the lock as it is (`packages`: an `add` naming packages; `option`: a `sync`, or an `add` naming none, whose subcommand has a `locked` option class and none of them is given, `{options}`; `instead`: such an `add` without the class, when the command has a `sync` subcommand without one, `{instead}`: `npm ci`). One aimed elsewhere (`-g`) or a dry run is no install. `says` gives each kind's finding, `{command}` the command as written.

```yaml
# packs/docker/rules/locked-install.yaml
enforce:
  - target: grep
    mode: forbid
    records: dockerfile
    key: [RUN]
    installs:
      which: unlocked
      says:
        option: "{command}: add {options}"            # pnpm install: add --frozen-lockfile
        instead: "{command}: use {instead}"           # npm install: use npm ci
        packages: "{command}: add dependencies to the project's manifest and lock file, not in the image"
```

Tests: `crates/forge-check/src/grep.rs` (unit: `records_by_key_and_stage_and_installs`), the examples of `docker/no-secret-arg-env`, `docker/locked-install`, `docker/deps-before-copy`.

A rule has at most one `ast-grep` target and at most one `grep` target: a pattern needing another mode or another language is another rule. Loading rejects a second one (`invalid rule: 2 grep targets; a rule has at most one`).

**Tool targets and their stand-in.** A `tool` target is audited where its tool is configured (§11). One naming a tool no adapter audits (a pack's or the project's, §16.2) is refused when it loads: `invalid rule: no adapter audits <tool> (the tools a tool target audits: <names>)`. An `ast-grep` target in the same rule stands in for it: it is used only when none of the rule's `tool` targets has its tool configured, and no active pack switched that diagnostic off (§5 `tool_off`). Where the tool is configured, the ast-grep target is not run.

**`check` target fields.**

| Field | Meaning |
|---|---|
| `stage` | `format`, `lint`, `codegen`, `typecheck`, `migration` or `test`: when it runs (§10.3) |
| `run` | the shell command for the whole project (`--all`, and when no `changed_run` applies) |
| `changed_run` | optional: the command for the changed files (`{files}`), used with `--changed`, `--since`, `--turn` and after an edit |
| `fix_run` | optional, `{files}` required: safe fixes applied after an edit, before the lint (§10.8) |
| `fix_lints` | optional, `true`, needs `fix_run` and `changed_run`: the fix run also reports what remains, so it is the edit's lint result and `changed_run` is not run again after the edit |
| `format_stdin` | optional, `format` and `lint` only, `{file}` required: the formatter as a filter on stdin, formatting it as `{file}` would be; used to compute added lines (§10.2) |
| `when_changed` | optional globs or roles: the check runs (outside `--all`) only when a changed file matches one |
| `config_files` | optional, `lint` only, globs or roles: the tool's own config files it also lints; a changed one is in the check's scope |
| `fail_on_warnings` | optional, `true`: warnings fail the check and are attributed like errors |
| `timeout` | optional, 1 to 600 seconds: the check is stopped past it and fails saying so (§10.4) |
| `base` | optional, `change` (the default) or `branch`: what its builtins compare with. `branch` is for a rule about the branch as a whole (one version bump, one changeset per branch; a migration the branch added and that is not merged yet may still be edited): at Stop and with `--changed`, its builtins see the files changed since the merge base of HEAD with the default branch, and their copies there (§10.2) |

A check command is shell. It names project tools through their adapters, `forge_do <tool> <operation> [args]` (§16): a command that runs an adapted tool directly (`ruff check {files}`, `pytest -q`) is refused with `run <tool> as "forge_do <tool> <operation>"`. The adapted tools are the built-in packs' adapters with operations (§16.2). A project tool whose name has a `-` and no adapter runs as `forge_exec_tool <name>`; running it directly is refused. Text in single quotes is data, not a command, for this test.

**`keys` targets: config-key assertions.** A rule about what a config file says (a setting not loosened, an approval not added, a cooldown long enough, two versions that agree) declares the file, the key and what must hold; the engine reads the file and compares it with the change's base. It knows formats, key paths and operations, never a tool: which files, keys and values matter, and the text the agent reads, are the rule's.

```yaml
# packs/typescript/pnpm/rules/allow-builds.yaml
enforce:
  - target: keys
    files: [{file: pnpm-workspace.yaml}]
    absent: empty
    hint: accept
    assert:
      - {key: "allowBuilds.*", op: stays-off, value: true, says: "allowBuilds approves {1} (its install scripts would run); the user approves it, not Claude"}
      - {key: onlyBuiltDependencies, op: no-new-entries, says: "onlyBuiltDependencies adds {entry} (its install scripts would run); the user approves it, not Claude"}
```

| Field | Meaning |
|---|---|
| `files` | the places of the settings, in order: `file` (a repository-relative glob, or a path), `format` (by default from the name: `.json` jsonc, `.yaml`/`.yml` yaml, `.toml` toml, `.ini`/`.cfg` ini, `.npmrc` (npm's data) kv-lines, `key=value` lines, a key set twice or as `key[]` a list; also `json`, `text`: the first line that is not empty or a `#` comment), `table` (the dotted table holding them; an INI file's section), `always` (with `pick: first`: the file holds without its table) |
| `config` | a tool whose adapter's `config` (§16.2) adds its places: its own files, the settings at their top, and its table of a shared file (`config: ruff`: `ruff.toml`, `.ruff.toml`, `pyproject.toml`'s `tool.ruff`), or its ordered `places` (`config: pytest`: `pytest.ini`'s `[pytest]`, …, `setup.cfg`'s `[tool:pytest]`); in any directory, or with `pick: first` the root's |
| `pick` | `each` (the default): every changed file a glob place matches (every project file with `--all`), and every path place; `first`: the first place that holds (it exists, and has its table or `always`), as a tool picks its config, each side on its own; none holds: nothing is asserted |
| `absent` | `empty`: a file the change created or deleted is compared as an empty one (every entry it has is new, every entry it had removed). By default a comparison needs the file on both sides |
| `advise` | `true`: its findings are advice, at Stop only (`forge_advise`, §10.7). A rule's keys targets all advise or none |
| `hint` | `accept`: after the target's findings the agent reads, once, the engine's text `Restore it, or ask the user to accept this change.` |
| `setup` | `{offer, step}`: in the agent's turn, a file of the step's edit that the change created gets that edit before it is asserted, as `forge apply` makes it (§3.5), and the agent reads the advice `<file>: added <step's added>.` The step's value of an assertion's key is its `{setup}`, and a `version-at-least` without `version` takes its version from it (through `pattern`): one source for the setup and the requirement (`python/uv/exclude-newer`'s `required-version`) |
| `assert` | the assertions, each `key` (a path, or a list of them), `op`, its parameters, and `says` (the finding) |

A **key path** is dot-separated: a name (`"a.b"` quoted when it holds a dot), `*` (each key of a map, each item of a list), `/regex/` (the keys it matches; with a group, what it captured), `{a,b}` (these keys), each optionally followed by `[k=v]` (the maps whose `k` is `v`) or `[k=*]` (a list of maps, one match per value of their `k`: mypy's `overrides[module=*]`). A name met on a list reads each item (`devEngines.packageManager[name=npm].version` reads an object or a list of them). `a.b|c.d` is the first of these paths that is there. `.` is the whole value (a `text` file's line). What `*`, `/regex/`, `{a,b}` and `[k=*]` matched is `{1}`, `{2}`, … in `says`.

**Comparisons** read each changed file and its base copy (with `--all` there is no base, and nothing to compare). Matches of the two sides are paired by what their wildcards matched.

| `op` | A finding for | Parameters |
|---|---|---|
| `no-new-entries` | each entry the base did not have (`{entry}`); with `by`, only one the base's entries of `by` covered (itself, a prefix, or `all`; `by_default` when the base sets none): ignoring a code nothing selected loosens nothing | below; `by`, `all`, `by_default` |
| `no-removed-entries` | each entry the base had and the file no longer has; an entry the change moved to another file of the target is not removed | below |
| `coverage-by-prefix` | each entry of the base that no entry of `by` (default: `key`) covers now: itself, a prefix of it, or `all` (ruff's `ALL`) | `by`, `all` |
| `stays-on` | a value that was on and is not (turned off, or removed) | `value` (what is on; default: `true` or a text reading true: `true`, `1`, `yes`, `on`), or `unless` (on: set to anything but this) |
| `stays-off` | a value that is on and was not | as `stays-on` |
| `unchanged` | a value that differs from the base's; over a wildcard, a match the base did not have counts, one that is gone does not | |
| `no-loosen` | a value lower than the base's on `levels` (lowest first; a list: equal levels), or as a number (`stricter: higher`, or `lower`: a limit, where 0 or less is none); an unset side is at `unset` (default: the lowest level; `ignore`: not compared); a value not on the levels is not compared | `levels` or `stricter`, `unset`, `object_key`, `inherit` |

**Entries.** A path ending with `*` or `/regex/` compares its matches (`jobs.*`: the jobs; `{entry}` is the last match). Otherwise a value's entries are a list's items, a map's keys, or the value itself; `split` (`words`, `lines`, or a separator) reads a text as a list (`value_flags`: with `words`, options that take the next word, `-p no:x` one entry), `each` splits each entry again, `allowed` (a regular expression) drops the entries it matches, a value allowlist (`python/config-ratchet`: loopback hosts in pytest's `--allow-hosts`), `patterns` makes the entries what these regular expressions match in a text, `matching` keeps the entries a regular expression matches (with a group, the entry is what it captured), `ignore_space` compares them without spaces, and `values_matching` (`no-new-entries` over matches) counts a new match only when its value matches. `object_key` reads a map value at a key (a rule's `{severity: error}`), and `inherit` lets a text met on the way stand for every key below it (Biome's group level). `if: {key, any}` asserts only on the documents whose key has one of these entries (the base's for what was removed, the change's for what was added).

**Requirements** are asked of the files as they are and as they were (a changed file's base copy, any other as it is): what fails now and did not at the base is the change's, and so is what fails in a file the change created; with `--all`, everything that fails. A setting the project already lacked is its setup, which `forge apply` offers (§3.5), not the change's.

| `op` | Holds when | Parameters |
|---|---|---|
| `at-least` | the value is a duration of at least `at_least` (`cooldown`: Forge's cooldown, three days; or a duration); unset fails | `at_least`, `unit` (a bare number's: `days`, `minutes`, `seconds`), `durations` (a text may be a duration: `3d`, `72h`, `7 days`, `P1W`) |
| `version-at-least` | every value names `version` or later as the lowest it allows (`>=11.10`, `^4.1`, `11.12.0`); with `required`, no value fails too | `version` (none: the target's `setup` gives it), `pattern` (a value counts when it matches; its group is the range), `required` |
| `contains-any` | the list has one of `values` | `values`, the entry parameters |
| `satisfies` | the version (a partial one, `22`, stands for the newest of its line) satisfies each range at `of: {file, key}`; the finding is the version's file's, or the other's when only it changed | `of` |
| `same-major` | the ranges at `key` and at each `with` path allow the same lowest major (a value that is not a range: a note) | `with` |
| `in-set` | each entry at `key` (a path ending in a wildcard) whose name, its last capture, is in `set` has a value `allowed` matches; what fails is the entry with its value, so a value changed to another that fails is the change's | `set: {file, format, workspaces, unless, keys}`: the names its `keys` give in `file` (a path ending in a wildcard: the names it matches; another: the text values at it), each with `as`, what `{set}` says for them (`{1}`…: that path's captures), the first source of a name winning; `workspaces: true`: `file` in each workspace package (§5.3); `unless: {key, any}`: a file whose key has one of these entries gives no names. `allowed`. `typescript/pnpm/catalog` (the catalog's names, unless `catalogMode: strict`) and `typescript/pnpm/workspace-protocol` (the workspace packages' `name`) |

An assertion's `file` reads that file instead of the target's (`package.json`'s pins beside `.npmrc`'s setting). **`says`** holds `{key}` (the path read, after the place's table), `{table}` (`tool.ruff.`, an INI file's `[pytest] `), `{file}`, `{1}`…, `{entry}` and `{entry.<path>}`, `{before}` and `{after}` (`unset` when absent), and the operations' own: `{value}`, `{want}` and `{duration}` (`at-least`), `{pins}` (`version-at-least`), `{range}` and `{range_key}` (`satisfies`), `{name}`, `{major}`, `{with}`, `{with_value}`, `{with_major}` (`same-major`), `{value}` and `{set}` (`in-set`), and `{setup}` (the target's setup step's value of the key, as the step writes it). The agent reads `<file>:<line> <says>`, the line being that of the key or entry when the file has it, and `<file> <says>` otherwise; a file the change left unreadable is the finding `<file> cannot be parsed (<why>)`.

A rule's keys targets run as one check of the `lint` stage, `forge_keys` (`forge_advise forge_keys` for advice), when a file they read changed (§10.3). The finding is what the change broke, so the checker takes it as it is (§10.4). The schema is `schemas/rule.schema.json`'s `keys` target; what loading refuses beyond it is §6.3.

**File targets: `pair`, `immutable`, `forbidden`, `related`.** A rule about what a change does to files (a schema change that comes with its migration, a chart that bumps its version, a migration the base had that stays as it is, a credential file that never enters the repository, a new public name that its stub must have too) names the files and what must hold; the engine reads the change and its base. It knows file sets, their predicates, path templates and these four forms, never a tool: which files (often a role read from the tool's config, §15.4), which lines count, and the text the agent reads are the rule's.

```yaml
# packs/typescript/drizzle/rules/migration-present.yaml
enforce:
  - target: pair
    stage: migration
    changed:
      files: ["@drizzle-schema"]          # drizzle.config's schema (§15.4)
      deleted: true
      compare:                           # what reaches the database
        indent: true
        skip: ['^[ \t]*//', '^[ \t]*(import[ \t{*]|export[ \t]+(type|interface)[ \t]|export[ \t]*\*)']
        blocks:
          - {from: '^[ \t]*/\*', through: '\*/'}
          - {from: '(^|[^A-Za-z0-9_$])(defineRelations|relations)[ \t]*\(', balance: "()"}
    needs:                               # each needs a changed file
      - {files: ["@drizzle-migrations"], matching: ["**/*.sql"]}
      - {files: ["@drizzle-migrations"], matching: ["**/meta/_journal.json", "**/migration.sql"]}
      - {files: ["@drizzle-migrations"], matching: ["**/meta/*_snapshot.json", "**/snapshot.json"]}
    says: "the Drizzle schema changed, but the migrations folder has no new generated migration (…)"
    hint: "Generate it (drizzle-kit generate) and commit everything it writes; never write migrations by hand."
```

A **file set** is `files` (globs, `@role`s, `!` exclusions; a role with no pattern here holds nothing), narrowed by `matching` (globs it must also match: a role's SQL files) and `content` (`{pattern, lines}`: its text, or its first `lines` lines, matches the regular expression). Where a change of the file is asked, `compare` says what counts: the file's lines without blank ones, those a `skip` expression matches, with `comments: true` those that are only a comment in the file's language (the builtin data `comments`: each language's file names and the prefixes that start such a line, §6.4) (such a line starts no block), and `blocks`, each from a line `from` matches to the line `through` matches (that line included; `from`'s own line first), to the line before the next one `until` matches, or until the brackets `balance` names (`"()"`) opened from `from`'s line close; `indent` compares them without leading and trailing spaces; `only` reads what its expression matches in them, match by match, spaces as one. Two texts read alike are no change; without `compare`, any change is one.

| Target | Field | Meaning |
|---|---|---|
| `pair` | `changed` | the set whose change needs the others; none (or no `files`): the rule's scope, the check's files. `deleted: true`: a file the change deleted counts too (asked at its base copy) |
| | `group` | `{nearest, unless}`: each changed file belongs to the nearest directory at or above it holding the file `nearest` (`Chart.yaml`, `package.json`); a group whose `nearest` file's text `unless` matches, and a file with no such directory, are left out. `{dir}` in `needs` and `says` is the group's directory |
| | `needs` | sets that each need a changed file (of the group's, with `{dir}`): `added: true` counts only a file the change created; `key` (one file) needs that dotted key's value (YAML, JSON or TOML, by its name) to differ from the base's, and a file or value the base did not have needs nothing; `any: [set, …]` holds when one of them does. A need whose roles hold no pattern here (no `.changeset/config.json`, no towncrier directory) makes the pair assert nothing |
| | `if` | sets that each have a file in the project, asked only when something is missing (a package.json script runs a client generator); `{if}` is the first one's `content` group 1 |
| | `companion` | instead of `needs`: `{first, line, unmatched}`: each file of `changed` has the first of `first` that exists (`{file}`, `{dir}`: its path and directory), with a line `line` matches. A file with none is `says`; one whose companion has no such line is `unmatched` (`{companion}`). Every file of the set is asked when a companion may have changed, and one is reported when the change touched it, its companion or a candidate before it |
| | `report` | `each` (the default): a finding at each changed file of a unit that misses a need (`{file}`), or one per group (`{dir}`, `{value}`: the key's value); `once`: one finding for them all (`{files}`: three, then how many more; `{groups}`: every group) |
| | `hint` | a line the agent reads once after the findings (`{if}`) |
| | (texts) | in any file target's texts, `{<data>[<fact>].<key>}` is the builtin data `<data>`'s entry (§6.4) named by the repository root's fact `<fact>` (§5.4), its `<key>`, else the fact's value: `{lock[js.pm].exec}` is how the project's package manager runs a package's command (`npx`, `pnpm`, `yarn`, `bunx`) |
| `immutable` | `files`, `matching` | the files the base had that the change modified or deleted (`{what}`: `modified`, `deleted`) |
| | `content` | asked of the base copy: an ADR whose base says it is accepted |
| | `compare` | what may change: the lines it leaves out (an ADR's status) |
| `forbidden` | `files` | the change's files of the set (every project file with `--all`); none: the rule's scope |
| | `content`, `attribute` | the file's text matches; git sets the attribute on it (`linguist-generated`) |
| | `marker` | a directory above the file holds one of these files (`pyvenv.cfg`, `CACHEDIR.TAG`): the finding is that directory's (`venv/`), the shallowest one's |
| | `directories` | a file under a directory the set matches (`<dir>/`) is that directory's finding (`node_modules/`), the shallowest one's |
| | `sibling` | `{name, ignored}`: the file's sibling `name` is (`true`) or is not (`false`) git-ignored: the finding is the sibling's (a template's `.env`) |
| | `depends_on` | globs: when one of them changed, every project file of the set in that file's directory or below is asked, not only the changed ones (a `.gitignore` that stops ignoring a `.env`: a nested one ignores nothing outside its directory, so `.serena/.gitignore` asks nothing of the root's template). Test: `crates/forge-cli/tests/check.rs::a_nested_gitignore_asks_only_its_own_directory` |
| `related` | `files`, `named` | the files asked (globs and roles), narrowed by `named` (globs of the file name, `!` before an exclusion): the change's that exist, every project file of the set with `--all` |
| | `names` | what a file declares: `first`, sources in order, the first that applies giving the names: a `pattern` (each line's group 1 is a name, at that line), read in `within` blocks if given (blocks as `compare` reads them), or a `within` block alone (its `from` group 1 is a name, at its first line, when a line of the block matches `has`); a source with `within` applies when the text has such a block. `new: true`: only the names the base copy did not have, by any source or by `known` (patterns too); a file with no name is not asked |
| | `related` | its related files: `templates` (`{file}`, `{dir}`, `{name}`, `{stem}`, `{module}`), or the project's `files` whose `same` template reads as the file's (`{module}`: the path below the outermost of the directories holding a `package` file, without its extension) |
| | `mention` | a template one of the related files must name (`{stem}`), instead of every name in each: a finding at each name's line (`{name}`, `{related}`: the first template). `established: true`: only where the first related file already names another file of the set in the file's directory that declares names (the convention is in use) |
| | `comments` | a related file's lines that are only a comment in its language (the builtin data `comments`) name nothing |
| | (finding) | without `mention`: one per related file that lacks names, about the change as a whole (`{related}`, `{missing}`, `{file}`). A name is named when it is a word of the text (not next to a letter, a digit or `_`) |
| all | `says`, `advise`, `stage`, `base` | the finding; `advise: true`, its findings are advice at Stop only (§10.7); `stage` (`pair`, `immutable`, `related`; default `lint`) and `base` (`branch`, §10.2; not `related`) as a check target's |

```yaml
# packs/python/sqlalchemy/alembic/rules/model-registered.yaml
enforce:
  - target: related
    files: ["**/models/**"]
    named: ["*.py", "!__init__.py", "!conftest.py", "!test_*"]
    names:                                # a class whose body sets __tablename__
      first:
        - within: {from: '^class[ \t]+([A-Za-z_][A-Za-z0-9_]*)', until: '^[^ \t#\r]'}
          has: '^[ \t]+__tablename__[ \t]*[:=]'
    mention: "{stem}"                     # its module, imported by one of them
    related: {templates: ["{dir}/__init__.py", "alembic/env.py"]}
    comments: true
    established: true                     # where __init__.py imports the other models
    says: "model {name} is not imported by {related}, which imports the other models: …"
```

A rule's file targets run as one check, `forge_files` (`forge_advise forge_files` for advice), in their stage, against their base, when a file of their sets changed (a target naming no files: when an in-scope file did); they agree on `advise`, `stage` and `base`. Pairs, immutable files and related files compare the change with its base, so their findings are the change's as they are; with `--all` there is no change, and they assert nothing. Forbidden files are attributed by the checker (§10.4): a file's own finding names it (`<path>:0`, the whole file), and one at a directory or a sibling is text, as it is; a path an earlier forbidden target of the rule placed a finding at is not placed again, and a finding under a directory that has one is that directory's. A finding whose text equals an accepted change of the rule is dropped (§10.5). The schema is `schemas/rule.schema.json`'s `pair`, `immutable`, `forbidden` and `related` targets. Tests: `crates/forge-check/src/builtins/related.rs` (unit), `crates/forge-packs/tests/loading.rs::file_targets_and_what_loading_refuses`, the rules' examples (`python/stub-sync`, `python/sqlalchemy/alembic/model-registered`), `crates/forge-cli/tests/check.rs::pytest_runs_the_related_tests` (`forge_related`).

**`guard` target fields.** The format is below; how commands are parsed and decided is §9.

```yaml
- target: guard
  decision: deny | ask
  command: <match> | [<match>, …]   # any one matches
  check: ephemeral-exec | package-add | package-manager | pre-turn-changes
  fact: string                      # package-manager only, required: the fact naming the manager (python.pm)
  reason: string                    # optional, one line: replaces the description for this target
  once: true | {quiet: <seconds>}   # optional, deny only: refused once (below)
```

A guard target has `command`, `check`, or both. With both, the check decides on what `command` matched. With `check` alone, the check reads every command line. A raw regular expression on the whole command text is not accepted. A `<match>` describes one simple command; every field given must hold, and a list holds when any of its entries does (except `flags_all`):

| Field | Holds when |
|---|---|
| `name` | the command's name (its basename) is one of these; `*` is a wildcard |
| `sub` | the first positionals are these, in order; an entry is alternatives separated by `\|`, or a `/regex/` |
| `args_any` | some positional after `sub` is one of these (or matches a `/regex/` entry) |
| `last_arg` | the last positional matches this regex |
| `flags_any` | some option is one of these: `--force` (and `--force=x`, not `--force-with-lease`), `-f` (and inside a cluster such as `-uf`), `--opt=value` (or as two words) |
| `flags_all` | every one of these options is given; an entry may be alternatives separated by `\|` |
| `flags_none` | none of these options is given |
| `value_flags` | (no condition) options that take the next word as their value, besides those the command's grammar says take one (§9.7) |
| `arg_regex` | some argument after the name matches this regex |
| `stdin` | with `arg_regex`: the regex also searches a heredoc or here-string fed to the command |
| `words` | a regex searched in the command's words from its name, joined by single spaces (the escape hatch) |
| `option_values` | some option (key: alternatives separated by `\|`) has a value matching the regex |
| `env_any` | the command assigns one of these variables (`SKIP=x git commit`, `export HUSKY=0`); `NAME=value` requires that value. With `name`, a statement of the line that sets it counts too (`export HUSKY=0 && git commit`, `SKIP=x; git commit`), and a command of another name assigning it does not (`SKIP=1 npm test`) |
| `wrapped_by` | the command is reached through one of these wrappers (`sudo pip install`) |
| `pipe_to` | the command's output is piped into one of these commands (`*`: any) |
| `pipe_runs_stdin` | with `pipe_to`: the command piped into runs what it reads as its program, as its command grammar's `stdin` says (§9.7): a shell or interpreter (Python, Node, Bun, Deno) given no script (no positional argument, `-`, or a shell's `-s`) and no inline program (`-c`, `-e`, `--eval`, `-p`, `--print`, `-m`); a command with no `stdin` is taken to run it. `curl x \| bash -s -- --yes` holds; `curl x \| python3 -m json.tool` and `curl x \| node -e '…'` do not |
| `redirect_to` | the command writes, through a redirection, a file whose path matches this regex |

Names and values are matched whole, with `*` as a wildcard. The match is tried at each command position: the command itself, what a wrapper runs (`sudo`, `env`, `nice -n 5`, `timeout 5`, …) and what a runner runs, as the commands' grammars say (§9.7: `npx`, `bunx`, `bun x`, `npm exec`, `pnpm exec|dlx`, `uv run`, `uvx`, `poetry run`, `python <script>`, `python -m <module>`, …): `name: prisma` matches `bunx prisma migrate reset`.

The built-in checks: `ephemeral-exec` (a package launcher that would fetch what it runs from a registry), `package-add` (a command that adds a named package; read-only and lock-file installs pass), `package-manager` (with `fact`: packages put into the project's packages around the way that fact names: where a package manager owns them (`python.pm`: uv, Poetry, PDM, Pipenv; `js.pm`: npm, pnpm, Yarn, Bun), pip, another manager, conda or a hand-made virtualenv; an undeclared package where a `pyproject.toml` or nothing declares them; `invalid rule: the package-manager check names its fact (`fact: python.pm`), and only it does`), `pre-turn-changes` (a `git checkout` / `git restore` that discards paths holding uncommitted changes from before the turn). §9 says what each decides; what they know of commands is the commands' grammars (§9.7).

**Behaviour: `history` and `once`.** A rule about how the agent works, not about one call, decides from the session's recent tool calls: deterministic facts the PreToolUse hook records, never a judgment (§8.6). It is project level, and its targets are guard targets and `via: hook` permission targets, which then also cover `Grep` and `Glob` (tool alone).

```yaml
history:
  count:                         # the kinds of calls counted; a call counts once, for the first kind it matches
    - kind: <name>
      limit: <n>                 # optional: this many of the kind and the condition holds
      calls: [<call>, …]         # any one matches
  total: <n>                     # optional: all the counts together reach it and the condition holds
  reset: [<call>, …]             # optional: calls that start the counts again
  gap: <seconds>                 # optional: a counted call longer than this after the previous one starts them again
enforce:
  - {target: guard, decision: deny, command: …, once: true | {quiet: <seconds>}}
```

- A `<call>` is `tool: <name>` (`*` wildcards: `mcp__serena__*`), or `command: <match>` for Bash (a guard `<match>`, at every command position), with optional `files` (globs or `@role`s, as `scope.files`): the call names a file they match (a file tool's `file_path`, `notebook_path`, `relative_path` or `path`, as written; a word of the matched command other than a command name). `files` that are only roles without a pattern here match nothing, and the whole history then counts nothing: the rule is inert where its files do not exist (`code/use-serena` where Forge did not set Serena up).
- The condition holds on the counted call that brings its kind to `limit`, or all the counts to `total`; the counts then start again. With `history`, a guard target matches a Bash call by its `command` (none: any command line) and a permission target by its rule; the rule's first matching deny target, else ask target, decides that call, with its `reason`, else the description. A call that matches no kind decides nothing and changes nothing.
- `once` (a deny the hook decides, with or without `history`): the first call the target decides is refused; the rule then stays quiet, for `quiet` seconds or, with `true`, the rest of the session: the same call made again goes through, and a rule with `history` counts nothing meanwhile.
- Counts and quiet periods are per session and per agent (the main agent and each subagent apart), in `<session>/history/<agent>.json` (§8.3). A reset call clears the counts even while the rule is quiet.
- `forge.yaml` `disable` turns such a rule off and a local rule with its id replaces it, like any rule (§6.1). Examples cannot show a run of calls: a rule with `history` has none, and its tests are the hooks' (§8).

```yaml
# packs/code/rules/use-serena.yaml (§17.8)
history:
  count:
    - {kind: search, limit: 3, calls: [{tool: Grep}, {command: {name: [grep, rg, ugrep, ag, egrep, fgrep]}}, {command: {name: git, sub: [grep]}}]}
    - {kind: read, limit: 3, calls: [{tool: Read, files: ["@serena-code"]}, {command: {name: [cat, head, tail, sed, less, more, nl, bat]}, files: ["@serena-code"]}]}
  total: 4
  reset: [{tool: "mcp__serena__*"}]
  gap: 1000
enforce:
  - {target: guard, decision: deny, once: {quiet: 120}}
  - {target: permission, decision: deny, rule: Read, via: hook, once: {quiet: 120}}
  - {target: permission, decision: deny, rule: Grep, via: hook, once: {quiet: 120}}
```

### 6.3 What loading refuses beyond the schema

- `format_stdin` outside `format` and `lint`; `config_files` outside `lint`; `fix_lints` without `fix_run` and `changed_run`; `base: branch` with `fix_run`, `fix_lints` or `format_stdin` (they judge the change itself).
- A `guard` target with neither `command` nor `check` (outside a rule with `history`); the `pre-turn-changes` check without a `command`.
- `once` other than on a deny the hook decides (a guard target, a `via: hook` permission target), or written `false`; a rule with `history` or `once` whose guard target has a `check`; a rule with `history` with another kind of target, without a `limit` or a `total`, with a kind counted twice, a call that is both or neither a `tool` and a `command`, or `tool: Bash`; a `via: hook` permission target on `Grep` or `Glob` without `history`.
- `review` on a rule with neither a guard `ask` target nor the test-edit check (`run: forge_test_edits`).
- `needs` without `where`; `where` with a mode other than `forbid` or `advise`; `where: {X: {deprecated: …}}` written other than `deprecated: true`; `deprecated` in a Python rule's `where` (only the TypeScript engine answers it, §15).
- A dependency without a `version` in `when.deps` or `examples.deps`.
- A check command that runs an adapted tool directly, or a dashed project tool outside `forge_exec_tool`.
- A `keys` target with neither `files` nor `config`; a `config` tool whose adapter has no `config`; `pick: first` with a glob; a key path or a regular expression that does not parse; `no-loosen` without `levels` or `stricter` (or with both), `version-at-least` without `version` or the target's `setup`, `contains-any` without `values`, `satisfies` without `of`, `same-major` without `with`, `in-set` without `set` or with a key path not ending in a wildcard, `at-least` with neither a `unit` nor `durations`, `at_least` neither `cooldown` nor a duration, `stays-on` / `stays-off` with both `value` and `unless`; keys targets of one rule that do not all advise, or all not.
- A `pair` with both `needs` and a `companion`, or neither; a companion pair with a `group` or `if`, or without its `changed` files; `{dir}` outside a grouped pair; `added`, `key` or `any` outside `needs`, `deleted` outside `changed`, `compare` in an `if` set; a set without `files` (but `changed`), with `any` and anything else, or with `key` and other than one file; a `compare` block without exactly one of `through`, `until`, `balance` (two characters); a regular expression that does not parse; a `forbidden` target with more than one of `marker`, `sibling`, `directories`, or `directories` without `files`; a `related` source without a `pattern` or a `within` block, or with `has` and a `pattern`; `related` with both `templates` and `files`/`same`, or neither; `{module}` without `package`; `established` without `mention`; `known` without `new`; file targets of one rule that disagree on `advise`, `stage` or `base`, or that mix `forbidden` with `pair`, `immutable` or `related` (who attributes their findings).
- A file role (`@name`) that no role defines (§15.4).
- A `detect.content_any` pattern that is not a regular expression, an unknown fact or fact value in `detect.facts_any` or a context item's `when.facts`, an unknown fact in a guard target's `fact` (a built-in rule's against the built-in facts, a local one's against the repository's), two context items with the same `id` and different texts, and a `requires` or `when.packs` naming an unknown pack (pack checks, §5).

### 6.4 Builtins

A check command calls Forge's builtins as shell functions named `forge_<name>` (`forge_do`, `forge_once`, `forge_advise`, `forge_role`, `forge_tflint`, …). They are of two kinds: the engine's machinery, generic over the packs' data, and the extensions the built-in packs declare (below). The checker runs each command with `sh -c` after a preamble that:

- sets `IFS` to a newline and turns off globbing (`set -f`);
- defines each builtin as `forge_<name>() { "$FORGE_EXE" internal <name> "$@"; }`, where `FORGE_EXE` is the running Forge executable;
- defines a wrapper for each tool the command names whose adapter says where Forge finds it (§16.2): the project's own (`vitest() { forge_exec_tool vitest "$@"; }`), Forge's pinned release (`ty`), or the tool its `pick` chooses (`terraform` runs `tofu` in an OpenTofu project), so the command gets that tool;
- sets `c_id` to the rule id and `FORGE_COOLDOWN_SECONDS` to 259200 (three days).

The command is the body of a shell function, so `return` works in it. `{files}` becomes `$FORGE_FILES` (the check's files, one per line) and `{file}` becomes `"$FORGE_FILE"`. Every `forge_<name>` a shipped pack calls is a registered builtin with a shell function (a test enforces it).

**The machinery** is the engine's own, and names no tool, framework or rule: `forge_do`, `forge_exec_tool`, `forge_pinned` (tools through their adapters, §16), `forge_once`, `forge_advise`, `forge_accept_hint` (advice and accepted changes, §10.7), `forge_role`, `forge_role_files`, `forge_scope_files`, `forge_state_file` (file roles and the check's files), `forge_keys`, `forge_files` (the `keys` and file targets, §6.2), `forge_lock` (the locks the builtin data `lock` describes), `forge_related` (the related files the builtin data `related` describes), `forge_large_files`, `forge_new_files`, `forge_test_edits` (the change's files and tests, §10.3, §9.4), `forge_toml_get`, `forge_pkg_deps`, `forge_fact` (small readers of the project, §5.4). The list is `forge_packs::extension::MACHINERY`.

**Extensions.** A builtin that parses a format or speaks a protocol no generic target expresses (Alembic's revision graph, a registry's API, a Dockerfile's stages, a tool's report) is an extension: code that ships with Forge and belongs to a built-in pack, which declares it in its `pack.yaml`:

```yaml
# packs/python/pack.yaml
extensions:
  - name: condor                # the builtin: forge_condor; names are global
    description: "Forge's pinned condor now and at the base: the Python code the change leaves unused, by kind and privacy."
    data: [condor]              # the builtin data it reads (below)
    roles: [installed-dependencies, python-environments]   # the file roles it reads (§15.4)
    tools: [condor, ruff]       # the tools it runs or asks about, through their adapters (§16)
    rules: [python/no-dead-code]                           # the rules whose checks call it
```

- **Declared and checked at build time.** Forge's build indexes the declarations, the way it indexes adapters: an extension name is unique and not one of the machinery's; each data name is some pack's `builtins/<name>.yaml` and is read by one pack's extensions only (other packs may give keys of it); each role and tool exists in some pack; `rules` is exactly the rule files that call `forge_<name>`. The registry of extensions is generated from the index: a declared extension whose code does not exist does not compile, and code no pack declares is never called.
- **Refused at load.** A check command calling a `forge_<name>` that is neither machinery nor a declared extension is refused (`invalid rule: forge_<name> is neither one of the engine's builtins nor an extension a built-in pack declares (§6.4)`), and so is one calling an extension of a pack that is not active wherever the rule's pack is: its own, an ancestor, a pack one of them `requires`, transitively (`invalid rule: forge_<name> is an extension of pack <pack>, which <the rule's pack> does not require (…)`). A local rule (`.forge/rules/`) is its id's pack's: `kubernetes/helm/mine` calls `forge_helm`. A local rule outside a pack (`nowhere/x`) calls the extensions of any active pack: it loads, and where the pack of an extension it calls is not active it is not enforced (`not enforced here: forge_<name> is an extension of pack <pack>, which is not active here`). A local pack declaring `extensions` is refused: its code would have to ship with Forge. Tests: `crates/forge-packs/tests/loading.rs::extensions_a_rule_may_call`, `crates/forge-cli/tests/spec_cli.rs::a_rule_outside_a_pack_calls_active_extensions`, `crates/forge-packs/src/extension.rs` (unit).
- **The contract.** Its code is a function of the module named after its pack (`crates/forge-extensions/src/python/sqlalchemy/alembic/`), given the builtin's context (`BuiltinCtx`), the checker's (`CheckCtx`) and its arguments; it answers by the output protocol below. It reads only the builtin data its pack declared for it, parsed into its own types (another name is a Forge failure note), runs only the tools declared for it that have an adapter (another is a note; a pinned plugin no adapter knows, a tflint ruleset, is its own data), and names no rule: its findings are about the rule that runs it. A project changes what it reads through `.forge/builtins/` (below) or turns its rules off; it cannot replace the code. A local pack may one day declare an extension run as a subprocess or a WebAssembly module behind the same contract; none exists yet.
- **Documented with its pack.** Each extension is listed on its pack's page (§13): what it decides, what it reads, the rules that call it.

`forge internal <name> [args]` runs one builtin. It reads its context from the environment the checker set: `FORGE_ROOT` (the repository), `FORGE_BASE` (a directory holding the base copy of each changed file; unset with `--all`), `FORGE_CHANGED` (a file listing the changed files; unset with `--all`), `FORGE_RULE`, `FORGE_SCOPE` (`all`, `changed` or `turn`), `FORGE_NOTES` (where notes go), `FORGE_ACCEPTED` (the rule's accepted changes, §10.5), and the checker's own: `FORGE_FILES`, `FORGE_MODE` (`changed`, `since`, `all`, `turn`), `FORGE_SNAPSHOT`, `FORGE_ADDED`, `FORGE_ROLES`, `FORGE_CHECK_RULE`, `FORGE_CHECKS`, `FORGE_ADVISED`, `FORGE_ATTRIBUTED`, `FORGE_TMP`, `FORGE_WS_ROOT`.

**Output protocol of a builtin.**

- stdout: its findings, as the agent reads them: `path:line message`, one per line; a line starting with whitespace continues the previous finding.
- Notes for the person: JSON lines appended to the `FORGE_NOTES` file, never on stdout.
- Exit status: 0 when nothing fails, 1 when a finding fails the check. A builtin whose findings are all advice marks the check as advice (§10.7) and prints them without the `Advice: ` prefix, which the checker writes.
- A builtin that compared the tree with its base itself, so that its findings are the change's wherever they are (`forge_condor`: a function whose last caller the change removed is in a file it did not touch; a reader with `attribute`, §16.5, such as trivy's: a misconfiguration in an unchanged file of a changed directory), creates the `FORGE_ATTRIBUTED` file: the checker takes its findings as they are (§10.4).
- A finding whose text equals one of the rule's accepted changes is dropped. In a reader with a `hint` (§16.5: oasdiff's, `Restore what clients rely on, or ask the user to accept the break.`), what the agent reads about accepting a finding ends each finding's text: a line of its own would name no location, and attribution keeps only the lines naming one (§10.4). A `keys` check (`forge_keys`, §6.2) compares with the base itself, so it says its `hint` once, on a line of its own.
- A per-file tool's reader (`files: change`, §16.5: zizmor's, kube-linter's) checks the check's files in a change: when only a `when_changed` file changed, it has nothing of its own to check (with `--all`, every in-scope file).
- A builtin that cannot run (a missing tool, a failure of Forge itself) writes a note and exits 0: Forge's own problems never fail a check. A builtin name nothing registered writes the note `not enforced: forge_<name> is not available yet in this Forge` and exits 0 (a local pack's command cannot reach one: loading refuses it).

A line of a check's output that starts with `forge:` is taken as a note for the person, never as a finding.

**Builtin data.** A builtin's lists and tables (a tool's rules, config files, settings keys, message texts) are pack data, in the pack that owns the tool or framework: `<pack>/builtins/<name>.yaml`, a map. The built-in packs' files of one name are merged by top-level key (a key two packs give is an error; one key per tool: `lock.yaml`'s `npm` is `typescript/npm`'s), listed at build time; a project's `.forge/builtins/<name>.yaml` replaces the keys it gives (§5.6). A builtin whose data does not load writes a Forge failure note. The data, by name:

| Data | Read by | Packs |
|---|---|---|
| `squawk` | Squawk's reader (§16.5, `keep: squawk.blocking`): the blocking rules | `sql` |
| `condor` | `forge_condor`: the kinds that are code, the roles not scanned, the config tables, the names a framework calls, the kinds left to another rule's tool | `python` |
| `lock` | `forge_lock <tool>`, `forge_lock` alone, `forge_large_files`: each package manager's lock files, the one it creates, its manifest, its command; `rank`, `install`, `kept_by`; `exec`, how it runs a package's command (`{lock[js.pm].exec}`) | `python/uv`, `typescript/{npm,pnpm,yarn,bun}` |
| `gitleaks` | gitleaks' reader (§16.5, `writes: {config: {data: gitleaks.config}}`): Forge's gitleaks config | `secrets` |
| `docker` | `forge_docker_nonroot`: the images that run non-root by default | `docker` |
| `records` | a grep target's `records` (§6.2): each record syntax's `continued`, `comment`, `head` and `stage` (`dockerfile`) | `docker` |
| `tflint` | Forge's tflint config and rulesets, the lock line that says a ruleset's provider is `used`, its `plugin` directory (below `TFLINT_PLUGIN_DIR`, no `tflint --init`) and config block | `terraform` |
| `config-formats` | a keys target without a `format` (§6.2) and `forge_files`: the format of a config file by its name (`.npmrc`: `kv-lines`) or `*.<extension>` | `code`, `typescript/npm` |
| `docs_mentions` | `forge_docs_mentions`: the `common` names a removed definition may have that are not looked for in the docs | `docs` |
| `new_deps` | `forge_new_deps`: each ecosystem's registry, its `url` and the variable replacing it (`FORGE_REGISTRY_PYPI`) | `supply-chain` |
| `compose_services` | `forge_testcontainers_advice` and `forge apply`'s Testcontainers offers (§3.5), through the docker/compose pack's code: `compose`, the files Compose reads by default and the images that run beside an application without being a dependency (`not_dependencies`: a name, or `{name, contains}`); `testcontainers`, its `modules` by the images a service runs them from and the `languages` whose tests use it (`{language, label, package, tests, setup, ecosystem, declares, imports, by_line}`) | `docker/compose`, `testcontainers` |
| `comments` | a file target's `compare: {comments: true}` (§6.2): each language's files (globs of the name) and the prefixes of a line that is only a comment | `python`, `typescript` |
| `related` | `forge_related <tool> <file>…`: a tool's related files of the given files, which it prints sorted, one per line. Each file takes the first entry whose `named` (globs of its file name) it matches; `related` are path templates (`{file}`, `{dir}`, `{name}`, `{stem}`), and one with a glob lists the project's files it matches; `turn: true`: at Stop the entry's files edited during the turn count too, even reverted (`pytest`: a test file is its own test, a module's are `tests/**/test_{name}`; `python/pytest/run` runs `forge_do pytest test-files $(forge_related 'pytest' {files})`) | `python/pytest` |

The dependency sections of a package.json the extensions read are the ecosystem data's (§5.3), whether a project's migrations target Postgres or run on SQLite, and where its database is, are facts (§5.4: `sql.dialect`, `alembic.sqlite`, `db.url`, `db.host`) that rules gate on (`when.facts`, §6.1) and commands read (`forge_fact <name>` prints a fact's value in the place the command runs in). What a config file's settings must say (the cooldowns, the install-script approvals, the config ratchets) is not builtin data: it is the rules' `keys` targets (§6.2). Which files go together, stay as they were or do not belong (a migration with its schema change, a `.dockerignore` excluding `.env` files, a credential file, build output, a generated file) is not builtin data either: it is the rules' file targets (§6.2), and the layouts they read are roles (§15.4). How a tool's output becomes findings (its arguments, Forge's own config for it, its line formats, the codes kept, its messages) is not builtin data either: it is the tool's adapter's `findings` (§16.5); a reader names builtin data only for a text or a list a project may replace (`gitleaks.config`, `squawk.blocking`). A builtin that runs a tool runs its adapter's operation (`forge_helm` validates with kubeconform's `validate`, whose arguments hold the schema locations).

### 6.5 Examples

An example is one of:

- a string: code, written to a file inside the rule's scope;
- a fixture `{files: {<path>: <content>}, head: {<path>: <content>}}`: `head` is committed first, then `files` are written on top as the change being checked;
- for a guard rule, a command string or `{command, files}`: the command runs from a directory holding `files` (such as `node_modules/.bin/tsc`), which is its repository root.

Built-in packs prove their rules by their examples in Forge's test suite: every `match` example triggers the rule and no `no_match` example does (ast-grep and grep examples; check examples run through `forge check` in a temporary repository; guard examples through the guard). For a check, advice triggers a `match` example (a duplicate that is advice at Stop), while a `no_match` example fails only on a finding that fails the check: one that is advice and not a failure (a new public setting `forge_condor` cannot prove unused) passes. A rule of `tool` targets only has no examples: it switches on the tool's own checks, which the tool's release tests, and Forge does not test them again. A rule with `where` proves only its `match` examples without the types engine. A check example whose tool or builtin is not available is reported as skipped, read from the run's notes, never from its text.

### 6.6 Content lints

Loading never fails on these; `forge packs lint` prints them and exits 1 when there are any, and the built-in packs' tests require none. The agent-facing text of a rule is its `description`, `review` and guard `reason`s; of a pack, its `context` items' `text`; of a capability, its `description` and `text` (§20.1).

| Lint | Finds |
|---|---|
| `cut-by-comment` | an unquoted agent-facing scalar followed by ` #` on its last line: YAML read the rest as a comment |
| `grep-scope` | a grep target (whose pattern spells letters) with no `scope.files` and language `any`, or whose `scope.files` reach Markdown or docs |
| `forge-internals` | agent-facing text naming Forge or its internals: `.forge`, `check.sh`, `forge.yaml`, `forge.lock`, `forge apply\|diff\|check\|status\|hook`, `claude-forge` (but the phrase `claude-forge use`, §1.6), `FORGE_*` variables, `forge-state`, `models.tsv`, `accept:`, the word `Forge` |
| `enforcement-claim` | context text claiming a tool enforces the norm ("is rejected by", "rejects", "is linted by", …), or describing enforcement instead of the norm ("is rejected", "are rejected"): false wherever the tool is not installed; the text states the norm ("Queries use `select()`, not `session.query()`") |
| `enforcement-limit` | agent-facing text about what is not checked ("is not checked", "not recognised", "not checked by") |
| `advice-prefix` | a description starting with `Advice`: the prefix comes from the mode |
| `inject-size` | a capability delivered `inject` whose `text` is over 1,500 characters: it goes in every prompt that selects it (§20.5) |
| `relevant-statement` | a capability's `relevant` statement that spans lines or is negated (`not`, `no`, `never`, `without`, `n't`, …): the capability engine reads one positive statement about the task |
| `threshold-examples` | a capability `threshold` set without both `examples.selected` and `examples.not_selected` to show it |
| `duplicate-relevant` | a capability `relevant` statement another capability has too (case, spacing and the final stop aside), across packs: both would be selected for the same tasks |
| `yields-to` | a capability's `yields_to` id that is no other loaded capability: it never steps aside (§20.5) |

### 6.7 Example

```yaml
# packs/typescript/rules/no-explicit-any.yaml
id: typescript/no-explicit-any
description: No explicit any. Use unknown with narrowing, or a Zod schema.
scope: {language: typescript}
enforce:
  - target: tool
    tool: biome
    expects: lint/suspicious/noExplicitAny
    snippet: '"linter": {"rules": {"suspicious": {"noExplicitAny": "error"}}}'
  - target: ast-grep
    mode: forbid
    rule: {any: [{pattern: "$A as any"}, {kind: predefined_type, regex: "^any$"}]}
examples:
  match: ["const x = y as any", "function f(a: any) {}"]
  no_match: ["const x: unknown = y", "const many = 1"]
```

### Tests

- §6.1 file format, strict YAML, layout, ids, local rules, `scope.paths`, `scope.scratch`: `crates/forge-check/src/scope.rs` (unit: `anchored_paths_admit_only_the_repository_s_files`), `crates/forge-check/src/scratch.rs` (unit), `crates/forge-cli/tests/hook.rs::a_script_outside_the_repository_is_checked_with_the_projects_tools`, `crates/forge-packs/tests/loading.rs`, `crates/forge-packs/tests/schemas.rs`, `crates/forge-packs/src/yaml.rs` (unit).
- §6.1 scope and globs: `crates/forge-check/src/scope.rs` (unit), `crates/forge-packs/src/glob.rs` (unit).
- §6.1 `when.facts`: `crates/forge-check/tests/spec_check.rs::facts_gate_a_rule_when_it_runs` (judged when the rule runs, the note), `crates/forge-cli/tests/spec_cli.rs::status_lists_the_rules_facts_leave_out_here` (the lock keeps it; status, `--json`, explain; an unknown fact refused).
- §6.2 targets, modes, prose files, tool stand-in: `crates/forge-check/tests/spec_check.rs`, `crates/forge-cli/tests/check.rs`, `crates/forge-check/tests/pack_examples.rs`; file targets: `crates/forge-packs/tests/loading.rs::file_targets_and_what_loading_refuses`, `crates/forge-cli/tests/check.rs::file_targets_with_all_and_accepted`, `::a_chart_is_bumped_once_per_branch`, `::a_migration_the_branch_added_may_be_edited`, `crates/forge-check/src/builtins/files.rs` (unit: `compare`, templates), the rules' examples; guard format: `crates/forge-packs/tests/schemas.rs::guard_targets_are_structural`, `crates/forge-guard/tests/corpus.rs`.
- §6.3 refusals: `crates/forge-check/tests/spec_rules.rs`, `crates/forge-packs/tests/loading.rs::target_kind_checks`, `crates/forge-packs/src/validate.rs` (unit).
- §6.2 behaviour (`history`, `once`): `crates/forge-hooks/src/behaviour.rs` (unit: limits and total, the gap, calls by tool, command and file), `crates/forge-hooks/tests/spec_hooks.rs` (`a_run_of_reads_and_searches_of_code_without_serena_is_reminded_once`, `the_reminder_counts_three_of_a_kind_per_agent_and_is_quiet_two_minutes`, `a_project_disables_or_replaces_a_behaviour_rule`, `a_guard_target_given_once_refuses_the_first_matching_command_only`), `crates/forge-packs/tests/loading.rs::behaviour_rules_load_and_what_they_refuse`.
- §6.4 builtin data: `crates/forge-packs/tests/builtin_data.rs` (every file parses, no key in two packs, a project's file replaces keys), the domain crates' examples.
- §6.4 builtins: `crates/forge-cli/src/check.rs` (unit: every builtin the packs call is registered), `crates/forge-check/src/shell.rs` (unit), `crates/forge-check/src/builtins/mod.rs` (unit: an unregistered builtin is a note), `crates/forge-check/tests/spec_check.rs::builtin_protocol_accepts_and_notes`, `::self_attributed_findings_are_taken_as_they_are`.
- §6.5 examples: `crates/forge-check/tests/pack_examples.rs`, `crates/forge-cli/tests/check.rs::check_examples`, `crates/forge-guard/tests/examples.rs`, the domain crates' `tests/examples.rs` and `tests/pack_examples.rs`.
- §6.6 lints: `crates/forge-packs/tests/lints.rs`, `crates/forge-packs/tests/loading.rs::lints_on_a_local_pack`, `crates/forge-packs/src/lint.rs` (unit), `crates/forge-core/src/internals.rs` (unit).
- The tool-target stand-in (ast-grep used only where the tool is not configured): no dedicated test in `crates/` (covered indirectly by the e2e samples in `crates/forge-cli/tests/e2e.rs`).
