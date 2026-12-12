# Authoring studios: research for the Forge pack-author UI

Persona: the **pack author**. That is a Forge maintainer writing bundled packs, or a project team writing `.forge/packs/`. They write `pack.yaml` (`when` and norms), `rules/<name>.yaml` (enforcements and `match`/`no_match` cases), `policies/` (permissions, command guards, behaviours), `capabilities/` (procedures plus "relevant" statements for the selector), `tools/<tool>.yaml` (operations, output readers, dialects, version ranges) and `commands/<cmd>.yaml`. Today the loop is `forge pack validate` → `forge pack test` → `forge check --rules <ids>` → `forge explain <id>`, with the docs site rendering `forge pack dump`.

Research was done on 2026-12-12 from public docs. Where a doc did not confirm a detail, this file says so rather than inventing it.

---

## 1. Semgrep Editor / Playground

URLs: https://semgrep.dev/playground (public playground) · https://docs.semgrep.dev/semgrep-code/editor · https://docs.semgrep.dev/writing-rules/testing-rules

**Layout.** There is a header (Save, "Save and enable" into a detection policy, and a More menu with create, fork, share, publish, import, download and delete). Below it are three panes:
- **Library** (left, collapsible). It holds the org's custom rules, snippets and Registry rules. You can search by name or path (`python.flask`), filter by language, source, severity, visibility or "mine", sort by name or update time, and group by folder or ruleset.
- **Rule editor.** It has a **YAML** tab and a **Structure (beta)** tab. Structure is a guided form for search and taint rules: sources, sinks and sanitizers are separate blocks, each pattern node shows a **match-count badge**, and patterns can be dragged, dropped and toggled on or off. The YAML tab has an **Inspect rule** section after a run that shows what each sub-pattern matched. This is the "metavariables" or "which clause did what" view.
- **Test code pane.** It holds sample code, a Run button and a Metadata tab. Results come in **Errors / Matches / Tests** sections with a summary status bar. A **Live code** tab supports code search.

**Tests are annotations in the example code.** A comment on the line before the code says what should happen: `ruleid: X` means it must match, `ok: X` means it must not, and `todoruleid` / `todook` mark known gaps without failing. Autofix tests live in `rule.fixed.py`, and a failure shows a line diff. The CLI is `semgrep --test`, and `--validate` checks rule structure.

**From finding to test.** "Open in editor" on a real finding loads that file as test code, scrolled to the finding. "Use as test code" saves it into the rule's tests, and "Restore test code" reverts.

**Preview on real data.** "Code search" runs a draft rule against selected GitHub repos and lists every match linked to its line. It can show only the first match per repo. It needs a paid plan.

**Sharing and publishing.** Rules are private by default. There are org-only links, public links, and permalinks pinned to a version. "Publish" fills in the metadata and **opens a PR** to the Registry repo, and a submission needs true-positive and true-negative tests. Registry rules must be forked before you can edit them, and changing `id` creates a copy.

**Notable.** There is an "Enable in **Guardian** scans" button that runs the rule during coding-agent sessions. Semgrep now treats agent sessions as a scan target, which is Forge's own space.

**Transfers to Forge.**
- Rule YAML on the left and example code on the right maps directly to `rules/<name>.yaml` with its `match`/`no_match` cases. Each case should be a live mini-editor with a ✓/✗ badge, coming from `forge pack test --rules <id>`.
- A per-clause match-count badge maps to a per-enforcement badge. A rule has several enforcements (ast-grep, grep, a tool code, `keys`, `files`), and the author needs to see which enforcement fired on which case.
- "Use finding as test code" maps to: from a `forge check` finding in the repo, **"add as `match` case"** (or as a `no_match` case after a false positive). That writes the snippet into the YAML.
- "Publish opens a PR" maps to: project pack, then "propose upstream", which opens a PR moving the pack into bundled packs. Git stays the registry.
- A Library with filters maps to browsing the ~260 packs and ~720 rules, grouped by `<lang>/<package>/<tool>`, plus project overrides marked as overriding.

