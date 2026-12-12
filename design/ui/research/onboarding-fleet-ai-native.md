# Onboarding, fleet views and AI-native UIs — research for Forge

Scope: three areas. (1) Tools that give a new developer a map of an unfamiliar codebase, and whether Forge's norms + catalogues + active packs should render as a human "project handbook". (2) Multi-repo / fleet views and how they get data without phoning home. (3) Generative / AI-native UIs, and whether a person-facing UI built on the fly by Claude from `forge status --json` holds up.

Research date: 2026-12-12. Sources are mostly vendor docs and blogs; vendor claims are marked as such.

---

## 1. Onboarding and human knowledge from the same sources

### DeepWiki / Devin Wiki
- URLs: https://docs.devin.ai/work-with-devin/deepwiki · https://www.marktechpost.com/2025/04/27/devin-ai-introduces-deepwiki-a-new-ai-powered-interface-to-understand-github-repositories/ · criticism: https://forum.openwrt.org/t/important-consideration-deepwiki-ai-generated-docs-may-contain-inaccuracies/249471 · https://zeli.app/en/story/48930871
- UI: auto-indexed wiki per repo; architecture diagrams and flowcharts; every page links back to source files; "Ask" box for Q&A over the repo. Steering file `.devin/wiki.json` (`repo_notes`, `pages`) committed in the repo.
- Failure record (the important part): maintainers (OpenWrt, LibreOffice thread on HN) report confident hallucinations — wrong config options, a build system the project never used; pages not regenerated after the repo changes, so they go stale fast; coverage biased toward whatever already has code docs.
- Transfers to Forge: source links on every statement; a committed steering file is the same idea as forge.yaml.
- CHALLENGE: DeepWiki is the exact anti-model for a Forge handbook. Its prose is *inferred*; Forge's norms are *decided and enforced*. A Forge handbook only earns trust if every line is traceable to a pack item + a detection fact + (if relevant) a forge.yaml decision, and if it is regenerated from the same run that writes the agent's setup (same lock hash). No model-written prose in the handbook body.

### Swimm (Smart Tokens + Auto-sync)
- URLs: https://swimm.io/blog/how-does-swimm-s-auto-sync-feature-work/ · https://smashingmagazine.com/2023/01/swimm-code-documentation-streamlined/
- UI: docs stored in repo; "Smart Tokens" bind words in a doc to a symbol/path; a CI/GitHub App checks on each PR whether bound tokens changed and either auto-updates or flags the doc for review.
- Transfers: the *binding* idea — a handbook entry about "fixtures in tests/conftest.py" should be bound to the fact that produced it, so a change in the fact changes the page.
- CHALLENGE: Swimm still maintains human-written docs beside code and needs sync machinery to stop drift — the owner's rule says don't maintain docs at all. Forge needs no sync: the handbook is a pure function of (packs, detected facts, forge.yaml). If you ever need "auto-sync", you have built the wrong thing.

### Backstage TechDocs + Software Catalog
- URLs: https://backstage.io/docs/features/techdocs/how-to-guides · https://backstage.io/docs/integrations/github/discovery
- UI: per-component docs tab (MkDocs, markdown beside code, `backstage.io/techdocs-ref: dir:.`); catalog pages per entity with owner, lifecycle, relations, plugins as tabs. Discovery crawls a GitHub org for `catalog-info.yaml` — no agent in the repos.
- Transfers: "docs tab on the entity" — Forge's unit (a monorepo package) is the entity; the handbook is that unit's tab. Org discovery by reading a committed file is exactly how a fleet view could read `forge.lock`.
- CHALLENGE: TechDocs is docs-like-code, but the docs are still hand-written and rot like any wiki. Its value is in the *placement* (next to the entity), not the content model.

### CodeSee maps & tours; CodeTour (VS Code)
- URLs: https://learn.codesee.io/divide-and-conquer-developer-onboarding-with-tours/ · https://github.com/vsls-contrib/code-tour · https://github.com/coder/code-server/pull/2412
- UI: dependency maps of folders/files; "tours" = ordered steps pinned to file+line, committed as `.tours/*.tour` JSON; on clone, VS Code offers "start the tour".
- Transfers: an ordered, *stepped* walk is better for a newcomer than a reference page. A Forge tour could be generated: "1. This unit is Python, managed by uv (pyproject.toml:3). 2. Tests: pytest, fixtures here (catalogue). 3. These rules are on; this one is personal-off."
- CHALLENGE: hand-authored tours rot like docs (line anchors move). Generated tours must anchor to facts Forge already found (file + reason), never to line numbers someone typed.

