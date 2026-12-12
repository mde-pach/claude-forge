# In-flow surfaces and CLI/TUI craft: research notes for Forge person-facing UI

Scope: surfaces that live inside the developer's existing flow (Claude Code itself, the editor, the PR, the terminal), not a separate web dashboard. Each section gives what the inspiration does, what carries over to Forge, and a challenge. Facts about Claude Code were checked against the docs on 2026-12-12. Statements marked "(from memory)" were not re-checked against a page.

Forge concepts used below: **rules** (enforced, locked, not enforced), **policies**, **packs**, **notes** (missing tool, not enforced, machine problems; for the person only, never the agent), **hooks** (PreToolUse deny/ask, edit checks, Stop block), **pre-commit**, **CI** (`forge check --since origin/main`), **reports** (`forge status / explain / diff / check`, text and JSON), **served tools** (language servers, MCP servers).

---

## 0. The constraint that matters most: which channel reaches whom

Every in-flow idea depends on one question: does this text reach the model, the person, or both? The docs answer it per channel:

| Channel | Person sees | Agent sees | Source |
|---|---|---|---|
| Statusline script stdout | yes | **no**: "runs locally and does not consume API tokens" | [statusline](https://code.claude.com/docs/en/statusline) |
| Mod `$.ui.place` transcript row | yes (terminal) | **no**: "Claude doesn't see it" | [mods interface](https://code.claude.com/docs/en/plugins/mods/interface.md) |
| Mod pane / band above prompt / toast | yes | no (drawn UI, not context) | [mods reference](https://code.claude.com/docs/en/plugins/mods/reference.md) |
| Hook `MessageDisplay.displayContent` | yes | no: "Display-only: the transcript and what Claude sees keep the original" | [hooks](https://code.claude.com/docs/en/hooks) |
| PreToolUse `permissionDecisionReason` with `ask` | yes (permission prompt) | no, **except in `-p`**: then "Claude reads the reason in the tool result" | hooks |
| PreToolUse `permissionDecisionReason` with `deny` | — | yes | hooks |
| Stop `decision: block` `reason` | — | yes ("Tells Claude why it should continue") | hooks |
| `additionalContext` | no (not a chat message) | yes (system reminder) | hooks |
| `systemMessage` | **depends on the event**: a terminal notice on CwdChanged/FileChanged; dropped on many events; **for async hooks it goes to Claude and is not shown to you**; on DirectoryAdded Claude reads it | sometimes | hooks |
| SessionStart plain stdout | — | yes | hooks |
| Hook exit 0 stderr | debug log only | no | hooks |
| Plugin **monitor** stdout | task panel | **yes**: "What it prints reaches Claude as notifications" | [plugin components](https://code.claude.com/docs/en/plugins/components.md) |
| LSP server diagnostics (Claude Code `lspServers`) | — | **yes** by default (`diagnostics: true` pushes them into context after edits) | [manifest reference](https://code.claude.com/docs/en/plugins/manifest-reference.md) |
| MCP elicitation dialog | yes (form, or url) | the server decides what it returns | [mcp](https://code.claude.com/docs/en/mcp) |
| MCP Apps (`ui://`) | **not rendered by Claude Code**; rendered by Claude web/Desktop chat, VS Code Copilot, Goose... | the app can push context updates | [MCP Apps](https://modelcontextprotocol.io/docs/extensions/apps) |

Consequences for Forge:
- Notes can go safely to the **statusline**, **mod rows, panes, bands and toasts**, **MessageDisplay**, and anything outside Claude Code (editor, terminal, PR).
- Notes must **never** go to: `systemMessage` (routing changes per event and for async hooks), monitors, Claude Code-registered LSP diagnostics, `additionalContext`, Stop reasons, or deny reasons.
- `ask` reasons are person-only in interactive mode but turn into agent text under `-p`. A Forge note put in an `ask` reason leaks in headless runs.
- The statusline is **hidden during permission prompts** ("temporarily hides during certain UI interactions, including the help menu and permission prompts"). So the statusline cannot explain a Forge `ask` while the prompt is showing; the reason text has to do that.

---

## 1. Claude Code surfaces

### 1.1 Statusline
URL: https://code.claude.com/docs/en/statusline

- Any shell command; gets session JSON on stdin (model, `workspace.current_dir/project_dir`, `workspace.git_worktree`, `workspace.repo`, `cost.*` including `total_lines_added/removed`, `context_window.*`, `rate_limits.*`, `prompt_cache.*`, `session_id`, `transcript_path`, `worktree.*`, `effort.level`, `output_style.name`, `vim.mode`).
- Multiple lines (one per printed line), ANSI colors, **OSC 8 clickable links**, `COLUMNS`/`LINES` in env, `padding`.
- Updates: session start, each new assistant message, `/compact`, permission mode change, vim toggle, rate-limit/cache expiry, optional `refreshInterval` (≥1 s). **300 ms debounce; an in-flight run is cancelled** when a new trigger arrives.
- Docs recommend caching expensive work per `session_id` in a temp file.
- Renders in its own row above the footer badges; hidden during permission prompts and help.

Transfer to Forge:
- `forge statusline` subcommand, reading the stdin JSON. One line: `forge ● 14 rules · 3 locked · 1 note` with color by state, OSC 8 link on "1 note" to a `forge explain` page or a local file.
- Show the **last Forge intervention** in this session ("denied `pip install` 2m ago", "Stop blocked: 2 rules"). That needs a per-session state file written by hooks (keyed by `session_id`, which hooks also receive). The statusline then only reads a file and never runs checks.
- A second line can show served-tool health: `ty ✓ ruff-server ✓ mcp:forge ✓`.

Challenge:
- It must be fast and must not compute. It gets cancelled on each new trigger, so a slow `forge status` would never finish. It has to be a cheap cache read.
- Only one statusline per user. Most people already have one (ccstatusline, ccusage). Forge should be a **segment**: a command widget that prints a short string. It should not try to own the whole line.
- Not visible while the permission prompt Forge triggered is open.
- Not available in `-p`, CI, or the web/mobile app.

### 1.2 Community statuslines: ccstatusline, ccusage
URLs: https://github.com/sirmalloc/ccstatusline, https://github.com/ryoppippi/ccusage

- ccstatusline: widget model (git, tokens, usage blocks, cache, context bar, session cost, **Custom Command widget** with output caching up to 60 s and a timeout), powerline mode, multi-line, flex separators, hide conditions, a React/Ink TUI configurator with live preview, and a persistent git cache keyed on `.git/HEAD`/`.git/index` mtimes.
- ccusage: `daily/weekly/monthly/session/blocks` reports, **tables that switch to compact layout under 100 columns**, `--json`, `--compact`, `--breakdown`, and its own `statusline` command.

Transfer: Forge ships a tiny `forge statusline --segment` that ccstatusline's custom-command widget can call. It also ships one full default line for people without a statusline. Use the mtime-keyed cache idea, keyed on Forge's lock/config files.

Challenge: the widget ecosystem caps a custom command at a short time. Forge output must fit roughly 20 to 30 columns.

### 1.3 Mods (plugin code that draws inside Claude Code)
URLs: https://code.claude.com/docs/en/plugins/mods/overview.md, .../mods/interface.md, .../mods/reference.md

This is the strongest in-flow surface found. Mods are JS/TS handlers in a plugin. They run inside Claude Code in the terminal, Desktop and VS Code, and they can draw:
- **Pane**: docked as a sidebar beside the transcript in a wide fullscreen terminal (≥144 cols unrequested), or inline above the prompt. It has tabs, buttons, `Input`, `Select` and `Code` (with diff format).
- **Band above the prompt**: one row per mod, collapsible by the user (Ctrl+X Ctrl+A). "Don't make the band the only place your mod shows something the user has to answer."
- **`$.ui.place` transcript rows**: a line after the latest message that "Claude doesn't see". Max 500 per mod per conversation. Gone on rewind and compaction (non-fullscreen).
- **`$.ui.toast`**: 4 s default.
- **Redraws of built-in sites**: `ToolUse`, `ToolResult`, `Spinner`, `AskUserQuestion` (elements above the question dialog: max 12 rows in the terminal), `PromptHint`, `SessionMode`.
- **Commands with no Claude turn** ("a `/command` that runs your function at once, with no Claude turn, even while Claude is working").
- `$.process.run` (30 s default, 4 MiB output), `$.store` (persistent JSON, 4 MiB), reactive `$.state`.
- `tool.call` hooks can hold a call and ask the user. The sample `blast-radius` mod holds `rm -rf` and shows what would change, with proceed/cancel buttons. Built-in `/diff` is itself a mod.
- Trust: mods run unsandboxed with user permissions. Orgs can restrict them (`allowManagedModsOnly`, built-in guard `cc-plugin-sec-default`). `disableAllHooks` stops them. They draw nothing under `claude -p`/SDK.

Transfer to Forge (in a "forge" plugin that also carries Forge's hooks, MCP and skills):
- **`/forge` pane**: tabs *Rules* (enforced / locked / not enforced), *Notes*, *Tools* (served tools, health), *Session* (what Forge denied, asked or blocked this session). Opening it is a no-turn command, so it costs zero tokens and leaves the agent's context untouched.
- **Notes as transcript rows**: when a hook writes a note (e.g. "ruff not installed: rule `python/ruff/lint` not enforced"), the mod places a dim row right where it happened. This is the in-context, person-only channel that hooks lack.
- **Redraw Forge's own ToolUse rows**: when Forge denied a Bash call, show `forge ✗ denied by python/uv/pip-install` with an `[explain]` button that opens the pane on that rule.
- **Ask with evidence**: for a Forge `ask`, draw elements above the permission dialog (≤12 rows): the rule, its source pack, the command's matched span.
- **Band**: one collapsible line when Stop is blocked: `Stop blocked · 2 rules broken · [show]`.

Challenge:
- **Forge-is-the-engine tension**: a mod is JS. It must be a thin, generic renderer of `forge status --json` / a session event file. It holds no domain logic and stays the same for every pack. If it needs pack knowledge, the JSON schema is missing a field.
- Hooks are separate processes, while the mod lives in Claude Code. They need a channel: the mod watches a per-session file Forge writes (via `$.process.run` or `$.fs.read` on a timer), or it listens to `tool.call`/`tool.result` events and parses Forge's hook output.
- Fullscreen-only sites (BesidePrompt, Underlay) and terminal-only `place` mean behavior differs across apps. The fallback must be the plain statusline and CLI.
- Orgs may block user mods. The mod must be optional; Forge must work without it.
- Mods are new and fast-moving (version gates everywhere: v2.1.287+, sites at v2.1.323/331). Pin a minimum `engines`.

### 1.4 Plugins, slash commands, skills, output styles, themes
URLs: https://code.claude.com/docs/en/plugins-reference (manifest), https://code.claude.com/docs/en/output-styles

- A plugin can ship skills/commands, agents, hooks, MCP servers, **LSP servers**, output styles, themes, monitors, workflows, `bin/` executables (on Claude's Bash PATH), and `userConfig` (prompted at enable, shown in `/config`).
- Output styles change the system prompt for every response. That makes them **agent-facing**: they are instructions, not a person-only display. `force-for-plugin` overrides the user's style. Avoid it.
- Slash commands/skills: a `/forge:status` command is a *prompt*. Running it makes Claude read Forge output, which **costs a turn and puts the report in the agent's context**.

Transfer:
- Skills fit agent-facing explanations ("how to satisfy rule X"). The person-facing `/forge` should be a **mod command** (no turn), not a skill.
- `userConfig` can hold person preferences (statusline verbosity, whether to place note rows).

Challenge: an `/forge:status` skill would leak notes to the agent. That breaks the core rule. If a Forge skill exists, it must call a `forge ... --for-agent` view that excludes notes.

### 1.5 Hook display fields
- `statusMessage`: a custom spinner text while the hook runs ("forge: checking 3 rules…"). Person-only and cheap.
- `terminalSequence`: OSC 0/1/2/9/99/777 and BEL, allowlisted. A hook can set the **window title** or raise a **desktop notification**, e.g. when Stop is blocked while the person is away. Person-only.
- `MessageDisplay.displayContent`: rewrites what the person sees of a message without changing the agent's copy.

Transfer: `statusMessage` on every Forge hook so the person knows Forge is acting. Use an OSC 9/777 notification for "Stop blocked" when a session waits on the person.

Challenge: `terminalSequence` support depends on the terminal (iTerm2, Kitty, WezTerm, Ghostty). The notification must stay short and not repeat (see VS Code notification guidance below).

### 1.6 MCP Apps and mcp-ui
URLs: https://modelcontextprotocol.io/docs/extensions/apps, https://modelcontextprotocol.io/extensions/client-matrix, https://github.com/MCP-UI-Org/mcp-ui, https://mcpui.dev/

- A tool declares `_meta.ui.resourceUri` → a `ui://` HTML resource. The host renders it in a sandboxed iframe. The app can call tools, send messages and **update model context** over postMessage JSON-RPC. Supported hosts include Claude (web), Claude Desktop, VS Code Copilot, M365 Copilot, Goose, Postman and MCPJam.
- **Claude Code does not render them.** Its MCP doc says UI resources are "pages for a host application to render rather than content for Claude to read". They are hidden from `@` and resource lists.
- `_meta.ui.visibility` can make a tool app-only, i.e. not offered to the model.

Transfer: limited. A Forge MCP server could offer an app-only `forge_status_view` tool for people who use Forge's MCP from Claude Desktop/claude.ai chat. It's a niche case.

Challenge: the app can push context to the model, so notes could leak through it. Claude Code is the main host and does not render apps. Low priority.

### 1.7 MCP elicitation
URL: https://code.claude.com/docs/en/mcp#respond-to-mcp-elicitation-requests

- A server can ask the person mid-task with a form, or with **url mode** (open a URL). Claude Code shows a dialog in the terminal, in VS Code (v2.1.346+) and partly in Desktop. The answer goes to the server.

Transfer: a Forge MCP tool that needs a person decision (e.g. "allow this setup step?") could elicit instead of asking through the agent. Url mode could open a local `forge ui` page.

Challenge: elicitation only happens inside an agent-initiated tool call, so it is not a general person surface. The Forge rule "a rule never asks the engine to decide" also applies: elicitation must not become a path for rules that depend on judgement.

### 1.8 Claude Code LSP servers in plugins
URL: https://code.claude.com/docs/en/plugins/manifest-reference.md#lspservers

- `lspServers` entries get diagnostics pushed into Claude's context after edits (`diagnostics: true` default).

Challenge for Forge: if Forge's own type service is registered here, its diagnostics reach the **agent**. That is correct for rule violations and wrong for notes. Notes must never be emitted as LSP diagnostics on a channel that Claude Code consumes. If Forge exposes an editor LSP (see 2.1), it needs one configuration for the person's editor and another for Claude Code, or `diagnostics: false` for Claude Code.

---

## 2. Editor surfaces

### 2.1 VS Code: Problems panel, CodeLens, inlay hints, status bar, tree views, walkthroughs, webviews
URLs: https://code.visualstudio.com/api/ux-guidelines/overview, .../status-bar, .../notifications, .../webviews, .../walkthroughs

- **Problems panel** via LSP `publishDiagnostics` (severity, code, `codeDescription.href` link, related info, tags `Unnecessary`/`Deprecated`). It gets **code actions** (quick fixes) for free. `ruff server` is the reference: a Rust linter that is its own LSP (https://docs.astral.sh/ruff/editors/).
- **Status bar**: "keep labels brief", "use icons sparingly", left = workspace, right = file. No custom colors. The error/warning background is a "last resort". Progress uses a spinning icon.
- **Notifications**: "respect the user's attention", one at a time, "Do not show again" on every one, no repeat.
- **Webviews**: only when the native API can't do it. Theme-aware. Not for wizards. Don't open on update. Expose actions as commands.
- **Tree views** (view containers in the activity bar), welcome views for empty states, and **walkthroughs** (multi-step onboarding checklists with completion events).
- **CodeLens/inlay hints** (from memory): a line of actionable text above a symbol, and inline hints.

Transfer:
- **`forge lsp`** (or the existing served type service gaining a Forge source): rule violations as diagnostics with `code = rule id`, `codeDescription.href` → rule docs, quick fixes where the rule has a fix. The editor gets this without any Forge-specific extension: every LSP-capable editor (VS Code, Neovim, Helix, Zed, JetBrains via LSP) shows it.
- **CodeLens on config files** (`pyproject.toml`, `forge` config): above `[tool.ruff]`: "Forge: 3 rules from python/ruff · 1 code left out (newer than ruff 0.4)". This matches the "a code newer than the project's tool is left out" behavior in recent commits.
- **Status bar item** (thin extension or LSP `$/progress` + window/showMessage): `$(shield) Forge 14 · 1 note`. Clicking opens a tree.
- **Tree view "Forge"**: Packs → Tools → Rules (enforced/locked/not enforced), plus a Notes node. This is a native API, so no webview is needed.
- **Walkthrough** for first run: "Install missing tools", "Lock rules", "Add pre-commit", "Add CI". Each step completes on a real fact (the file exists, `forge status` reports it).

Challenge:
- A real VS Code extension means TypeScript, a marketplace and a second release train. Plain LSP gets around 70% of the value for zero editor-specific code. Recommend LSP first.
- Same LSP process, two consumers: the person's editor (notes allowed as `Information`/`Hint` diagnostics on config files) and Claude Code (must not see notes). This needs a per-client mode. Per the Forge "no test hooks" rule, that is a real product flag (e.g. client name from `initialize.clientInfo`), not a test knob.
- Duplicate diagnostics: if ruff's LSP is also running, Forge must not repeat ruff's findings. Forge diagnostics should cover *Forge's* facts (config, rules, locks, tool versions), not the tools' own outputs.

### 2.2 JetBrains Qodana
URL: https://www.jetbrains.com/help/qodana/html-report.html

- HTML report: **sunburst** of problems by category and inspection; filters; list by problem or by file; **baseline** tab (demoted problems kept as known); Exclude → writes `qodana.yaml`; per-user Hide; "Report false positive"; an Inspections tab that toggles inspections for the next run and downloads config; license audit; **open the report in the IDE**. It cannot open via `file://`; it has to be served.

Transfer:
- **Baseline** maps to Forge's "since origin/main" diff mode. Show the split "new in this branch" vs "already there" everywhere (PR, statusline, pane).
- "Exclude → writes config" maps to a Forge flow where a person action produces a config diff that they review. The UI never changes behavior directly; it proposes a file change.
- The sunburst works for "rules by pack/tool/state". Hierarchical part-to-whole is the right shape for packs → tools → rules.

Challenge: Qodana's report needs a web server even to open locally. That's the exact cost Forge would take on. A single-file HTML (vitest `singleFile`) avoids it.

---

## 3. PR and CI surfaces

### 3.1 GitHub check runs and annotations
URL: https://docs.github.com/en/rest/checks/runs, https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-commands

- Workflow commands `::error file=,line=,endLine=,col=,title=::msg` / `::warning` / `::notice` → inline annotations on the PR diff. "GitHub Actions steps are also capped at 10 warnings and 10 errors" per step.
- Checks API: 50 annotations per request (append via updates); `annotation_level` notice/warning/failure; `output.summary`/`text` are Markdown up to 65,535 chars; **up to 3 `actions` buttons** (label ≤20 chars) → `check_run.requested_action` webhook; conclusions include `neutral`, `action_required`, `skipped`.
- `::group::` folds log sections.

Transfer:
- `forge check --format github` emits `::error` lines with `title=<rule id>`. Keep the per-step cap in mind: emit the most important 10 errors, then summarize the rest.
- Use a `neutral` conclusion when Forge only has notes (e.g. a tool missing in CI, rule not enforced). It's visible without failing the build.
- Notes become `::notice` annotations, not on code lines but on the config file (`file=pyproject.toml`).

Challenge: the 10/10 cap per step silently drops annotations. Forge must say "and 23 more, see summary". Check-run buttons need a GitHub App, not just an Action.

### 3.2 Job summaries (`$GITHUB_STEP_SUMMARY`)
URL: workflow commands page above; https://github.blog/news-insights/product-news/supercharging-github-actions-with-job-summaries/ (from memory)

- GFM Markdown appended to a file; **1 MiB per step**; max 20 step summaries shown per job; secrets auto-masked; frozen once the step completes.

Transfer: `forge check --summary-md >> $GITHUB_STEP_SUMMARY`. A table "Rules checked / broken / new since main", a `<details>` per broken rule with the command to run locally, and a **Notes** section ("2 rules not enforced in CI: ty missing").

Challenge: summaries are per run and get lost in the Actions tab. Most people read the PR conversation, not the summary, so the summary should be paired with a sticky comment.

### 3.3 Sticky PR comments: Codecov, sticky-pull-request-comment, Danger, Atlantis, Vercel
URLs: https://docs.codecov.com/docs/pull-request-comments, https://github.com/marocchino/sticky-pull-request-comment, https://danger.systems/js/, https://www.runatlantis.io/guide, https://runatlantis.io/docs/using-atlantis

- **Codecov**: configurable layout (`header, diff, flags, components, files, footer`), `condensed_*` variants, `behavior: default|once|new`, **`require_changes`** (`coverage_drop`, `uncovered_patch`, combinable with AND/OR) so it only posts when something matters, and "once posted, the comment is always updated".
- **sticky-pull-request-comment**: hidden `header` key identifies the comment; modes `recreate`, `hide_and_recreate` (minimize as OUTDATED), `append`, `only_update`, **`skip_unchanged`**.
- **Danger**: `message/warn/fail/markdown` build one results table, updated in place as rules are satisfied; `fail` blocks.
- **Atlantis**: the PR comment is a *control surface*. `atlantis plan/apply/unlock` typed as comments; plan output in collapsible details; a lock link at the bottom.
- **Vercel** (from memory): a bot comment with a table per project (status, preview URL, updated time) that updates in place.

Transfer: one **sticky Forge comment** per PR:
```
Forge · 2 rules broken (both new in this PR) · 1 note
| Rule | Where | Since |
| python/ruff/lint | src/app.py:12 | this PR |
...
<details>Notes (for people): ty not installed in CI → python/ty/types not enforced</details>
```
- Post only when there is something (Codecov's `require_changes` idea). After that, always update it. Hide it as RESOLVED when everything passes.
- Possibly an Atlantis-style command such as `/forge explain python/ruff/lint` in a comment. Defer that; it needs an App.

Challenge:
- In a PR comment, notes are visible to people **and to any AI reviewer bot reading the PR** (Claude GitHub App, Copilot review). "Notes never reach the agent" was written for the coding agent in a session. A PR comment is read by other agents too. Either accept this (state that the rule covers the session agent only) or put notes in a collapsed section marked as person-facing. Either way it is a policy decision to raise.
- Posting comments needs `pull-requests: write` and doesn't work for fork PRs without `pull_request_target`, which has security risks. Codecov solves this with an App, which Forge doesn't have. Job summary + annotations work without a token. The comment should be optional.

### 3.4 SARIF / code scanning (alternative paradigm)
URL: https://docs.github.com/en/code-security/code-scanning/integrating-with-code-scanning/sarif-support-for-code-scanning (from memory)

- Upload SARIF → alerts in the Security tab, PR annotations, dedup across runs, dismiss with a reason.

Transfer: `forge check --format sarif` gets persistent, dismissible findings and a baseline for free, and works in GitLab/Azure as well. Qodana uses SARIF too.

Challenge: code scanning is a security feature (requires Advanced Security on private repos). Rules about tool config are not security findings, so the wrong team would triage them.

---

## 4. Terminal UI craft

### 4.1 Cargo, rustc diagnostics, miette, uv
URLs: https://github.com/zkat/miette, https://docs.astral.sh/uv/ (output from memory), https://doc.rust-lang.org/cargo/

- **Cargo**: right-aligned bold green verbs (`   Compiling`, `    Finished`, `     Running`) form a scannable left column. There is a single progress bar line (`Building [=====>  ] 42/97`). `warning:`/`error:` headers are followed by `-->` file:line, a source snippet with `^^^` underline, then `= help:` / `= note:` lines. `--message-format=json` exists for machines.
- **miette**: the same diagnostic shape as a library: code, URL, labels on spans, help, related errors; a graphical or narrated (screen-reader) renderer.
- **uv**: terse, past-tense summaries with timing (`Resolved 42 packages in 12ms`, `Installed 3 packages in 4ms`), then a `+ pkg==1.2` / `- pkg==1.1` diff list, dim secondary text, and hints prefixed `hint:`.

Transfer:
- `forge check` output in the rustc/miette shape: `error[python/ruff/lint]: ...` → `--> src/app.py:12:4` → snippet → `= help: run forge explain python/ruff/lint` → `= note:` for person-only notes (CLI output to the person, never through hooks).
- `forge apply/diff` in uv style: one summary line, then a `+`/`-` list of config keys or rules, with timing.
- `forge status` with cargo-style aligned verbs: `   Enforced  14 rules`, `     Locked  3`, `Not enforced 1  (ruff missing)`.
- Use miette directly; it is Rust and fits a single binary.

Challenge: the same text goes into hook stderr/JSON. Keep two renderers: the person renderer (colors, notes, hints) and the agent renderer (no notes, no ANSI, stable).

### 4.2 Doctor-style checklists: flutter doctor, brew doctor, rustup
URLs: https://docs.flutter.dev/get-started/install/help, https://docs.brew.sh/FAQ (brew doctor, from memory), https://rust-lang.github.io/rustup/ (from memory)

- `flutter doctor`: one line per area with `[✓]`, `[!]`, `[✗]`, indented `•` facts and `!`/`X` problems, each with **a fix command** ("Run `flutter doctor --android-licenses`") and a docs link; `-v` expands. The summary at the end: "Doctor found issues in 2 categories."
- `brew doctor`: "Your system is ready to brew." or a list of `Warning:` blocks, each with an explanation and a command to fix.

Transfer: **`forge doctor`** (or the default view of `forge status` for a person) grouped by *area*:
```
[✓] Packs        python, js (3 packs)
[!] Tools        ruff 0.3.0 found; ty missing
    ! ty not on PATH → rule python/ty/types not enforced
      Install: uv tool install ty    (see forge explain python/ty/types)
[✓] Hooks        installed in .claude/settings.json
[✗] Pre-commit   not set up → run: forge apply pre-commit
[✓] CI           forge check found in .github/workflows/ci.yml
Forge found issues in 2 areas.
```
This is exactly where notes belong: machine problems are the person's to fix.

Challenge: Forge's memory says "setup needs, no installs". The doctor *shows* install commands but never runs them. Fix hints must come from pack data (tool files), not hard-coded Rust strings, per "Forge is the engine".

### 4.3 git interactive flows (`git add -p`)
- `Stage this hunk [y,n,q,a,d,s,e,?]?`: a one-key decision per item, `?` for help, and a quit that keeps earlier decisions.

Transfer: `forge apply -p`: step through each proposed change (a config key, a hook entry, a locked rule) with `y/n/q/?`. It's a person-only, keyboard-fast review of what Forge will write, and it fits "propose a diff, person decides".

Challenge: it doesn't work in CI or non-TTY contexts, so Forge needs `--yes` and a refusal when stdin is not a TTY.

### 4.4 Charm: Bubble Tea, Lip Gloss, Gum, VHS
URLs: https://github.com/charmbracelet/bubbletea, https://github.com/charmbracelet/lipgloss, https://github.com/charmbracelet/gum, https://github.com/charmbracelet/vhs

- Bubble Tea: Elm architecture (model/update/view). Lip Gloss: CSS-like terminal styling with adaptive light/dark colors. Gum: TUI components as shell commands (`gum choose`, `gum confirm`, `gum spin`, `gum table`, `gum style`).
- **VHS**: `.tape` scripts → GIF/MP4/PNG and **`.txt`/`.ascii` golden files for CI**; `Wait` for a regex; `Require` a program.

Transfer:
- Go is not an option for Forge, but the Elm architecture maps to Ratatui (below).
- **VHS golden files** are a real fit for Forge's test philosophy (real tools, no fakes): record `forge status` / `forge doctor` / a TUI flow as `.txt` goldens and compare them in tests. Also generate docs GIFs from the same tapes.

Challenge: VHS needs ffmpeg and a headless terminal (ttyd). Heavy for the test suite. Use plain snapshot tests of renderer output (e.g. `insta`) for most cases and keep VHS for docs.

### 4.5 Ratatui ecosystem, k9s, lazygit, btop, gh-dash
URLs: https://ratatui.rs/showcase/apps/, https://k9scli.io/, https://github.com/jesseduffield/lazygit, https://github.com/aristocratos/btop, https://github.com/dlvhdr/gh-dash

- **Ratatui** (Rust): the showcase includes gitui, bottom, yazi, atuin, television, oxker, csvlens, oha, and Codex's TUI. It's proven for dev tools in a single binary.
- **k9s** (from memory): `:resource` command mode to switch views, `/` filter, a single-key action legend in the header, drill-down (pod → container → logs), "pulses" overview, xray tree, skins.
- **lazygit** (from memory): fixed panels (status, files, branches, commits, stash) plus a main diff view; the bottom line shows context-sensitive keybindings; `?` menu; every action is a single key on the focused item; custom commands in config.
- **btop**: graphs and meters; themeable; mouse support.
- **gh-dash**: a `gh` extension TUI with configurable sections (PRs, issues) from YAML filters, a preview pane, and keybindings to run `gh` actions.

Transfer: **`forge tui`** (Ratatui, k9s/lazygit shaped):
- Left: Packs → Tools → Rules tree, each with a state glyph (● enforced, ◆ locked, ○ not enforced, ⚠ note).
- Right: the `explain` view for the selection: config source, version span, which hook enforces it, last violations.
- `:` views: `:rules`, `:notes`, `:tools`, `:servers`, `:session` (live tail of hook decisions from the session event file).
- Bottom line of key hints; `e` explain, `d` diff, `a` apply (with an `apply -p` style confirm), `c` check now.
- Served-tools view like btop/k9s pulses: each language server / MCP server with uptime and request count. This supports the "servers are shared resources" model: one place to see the server every consumer uses.

Challenge:
- Ratatui + crossterm is a modest dependency. Forge already has `portable-pty`, but not crossterm. It's still a second UI layer to maintain.
- Where does a person run it? In a second terminal split beside Claude Code. Claude Code's own fullscreen UI owns the first one, so a Forge TUI competes with the mod pane (1.3). Pick one: the mod pane inside Claude Code, the TUI for everyone else (Cursor, Codex, plain shell, CI debugging).

### 4.6 Textual and textual-serve
URLs: https://textual.textualize.io/, https://github.com/Textualize/textual-serve

- Python TUI framework. `textual-serve` runs the app in a subprocess per browser visit over a websocket with a custom protocol: "no way for a malicious user to do anything the app-author didn't intend" (not a shell).

Transfer: the paradigm "one UI, two renderers (terminal and browser)". The Rust equivalent is a Ratatui app rendered to a browser through a web terminal (e.g. Ratzilla/WebAssembly backends, from memory), or serving the TUI over a websocket like Zellij's web client (axum + two websockets, token login, HTTPS enforced off-loopback; https://zellij.dev/documentation/web-client).

Challenge: Python, not Rust. The browser-terminal path drags in an async runtime and auth. That's a lot of machinery for a view.

### 4.7 Turborepo and Nx task TUIs
URLs: https://nx.dev/docs/guides/tasks--caching/terminal-ui, https://nx.dev/blog/nx-21-terminal-ui, https://turborepo.dev/blog/turbo-2-0

- Nx: task list with status and an output pane, `?` shortcuts, h/j/k/l, show up to 2 task outputs side by side, filter, interactive tasks, **auto-exit 3 s after tasks finish**, **off in CI**, `--no-tui`/`NX_TUI=false`.
- Turborepo 2.0: select a task to view its logs; Enter attaches to an interactive (persistent) task; `--log-order` gives the streamed fallback.

Transfer: `forge check` across many tools could show a task-list TUI (one row per tool: ruff ✓ 0.2 s, ty … running, eslint ✗) when run by a person in a TTY. It auto-exits and falls back to streamed lines in CI and non-TTY.

Challenge: detecting TTY/CI correctly is the hard part. Forge also runs as a hook, which has no TTY ("Hooks run without a controlling terminal"). That's fine: the TUI is only for direct person invocations.

---

## 5. "Localhost UI served by the CLI"

### 5.1 vitest --ui and the HTML reporter
URL: https://vitest.dev/guide/ui
- Live UI at `localhost:51204/__vitest__/` with a **token** in the URL; it's a separate `@vitest/ui` package (opt-in); module graph, coverage, rerun, snapshot update.
- **HTML reporter** → static `.vitest/index.html`; `singleFile: true` inlines everything so it opens over `file://`; read-only; meant for CI.

### 5.2 Playwright UI mode
URL: https://playwright.dev/docs/test-ui-mode
- Watch per test, timeline, DOM snapshots, filters by tag/status, "open in VS Code at line"; `--ui-host/--ui-port` with a warning that anyone who can reach it sees secrets.

### 5.3 Drizzle Studio and Prisma Studio
URLs: https://orm.drizzle.team/drizzle-studio/overview, https://www.prisma.io/studio
- Drizzle: `drizzle-kit studio` runs a **local API server only** (127.0.0.1:4983). The UI is **hosted at local.drizzle.studio** and connects to it. The CLI ships no frontend. The frontend is closed source.
- Prisma Studio (from memory): `npx prisma studio` serves a local web app on port 5555.

### 5.4 Wrangler / Vite dev servers
- Hotkey bar in the terminal (`[b] open a browser, [d] open devtools, [x] exit`; Vite's `press h + enter`) (from memory). The CLI is the launcher and the web page is optional.

### 5.5 Astro dev toolbar / Vite error overlay
URL: https://docs.astro.build/en/guides/dev-toolbar/
- An overlay injected into the developer's own running app: Inspect, **Audit with a red-dot badge**, Settings, a "Copy debug info" button that runs `astro info`; dev-only; disable per project or per user (`astro preferences disable devToolbar`).

### 5.6 Storybook
URL: https://storybook.js.org/
- A catalog of components, each with *stories* (named states) and addon panels (controls, a11y, interactions).

Transfer for 5.x:
- **`forge report --html` single file** (vitest `singleFile` style): zero server, works as a CI artifact, opens over `file://`. Contents: Qodana-like sunburst of packs/tools/rules, a rule table with filters, notes, version spans. This gives most of the "dashboard" value at almost no cost: one embedded template and JSON inlined.
- **`forge ui`** live server only if a live view is truly needed (watch session events, served-tool health). Use a token URL like vitest, loopback only, print the URL with OSC 8 in the terminal, and give it a hotkey bar like wrangler.
- **Storybook → "rule stories"**: each rule shown with its fixtures (a passing and a failing example, from the pack's tests) so a person sees what the rule means. This links to Forge's Examples/Anchors direction in memory ("read from sources"). Stories come from pack data, not from Rust.
- **Astro's "Copy debug info"** → `forge doctor --copy` / a "copy report for an issue" button.

Challenge: what serving a web UI costs a Rust single binary:
- Forge currently has **no async runtime and no HTTP server** (workspace deps: clap, rayon, ureq, ...; no tokio/axum/hyper). A live server means either `tokio + axum + rust-embed` (a big dependency tree, more compile time and binary size; rust-embed/axum-embed is the standard pattern, size not measured) or a tiny sync server (`tiny_http`, or std `TcpListener`) plus SSE for live updates.
- A frontend toolchain (Vite/React) in the repo: a second language, a second build, CI to keep the embedded assets in sync. One hand-written HTML file plus vanilla JS avoids most of it.
- Security: Playwright and Zellij both warn about exposure. Use loopback only, a token, and no write endpoints, or every write goes through `forge apply` with confirmation in the terminal.
- The drizzle split (hosted UI, local API) avoids shipping a frontend, but it requires hosting a site and creates a dependency on Forge's own web presence. It conflicts with "installed nowhere / no backward compat" simplicity and with offline use.
- The memory note "Servers are shared resources" points to a design where a `forge ui` server, if it exists, is *the* long-lived Forge process the hooks and tools talk to. That's a big architectural step that would need its own design. A static single-file report has none of these costs.

---

## 6. Distinct UI paradigms seen (alternatives to "a dashboard")

1. **Ambient indicator**: statusline segment, VS Code status bar item. Always visible, glanceable, links out.
2. **In-place annotation**: Problems/LSP diagnostics, PR line annotations, mod transcript rows. The finding sits where the thing is.
3. **Sticky living document**: Codecov/Danger/Vercel PR comment. One artifact updated in place, quiet until relevant.
4. **Doctor checklist**: flutter/brew doctor. Areas with ✓/!/✗, each problem paired with its fix command.
5. **Explorer TUI**: k9s/lazygit/gitui. A tree + detail + one-key actions, for people who live in the terminal.
6. **Task-run TUI**: Nx/Turbo. Transient, auto-exits, falls back in CI.
7. **Interactive step-through**: `git add -p`. One decision per item.
8. **Host-embedded panel**: Claude Code mods (pane/band/rows), Astro dev toolbar, VS Code tree/webview. The UI lives in the tool the person already has open.
9. **Static report artifact**: vitest HTML single file, Qodana report, job summary. No server; shareable.
10. **Live local server**: vitest --ui, Playwright UI, Prisma Studio, drizzle (hosted UI + local API).
11. **Conversation as control surface**: Atlantis commands in PR comments; MCP elicitation inside a session.
12. **Recorded output as test**: VHS golden files.

---

## Patterns to steal

- **One fact source, many renderers.** Every surface reads `forge status --json` (or a session event file). The statusline, mod, LSP, PR comment and HTML report are thin views. This keeps "Forge is the engine" and "no domain content in Rust renderers".
- **Separate person and agent renderers at the type level.** Notes exist only in the person renderer. Each output channel declares its audience (table in §0).
- **Quiet until relevant** (Codecov `require_changes`, VS Code "respect attention", Astro red dot): no comment when everything passes, a badge only when there's something to do.
- **Update in place, never pile up** (sticky comments, `skip_unchanged`, hide as OUTDATED/RESOLVED).
- **New vs existing** (Qodana baseline, `--since origin/main`): always split "introduced here" from "already there".
- **Every problem carries its fix command and a link** (flutter doctor, rustc `= help:`, LSP `codeDescription.href`).
- **Cache in the cheap path** (statusline 300 ms debounce and cancellation; ccstatusline mtime-keyed cache).
- **Graceful fallback** (Nx off in CI, mods absent in `-p`, `--log-order` streamed mode, compact tables under 100 cols).
- **Opt-out at two levels** (Astro: per project and per user).
- **Status glyph vocabulary** reused across every surface: ● enforced, ◆ locked, ○ not enforced, ⚠ note, ✗ broken.
- **Hotkey bar for the launcher** (wrangler/Vite): the CLI prints `[o] open report  [t] tui  [q] quit`.
- **Golden-file the UI** (VHS `.txt`, snapshot tests).

## Anti-patterns

- **Using `systemMessage` for notes.** Its routing changes per event and goes to Claude for async hooks.
- **A `/forge:status` skill or slash command that prints notes.** It runs a turn and puts notes into the agent context.
- **Plugin monitors for Forge events.** Their stdout "reaches Claude as notifications".
- **LSP notes through Claude Code's `lspServers`.** Diagnostics are pushed into context.
- **Notes in `ask` reasons.** They are person-only interactively and agent text under `-p`.
- **Output styles to "format Forge's messages".** That changes the system prompt and reaches the agent.
- **Owning the whole statusline**, or computing in it. It gets cancelled, it's slow, and it collides with the user's statusline.
- **A notification or band for every event.** VS Code: one at a time, "do not show again", no repeats. The mod band is collapsible and shouldn't hold answers.
- **A webview where a tree/diagnostic works.** VS Code guidance: webviews only when the native API can't, and never as wizards.
- **A live web server as the first UI.** It needs an async runtime, an auth token and a frontend toolchain for something a single-file HTML can do.
- **A PR comment on every push or on success.** Noise, and bots stacking comments.
- **Exposing UI servers on 0.0.0.0** (Playwright and Zellij warnings).
- **The UI changing behavior directly.** Every person action should end as a reviewable config diff (`forge apply`), like Qodana Exclude → `qodana.yaml`.

## New UI ideas for Forge

1. **`forge statusline` segment.** It reads a per-session cache that Forge's hooks write and prints `forge ● 14 ◆ 3 ⚠ 1` with OSC 8 links. On the second line it shows the last intervention ("✗ denied pip install · 2m"). It's a ccstatusline custom-command widget or a full default line. Person-only by construction (docs: does not consume tokens). It never runs checks.

2. **Forge mod: `/forge` pane + transcript note rows.** It's a no-turn command that opens a pane with tabs Rules / Notes / Tools / Session. Notes appear as `$.ui.place` rows at the moment they occur ("Claude doesn't see it"). Forge's own denied ToolUse rows get redrawn with an `[explain]` button. On a Forge `ask`, ≤12 rows of evidence show above the permission dialog. It's a thin generic renderer of Forge JSON with zero pack knowledge. It's optional, and the statusline/CLI is the fallback.

3. **`forge doctor`.** A flutter-style area checklist (Packs, Tools, Served tools, Hooks, Pre-commit, CI, Machine) with ✓/!/✗, the fix command, and `forge explain` links from pack data. This is the main home for notes. `--copy` puts a sanitized report on the clipboard for issues.

4. **`forge lsp` diagnostics on config files.** Rule ids as diagnostic codes, doc links, CodeLens above `[tool.ruff]` ("3 rules · 1 code left out: newer than ruff 0.4 · Prefers ruff over black → guide"). Two audiences in one server: the person's editor gets notes as `Information`, Claude Code gets violations only. It works in any LSP editor, with no extension to start.

5. **Sticky PR comment + job summary + annotations from one renderer.** `forge check --since origin/main --format github` emits annotations (capped, with a "+N more" line), a summary table, and an optional sticky comment. Each finding is marked new in this PR vs existing. It posts only when there are findings and is hidden as RESOLVED when clean. Notes go in a collapsed "for people" section, which needs a policy decision about AI PR reviewers reading them.

6. **`forge report --html` single file.** No server: a sunburst of packs → tools → rules by state, a filterable rule table with version spans, notes, and **rule stories** (pass/fail fixtures from pack tests, Storybook-style). It's a CI artifact and opens over `file://`. Cost: one embedded template.

7. **`forge tui` explorer (Ratatui, k9s/lazygit shape).** Tree on the left, explain on the right, `:rules :notes :tools :servers :session` views, a one-key hint bar, a live session tail, and served-tool health. It's for people outside Claude Code or debugging Forge itself. It falls back to plain output without a TTY.

8. **`forge apply -p`.** A `git add -p`-style step-through of every change Forge would write (config keys, hook entries, locks), `y/n/q/?`. It turns "Forge proposes, person decides" into a fast, keyboard-only flow.

9. **Hook `statusMessage` + OSC notification.** Each Forge hook sets a spinner text ("forge: checking 2 rules on src/app.py"). When Stop is blocked and the session waits, it raises one desktop notification and sets the window title (`terminalSequence` OSC 9/777), with no repeats.

10. **Golden UI tests with VHS/snapshots.** Every person-facing renderer (doctor, status, statusline, PR markdown) has text golden files checked in. VHS tapes generate the docs GIFs from the same scripts.

## Challenges to carry into the design

- **Audience typing is the core design problem.** Each Claude Code channel has its own routing (§0), and some flip between interactive and `-p`. Forge needs a single "audience" notion in its output model so a note cannot be rendered into an agent channel.
- **PR surfaces have AI readers too.** Decide whether "notes never reach the agent" covers AI reviewers reading PRs.
- **The mod is JS inside a Rust-only engine.** Keep it a generic renderer, or it becomes a second home for domain logic.
- **Live web UI cost** in a sync Rust binary: async runtime, embedded assets, token auth, a frontend build. Start with static HTML. Only add a live server if a shared long-lived Forge process exists for other reasons (served tools).
- **The statusline is hidden exactly when Forge asks**, so the `ask` reason text must explain on its own.
- **Version churn**: mods, statusline fields and elicitation are all version-gated (v2.1.2xx–3xx). Pin minimums. Per "no backward compat", don't add fallbacks for older Claude Code; declare the minimum.

## Best URLs

- Statusline: https://code.claude.com/docs/en/statusline
- Mods: https://code.claude.com/docs/en/plugins/mods/overview.md · https://code.claude.com/docs/en/plugins/mods/interface.md · https://code.claude.com/docs/en/plugins/mods/reference.md
- Hooks (output routing): https://code.claude.com/docs/en/hooks
- Plugin components (monitors → Claude): https://code.claude.com/docs/en/plugins/components.md
- Plugin manifest (lspServers, userConfig): https://code.claude.com/docs/en/plugins/manifest-reference.md
- MCP in Claude Code (elicitation; UI resources not rendered): https://code.claude.com/docs/en/mcp
- MCP Apps: https://modelcontextprotocol.io/docs/extensions/apps
- ccstatusline: https://github.com/sirmalloc/ccstatusline · ccusage: https://github.com/ryoppippi/ccusage
- VS Code UX: https://code.visualstudio.com/api/ux-guidelines/overview (+ /status-bar, /notifications, /webviews)
- Qodana report: https://www.jetbrains.com/help/qodana/html-report.html
- Checks API: https://docs.github.com/en/rest/checks/runs · Workflow commands: https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-commands
- Codecov comments: https://docs.codecov.com/docs/pull-request-comments · sticky comment: https://github.com/marocchino/sticky-pull-request-comment · Danger: https://danger.systems/js/
- vitest UI: https://vitest.dev/guide/ui · Playwright UI mode: https://playwright.dev/docs/test-ui-mode · Astro toolbar: https://docs.astro.build/en/guides/dev-toolbar/
- VHS: https://github.com/charmbracelet/vhs · Ratatui showcase: https://ratatui.rs/showcase/apps/ · textual-serve: https://github.com/Textualize/textual-serve
- Zellij web client (axum, token): https://zellij.dev/documentation/web-client · Drizzle Studio: https://orm.drizzle.team/drizzle-studio/overview
- Nx TUI: https://nx.dev/docs/guides/tasks--caching/terminal-ui · Turborepo 2.0: https://turborepo.dev/blog/turbo-2-0
- flutter doctor help: https://docs.flutter.dev/get-started/install/help · miette: https://github.com/zkat/miette