**Challenge.** Semgrep keeps rules in its own server state (Save, private by default, forks). Forge packs are files in git, so "Save" must mean writing the file and "fork" must mean copying into `.forge/packs/`, with the override relation visible. Semgrep runs in a sandbox. Forge runs **real local tools** (ruff, eslint and others at a version), so the playground can't run in a browser alone. It needs a local server, or must be the docs site talking to `forge` on localhost.

---

## 2. ast-grep playground

URLs: https://ast-grep.github.io/playground.html · https://ast-grep.github.io/reference/playground.html

- There are two matcher modes: **Pattern** (with an optional rewrite, like `ast-grep run`) and **YAML** (a full rule, like `ast-grep scan`). Several rules separated by `---` run together.
- The source editor has a language dropdown. The **Source AST dump** shows each node's kind and field.
- **Matcher info.** Pattern mode shows the pattern's own AST. YAML mode shows the **meta-variables bound** to matched nodes and any rule errors.
- **Show Full Tree** toggles between the named AST and the full CST with anonymous tokens. You need the CST when a pattern must match punctuation.
- A **Diff** tab shows the rewrite or `fix` applied inline.
- Diagnostics: when the rule has `id`, `message` and `severity`, matches show as wavy underlines, and hovering shows the message and id. Matches look like what the end user sees.
- **Share** puts the source, rule and language into the URL.

**Transfers.** Forge rules often wrap ast-grep, so the pattern tree next to the source tree is the debugger authors need when a `match` case fails. Show it **only on the failing case**. Rendering findings as wavy underlines with the rule's message is a good preview of what the agent will be told. The Diff tab maps to setups (proposed changes to project files) and to rules with fixes.

**Challenge.** A URL holding everything is great for a single-file playground. A Forge rule, though, lives in a pack, inherits `when`, and may reference a tool config dialect. A share link would have to carry a pack fragment, or simply be a git permalink to a branch.

---

## 3. CodeQL for VS Code (AST viewer, query history, MRVA)

URLs: https://docs.github.com/code-security/codeql-for-vs-code/running-codeql-queries-at-scale-with-mrva/ · https://docs.github.com/en/code-security/codeql-for-vs-code/using-the-advanced-functionality-of-the-codeql-for-vs-code-extension/exploring-the-structure-of-your-source-code

- The **AST viewer** runs `printAST.ql` on the open file and **links both ways**: clicking a node selects the source, and clicking source selects the node.
- **Query history** (from general knowledge of the extension, not re-checked on this pass) lists each run with its database and time. You can compare two runs' results and open old results again. **Quick evaluation** evaluates a selected predicate or sub-expression in place. That doc was not fetched on this pass.
- **MRVA (multi-repository variant analysis).** You pick a list (Top 10/100/1000 repos for the language, an org, or a custom list stored as `databases.json` in the workspace, so lists are files). Right-click a query and choose "Run Variant Analysis". The **results view** has one row per repo with its result count, status (running or done), visibility and stars. Expanding a repo shows each result linked to source, and "Show paths" for data flow. You can **export** to a gist or a Markdown file, and **"Copy repository list"** copies the repos that had results as JSON so they become a new list.

**Transfers.**
- MRVA is the strongest "preview on real data" model for Forge. Run a draft rule over **a corpus of local checkouts**: the bench repos under `~/project/swe-atlas-forge`, or a team's own monorepo services. Show one row per repo with hit counts and the first hits. "Copy the repos with hits as a new list" maps to "turn hits into `match` cases".
- Keeping the repo list as a file in the workspace fits Forge's "UI edits files" constraint.
- Query history with a diff of two runs maps to running a rule before and after an edit on the same repo, then showing **new, gone and same** findings. This is the core regression check for a rule change.
- A two-way linked AST maps to the ast-grep debugger above.