### VS Code walkthroughs (and JetBrains feature tours)
- URLs: https://code.visualstudio.com/api/ux-guidelines/walkthroughs · https://code.visualstudio.com/api/references/contribution-points (contributes.walkthroughs)
- UI: multi-step checklist with media; each step ticks itself off via `completionEvents` (`onCommand:`, `onSettingChanged:`, `onContext:`, `extensionInstalled:`, `onView:`). JetBrains ships comparable IDE-feature tours (not project-specific; not researched in depth).
- Transfers: **self-completing checklist driven by observable state.** Forge can do this deterministically: "personal decisions made? user level applied? preferred toolchain on? hooks installed?" each step ticks from `forge status`, not from clicks.
- CHALLENGE: walkthroughs teach a tool, not a project. Keep Forge's checklist about *this repo's setup state*, not about learning Forge.

### Sourcegraph Deep Search / Cody; Greptile
- URLs: https://sourcegraph.com/docs/deep-search · https://sourcegraph.com/blog/deep-search · https://greptile.com/learning · https://www.greptile.com/docs/code-review/key-features
- UI: Deep Search answers natural-language questions agentically and lists **exactly which searches ran and which files were read** as sources; docs admit it samples and is not exhaustive. Greptile builds a repo graph, reads existing CLAUDE.md/AGENTS.md as rule context, and *auto-discovers rules* from review comments (vendor claim).
- Transfers: the "show your sources/queries" panel is the right shape for any explanation Forge surfaces. Greptile's "suggest a rule from repeated review comments" maps to a Forge capability: propose a pack/forge.yaml decision — but as a proposal, never an inferred rule.
- CHALLENGE: Greptile's learned rules violate "rules are structural" — they decide applicability by inference. Forge must refuse that pattern; only the *proposal* step may be model-assisted.

### Mintlify Autopilot
- URLs: https://www.mintlify.com/docs/autopilot · https://thenewstack.io/mintlify-autopilot-docs-agents/
- UI: always-on agent watches code repos, opens a docs PR on its own branch, requests review from the code owner; a run with nothing to update opens nothing.
- Transfers: "no change → no PR, no noise" is a good rule for any Forge regeneration (`forge sync` writing nothing when nothing changed; a handbook diff only when facts changed).
- CHALLENGE: model-written docs PRs are still docs maintained beside code, with reviewer fatigue as the drift-control. Not Forge's model.

### ADR viewers (log4brains)
- URLs: https://github.com/thomvaill/log4brains · https://thomvaill.github.io/log4brains/adr
- UI: markdown ADRs in repo → static site with timeline, search, status (accepted / superseded), built in CI.
- Transfers: forge.yaml decisions ARE decision records: "rule X: off (project) — reason". A timeline of forge.yaml changes from `git log` (who turned what off, when, why) is an ADR log Forge gets for free.
- CHALLENGE: ADR value comes from the *reason* text. If forge.yaml lets people turn rules off without a reason, the timeline is empty. Consider making the reason a required field for `off` (structural, deterministic).

### Verdict on the "living project handbook"
Valuable, *if* it is a projection, not a document. What none of the tools above have: a guarantee that the human page and the agent's instructions come from the same build. Forge has that (forge.lock). The handbook's selling line: "**This is what the agent was told, and what CI enforces — nothing else.**" Pitfalls: (a) generic pack prose ("use pytest fixtures") reads as boilerplate — lead with repo-specific facts and catalogues, demote generic norms; (b) notes for the person must be visibly separate and never written into the agent's files; (c) staleness — stamp every page with lock hash + Forge version and show "out of date vs. working tree" if the lock doesn't match.

---

## 2. Fleet / multi-repo views

