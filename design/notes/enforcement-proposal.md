# Proposal: who a rule is enforced for, and how its tool is set up

Status: implemented, all four stages (§10), and in the spec (§3.5, §4, §5.5, §8.2, §11, §16,
§17.6). Sections of the spec it changes are named in brackets.

Found while implementing stage 2: a ruff `select` in the project's config replaces the codes of
the file it extends (checked on ruff 0.17.1), so apply names that key (the adapter's `replaces`);
Biome takes any `biome.json` below the root for a nested root config, so Forge's file is
`.forge/tools/biome.settings.json`; oxlint prints only the rules of its enabled plugins, so the
snippets' `plugins` lists are joined. Stage 4 is pack data: an offer per project tool
(`install-ruff`, `install-biome`, `install-typescript`) with the existing `lacks` and `add`;
ty stays Forge's pinned tool (its adapter's runner), on the agent's PATH.

## 1. The problem it solves

- Forge enforces a tool's codes (ruff, ty, Biome, oxlint, ESLint, tsc) by settings the project's
  files may not hold: ruff's `--config` overrides and ty's `--error` levels are added at run time
  (`own_config`, §11), and for Biome, oxlint, ESLint and tsc nothing is written at all (the audit
  only reports "not enforced"). So the agent's own run of a tool and Forge's run disagree (the
  session-window-debug run: ty's `missing-override-decorator` reported by Forge, invisible to
  `ty check`), and most tool rules depend on a config nobody wrote.
- Every active rule applies to everyone who works on the repository: nobody is asked, and there
  is no way to be stricter for oneself than for the team.

## 2. The model

A rule is a named convention (`python/django/ruff`, `python/banned-api`, `docker/no-latest-tag`).
For each active rule there is one decision:

| Decision | Who it binds | Recorded in | Enforced by |
|---|---|---|---|
| **project** | everyone on the repository | `forge.yaml` (committed) | everyone's agent hooks, the pre-commit hook, CI |
| **local** | me, on this repository | `.forge/local/forge.yaml` (never committed) | my agent's hooks and my pre-commit hook; never CI |
| **off** | everyone | `forge.yaml` (committed), with a reason | nothing |

**off** turns the convention off, not the tool:

- the rule's settings leave Forge's generated config (§5.1) and the audit no longer requires them;
- the tool keeps running: it is run by a check rule (`python/lint` runs ruff, `python/typecheck`
  ty), with every other setting that is on, the other rules' and the project's own;
- Forge never switches anything off in the tool: a code the project's own config selects is still
  reported; Forge no longer requires it. The tool stops only when the rule that runs it is
  **off** (`python/lint`), a convention of its own.

Rigidity:

- The local layer only adds: it can enforce a rule the project set **off** or has not decided,
  never turn off a **project** rule. Relaxing a project rule is a project decision (**off**, with
  a reason, visible in `forge status` for everyone).
- A project config that switches off a code a **project** rule requires is a conflict: `forge
  check` fails on it as on drift, `forge apply` reports it (§2.6). There is no silent "not enforced".

## 3. The question (`forge apply`) [§3, §3.5]

`forge apply` shows what the active packs want to enforce and asks, a pack first, then its rules
when the person wants to choose one by one:

```
python/django (3 rules)
  python/django/ruff         ruff: no null=True on string fields, no locals() as template context, …
  python/django/no-raw-sql   …
Enforce them? [p]roject / [l]ocal (just me) / [o]ff / [c]hoose per rule
```

- Asked once per rule: a rule with a decision is not asked again. A rule that becomes active later
  (a new dependency activates a pack) is asked on the next apply; `forge status` lists the rules
  with no decision.
- `forge.yaml` records the project decisions by pack or by rule, a rule's entry over its pack's:

  ```yaml
  enforce:
    python: project
    python/django: project
    python/django/no-raw-sql: {off: "we review raw SQL in code review"}
  ```

  This replaces `disable` (no backward compatibility, §no-backward-compat).
- `.forge/local/forge.yaml` holds the local ones, in the same shape, with `local` as the only value.
- Without a terminal (`--yes`, CI, a fresh clone): see open question 1.

## 4. The tool of a tool rule [§16, §17]

A rule enforced by a tool (its `tool:` targets) needs the tool, at a version its adapter supports.
Where the tool comes from follows the decision:

- **project**: the tool is a dependency of the project, so everyone has it at the same version.
  `forge apply` adds it as a development dependency where it is not one (`uv add --dev
  "ruff>=…"`, `npm install -D @biomejs/biome@…`, through the package manager the place uses,
  as the setup offers already do), within the range the adapter supports. A declared version
  outside that range is reported, not changed. The agent then runs it the project's way
  (`uv run ty`, `npx biome`), with no Forge involvement.