**Challenge.** MRVA runs on GitHub Actions against prebuilt CodeQL databases. Forge needs the repo's real environment (tool versions, `pyvenv.cfg`, installed packages) for tool-code rules, so a cross-repo run is only as good as each repo's set-up state. The UI must show per-repo **"could not run: ruff not installed / version outside span"** as a first-class result, not hide it.

---

## 4. OPA Rego Playground

URLs: https://play.openpolicyagent.org · https://openpolicyagent.org/blog/rego-playground-new-features-ec0345a73b9e · https://www.openpolicyagent.org/docs/latest/policy-testing/

- Layout: the policy is on the left, and **INPUT / DATA / OUTPUT** are stacked on the right. Newer builds add a **LINT** pane.
- **Evaluate** runs the policy. From general knowledge, the playground can also evaluate a **selected expression**, and has a **coverage** toggle that colours lines that were and were not evaluated. The official blog only confirmed examples, publish and the Data panel.
- **Examples catalogue.** Preloaded scenarios such as Kubernetes admission and Envoy authz, searchable.
- **Publish** serves the policy as an **OPA bundle**. The playground then prints how to run a local OPA against it with the same input. Later publishes propagate to the OPA instances using that bundle.
- CLI side: `opa test` with `test_` rules, `-v`, `--var-values` (shows the failing expression and its variable values), `--coverage` (line ranges never true or never evaluated, and why: `index_excluded`, `early_exit`), and `with` mocking.

**Transfers.**
- INPUT / DATA / OUTPUT maps to the **command-guard tester**. The input is a bash line, which the UI shows parsed into Forge's command model (argv, flags, pipes, subshells, redirects, from `commands/<cmd>.yaml`). The data is the active policies and the project facts. The output is allow, deny or ask, plus the reason and the policy id.
- Coverage colouring maps to **coverage of a pack**: which `when` branches, which rule enforcements and which guard clauses were ever exercised by the test cases. Something nothing tests shows grey. This is cheap and deterministic.
- `--var-values` maps to the **reason tree for `when`**. Show the condition, each fact it read (a file exists, a package is in `pyproject`, a tool version), its value, and the verdict. This is the same thing as `forge explain`, rendered as a tree.
- "Publish prints how to run it locally" maps to: every UI action shows the **equivalent CLI line** (`forge pack test --rules python/ruff/pyflakes`) so the UI never holds hidden power.

**Challenge.** Rego is pure evaluation over JSON, so the browser can run it. Forge's `when` reads facts from a real repo, and enforcements run real tools. The input pane needs a **"facts from repo X"** source, and a synthetic-facts mode would risk drifting from reality.

---

## 5. Regex101

URL: https://regex101.com/

- The pattern and test string are on top. Modes are **Match / Substitution / Extraction / Unit Tests**.
- **Explanation** panel: a token-by-token English description. **Match information**: each match with its groups. **Quick reference.**
- The **Debugger** steps through matching and backtracking.
- **Unit tests** are saved with the regex as assertions like "should match / should not match / group N equals". Flavours include PCRE2, JS, Python, Go, Java, .NET and Rust, and a **converter** moves a pattern between flavours (Pro).
- Save, share, versioned permalinks, a community library, and code generation in your language.

**Transfers.**
- The **explanation panel** maps to an "explain this rule in words" view generated **deterministically** from the YAML. For example: "Fires when ast-grep pattern `print($$$)` matches in files under `src/**` in packs where `when: python`, unless …". This is what the docs page already renders, so it should be one component shared by the docs and the studio.
- **Flavours plus converter** map to **tool version spans and config dialects**. Example: "this ruff code exists from 0.4. On the project's 0.3 it is left out of the config, and this rule steps aside." The author needs a version slider that shows which cases change verdict across a tool's span.
- Grep enforcements are regexes, so embed a regex101-style match view for `grep` enforcements.

**Anti-pattern.** Regex101 tests live inside regex101's state. Forge's tests must live in the rule YAML.