### Sourcegraph Code Insights
- URLs: https://sourcegraph.com/docs/code-insights · https://sourcegraph.com/docs/code-insights/references/common-use-cases
- UI: line charts of any search query over N repos; "detect and track" series auto-split by captured value (e.g. version string) → which versions are in use; **backfilled from git history**, so a new insight immediately has a trend.
- Data without phoning home: it searches code that's already indexed; nothing reports in.
- Transfers: a fleet chart "repos per Forge version" or "repos on ruff vs flake8" is just a capture-group over committed `forge.lock` files. Backfill from git history gives a migration trend on day one.
- CHALLENGE: needs a search index (Sourcegraph). Forge's equivalent must work with just `git` + GitHub API, or a folder of clones.

### Backstage Software Catalog + Soundcheck
- URLs: https://backstage.spotify.com/docs/plugins/soundcheck/core-concepts · https://backstage.spotify.com/docs/plugins/soundcheck/core-concepts/tracks · https://backstage.spotify.com/docs/plugins/soundcheck/core-concepts/tech-health
- UI: **tracks → levels → checks → certifications**; per-entity tab; Tech Health dashboard with pass rate aggregated by check / track / entity / team, filterable, CSV export; Tech Insights for leadership with % compliance per campaign. Checks defined in YAML or a no-code UI.
- Transfers: "preferred toolchain" is a track with levels (L1 on ruff, L2 on ty, L3 on uv). Each check is a fact in forge.lock. Aggregation by *team* needs ownership — read CODEOWNERS, don't invent an owner model.
- CHALLENGE: Soundcheck's checks run against a portal's collected facts; levels can become gamified vanity. Forge must avoid "score" framing for rules that are legitimately off (a project off with a reason is not a failure).

### Cortex / OpsLevel scorecards
- URLs: https://docs.cortex.io/standardize/scorecards/create · https://docs.opslevel.com/docs/scorecards · https://www.opslevel.com/resources/how-to-set-up-your-service-maturity-rubric
- UI: rubric of checks by category × level; campaigns with deadline, notifications, progress; scorecards-as-code (GitOps).
- Transfers: a "campaign" = a time-boxed move (e.g. "all repos to Forge ≥ 0.9 / ruff by Q1") with a progress bar over repos.
- CHALLENGE: these are SaaS that ingest everything. Forge: the campaign definition is a file in an org repo; progress is computed by reading the fleet's committed locks.

### Spotify Fleet Management / Fleetshift
- URLs: https://engineering.atspotify.com/2023/4/spotifys-shift-to-a-fleet-first-mindset-part-1 · https://engineering.atspotify.com/2023/5/fleet-management-at-spotify-part-3-fleet-wide-refactoring · https://backstage.spotify.com/fleetshift · https://infoq.com/news/2026/10/spotify-ai-quality-controls
- UI/mechanism: a "shift" = a container run against each repo producing a diff; **diffs inspectable before any PR**; roll out to a subset first; automerge on green CI; >2.5M automated PRs; InfoQ 2026 reports a dependency bump that passed checks and broke prod → adding safeguards/rollback.
- Transfers: the fleet view should end in an action: "open `forge sync` PRs for the 7 repos behind" with a preview of each diff and canary subset.
- CHALLENGE: automerge at scale needs real confidence; Forge's own lesson (version spans, declared failures) says per-repo tool versions differ. Canary-first + per-repo diff preview is mandatory, not optional.

### Renovate Dependency Dashboard / Mend developer portal
- URLs: https://docs.renovatebot.com/key-concepts/dashboard/ · https://docs.renovatebot.com/mend-hosted/hosted-apps-config/
- UI: **one pinned issue per repo** listing pending / rate-limited / errored updates, with checkboxes that trigger actions; Mend portal shows per-org → per-repo job logs.
- Transfers: the "status issue in the repo itself" pattern needs no server — a GitHub Action can keep a "Forge status" issue updated per repo, and the issue *is* the inbox. Checkbox-as-command is a nice no-server control surface.
- CHALLENGE: per-repo issues don't aggregate; Renovate's org view lives on Mend's servers. Forge's aggregate must be computed client-side from the per-repo artifacts.

