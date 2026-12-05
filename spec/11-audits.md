## 11. Audits of tool targets

A `tool` target (§6.2) says that a rule is enforced by the project's own tool and config: a tool whose adapter audits (§16.2 `audit`; the built-in packs': Biome, ruff, ty, tsc, ESLint, oxlint) reporting a diagnostic as an error. The settings a target asks for (its `snippet`) reach the tool through the project's own config: Forge writes them, for the rules the project enforces, in a file of its own that the project's config includes (§11.1), so the agent's plain run of the tool and Forge's give the same verdict. The project's config stays the authority: a setting of its own that turns a project rule's code off wins, and the audit reports it. Where the tool is configured, how the config it runs with is read, how an example reaches it, how its output reads and the reason an unsatisfied audit gives are its adapter's `audit`; the tables below are the built-in adapters'. Audits run in `forge apply`, `forge status` and `forge explain` (§3), at project level, never in hooks. Their results are machine state, for the person: they never reach the rules files or the agent.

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

**Forge's settings of the project's rules.** For each tool an active check runs (`forge_do <tool>`: ruff by `python/lint`, ty by `python/typecheck`, Biome, oxlint, ESLint, tsc) whose adapter has a `forge_config` (§16), `forge apply` writes `.forge/tools/<file>`: the adapter's `base`, then the snippets of the active `tool:` targets of the rules the project enforces (§5.5: not the rules left to each person, not those off), merged (tables and objects deeply, arrays joined, each item once). It is owned (§4), recorded in the lock with its hash, and regenerated on every apply. The project's config of the tool, in each place the tool applies (below), includes it with the tool's own mechanism, the adapter's `include`: ruff's `extend = ".forge/tools/ruff.toml"` (at the top of `ruff.toml`, or in `[tool.ruff]`), Biome's and oxlint's `"extends": ["./.forge/tools/…"]`, tsconfig's `"extends"` (a single base made a list, Forge's last), an ESLint flat config's `import forge from "./.forge/tools/eslint.config.mjs"` and `...forge` spread last in the exported array (`export default [...]`, `defineConfig([...])`, `tseslint.config(...)`, `module.exports = [...]`). Apply adds that key once, printing `forge: <file>: includes Forge's settings (<Forge's file>)`; where the tool is used and configured nowhere, it creates the adapter's `create` with only that key (`forge: <file>: created, with Forge's settings for <tool> (…)`). A config Forge does not rewrite (a JSON file with comments, an ESLint config of another shape, a TOML `extend` naming another file) is reported with the change to make. ty includes no other file (its config takes `environment`, `src`, `rules`, `terminal`, `analysis`, `overrides`): its adapter's `owned` names the table Forge writes instead, each expected rule at `"error"` in `ty.toml`'s `[rules]` or `pyproject.toml`'s `[tool.ty.rules]` (`ty.toml` created where neither is). Biome's file is `biome.settings.json`: Biome takes any `biome.json` below the root for a nested root config.

A key of the project's config that replaces what the included file sets is the project's decision, and apply names it (the adapter's `replaces`): ruff's `lint.select` replaces the codes of the file it extends, so `forge: pyproject.toml: tool.ruff.lint.select replaces the settings of .forge/tools/ruff.toml, which it includes, so the project's rules are not enforced: make it tool.ruff.lint.extend-select (it then adds to them)`. `forge status` lists these, and the changes apply would make, with its drift. Forge's runs pass no settings of their own: the tool reads its config as the agent's run does. ruff's `base` is `select = ["E4", "E7", "E9", "F"]` (the rules ruff selected by default before 0.17.0, named so that a release's own defaults do not change what is checked). Where the project does not install ruff, Forge runs its pinned release (the adapter's `fallback`, §17) with the project's config. Test: `crates/forge-cli/tests/spec_cli.rs::the_project_rules_settings_reach_each_tool_through_its_config`.

**This person's own rules.** The rules a person enforces just for themselves (§5.5) have their settings in their own file of each tool's, `.forge/local/tools/[<package>/]<file>`, written by `forge apply` (`forge: <file>: your own rules' settings (never committed)`) and removed when no rule of theirs needs it; `.forge/local/` is never committed (§4). It includes the project's config of the tool (ruff's `extend = "../../../ruff.toml"`, Biome's and oxlint's `extends`, an ESLint config's import and spread), so it is always the project's settings and theirs; ty's, whose config replaces the project's rather than adding to it, is a copy of the project's ty config with their levels, written again on every apply. Forge's runs of the tool, its checks and its audits, pass it (the adapter's `local_arg`), from the file of the nearest directory; the agent's session reads it as §8.2 says. A tool without a local layer (tsc) leaves a person's own rule of it to the project's config. The types engine's servers read the project's config only. Test: `crates/forge-cli/tests/spec_cli.rs::a_persons_own_rules_have_a_tool_config_of_their_own`.

In a monorepo, a tool's audits run in each workspace package that configures it or depends on it, and at the root when the root configures it (or only depends on it while no package has its config file). A target switched off by an active pack (`tool_off`, §5) is not audited: `forge status` reports `not enforced here: <tool> <expects> switched off by <pack> (<reason>)`.

### 11.2 Running an audit

For each audited target, where its tool is configured:

1. **Find the tool.** The project's own install (`node_modules/.bin`, `.venv/bin`, the project's Python environment); a pinned one (ty) is Forge's (§17). Not found → **skipped**: `<tool> is configured but not installed (node_modules/.bin, .venv/bin)` (the ecosystems' environments' executables, §5.3; `or the project's Python environment` for a tool of that `environment`, its `label`); for a pinned one, the reason and `(Forge runs its pinned <tool>)`.
2. **Ask its adapter** (§16) for the installed version's audit operation (`audit.op`): ruff `lint-json-stdin`, Biome, ESLint and oxlint `lint-json` (oxlint's from 1.63.0, which named the codes as they are now), tsc `typecheck`, ty `typecheck-gitlab`. A release no range covers → **unavailable**: `no Forge adapter covers <tool> <version> (Forge drives <tool> <first> and later)`. A range that cannot do it → **unavailable**: `<tool> <version> cannot <op> (it needs <tool> <version> or later)`.
3. **Read the config it runs with** (the adapter's `audit.effective`): printed by an operation (ruff `check --show-settings <file>`, the codes after `linter.rules.enabled = [`; oxlint `--print-config`; ESLint `--print-config <file>`, the file an empty one of the rule's scope Forge writes and removes), or, for a tool that prints none (ty, Biome), read from the project's config and the files it includes (`extends`, relative paths), theirs under its own. A code's level is at the JSON pointers its form maps to (Biome's `lint/<group>/<name>` at `/linter/rules/<group>/<name>`, then the group's own level; oxlint's `eslint(<name>)` at `/rules/<name>`, `<plugin>(<name>)` at `/rules/<plugin>/<name>`), a list's first item or an object's `level` read as the level, on when it is one of `on` (the levels Forge's runs block on: oxlint's and ESLint's warnings too). Not on → **unsatisfied**: `not on at a level that blocks in the config <tool> runs with here: the project's config switches it off, or does not include Forge's settings (forge apply says what to change)`. A rule with no `match` example is then **satisfied**; tsc, whose codes are not settings, has no `effective` and audits by examples only.
4. **Check the code exists in that release.** For a tool with a code history in its adapter (ruff, Biome, oxlint), a code newer than the installed release → **unavailable**: `<code> needs <tool> ≥ <since>; this project has <version>`. An unavailable audit never prints a snippet.
5. **Run each example**, handed over as `audit.example` says (`stdin`, `file`, `files`, or a `config` Forge writes naming it, §16.2): the examples test Forge's own content (a banned API's message, a code's reach), with the project's config. A rule with no `match` example and no `effective` is **skipped**. Each example is written inside the rule's scope, next to the project's config, under a name no other audit uses, and removed afterwards (an example given as a one-file fixture keeps that path's directory and file type). A fixture of several files (modules that import each other) is written, its paths kept, under a directory of that name, and Biome, ESLint or oxlint runs on all of them; ruff and tsc, which take one file, skip the audit. ruff reads it from stdin with `--stdin-filename`; tsc runs with a temporary tsconfig that extends the project's and lists only the example.
6. **Read the result** as the adapter's `audit.report` says, with the readers of a check's findings (§16.5): its diagnostics, each a `code`, an error, or a warning when `severity` makes it advice (a level `severity` names neither way is not reported). `format: json` reads the tool's JSON output (`json.items`, `json.fields`); the default reads its lines (stdout then stderr) with `read`'s patterns, every match a diagnostic. `skips`: a diagnostic whose `on` text matches says the example could not be judged; the audit is skipped with `says`. The built-in adapters':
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

Audits print one line per rule, tool, directory and outcome, the codes they concern joined:

```
forge: <rule-id> <tool> <expects>[, <expects>…][ (in <dir>)]: satisfied | unsatisfied | skipped | unavailable[ (<detail>)]
```

There is no config to add: the settings are in Forge's file (§11.1), and what fails is the project's config, which apply names.

- `forge apply` prints the unsatisfied audits.
- `forge status` prints every audit under `Audit:`, and `--json` gives them as `audits` (`rule`, `tool`, `expects`, `status`, `dir`, `detail`, `snippet`: the target's settings, for an example that fails).
- `forge explain <id>` prints the rule's audits.

A rule is enforced by its tool when every place's audit of that tool is satisfied. In `forge status`'s count, an unsatisfied audit gives its adapter's `audit.unsatisfied`: `ruff codes not selected`, `Biome rules not at error`, `ty rules not at error`, `tsc options not set`, `ESLint rules not at error` or `oxlint rules not enabled`; a skipped one `<tool> not installed` or `<tool> audit skipped`; an unavailable one its detail. The summary line is `<n> active, <m> enforced, <k> not enforced (<count> <reason>, …)`, each rule counted under its first reason, the most frequent first.

### Tests

- §11.1 where a tool is configured: `crates/forge-detect/src/place.rs` (no dedicated test of `tool_places`: covered through the plans of `crates/forge-cli/tests/apply.rs` and `crates/forge-cli/tests/e2e.rs`).
- §11.2 and §11.3: `crates/forge-check/src/probe.rs` (unit) `verdicts` (each built-in adapter's report), `crates/forge-check/tests/spec_audits.rs` (`ruff_satisfied_unsatisfied_and_noisy`, `the_installed_release_decides_first`, `a_tool_not_installed_is_skipped`, `a_warning_is_unsatisfied`, `the_effective_config_decides_a_rule_without_examples`), `crates/forge-check/tests/pack_examples.rs::tool_snippets_reach_forges_files`, `crates/forge-check/src/tool_settings.rs` (unit: the merges), `crates/forge-cli/src/project/tool_configs.rs` (unit: the include edits), `crates/forge-check/src/probe.rs` (unit: example paths, verdicts).
- §11.4: `crates/forge-check/tests/spec_audits.rs::enforcement_summary_counts_reasons`, `::audits_print_one_line_per_rule`, `crates/forge-cli/tests/e2e.rs::status_reports_tools_and_pin_differences`.
- ESLint, oxlint, tsc and ty audits against the real tools: no test in `crates/` (they need the tools installed).