---

## 6. AST Explorer, typescript-eslint playground, ESLint Code Explorer, Tree-sitter playground

URLs: https://astexplorer.net · https://github.com/fkling/astexplorer · https://typescript-eslint.io/play/ · https://explorer.eslint.org (ESLint Code Explorer) · https://tree-sitter.github.io/tree-sitter/7-playground.html

- **AST Explorer.** Pick a parser per language, with config. Hovering a node highlights the source, and moving the cursor in the source highlights the node. A **Transform** pane (ESLint rule, babel, jscodeshift) shows output live. Snippets can be saved and forked, with a URL.
- **typescript-eslint playground.** There is an AST viewer with tabs (ESTree, TypeScript AST, **Scope**, and a type viewer was in progress). Rule errors show in the editor.
- **Tree-sitter playground.** The tree updates as you type and **follows the cursor**. A "Show anonymous nodes" toggle and a **query editor** colour captures in both the code and the query, with diagnostics on invalid query parts.

**Transfers.** The tree-sitter query editor is the closest analogue to ast-grep patterns, and colouring captures the same way in the pattern and the code is a cheap win. A **Scope/Types** tab is a reminder that some Forge rules depend on information a tool computes, such as type-checker codes. For those, the "AST" view should be the **tool's raw output** instead (see the output-reader debugger below).

**Challenge.** All of these are single-file. Forge has cross-file checks (at Stop) and `files`/`keys` checks on config files, so the example editor must support **multi-file fixtures** (a mini file tree per case).

---

## 7. Vale Studio → Vale CMS

URLs: https://vale.sh/ · https://vale.sh/cms · https://medium.com/valelint/vale-studio-2-0-cb33e1abca95

- Old **Vale Studio** had the rule source on the left, example prose on the right, and a rule library.
- **Vale CMS** (current) runs the **real Vale engine in the browser**. It shows a sequence rule next to the **token sequence it resolved to** and the alerts it produced, updating live. Filters, views and templates get live previews. It **connects to GitHub/GitLab or a local folder**, and "your content stays the source of truth". It also claims that "a rule the assistant proves compiles is the same rule the editor lints with".

**Transfers.** This is the clearest precedent for Forge's constraint: a **studio that edits files in your repo**, runs the **same engine** as the CLI, and adds no hidden state. The "resolved token sequence" view is the analogue of showing what a Forge enforcement compiled to, for example the final ruff `select` list, or the generated config fragment in a tool dialect.

---

## 8. Danger.js

URLs: https://danger.systems/js/ · https://danger.systems/js/guides/the_dangerfile · https://danger.systems/guides/troubleshooting

- `danger pr <url>` runs your **local** dangerfile against an existing PR and **prints the results instead of posting**. `danger local` runs it against the last merged change on the branch. There are `--text-only` and JSON outputs.

**Transfers.** This is "dry run against a real past event". For Forge, it means replaying a **recorded agent session**: run the draft pack's guards, rules and behaviour policies against the transcript's tool calls, and show what would have been blocked, warned or injected. This is the "this alert would have fired N times" pattern applied to the agent's own history.

**Challenge.** Session logs exist only where Forge has logged them. Replay must be deterministic, so it re-evaluates logged inputs and never re-runs the agent.

---

## 9. Comby

URL: https://comby.dev (comby.live returned 404 on this pass)

- A match template, a rewrite template and a `where` rule field, with the source on one side and a diff on the other. It is language-light (balanced delimiters, not a full AST).

**Transfers.** Not much beyond what ast-grep already offers. Its value is as an **alternative paradigm**: "structural but language-agnostic" is close to Forge's `grep` and `keys` enforcements on non-code files.

---

## 10. Biome GritQL plugins / Grit

URLs: https://biomejs.dev/linter/plugins/ · https://biomejs.dev/recipes/gritql-plugins · https://biomejs.dev/reference/gritql · https://github.com/getgrit/gritql