### GitHub org security overview; org rulesets + custom properties
- URLs: https://docs.github.com/en/code-security/concepts/security-at-scale/about-security-overview · https://docs.github.com/en/enterprise-cloud@latest/organizations/managing-organization-settings/managing-rulesets-for-repositories-in-your-organization · https://wellarchitected.github.com/library/governance/recommendations/managing-repositories-at-scale/rulesets-best-practices/
- UI: **Coverage** view (which feature enabled on which repo) vs **Risk** view (alerts); rulesets in **Evaluate mode** show on Rule Insights what *would* have been blocked; repos targeted by **custom properties** (e.g. tier=production).
- Transfers: (a) split "coverage" (is Forge installed, which packs, which version) from "outcomes" (rule hits in CI); (b) **evaluate mode** = a Forge rule set to "report" before "enforce", with a "would have blocked" log from CI; (c) target fleet policies by repo property instead of lists.
- CHALLENGE: evaluate-mode insights require a central collector. For Forge: CI uploads a JSON artifact; the fleet tool downloads artifacts via GitHub API on demand. No Forge endpoint.

### OpenSSF Scorecard / Allstar / Repolinter
- URLs: https://github.com/ossf/scorecard · https://raw.githubusercontent.com/ossf/allstar/main/README.md · https://todogroup.github.io/repolinter
- Mechanism: Scorecard runs as a CLI or Action against a repo via the GitHub API. Note: the public BigQuery dataset is gone, and the hosted Allstar app is retired — self-hosting only. Allstar config is an **org `.allstar` repo + per-repo override, overrides only if the org allows them**. Repolinter rulesets `extends` a URL/file (≤20 deep).
- Transfers: org-level defaults in a dedicated org repo with explicit "may repos override?" is a clean model for a team's shared forge.yaml baseline. And a hosted central service dying while the CLI lives on backs Forge's no-server stance.
- CHALLENGE: Allstar's "org repo + override" adds a layer of indirection Forge's flat forge.yaml doesn't have yet; only add it if fleets ask.

### Nx Cloud / Turborepo run summaries
- URLs: https://nx.dev/blog/nx-cloud-release-introducing-enterprise-task-analytics · https://vercel.com/changelog/turborepo-run-summary-is-now-available
- UI: per-run timeline, cache hit/miss per task, p50/p95 durations; Turborepo `--summarize` writes a JSON run summary locally (`.turbo/runs/`) that a dashboard can read.
- Transfers: **the local JSON summary file is the contract**; dashboards are optional consumers. Forge's `forge status --json` / a CI summary artifact is the same move.
- CHALLENGE: Nx Cloud is opt-in telemetry with a server; only the "local summary file" half matches Forge.

### How fleet data is gathered without phoning home (summary)
| Source | Who pulls | Forge equivalent |
|---|---|---|
| Committed file crawl (Backstage discovery) | portal reads `catalog-info.yaml` via GitHub API | read `forge.lock` + `forge.yaml` from default branches |
| Code search over index (Sourcegraph) | search index | `git` clones / `gh api` contents |
| CI artifact (Turborepo summary, Scorecard Action SARIF) | CI writes, dashboard downloads | CI uploads `forge-status.json` artifact |
| In-repo status issue (Renovate) | bot writes issue | Action maintains a "Forge status" issue |
| Git history backfill (Code Insights) | history | `git log -p forge.lock` for trends |

---

## 3. AI-native / generative UIs

### Claude artifacts / Claude Code `/insights`
- URLs: https://blog.vincentqiao.com/en/posts/claude-code-insights/ · https://www.ssw.com.au/rules/use-claude-insights (third-party; no official doc found)
- UI: `/insights` reads local session logs and writes a self-contained HTML report (usage, friction, CLAUDE.md suggestions) that opens in the browser; processing described as local.
- Transfers: precedent for "Claude produces a one-off HTML page from local data". Forge-shaped variant: `forge status --json` → Claude renders a page for the person.
- CHALLENGE: third-party reports disagree on details (path, model), a symptom of non-deterministic generated reports. Two runs = two pages.