- **local**: the tool only has to be on my machine: the project's installed one when its version
  is supported, else one on the machine's PATH, else Forge installs its pinned release in its
  cache (§17, as today). Forge links it into the PATH directory it gives the agent (§8.2; today
  only uv's), so my agent can run what Forge runs for me.

## 5. The tool's config [§4, §11, §16]

### 5.1 Project rules

- Forge writes the settings the project rules need, per tool, into a file it owns:
  `.forge/tools/<tool>.<ext>` (`ruff.toml`, `ty.toml`, `biome.json`, `oxlintrc.json`,
  `tsconfig.json`, `eslint.config.mjs`). It is generated from the active project rules on every
  apply, committed, recorded in the lock with its hash, never hand-edited (drift, §12).
- The project's own config includes it with the tool's own mechanism, one line Forge adds once:
  ruff `extend = ".forge/tools/ruff.toml"`, Biome and oxlint `"extends": [...]`, tsconfig
  `"extends"`, ESLint one import and one spread at the end of the exported array (the shapes
  `export default [...]`, `defineConfig([...])`, `tseslint.config(...)`,
  `module.exports = [...]`; another shape is reported with the line to add). Where the project
  has no config for the tool, Forge creates it with that line.
- How a tool includes another file is its adapter's data (`include: {key, format}`), not code
  per tool. A tool with no include mechanism names instead the keys Forge owns in the project's
  file (`owned: [...]`), which Forge writes and checks.
- The run-time settings go: `own_config` (ruff's `--config`, ty's `--error`, the servers' inline
  levels), the ruff config offer (`python/ruff-config`) and `fallback_ops`. One config per tool,
  so Forge's verdict and the tool's are the same.

### 5.2 Local rules

- `.forge/local/tools/<tool>.<ext>` extends the project's config (so it is always "the team's
  plus mine") and adds the settings of my local rules. Forge writes `.forge/local/.gitignore`
  (`*`), as it does for `.serena/`, so nothing there is committed and the project's `.gitignore`
  is not touched.
- Forge's runs on my machine pass that file (the adapter's `config_arg`: ruff `--config`, Biome
  `--config-path`, ESLint `-c`, tsc `-p`, ty `--config-file`).
- My agent is told at session start how to run the tool as Forge does (`ruff check --config
  .forge/local/tools/ruff.toml`); where the tool reads its config path from the environment
  (Biome's `BIOME_CONFIG_PATH`), Forge sets it in the session (`CLAUDE_ENV_FILE`), and the plain
  command agrees with Forge.
- In a monorepo the files follow the package: `.forge/local/tools/<package path>/<tool>.<ext>`.

## 6. The audit [§11]

The audit asks the tool what it runs with instead of running it on examples:

- the effective config, from the adapter's `effective` operation (ruff `check --show-settings`,
  tsc `--showConfig`, ESLint `--print-config <file>`, the others' equivalents): every code a
  rule requires is on, at error;
- the code exists in the installed release, from the adapter's `codes` operation (ruff `rule
  --all`, oxlint `--rules`; the adapters' `codes` history, §16, where the tool cannot list them).

A rule's examples run only where the rule has some: they test Forge's own content (the
`banned-api` lists and their messages), not the tool.

## 7. What it removes

- `own_config` and its run-time overrides, the ruff config offer, `fallback_ops`.
- `disable` in `forge.yaml` (replaced by `enforce: {<id>: {off: <reason>}}`).
- The "not enforced: <tool> rules not at error" advisory (now a conflict, or a decision).
- The special case that only uv is on the agent's PATH.

## 8. Checked against the tools (2026-12-05)

| Tool (release) | Include another file | Local layer | Agent's plain command | Effective config |
|---|---|---|---|---|
| ruff 0.17.1 | `extend`, from `ruff.toml` or `pyproject.toml` `[tool.ruff]`; a chain of two works (local → project → `.forge/tools`) | `--config <local file>` | no environment variable: the agent is told `ruff check --config .forge/local/tools/ruff.toml` | `check --show-settings` (`linter.rules.enabled`) |
| ty 0.0.86 | **none** (only `environment`, `src`, `rules`, `terminal`, `analysis`, `overrides`) | `--config-file` and `TY_CONFIG_FILE` **replace** the project's config, they do not add to it | `TY_CONFIG_FILE` in the session: plain `ty check` agrees | none: Forge reads the config it resolves |
| Biome 2.6.10 | `"extends": [...]`; the chain works | `--config-path <dir>` | `BIOME_CONFIG_PATH` in the session: plain `biome lint` agrees | none (`rage` only summarises): Forge resolves the `extends` chain itself |
| oxlint 1.96.0 | `"extends": [...]`; the chain works | `-c <file>` | no environment variable: the agent is told `oxlint -c .forge/local/tools/oxlintrc.json` | `--print-config` |
| ESLint, tsc | flat config import and spread; tsconfig `"extends"` (documented, not re-tested) | `-c`; `-p` | told the command | `--print-config <file>`; `--showConfig` |

Consequences for §5:

- ty has no include: for project rules Forge owns keys in the project's ty config (`owned`:
  the `rules` entries it writes into `ty.toml` or `[tool.ty.rules]`), checked like the lock's
  files. The local file is a full config: the project's resolved ty config plus the local rules,
  regenerated on every apply and whenever the project's changes (its hash is recorded).
- Where a tool cannot print its effective config (ty, Biome), the audit resolves the chain itself
  from the files (the adapter says how: `extends` keys, TOML tables), which it can because every
  link of the chain but the project's own file is Forge's.
- Every tool's local file is passed by a flag on Forge's runs; an environment variable is set in
  the agent's session where the tool reads one (ty, Biome), else the session context gives the
  agent the command.

## 9. Decided defaults (2026-12-05)

1. Without a terminal (`--yes`, CI, a fresh clone), a rule with no decision is **project**: what
   the packs propose, as today. `forge status` lists it as undecided until someone answers.
2. A teammate's apply asks nothing the project decided; it reports what the project enforces, as
   apply's report does today, and asks only the rules nobody decided.
3. Every rule takes a decision, whatever enforces it: recording one does not depend on the
   targets. Only a tool rule has a tool and a config to set up (§4, §5).

## 10. Stages

1. Decisions: `enforce` in `forge.yaml` and `.forge/local/forge.yaml`, the question in `apply`,
   `status`, the hooks and `check` reading local rules on this machine only.
2. Project tool config: `.forge/tools/`, the include line or the owned keys, removal of
   `own_config`, the ruff config offer and `fallback_ops`; the audit on the effective config.
3. Local tool config: `.forge/local/tools/`, the flag on Forge's runs, the session's variables or
   command, every tool Forge runs for me on the agent's PATH.
4. Project tool install: the tool as a development dependency, within the adapter's range.