- Each recipe in the docs has a **"Try this example in the Playground"** button. Node kinds are found with `biome inspect file` or the playground's syntax tree. Biome now owns GritQL.

**Transfers.** "Every docs example opens in the playground, pre-filled" maps to every rule page on the Forge docs site getting an **"Open in studio"** link that loads the rule with its cases. The docs site and the studio share one renderer.

---

## 11. Detection-as-code with preview on real data: Elastic, Datadog, Sigma, Grafana

URLs: https://www.elastic.co/docs/solutions/security/detect-and-alert/validate-and-test-rules · https://www.elastic.co/docs/api/kibana/operation/operation-rulepreview · https://docs.datadoghq.com/security/cloud_siem/detect_and_monitor/custom_detection_rules/create_rule/scheduled_rule/ · https://www.datadoghq.com/blog/detection-as-code-cloud-siem/ · https://securitylabs.datadoghq.com/articles/threatest-end-to-end-testing-threat-detection · https://github.com/magicsword-io/sigconverter.io · https://grafana.com/docs/grafana/latest/alerting/fundamentals/alert-rule-evaluation/

- **Elastic rule preview.** Quick preview (last hour, day or month) or advanced (custom range, schedule, look-back) produces a **histogram plus an alerts table** of what *would* have fired, and **creates no alerts**. It is also an API (`POST /api/detection_engine/rules/preview`). There is a pitfall: zero hits from a preview in a different context than production (mapping conflicts) confuses users.
- **Datadog.** A **Unit Test** button in the rule editor: paste a sample log (exported from Log Explorer) and say whether it should match. Their blog frames four layers: **unit test, backtest against history (Historical Jobs), simulation (Threatest runs the attack and asserts the alert), and production monitoring.**
- **Sigma / sigconverter.io.** One vendor-neutral rule, with a picker for **backend + processing pipeline** and the converted query shown live.
- **Grafana alerting.** The editor previews the query and the condition result per series. Rule state is the worst of its instances (Pending, Alerting, Recovering). No doc confirmed a "would have fired N times" history feature.

**Transfers.**
- Datadog's four layers map almost one to one onto Forge:
  1. unit test = the rule's `match`/`no_match` cases (`forge pack test`)
  2. backtest = `forge check --rules` over the current repo or a corpus, **before and after**
  3. simulation = the container e2e / bench, where a real agent hits the rule
  4. production = session logs of what fired
  The studio should show a rule's status on all four as **one strip**.
- The histogram plus table, with the promise that preview never acts, maps to a preview of `forge check --rules <draft>` that **never writes and never blocks**, clearly labelled.
- Sigma's backend plus pipeline picker maps to **tool and version picker**: the same rule rendered into ruff config versus flake8 config, or ty versus mypy. This is "config dialects" made visible.

**Challenge.** SIEMs preview against a central data store. Forge's "data" is the local repo plus local session logs, so there is no shared corpus unless the team commits one (as fixtures) or uses the bench repos.

---

## 12. jq play, JSON Schema validators, CUE and Kyverno playgrounds

URLs: https://jqplay.org · https://cuelang.org/play · https://pkg.go.dev/github.com/cue-sh/playground · https://playground.kyverno.io · https://www.jsonschemavalidator.net