### Vercel AI SDK generative UI; Google A2UI
- URLs: https://sdk.vercel.ai/docs/advanced/rendering-ui-with-language-models · https://app.unpkg.com/ai@7.0.173/files/docs/04-ai-sdk-ui/04-generative-user-interfaces.mdx · https://developers.googleblog.com/en/introducing-a2ui-an-open-project-for-agent-driven-interfaces/ · https://github.com/google/A2UI
- Pattern: the model doesn't write UI code; it **calls tools whose typed results map to pre-built components** (AI SDK). A2UI goes further: the agent emits declarative JSON against a **client-owned component catalog** — "the catalog is the trust boundary"; payload is data, not code. AI SDK's RSC `streamUI` remains experimental; recommended path is tool results → your components.
- Transfers (key finding): **"UI built on the fly" should mean the model chooses and arranges from a fixed catalog of Forge views, filled with data from `forge status --json`, never model-written numbers.** The model picks *which* view (rule detail, unit map, version spans) and in what order for the question asked; components render the real values.
- CHALLENGE: a fully free-form artifact (model writes HTML with data inlined) invites transcription errors — a wrong count or a rule shown "on" that is off. Catalog + data binding eliminates that class.

### "Chat with your config": Datadog Bits, Pulumi Copilot/Neo, Terraform MCP
- URLs: https://www.datadoghq.com/blog/introducing-bits-chat.md · https://www.datadoghq.com/blog/dash-2026-new-feature-roundup-ai.md · https://www.pulumi.com/blog/cli-ai-extensions/ · https://hashicorp.com/blog/terraform-mcp-server-is-now-generally-available
- UI: Bits builds a dashboard/widget from a prompt (choosing metrics itself) and explains queries; Pulumi had an "explain" option in the `preview/up` menu summarising pending changes (now folded into Neo); HashiCorp exposes plan details via an MCP server so *any* assistant can explain the plan — "the agent proposes, Terraform governs".
- Transfers: Terraform's split is the right one for Forge — **Forge owns the facts and the decision; the model only narrates them**. An `explain` affordance next to a deterministic artifact (plan ↔ `forge status`) is a well-understood UX.
- CHALLENGE: explanations of *why* a rule applies must not be generated — Forge already has the reason (detection fact + pack item). The model may rephrase it for a reader, but the UI must show the raw reason next to any prose.

### Copilot "explain", Cursor / Claude "why does this lint fire", Warp / Raycast AI commands
- (Not individually fetched; well-known patterns.) UI: inline "explain" on a diagnostic or diff; command palettes that run a saved prompt over the current context.
- Transfers: a Forge rule hit in a session or CI already carries rule id + pack + reason; "explain" should first show that deterministic payload, with optional LLM narrative under it.
- CHALLENGE: models explaining lints routinely invent rationale ("this rule exists because…"). Pack items should ship their rationale as data, so the explanation is quoted, not generated.

### Evaluation: person-facing UI built on the fly by Claude from `forge status --json`
Worth doing, in this shape:
1. **Deterministic data, generative layout.** `forge status --json` (schema-versioned) is the only data source. Claude selects/arranges views from a small fixed component set; every number and state is bound from JSON, never retyped.
2. **Reproducible baseline.** A static `forge report` HTML (no model) exists for CI and for diffing; the on-the-fly page is a lens over the same JSON, not a replacement.
3. **Notes isolation.** The person-facing session that renders the page must not be the coding agent's context — or the page must be built from a JSON view that excludes notes when generated inside the agent's session. Simplest: notes are only in the person UI; the JSON the agent can read omits them (`--for agent` vs `--for person` is a projection, not a knob for tests).
4. **No phone-home.** Rendering via a local Claude session/artifact is the person's choice; Forge itself makes no calls.
5. **Show provenance.** Every panel shows "from forge.lock @ <hash>, Forge <ver>, generated <time>", and flags drift if the working tree differs.

---

