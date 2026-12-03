## 11. Audits of tool targets

A `tool` target (§6.2) says that a rule is enforced by the project's own tool and config: a tool whose adapter audits (§16.2 `audit`; the built-in packs': Biome, ruff, ty, tsc, ESLint, oxlint) reporting a diagnostic as an error; where the project leaves a tool with an `own_config` unconfigured (ruff, ty), by Forge's runs of it (below). Where it is configured, how an example reaches it, how its output reads and the reason an unsatisfied audit gives are its adapter's `audit`; the tables below are the built-in adapters'. Forge never writes that config. It audits it: it runs the project's tool on the rule's examples and reads whether the expected diagnostic is reported. Audits run in `forge apply`, `forge status` and `forge explain` (§3), at project level, never in hooks. Their results are machine state, for the person: they never reach the rules files or the agent.

### 11.1 Where a tool is configured

A rule's `tool` target is audited where its tool is configured; elsewhere the rule's `ast-grep` stand-in applies (§6.2), or `forge status` reports `not enforced here: <tool> not configured`.

| Tool | Configured by | Or depended on |
|---|---|---|
| Biome | `biome.json`, `biome.jsonc` | `@biomejs/biome` |
| ruff | `ruff.toml`, `.ruff.toml`, `pyproject.toml` (with or without `[tool.ruff]`), or a plain-scripts project (Python sources and no `pyproject.toml`, `setup.py`, `setup.cfg` or `Pipfile`) | `ruff` |
| ty | `pyproject.toml`, `ty.toml`, or a plain-scripts project | — |
| tsc | `tsconfig.json` | `typescript` |
| ESLint | `eslint.config.{js,mjs,cjs,ts,mts,cts}` | `eslint` |
| oxlint | `.oxlintrc.json`, `oxlint.config.ts` | `oxlint` |

The adapter's `audit.places`: `files`, `sources` (a plain-scripts project: `files` with none of `without`), `deps` (`npm`, `pypi`).

**ty's levels.** (ty's adapter: `config`, `own_config: {from: expects, arg: --error}`, `types_engine` with `engine: python`.) ty is Forge's own pinned tool (§17), and Forge runs it: the `typecheck` check (`forge_do ty …`) and the types engine's servers (§15). Where the project leaves ty to its defaults (no `ty.toml` and no `[tool.ty]` table in the `pyproject.toml` ty reads, looking up from the directory to the repository root), Forge sets the levels the active `tool: ty` targets expect: `--error <rule>` for each on `ty check`'s command line, and `rules: {<rule>: "error"}` in the servers' inline configuration. Those rules are then enforced with no config to add, and their audits run ty the same way, so they are satisfied. Where the project configures ty itself, its config is the authority: Forge adds no level, and an unsatisfied audit suggests the config (written for `ty.toml` without the `tool.ty.` prefix when that is the file).