- **jq play** (from general knowledge; the search returned nothing): filter, JSON input and output, with flags (`-r`, `-s`, `-c`) as checkboxes, a cheat sheet and share links.
- **CUE playground.** Input on one side and output on the other, with an **input format** selector (CUE, JSON, YAML) and an **output mode** (export to JSON, YAML or CUE, or def). It runs on Go compiled to WASM.
- **Kyverno playground** (from general knowledge; the page text didn't load): panels for policy, resources, **context** (user and admission info), and results per resource with pass or fail. It comes with samples and a share link.
- **JSON Schema validators.** Errors are given with an **instance path and a schema path**.

**Transfers.**
- jq play maps to the **tool output-reader debugger**. The input is real raw tool stdout (ruff JSON, mypy text, eslint JSON). The reader comes from `tools/<tool>.yaml`. The output is the normalised findings Forge produced, and lines or records the reader **dropped or failed to parse are highlighted**. This is the most-needed and least-served debugger.
- The JSON Schema error style (instance pointer plus schema pointer) is already what `forge pack validate` emits with a JSON pointer. The studio should **jump the editor to the pointer** and underline it. That is cheap, and it is the LSP-style experience.
- The Kyverno "context" pane maps to the **facts pane** (the repo facts a `when` reads), and allows editing facts to ask "what if this repo had Django 5?" for **exploration only**.

---

## 13. Prompt and eval UIs: Promptfoo, LangSmith

URLs: https://www.promptfoo.dev/docs/usage/web-ui/ · https://docs.langchain.com/langsmith/run-evaluation-from-prompt-playground · https://docs.langchain.com/langsmith/analyze-an-experiment

- **Promptfoo viewer.** A grid with **test cases as rows and prompts or providers as columns**, and pass or fail per cell with assertion details. Display modes: all, failures, passes, errors, **changed**. There are filters on metrics and metadata, a histogram per prompt, a **scatter plot of prompt A against prompt B per test**, **Compare** (diff against another eval), and human **ratings and comments** that persist into exports and datasets. Viewer state lives in the URL. The config is a YAML file in the repo.
- **LangSmith Playground.** "Test over dataset" runs a prompt over every example. **+Compare** runs several prompt variants on the same dataset, **+Evaluator** adds an LLM-as-judge or code evaluator, and experiments are listed per dataset and compared side by side, with regressions against a baseline.

**Transfers: tuning a capability's "relevant" statements.**
- The **dataset** is logged task texts (the prompts that reached the selector), each labelled "should select" or "should not select" for a capability. The labels live **in the capability's YAML** as cases, like a rule's `match`/`no_match`, so the dataset is in git.
- The **grid** has one row per task text and one column per variant of the relevant statements (current against draft). Each cell holds the selector's verdict and its rationale. The filter "**changed**" is the key view: which tasks flip when the statement is edited.
- Across all capabilities, a **confusion view** shows which capabilities steal each other's tasks.
- Per the project's rules, tests **mock the selector** and never record real API calls. The studio can still call the real selector **interactively** to suggest labels, but committed cases are judged by the mocked path or by a human label. The UI must make this distinction visible ("live selector, not a test").

**Challenge.** This is the only **non-deterministic** surface. It needs N runs per cell, a flip-rate shown as uncertainty, and the result never presented as a pass or fail of the pack test.

---

## Patterns to steal (ranked by value for Forge)

1. **Test cases as live examples next to the rule.** Semgrep and Datadog both do this. Each `match`/`no_match` case is an inline editor with a ✓/✗ badge, and the badge says *which enforcement* fired.
2. **Turn a real finding into a test case in one click.** Semgrep ("Use as test code") and CodeQL ("Copy repository list") both do this. False positive becomes a `no_match` case, and a missed case becomes a `match` case. The UI writes the YAML.
3. **Before/after preview on real code, read-only.** Elastic preview, MRVA and CodeQL history all do this. `forge check --rules <draft>` on the repo, or a corpus of local repos, shows **new, gone and unchanged** findings, and never blocks or writes.
4. **Reason tree with values.** OPA `--var-values` and Kyverno context both do this. For `when` and command guards, show every fact read, its value and its verdict, the same data as `forge explain`.
5. **Coverage colouring.** OPA does this. YAML branches (`when` arms, enforcements, guard clauses) that no case exercises are greyed.
6. **Two-way linked tree view, shown on failure only.** ast-grep, CodeQL, Tree-sitter and AST Explorer all have it. Pattern tree, source tree, and bindings.
7. **Variant columns with a "changed" filter.** Promptfoo and LangSmith do this. Use it for relevant-statement tuning, and also for **tool versions as columns** (Sigma backends, regex101 flavours).
8. **Every docs example opens pre-filled in the playground.** Biome and Grit do this. The docs site and the studio share one renderer and one dump.
9. **Every UI action shows its CLI equivalent.** OPA's publish instructions do this, and it keeps the UI from having powers the CLI lacks.
10. **Publishing is a PR.** Semgrep does this. A project pack becomes a bundled pack through a PR, and nothing goes through a registry server.
11. **Show what a rule compiled to.** Vale's resolved tokens and Sigma's converted query do this. For Forge it is the final tool config fragment, or the exact command line run.

## Anti-patterns (for Forge specifically)

- **The studio holds state.** Saved rules in a server DB, private-by-default, forks with ids (Semgrep, regex101). Forge's source of truth is files in git. The studio is an editor plus a runner, never a store.
- **A browser-only fake engine.** Any re-implementation of matching in JS/WASM drifts from the real tools at real versions. Vale CMS's selling point is "same engine". Forge must call the local `forge` binary.
- **A share link that holds the whole world.** It fits a single file, but a Forge rule depends on its pack, `when`, tools and dialects. Share a git ref or branch plus a rule id instead.
- **Synthetic facts presented as truth.** Editing facts in the Kyverno style is fine as exploration but must be visually flagged, and must never end up in committed test cases unless they are written as fixtures.
- **Zero-hit confusion** (Elastic). A preview context that differs from production silently shows nothing. Forge must show "not run: tool missing / version outside span / `when` false" explicitly, per repo and per enforcement.
- **Hidden judgement.** An "AI suggests whether this rule applies" button contradicts the principle that rules are structural. AI may *propose cases or patterns*, never decide applicability.
- **Grid explosion.** A Promptfoo-style matrix over 720 rules is noise. Scope it to the rule or capability being edited, plus its neighbours.

## New UI ideas for Forge

1. **Rule Workbench** (Semgrep layout, file-backed). On the left is the pack tree, with bundled and project packs and override markers. In the middle is the `rules/<name>.yaml` editor, with `forge pack validate` diagnostics underlined at their JSON pointer. On the right is one card per `match`/`no_match` case. A case is a mini file tree, so `files`/`keys`/cross-file checks work. Each card shows a ✓/✗ badge and chips naming which enforcement fired, with tool and version. Saving writes the YAML and re-runs only this rule's cases. A footer shows the CLI line.

2. **Repo Preview (draft diff).** A "Preview on this repo" button runs `forge check --rules <id>` with the draft against the working tree, and with the committed version, then shows **+new / −gone / =same** findings grouped by file. Each finding has two buttons: "add as `match` case" and "false positive → add as `no_match` case". An optional **corpus mode**, MRVA-style, runs over a list of local repo paths kept in a file. It shows one row per repo with counts, and "not run (why)" in the same table.

3. **`when` Reason Tree.** For a pack or any item, show its condition as a tree, each leaf with the fact read (a file, a manifest entry, a tool version, an env from `pyvenv.cfg`), the **value found in this repo**, and the verdict. Branches no case covers are greyed. This is the visual form of `forge explain`, and the same component appears on the docs page with a "your repo" toggle.

4. **Command-Guard Tester** (OPA input/output). Type or paste a bash line, or pick one from session logs. It shows the **parsed command model** (argv, flags, pipes, `&&`, subshells, redirects, env prefixes) from `commands/*.yaml`, then each policy that looked at it, with the clause that matched and the verdict (allow, deny or ask, plus the message the agent sees). The button "Pin as test case" writes the line and the expected verdict into the policy's cases. Fuzz chips show near-variants (`rm -rf` → `rm -r -f`, `sudo rm …`, `bash -c "rm …"`) and their verdicts, to surface bypasses.

5. **Output-Reader Debugger** (jq play for tool output). Pick a tool and version, then paste or capture raw stdout and stderr, or take the last real run from the repo. On the left is the raw output with each record coloured by which reader rule parsed it, and **unparsed lines in red**. On the right are the normalised findings (code, file, span, message) as Forge sees them. A version slider re-checks the reader across the tool's declared span. Saving a capture makes it a fixture.

6. **Version-Span Matrix** (Sigma backends / regex101 flavours). For one rule, columns are the tool versions in its span (and dialects, such as ruff against flake8 config), and rows are the cases. Cells show the verdict, or "steps aside: code newer than tool". A **"what Forge writes"** pane shows the exact config fragment generated for the selected column, which is the compiled view.

7. **Relevance Tuner** for capability "relevant" statements (Promptfoo and LangSmith). Rows are logged task texts plus labelled cases from the capability YAML. Columns are the current statements and a draft. Cells show the selector's pick and its rationale. Views are "changed", "false picks" and "misses", plus a **confusion strip** of which other capability won that task. It is clearly badged "live selector, non-deterministic, N runs". The committed cases stay labels that the mocked test path checks.

8. **Session Replay** (`danger pr` for agent sessions). Pick a recorded session, and the draft pack's guards, rules and behaviours are re-evaluated over its logged tool calls and edits, on a timeline: "would have blocked here", "would have warned here", "would have injected capability X here". Nothing re-runs the agent. It answers "what would this rule have done last week".

9. **Four-Layer Status Strip** (Datadog's testing layers). On every rule or capability page, docs and studio alike: **cases** (pass/total and coverage %) · **repo preview** (hits now) · **bench/e2e** (fired in N runs) · **sessions** (fired N times, with M overrides by the agent or user). The weakest layer is highlighted.

10. **Open in Studio / Propose Upstream.** Every docs-site rule page gets "Open in studio" (the local studio loads the rule from the bundled pack and offers "override in `.forge/packs/`", which copies the file). Every project pack gets "Propose upstream", which writes a branch and opens a PR with the cases attached. Git is the registry.

## Alternative paradigms worth noting

- **No studio: editor plus LSP.** A Forge language server for pack YAML gives diagnostics at the JSON pointer, hover showing `forge explain`, code lenses "▶ run cases / ▶ preview on repo" above each rule, and inline ✓/✗ on case lines. This is the CodeQL approach (VS Code is the studio). It gives the least new UI, and Forge's "UI edits files" requirement comes free.
- **Notebook.** One pack becomes a notebook: cells are cases, previews and reason trees, and the output is regenerated. It is good for review, but awkward because the files are YAML, not a notebook format.
- **The docs site is the studio.** Astro pages already render every rule from `pack dump`. Add a local-mode toggle that talks to `forge` on localhost and the page gains Run, Preview and Explain. This means one renderer and no second app.
- **Agent-authored, human-reviewed.** Claude drafts the rule and cases from a finding, and the human sees only the workbench diff plus the four-layer strip. Semgrep's assistant and Vale CMS's "rule the assistant proves compiles" point this way. The UI's job becomes **review**, not authoring.

## Key challenges (summary)

1. **Real tools, locally.** No browser-only engine. The studio is a front end to the local `forge` binary (served from the docs site in local mode, or as `forge studio`).
2. **Files, not state.** Every save is a YAML write in the working tree, and every "share" is a git ref. Overrides are copies into `.forge/packs/` and must be shown as such.
3. **Determinism.** Rules, guards and `when` are deterministic and replayable. The selector is not, so it gets its own visibly different surface and is never mixed into pass/fail.
4. **Environment-dependence.** Previews depend on the tool versions and installs in each repo. "Not run, and why" must be a first-class result everywhere.
5. **Multi-file and cross-file cases.** Single-file playgrounds don't carry over directly, so cases need a mini file tree.
6. **Scale.** About 260 packs and 720 rules. Views must be scoped to one rule or pack and its neighbours, with corpus runs opt-in.