## Patterns to steal
1. Every statement links to its source (DeepWiki, Deep Search) — in Forge: pack item + detection fact + file.
2. Self-completing checklist from observable state (VS Code `completionEvents`).
3. Committed steering file + org-level baseline with explicit "may override" (`.devin/wiki.json`, Allstar `.allstar`).
4. Tracks → levels → checks; aggregate by check / repo / team; CSV export (Soundcheck).
5. Coverage view separated from outcomes view (GitHub security overview).
6. Evaluate mode with "would have blocked" log before enforcing (GitHub rulesets).
7. Detect-and-track version series, backfilled from git history (Code Insights).
8. In-repo status issue with checkbox commands (Renovate dashboard).
9. Local JSON run summary as the contract; dashboards are optional readers (Turborepo).
10. Preview diffs + canary subset before fleet-wide PRs (Fleetshift).
11. Model chooses from a component catalog; data bound, not generated (A2UI, AI SDK tool→component).
12. "Agent proposes, tool governs" (Terraform MCP).
13. Nothing changed → no PR, no page churn (Mintlify Autopilot).

## Anti-patterns
- Inferred prose presented as authoritative, not regenerated on change (DeepWiki record).
- Docs maintained beside code plus sync machinery to stop drift (Swimm).
- Rules learned/inferred from behaviour and auto-applied (Greptile auto rules) — violates "rules are structural".
- Central telemetry as the only path to a fleet view (Nx Cloud, Mend portal, retired Scorecard BigQuery / hosted Allstar show central services die).
- Vanity scores that count a reasoned "off" as failure (scorecard culture).
- Free-form model HTML with retyped numbers.
- Generic boilerplate first ("use fixtures") burying the repo-specific facts.
- Model-written "why this rule exists".

## New UI ideas for Forge
1. **Handbook from the lock** — `forge handbook`: static HTML/markdown per unit built from the same run as the agent setup; sections: Stack (detected, with file evidence) · How we do things (norms, repo-specific first) · What we already have (catalogues) · What's enforced where (session/commit/CI) · Decisions (forge.yaml with reasons). Footer: lock hash, Forge version, drift badge.
2. **"What the agent was told" diff view** — side by side: human handbook paragraph ↔ exact norm file text the agent reads, proving they're the same source. Notes appear only on the human side, visibly marked "never sent to the agent".
3. **Generated first-day tour** — ordered steps anchored to Forge facts (not line numbers), exportable as a CodeTour `.tour` file so it opens in VS Code.
4. **Setup checklist that ticks itself** — user level applied, personal decisions made, hooks active, preferred toolchain status; each item a fact from `forge status`.
5. **Decision timeline** — `git log` over forge.yaml rendered as an ADR-style timeline: rule, on/off, scope, reason, author, commit. Optionally require `reason:` for `off`.
6. **Fleet table from committed locks** — `forge fleet <org|dir>` reads default-branch `forge.lock`/`forge.yaml` via `gh api` or local clones: rows = repos, columns = Forge version, packs, tool pins, preferred-toolchain level, # rules off (with reasons on hover). No endpoint; CSV export.
7. **Version detect-and-track** — fleet chart "repos per Forge version / ruff vs flake8 over time", backfilled from `git log -p forge.lock`.
8. **Preferred-toolchain track** — Soundcheck-style levels (e.g. ruff → ty → uv) per repo; a reasoned `off` shows as "declined (reason)", not red.
9. **Evaluate mode for new rules** — a rule can be `report` before `project`; CI uploads `forge-status.json` artifact; fleet view shows "would have blocked N times in 14 days" before anyone switches it on.
10. **Fleet move with preview** — from the fleet table, "bring these 7 repos to Forge X": generate per-repo `forge sync` diffs, run on a canary subset first, then open PRs; no automerge by default.
11. **Repo status issue** — optional Action keeping one "Forge status" issue per repo (version, drift, rules off, pending moves) with checkbox commands (e.g. "[ ] open sync PR").
12. **Lens, not author: Claude-rendered views** — a fixed catalog of Forge view components (unit map, rule card, version spans, catalogue list); Claude, in the person's session, answers "why is mypy still here in api/?" by picking the rule card + version-span view bound to `forge status --json`, with the raw reason shown under any prose and a provenance footer.

## Open questions for the owner
- Should `off` require a reason (makes the decision timeline and fleet view meaningful)?
- Is a fleet view in scope for the CLI (`forge fleet`) or a separate reader of committed files?
- Is "evaluate/report mode" a new decision value beside project/personal/off, or out of scope?