**ruff's codes.** (ruff's adapter: `config`, `own_config: {from: snippets, arg: --config, …}`; the baseline below is its `select.baseline`.) Where the project configures ruff (`.ruff.toml`, `ruff.toml`, or a `pyproject.toml` with a `[tool.ruff]` table, looking up from the directory to the repository root as ruff does), its ruff and config are the authority, as for every project tool. Where it does not, Forge runs ruff with its own config, as `--config` overrides on the operations that lint (`lint`, `lint-json`, `lint-json-stdin`, `fix`): `lint.select = ["E4", "E7", "E9", "F"]` (the rules ruff selected by default before 0.17.0, named so that a release's own defaults do not change what Forge checks), and the active `tool: ruff` targets' snippets merged (tables deeply, arrays joined), one override per `lint` setting (`lint.extend-select = [...]`, `lint.flake8-tidy-imports = { banned-api = {...} }`; ruff does not merge two overrides of one table). It runs Forge's pinned ruff (§17), whose release knows every code that config names; a project's own or the machine's ruff may be older. Those rules are then enforced with no config to add, and their audits run ruff with the rule's own snippet the same way, so they are satisfied. Forge's own ruff only lints: it never rewrites the project's files, so its safe fixes after an edit run as a lint (`fix` as `lint`) and its formatting operations (`format`, `format-check`, `format-stdin`) do not run, with the note `not run (ruff <op>): the project does not configure ruff, and Forge's own ruff only lints; ...` for the person (the ruff adapter's `fallback_ops`, §16). `forge apply` offers a ruff config (§3.5), which turns them on. Test: `crates/forge-check/tests/spec_adapters.rs::forges_own_ruff_only_lints`. Where the project configures ruff but does not install it (a `ruff.toml` that `forge apply` created, say), Forge's pinned ruff runs with the project's config.

In a monorepo, a tool's audits run in each workspace package that configures it or depends on it, and at the root when the root configures it (or only depends on it while no package has its config file). A target switched off by an active pack (`tool_off`, §5) is not audited: `forge status` reports `not enforced here: <tool> <expects> switched off by <pack> (<reason>)`.

### 11.2 Running an audit

For each audited target, where its tool is configured:

1. **Find the tool.** The project's own install (`node_modules/.bin`, `.venv/bin`, the project's Python environment); a pinned one (ty) is Forge's (§17). Not found → **skipped**: `<tool> is configured but not installed (node_modules/.bin, .venv/bin)` (the ecosystems' environments' executables, §5.3; `or the project's Python environment` for a tool of that `environment`, its `label`); for a pinned one, the reason and `(Forge runs its pinned <tool>)`.
2. **Ask its adapter** (§16) for the installed version's audit operation (`audit.op`): ruff `lint-json-stdin`, Biome, ESLint and oxlint `lint-json` (oxlint's from 1.63.0, which named the codes as they are now), tsc `typecheck`, ty `typecheck-gitlab`. A release no range covers → **unavailable**: `no Forge adapter covers <tool> <version> (Forge drives <tool> <first> and later)`. A range that cannot do it → **unavailable**: `<tool> <version> cannot <op> (it needs <tool> <version> or later)`.
3. **Check the code exists in that release.** For a tool with a code history in its adapter (ruff, Biome, oxlint), a code newer than the installed release → **unavailable**: `<code> needs <tool> ≥ <since>; this project has <version>`. An unavailable audit never prints a snippet.
4. **Run each example**, handed over as `audit.example` says (`stdin`, `file`, `files`, or a `config` Forge writes naming it, §16.2). A rule with no `match` example is **skipped**. Each example is written inside the rule's scope, next to the project's config, under a name no other audit uses, and removed afterwards (an example given as a one-file fixture keeps that path's directory and file type). A fixture of several files (modules that import each other) is written, its paths kept, under a directory of that name, and Biome, ESLint or oxlint runs on all of them; ruff and tsc, which take one file, skip the audit. ruff reads it from stdin with `--stdin-filename`; tsc runs with a temporary tsconfig that extends the project's and lists only the example.
5. **Read the result** as the adapter's `audit.report` says, with the readers of a check's findings (§16.5): its diagnostics, each a `code`, an error, or a warning when `severity` makes it advice (a level `severity` names neither way is not reported). `format: json` reads the tool's JSON output (`json.items`, `json.fields`); the default reads its lines (stdout then stderr) with `read`'s patterns, every match a diagnostic. `skips`: a diagnostic whose `on` text matches says the example could not be judged; the audit is skipped with `says`. The built-in adapters':
   - ruff: `{items: "[]", fields: {code: code}}`, every one an error (ruff has no warning level).
   - Biome: `diagnostics[]`'s `category` and `severity` (`error` an error, any other a warning).
   - ESLint: `[].messages[]`'s `ruleId` and `severity` (2 an error, any other a warning); a message with `fatal` (the example could not be parsed) skips the audit with `<tool> could not parse the example: <its message>`.
   - oxlint: `diagnostics[]`'s `code` and `severity`, `error` and `warning` both errors: Forge's run of oxlint fails on its warnings (`typescript/oxlint/lint`, `--deny-warnings`), so a rule at `warn` is enforced; a diagnostic with no code (the example could not be parsed) skips the audit with `<tool> could not parse the example: <its message>`. Type-aware rules run (`--type-aware`): without oxlint-tsgolint the audit is skipped.
   - ty: the GitLab report's `check_name` and `severity` (`major`, `critical`, `blocker` errors; any other a warning).
   - tsc: the pattern `\berror (?P<code>TS[0-9]+)\b` in its output, each an error.
   Output that cannot be read → **skipped**: `could not read <tool>'s output: <its first line>`.

### 11.3 Verdicts

- Every `match` example gets the expected diagnostic as an error, and no `no_match` example gets it → **satisfied**. A stricter config satisfies the rule.
- A `match` example without it → **unsatisfied**: `<expects> not reported for: <example>`.
- A `match` example that gets it only as a warning → **unsatisfied**: `<expects> is only a warning in your <tool> config, and Forge's checks do not block on warnings (e.g. <example>)`. A warning never enforces a rule, unless Forge's run of the tool fails on warnings: its adapter's `severity` then makes the warning an error (oxlint's).
- A `no_match` example that gets it → **unsatisfied**: `<expects> reported for a no_match example: <example>`.

Examples longer than 60 characters are cut to 57 and `...` in these texts.

### 11.4 What the person reads

Each audit prints as:

```
forge: <rule-id> <tool> <expects>[ (in <dir>)]: satisfied | unsatisfied | skipped | unavailable[ (<detail>)]
…
forge: add to the <tool> config[ (in <dir>)]:     # once per tool and directory, after the audits
  <the unsatisfied audits' snippets, merged>
```

The snippets of one tool and directory are merged into one block: TOML snippets (`[table] key = value`, or a `[table]` line and its keys) grouped under each table once, the arrays of a key joined (`extend-select = ["S110", "S112", "TID251"]`); other snippets once each, as they are.

- `forge apply` prints the unsatisfied audits.
- `forge status` prints every audit under `Audit:`, and `--json` gives them as `audits` (`rule`, `tool`, `expects`, `status`, `dir`, `detail`, `snippet`).
- `forge explain <id>` prints the rule's audits.

A rule is enforced by its tool when every place's audit of that tool is satisfied. In `forge status`'s count, an unsatisfied audit gives its adapter's `audit.unsatisfied`: `ruff codes not selected`, `Biome rules not at error`, `ty rules not at error`, `tsc options not set`, `ESLint rules not at error` or `oxlint rules not enabled`; a skipped one `<tool> not installed` or `<tool> audit skipped`; an unavailable one its detail. The summary line is `<n> active, <m> enforced, <k> not enforced (<count> <reason>, …)`, each rule counted under its first reason, the most frequent first.

### Tests

- §11.1 where a tool is configured: `crates/forge-detect/src/place.rs` (no dedicated test of `tool_places`: covered through the plans of `crates/forge-cli/tests/apply.rs` and `crates/forge-cli/tests/e2e.rs`).
- §11.2 and §11.3: `crates/forge-check/src/probe.rs` (unit) `verdicts` (each built-in adapter's report), `crates/forge-check/tests/spec_audits.rs` (`ruff_satisfied_unsatisfied_and_noisy`, `the_installed_release_decides_first`, `a_tool_not_installed_is_skipped`, `a_warning_is_unsatisfied`, `ty_without_a_project_config_runs_at_the_rules_levels`, `ruff_without_a_project_config_selects_the_rules_codes`), `crates/forge-cli/tests/check.rs::ty_runs_at_the_active_rules_levels_unless_the_project_configures_it`, `crates/forge-cli/tests/check.rs::ruff_selects_the_active_rules_codes_unless_the_project_configures_it`, `crates/forge-ecosystems/tests/engine_servers.rs::python_engine` (the inline levels, against the real ty; skipped without uv), `crates/forge-check/src/probe.rs` (unit: example paths, verdicts).
- §11.4: `crates/forge-check/tests/spec_audits.rs::enforcement_summary_counts_reasons`, `::unsatisfied_audits_suggest_one_block`, `crates/forge-cli/tests/e2e.rs::status_reports_tools_and_pin_differences`.
- ESLint, oxlint, tsc and ty audits against the real tools: no test in `crates/` (they need the tools installed).
