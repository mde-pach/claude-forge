# UI research: upgrades, migrations and dependency health

Domain: how existing tools show an upgrade plan, risk, batching, progress and approval, and how
they hand migration work to an AI. Each section lists what transfers to Forge and a challenge.

Context recap (Forge): packs declare tools, version spans ("verified" newest release), preferred
tools (black→ruff format, mypy→ty, pip/poetry→uv, flake8/isort→ruff) and release moves
(pydantic 1→2, Django → latest, ESLint 8→9) as a migration block (official doc link + mechanical
steps). Forge never installs packages and never changes a value the project set. A setup that
needs packages *waits*; the person or the agent migrates, then Forge re-plans and verifies.

Research date: 2026-12-12. Items marked *(unverified)* come from memory or secondary sources and
were not checked against a primary page during this pass.

---

## 1. Renovate: Dependency Dashboard and Merge Confidence

URLs:
- https://docs.renovatebot.com/key-concepts/dashboard/
- https://docs.renovatebot.com/merge-confidence/
- https://docs.renovatebot.com/configuration-options/ (`dependencyDashboard*`, `prConcurrentLimit`, `prHourlyLimit`, `groupName`, `minimumReleaseAge`, `schedule`)

UI features:
- **The dashboard is a pinned issue in the repo**, not a web app. It is rewritten by the bot on
  every run. Sections (from the live dashboards; the docs page names only some): *Repository
  problems*, *Pending Approval*, *Awaiting Schedule*, *Rate-Limited*, *Pending Status Checks*,
  *Errored*, *Edited/Blocked*, *Open*, *Ignored or Blocked*, *Deprecations* (table: Datasource /
  Name / Replacement?), *Vulnerabilities* (OSV summary), *Detected dependencies* (collapsible tree
  per manager and file).
- **Checkboxes are the control surface.** Ticking a box under *Pending Approval* creates the PR;
  under *Rate-Limited* forces it now; under *Ignored* re-opens a closed update; a "rebase all"
  / "create all" box at the end. The issue is both report and remote control, with zero new UI.
- **Approval gating by class**: `dependencyDashboardApproval` per update type (e.g. only majors) or
  per package rule; the docs warn against requiring approval for everything because the
  dashboard then needs constant attention. Security fixes bypass approval.
- **Pacing**: `prConcurrentLimit` (default 10), `prHourlyLimit`, `schedule` ("before 6am on
  monday"), `minimumReleaseAge`, grouping (`groupName`, presets like "all non-major").
- **Merge Confidence badges** on each PR: *Age*, *Adoption* (% of Renovate users of this package on
  this release, weighted), *Passing* (% of updates to this release with passing tests),
  *Confidence* (Low / Neutral / High / Very High). Low = likely breaking (often major); Neutral =
  not enough data.
- **Abandonment / deprecation detection** surfaced in the same issue, with a "Replacement?"
  column: the dashboard already says "this package has a preferred successor".

Transfers to Forge:
- A **Forge dashboard issue** (or a section in a single long-lived issue) generated from `forge plan`
  output: *Waiting setups* (needs packages the project hasn't declared), *Preferred moves available*
  (black→ruff format, …), *Release moves* (pydantic 1→2), *Inactive rules* (tool outside span),
  *Codes needing a newer release*, *Detected stack* (the equivalent of "Detected dependencies":
  which packs apply where).
- Checkbox = "hand this move to the agent" (opens a PR from a Claude Code run) or "snooze".
- The *Replacement?* column is exactly Forge's `preferred:` field; Renovate proves the concept is
  legible in a table.
- Confidence semantics map to Forge's own deterministic facts, not crowd data: "verified" (the
  newest release Forge tested), "in span", "outside span". That is a better-grounded badge than
  adoption statistics.

Challenge:
- Renovate's checkbox *does the change itself* (bumps a version). Forge must not install or edit
  project values. A Forge checkbox can only **request** work: dispatch the agent, or mark intent.
  The issue must say clearly who acts.
- Dashboards rot into noise: long "Ignored" lists, people stop reading. Renovate's own advice
  against "approve everything" is the warning. Forge should show few items, ordered, with a
  single "next move".
- Writing to an issue requires a token and a CI job; Forge is a local CLI. The issue is a
  rendering target, not the source of truth.

## 2. Dependabot

URLs:
- https://docs.github.com/en/code-security/dependabot/dependabot-version-updates/configuration-options-for-the-dependabot.yml-file
- https://docs.github.com/en/code-security/dependabot/working-with-dependabot/managing-pull-requests-for-dependency-updates *(comment commands; unverified this pass)*

UI features:
- One PR per dependency by default; **groups** (`patterns`, `exclude-patterns`, `update-types`
  minor/patch/major, `dependency-type`, `applies-to` version vs security) combine updates.
- **Cooldown** (default 3 days; per semver level) delays fresh releases.
- **Conversation-as-control**: `@dependabot rebase`, `recreate`, `ignore this major version`,
  `ignore this dependency`. The PR thread is the UI. Ignores persist and are listed.
- Release notes, changelog and commits embedded in the PR body; a compatibility score badge
  (historical CI pass rate) on security PRs.

Transfers:
- Comment commands on a Forge PR comment: `@forge snooze ruff-format`, `@forge hand to agent`.
  Cheap, discoverable, no app.
- "Ignore this major version" ≈ Forge's need for the project to say "we stay on pydantic 1 for
  now": that is a **project decision** Forge should record and respect, not re-propose.

Challenge:
- PR-per-update is the canonical cause of **upgrade fatigue**. Forge moves are larger (tool
  replacement, framework release), so one PR per move is right, but they must be rare and batched
  by intent, not by package.
- Ignoring via chat hides the decision outside the repo config. Forge should write the decision
  where the person owns it (their config), and only if they ask; Forge never edits it itself.

## 3. Moderne / OpenRewrite

URLs:
- https://docs.moderne.io/hands-on-learning/introduction/module-4-devcenter
- https://docs.moderne.io/hands-on-learning/spring-boot-migration/module-1-migration-assessment
- https://docs.openrewrite.org/recipes/devcenter/devcenterstarter
- https://docs.openrewrite.org/running-recipes/data-tables (page body did not render in fetch)

UI features:
- **Recipes** are declarative, composable YAML (a migration recipe = list of smaller recipes).
  The same shape as Forge's migration block, but executable.
- **Dry run → results → commit**. Results show diffs per repo and **data tables** (structured
  rows the recipe emits: e.g. "dependencies found", "Spring Boot version per repo", "source files
  with errors"), downloadable as CSV/Excel.
- **DevCenter**: organization dashboard of **cards**, each card = one upgrade campaign (Java 25,
  Spring Boot 3, Jackson 2→3). Each card shows % of repos at target and a **parliament chart**
  colored green/yellow/red by distance from target; hovering highlights a category. A
  **Dry Run** button on the card runs its upgrade recipe (or opens last results). A security
  card with a radar chart; *Fix* → *Dry Run*.
- Cards are **configured by a recipe** (`LibraryUpgrade` with `cardName`, patterns,
  `upgradeRecipe`). The dashboard is itself data-driven, no bespoke UI code per card.
- Assessment flow: baseline the distribution, group repos into upgrade batches by current
  version, re-visit after each batch.

Transfers:
- **"Distance to target" as the progress unit**: green (on preferred tool, in verified span),
  yellow (on legacy tool but move documented), red (outside span / rules inactive). Works for one
  repo too: per *directory/project* in a monorepo, per *pack*.
- Cards driven by pack data: every `preferred:` and release-move in a pack becomes a card with
  zero UI code, matching the "next tool = tool file + tests, zero Rust" principle.
- Data tables → Forge's plan is already structured; expose it as JSON/CSV so any UI (issue,
  web, TUI) renders the same rows.

Challenge:
- Moderne *applies* changes; Forge must not. Forge's "Dry Run" equivalent is the **plan** (what
  would become active if the move happened), not a diff to the project.
- Fleet framing (many repos) is not Forge's primary unit; most Forge users have one repo. A
  parliament chart of "40 repos" becomes "7 subprojects / 12 packs" — less dramatic, still useful
  in monorepos.

## 4. Codemod.com

URLs (official pages not fetched; mirrors/indexes only):
- https://docs.codemod.com/introduction *(secondary mirror read)*
- https://codemod.com/registry *(unverified this pass)*

UI features *(partly unverified)*:
- **Registry** of codemods per framework/version (Next.js, React 19, etc.), each with
  before/after examples, test fixtures and run counts.
- **Insights**: dashboards counting occurrences of a code pattern over time ("usages of deprecated
  API X") → burndown as the codemod campaign proceeds.
- **Campaigns**: run a codemod package across repos with central tracking; roles Admin / Member /
  Viewer. AI step ("Codemod AI") fills the gap where the deterministic transform can't.

Transfers:
- **Pattern-count burndown** is a deterministic, structural progress measure: number of
  `@validator` uses left, number of `# type: ignore[mypy-code]`, number of `black`-only config
  keys. Forge could count via the very tools it drives (ruff rule hits for pydantic v1 idioms,
  e.g. ruff/`UP` codes) and chart that per move.

Challenge:
- Counting patterns is "engine decides" if Forge writes the matchers in Rust. It must come from
  packs (declared check commands) or from tool output, per the "rules are structural" principle.

## 5. Angular `ng update` and update guide

URLs:
- https://angular.dev/update-guide
- https://angular.dev/cli/update *(unverified this pass)*

UI features:
- The guide is a **form**: From version / To version / Application complexity (Basic, Medium,
  Advanced) / Other dependencies (ngUpgrade, Angular Material, Windows) → "Show me how to update!".
  Output (from use; not in fetched text): three phases *Before you update*, *During the update*,
  *After the update*, each a checklist; items filtered by complexity so beginners see less.
- `ng update` with no args lists packages that have updates and the exact command; with a
  package it bumps and runs **migration schematics** shipped by the library, printing each
  migration and what it changed. `--migrate-only --from=X` re-runs migrations.
- **Library-owned migrations**: the package author ships the migration with the release.

Transfers:
- **Complexity filter** = audience filter: show only mechanical steps first; reveal manual,
  judgement-heavy steps on demand. Forge's migration block could tag steps `mechanical` vs
  `judgement`.
- **Before / During / After** structure fits Forge exactly: *Before* = declare packages (the
  waiting setup's needs), *During* = person/agent performs steps, *After* = Forge re-plans and
  verifies (rules become active, checks pass).
- From/To pickers → Forge knows "From" (detected version) and "To" ("verified" release): no form
  needed, just the guide.

Challenge:
- `ng update` installs and rewrites; Forge cannot. Forge's guide must end with "now run your
  package manager" or "hand to agent", and then detect the result.

## 6. Python: django-upgrade, pyupgrade, bump-pydantic

URLs:
- https://github.com/adamchainz/django-upgrade · https://django-upgrade.readthedocs.io/
- https://github.com/asottile/pyupgrade
- https://github.com/pydantic/bump-pydantic (archived 2026-05-27; README says Pydantic V1 is EOL)
- https://docs.djangoproject.com/en/stable/howto/upgrade-version/ *(unverified this pass)*

UI features:
- **Target-version flags**: `django-upgrade --target-version 5.1`, `pyupgrade --py312-plus`.
  Fixers are keyed by the version that introduced them; running with a target applies all fixers
  up to it. Distributed as **pre-commit hooks**, so the "UI" is the commit diff.
- bump-pydantic: `--diff` preview, rule codes BP001–BP010, `--disable` per rule, and **TODO
  comments** (`# TODO[pydantic]: ...`) where it cannot migrate (BP009, BP010). The TODO is the
  hand-off to a human.
- Django's guide: upgrade one feature release at a time, run tests with `-Wa` to surface
  deprecation warnings, fix, then bump.

Transfers:
- Forge migration blocks should **name these tools as mechanical steps** (exactly what Forge
  already plans: link + mechanical steps). A TODO-marker convention gives the agent a findable
  worklist and gives Forge a countable progress metric (`TODO[pydantic]` left = N).
- "One feature release at a time" = Forge's per-version config (D2): the move UI should show a
  **ladder** of releases with the verified rung marked, not a jump.

Challenge:
- bump-pydantic being archived shows migration tools die once the migration window closes.
  Packs must not depend on a tool staying alive; the official migration doc link is the stable
  anchor, the tool is optional.
- These tools write to code. Forge can recommend them in the guide, the agent runs them.

## 7. Next.js codemods / Rector (PHP)

URLs:
- https://nextjs.org/docs/app/guides/upgrading/codemods *(unverified this pass)*
- https://getrector.com/documentation/levels · https://getrector.com/llms.txt

UI features:
- `npx @next/codemod@latest upgrade` (interactive: picks target, runs the version's codemods);
  individual transforms with `--dry --print`.
- Rector: **levels**. `withTypeCoverageLevel(0)` then raise by one, each step a small reviewable
  diff; enable PHP sets one version at a time (`php53: true` today, `php54: true` tomorrow);
  always `--dry-run` first.

Transfers:
- **Levels as the unit of progress**: a move split into small numbered rungs, each of which leaves
  the project green. Forge could express "turn on rule group N" for a newly preferred tool (e.g.
  ruff rules that replace flake8 plugins) as rungs; progress = current rung / total.

Challenge:
- The level is a project setting the person changes. Forge can show the ladder and the next
  rung; it must not bump the level itself.

## 8. Snyk upgrade paths and fix PRs

URLs:
- https://docs.snyk.io/scan-fix-and-prevent/fix/snyk-pull-or-merge-requests/breakability-risk-levels
- https://updates.snyk.io/merge-with-confidence-introducing-breakability-analysis-for-pull-requests/
- https://docs.snyk.io/scan-fix-and-prevent/scan-with-snyk/snyk-open-source/manage-vulnerabilities/upgrade-package-versions-to-fix-vulnerabilities

UI features:
- **Upgrade path** per vulnerability: the minimal direct-dependency bump that removes it,
  showing the transitive chain.
- **Breakability risk** (Low / Medium / High) in the fix PR body plus a follow-up comment
  summarizing likely breaking changes from changelogs. High = "treat as a development task".
  Missing changelog → defaults to caution. Explicitly not based on semver alone.

Transfers:
- Risk explained with **evidence** (quoted changelog lines) rather than a score. Forge's evidence
  is better: the pack's migration block, the verified span, and which rules would change
  activation. A move card can say "High: changes formatter output on every file" vs "Low: config
  rename only".
- "High risk → development task" = Forge's "hand to agent" lane; low risk = "person does it in
  one command".

Challenge:
- ML/changelog-derived risk is non-deterministic; Forge's rule is that the engine never judges.
  Any risk label must be **declared in the pack** (by the pack author) or derived from facts
  (span, verified), never inferred.

## 9. Socket.dev, deps.dev, endoflife.date, libyear

URLs:
- https://socket.dev *(unverified this pass)*
- https://deps.dev *(unverified this pass)*
- https://endoflife.date/python · API https://endoflife.date/api/v1/products/python/ · calendar `.ics` · RSS `.atom`
- https://libyear.com/

UI features:
- Socket: per-package scores (supply chain, quality, maintenance, vulnerability, license) and PR
  comments listing new alerts introduced by a dependency change *(unverified)*.
- deps.dev: per-version page with dependency graph, advisories, OpenSSF Scorecard, licence;
  version list marking the default/latest *(unverified)*.
- endoflife.date: table Release / Released / Active Support / Security Support / Latest, each in
  relative time ("Ends in 9 months") plus date; collapsed unmaintained rows; Gantt schedule; JSON
  API, RSS and **iCalendar feed**.
- libyear: one number = sum over dependencies of (release date of newest − release date of used).
  The site concedes it is deliberately crude; tools exist per ecosystem (pylibyear, libyear npm).

Transfers:
- **Relative-time phrasing** ("verified release is 4 months newer than yours", "support ends in
  3 months") is the clearest freshness signal; use it in Forge's status line.
- A **Forge "toolyear"**: sum over tools of the gap between the project's version and the pack's
  verified release, plus count of moves pending. Single number for a badge, trend for a chart.
  Strictly factual (dates come from the declared versions).
- Calendar feed idea: "your Django leaves security support on 2027-04-01" as an `.ics` the team
  subscribes to.

Challenge:
- Single-number metrics are gamed and misread (libyear punishes conservative pins that are
  fine). Forge must show the number next to *why* (which tool, which move), never alone.
- EOL data requires network/third-party data; Forge packs would have to carry dates themselves,
  and they go stale. Keep it in packs as declared facts, refreshed when the pack is.

## 10. Sourcegraph Batch Changes

URLs:
- https://sourcegraph.com/docs/batch-changes
- https://5.3.sourcegraph.com/batch_changes/how-tos/viewing_batch_changes
- https://sourcegraph.com/changelog/bulk-sync-changesets.md
- https://sourcegraph.com/blog/migrating-to-css-modules-with-codemods-and-code-insights

UI features:
- **Batch spec** (YAML: search query → steps in a container → changeset template) previewed
  before publishing: a list of changesets with diffs, "Publish" per selection.
- **Burndown chart**: proportion of changesets merged over time since creation.
- Changeset list with state (unpublished/draft/open/merged/closed), CI check state, review
  state; filters; bulk actions (publish, comment, merge, close, sync).
- Paired with **Code Insights** (pattern counts over time) for the CSS-modules migration: the
  burndown is of *code occurrences*, not just PRs.

Transfers:
- Two complementary burndowns: (a) *moves completed* (setups no longer waiting, preferred tool in
  use), (b) *occurrences left* (tool-reported findings tied to a move). Forge history comes from
  re-running the plan at each commit (git log of the plan) — no server needed.
- **Preview-then-publish** for agent work: Forge shows the set of moves it would hand to the
  agent; the person selects.

Challenge:
- Burndown over time needs stored history. Forge is stateless per run; history must come from
  git (plan output committed, or computed per commit in CI). Avoid adding a database.

## 11. Google Rosie / Large-Scale Changes

URL: https://abseil.io/resources/swe-book/html/ch22.html (Software Engineering at Google, ch. 22)

Features of the process:
- LSC proposal (purpose, impact, FAQ) → owner/committee approval → **Rosie** shards the change by
  ownership, each shard tested/reviewed/submitted independently; caps outstanding shards; ignores
  pre-existing presubmit failures; **global approver** auto-approves expected shards by pattern.
- **Cleanup and anti-backsliding**: review-time checks (Tricorder) block new uses of deprecated
  APIs so a migration stays done.
- Shards are "cattle not pets".

Transfers:
- **Anti-backsliding is Forge's natural strength**: once a move is done, Forge's active rules
  (e.g. the preferred tool's checks) prevent regression in agent sessions, at commit and in CI.
  The UI should present "move done → now guarded".
- **Shard by owner**: in monorepos, split a move per subproject/CODEOWNERS so each owner gets a
  small, independent piece.
- **Ignore pre-existing failures**: a move's verification should compare against the baseline, not
  demand a fully green repo (similar to ratchets).

Challenge:
- Google centralizes migrations in infra teams who "own the cost". Forge's users are the
  project's own people, who own conventions; Forge can't impose a committee. Its role is the
  guide and the guard, not the migrator.

## 12. Shopify: Deprecation Toolkit, dual boot

URLs:
- https://shopify.engineering/introducing-the-deprecation-toolkit
- https://shopify.engineering/upgrading-shopify-to-rails-5-0
- https://github.com/fastruby/next_rails

Features:
- **Deprecation Toolkit**: record current deprecation warnings into YAML (an allowlist) by running
  tests; any *new* deprecation fails the build. A ratchet.
- **Dual boot** (bootboot, next_rails): run CI on current and next Rails at once, so the
  upgrade progresses while feature work continues; `next_rails` also reports dependency
  compatibility with the next Rails.

Transfers:
- **Ratchet / baseline** pattern for moves: a legacy-to-preferred move can be *in progress*:
  the preferred tool's findings recorded as a baseline, only new ones block. The project owns the
  baseline file; Forge reads it. *(Needs care: only if the tool itself supports baselines,
  e.g. ruff has none native, mypy/ty differ; else this becomes engine logic.)*
- **Dual-run**: during black→ruff format or mypy→ty, run both tools (the project's legacy as
  enforced, the preferred as advisory) and show the diff in counts. The UI shows "ty agrees on
  95% of files" as readiness evidence.

Challenge:
- Dual-running doubles tool time in agent hooks; should be advisory at Stop/CI only.
- Ratchet files are project config; Forge must not write them, only explain how.

## 13. Spotify Fleet Management / Fleetshift / Soundcheck

URLs:
- https://engineering.atspotify.com/2023/4/spotifys-shift-to-a-fleet-first-mindset-part-1
- https://engineering.atspotify.com/2023/5/fleet-management-at-spotify-part-3-fleet-wide-refactoring
- https://backstage.spotify.com/fleetshift · https://backstage.spotify.com/docs/portal/core-features-and-plugins/fleetshift/openrewrite-shifts.md
- https://backstage.spotify.com/docs/plugins/soundcheck/core-concepts/campaigns
- https://infoq.com/news/2026/10/spotify-ai-quality-controls (background coding agent, secondary)

Features:
- Fleetshift runs a Docker image per repo to produce PRs; **automerge** after checks; reported
  >2.5M automated PRs merged (secondary sources); Log4j fixed on 80% of fleet in <11h.
- Complex changes go to a **background coding agent** (Honk), with Fleetshift orchestrating and CI
  validating; quality controls on the agent's output (InfoQ 2026-10).
- **Soundcheck campaigns**: name, owner, Slack channel, start/end dates, *checks* that measure
  progress, *filters* (which entities), **milestones** (named targets with pass-rate % and date).
  Per-entity page shows that entity's campaign status; CSV export; campaigns as YAML (read-only in
  UI when defined in config).

Transfers:
- **Milestones with pass-rate targets** map to Forge moves on a monorepo: "80% of subprojects on
  ruff format by Q1".
- **Checks measure progress** = Forge's verification: a move is done when Forge's plan says so,
  measured, not self-reported.
- **Campaign as YAML in the repo**, read-only in the UI: the person's intent ("we're moving to
  ty") belongs in their repo config; UIs render it.
- Agent for complex moves, deterministic tools for mechanical ones, CI as the judge: exactly
  Forge's split.

Challenge:
- Automerge of agent PRs failed in prod at Spotify despite checks. Forge's verification is lint/type
  level; it cannot claim behavioural safety. UI wording must say "Forge verified the setup", not
  "safe to merge".
- Deadlines and owners are org process; a single-repo tool adding dates is heavy. Optional.

## 14. AI-assisted migration UIs

### GitHub Copilot app modernization (Java)
URLs:
- https://learn.microsoft.com/java/upgrade/quickstart-upgrade (updated 2026-11-20)
- https://learn.microsoft.com/en-us/azure/developer/java/migration/migrate-github-copilot-app-modernization-for-java-working-with-assessment
- https://docs.github.com/en/copilot/tutorials/modernize-java-applications

Features:
- Sidebar panel with **QuickStart** button and a **Tasks tree** (Upgrade Spring Boot, Upgrade
  Jakarta EE…) → opens agent chat.
- Agent asks target versions, then writes **plan.md** with sections: Available Tools (detected
  JDKs/build tools), Guidelines (user constraints), Options (working branch, test config),
  Upgrade Goals, Technology Stack (compat analysis with reasons), **Derived Upgrades** (javax →
  jakarta required by SB3), Impact Analysis (deps/code/config/CI/risks), **Upgrade Steps** (ordered,
  with rationale and *verification criteria*). Person **edits the plan, then confirms**.
- Execution writes **progress.md** (step status), builds after each step, tests if enabled, loops
  until green; then CVE scan and fix.
- **summary.md**: Executive Summary, before/after table, Build and Validation, **Limitations**
  (unfixable), Recommended next steps.
- **Assessment report**: issues grouped by impact; low-impact optional.

### Amazon Q Developer / Transform (Java)
URLs:
- https://docs.aws.amazon.com/amazonq/latest/qdeveloper-ug/how-CT-works.html
- https://aws.amazon.com/blogs/devops/amazon-q-developer-java-upgrades-a-deep-dive-into-new-selective-transformation-feature
- https://aws.amazon.com/about-aws/whats-new/2024/11/amazon-q-java-transformation-step-by-step-library-upgrades

Features:
- Builds the project in a sandbox, generates a **transformation plan** (dependency versions,
  major code changes, deprecated replacements).
- After the run: **transformation summary + file diff**; summary compares **plan vs actual** and
  flags changes not in the plan. Nothing touches the project until accepted.
- **Step-by-step**: multiple diffs, each reviewable/testable separately; CLI selective
  transformation picks plan steps.

### Grit.io, Sweep, Devin *(unverified this pass; from memory)*
- Grit: GritQL declarative patterns + AI for the rest; migrations run as PRs with a review
  dashboard; acquired by Honeycomb (2025) and the hosted product wound down.
- Sweep: issue → PR bot ("Sweep: migrate X"); the GitHub issue is the request UI, the PR the
  review UI; later pivoted to an IDE plugin.
- Devin: "playbooks" (reusable written procedures) for repeated migrations; sessions run many
  in parallel, each yielding a PR; progress shown in a session list.

### Claude Code migration workflows *(from docs knowledge; not fetched)*
- Headless `claude -p` fanned out per file/package; subagents; the pattern "have Claude write
  the migration plan to a file, review, then execute"; hooks enforce checks after each edit.

Transfers (all AI tools):
- **Plan file in the repo, edited by the person, then confirmed**: Forge already produces the
  facts (detected tools, spans, moves, waiting needs). A `forge move <name>` could write a
  *migration brief* that Claude Code reads: goals, derived moves, mechanical steps, official doc
  link, **verification criteria = Forge's re-plan outcome**.
- **Derived moves**: e.g. pydantic 2 → FastAPI min version; ESLint 9 → flat config → plugin
  versions. Packs declare these dependencies between moves; the UI shows a small DAG.
- **Plan vs actual** diff after the agent: Forge compares expected post-move plan (rules that
  should activate, setups that should stop waiting) with the actual re-plan. This is Forge's
  unique, deterministic review aid.
- **Limitations section**: what remained manual (TODO markers, rules still inactive).
- Step-by-step diffs = one commit per mechanical step; the person reviews per step.

Challenge:
- These tools install JDKs, bump dependencies, fix CVEs on their own. Forge must not. In Forge's
  world the *agent* may edit `pyproject.toml` because the person asked it to; Forge itself
  only plans and verifies. The UI must make the actor explicit.
- Agent "loops until green" can paper over problems (suppressing rules, pinning around
  failures). Forge should flag new suppressions and changed project values in the plan-vs-actual
  view, since those are the project's conventions.
- Plan files authored by an LLM vary run to run. Forge's brief should be deterministic (from
  packs), with the agent's own plan layered on top.

---

## Patterns to steal

1. **Dashboard as a repo issue with checkboxes** (Renovate): zero infrastructure, lives where the
   team already works, doubles as a control surface.
2. **Distance-to-target coloring** (Moderne parliament chart): green/yellow/red per unit, % at
   target as the headline.
3. **Cards driven by declarative data** (DevCenter recipe-defined cards): every pack move becomes
   a card with no UI code.
4. **Before / During / After** guide with complexity filter (Angular).
5. **Ladder of rungs / levels** (Rector, django-upgrade target versions, Django "one release at a
   time"): small steps, each leaves the project green.
6. **Plan → edit → confirm → progress → summary with Limitations** (Copilot modernization).
7. **Plan vs actual** comparison after AI work (Amazon Q).
8. **Ratchet / baseline** so a move can be in progress without blocking (Deprecation Toolkit,
   Rosie ignoring pre-existing failures).
9. **Anti-backsliding** once done (Tricorder): Forge's enforcement is this.
10. **Comment commands** on PRs (Dependabot): `@forge snooze`, `@forge hand to agent`.
11. **Relative-time freshness** ("ends in 9 months") and calendar feeds (endoflife.date).
12. **Evidence-backed risk** (Snyk breakability quotes changelog lines; Renovate badges).
13. **Milestones with pass-rate targets and owners** (Soundcheck) for monorepos.
14. **TODO markers as the human hand-off** (bump-pydantic) → countable worklist.
15. **Pattern-count burndown** (Sourcegraph Code Insights + Batch Changes, Codemod Insights).

## Anti-patterns

- **PR flood / upgrade fatigue**: one PR per package per release (default Dependabot). People
  mass-close or automerge blindly. Forge: one move at a time, never more than N proposed.
- **Approve-everything gates** (Renovate's own warning): a queue that needs daily attention dies.
- **Ignore lists that grow forever**: decisions hidden in bot state, no expiry, no reason.
  Forge: decisions live in the project's config with a reason, owned by the person.
- **Opaque scores** (crowd "confidence", ML risk, libyear alone): unexplainable, gameable, and
  contrary to Forge's "the engine never decides" principle.
- **Bot that edits project values**: would breach Forge's contract; also the top trust-breaker
  in AI migrations (silent version pins, suppressions).
- **"Green CI = safe"** messaging: Spotify's prod incident; Forge verifies setup, not behaviour.
- **Fleet dashboards for a single repo**: heavy web apps with org metrics where a section in
  `forge status` suffices.
- **Dead migration tools in the plan** (bump-pydantic archived): the official doc must be the anchor.
- **Nagging about intentional choices**: re-proposing mypy→ty every run after the team said no.
- **Agent loops that hide residue**: "all green" while rules were disabled or ignores added.

## New UI ideas for Forge

1. **`forge status` upgrade panel (TUI/CLI)** — a compact "Path to recommended" section:
   headline `5/8 tools on preferred · 2 setups waiting · 1 release move`, then one row per move
   colored by distance (green done+guarded, yellow move documented, red outside span/inactive),
   each with the **single next action** and who acts (`you: declare ruff in dev deps` /
   `agent: forge handoff mypy→ty`). Data comes straight from the plan JSON.

2. **Forge Upgrade Dashboard issue** (Renovate-style, generated in CI from the plan JSON):
   sections *Waiting setups*, *Preferred moves*, *Release moves*, *Guarded (done)*, *Decided to
   stay* (with the reason the project wrote), *Detected stack*. Checkboxes do not change code:
   ticking "hand to agent" triggers a Claude Code action run that opens a PR; Forge's CI re-plan
   then updates the issue. The issue never stores state Forge needs; it is re-rendered from the plan.

3. **Migration brief for the agent** (`forge handoff <move>` writes it to `.claude/` or prints it):
   deterministic content from the pack — goal (from→to, verified release), official migration
   link, mechanical steps (e.g. `ruff format`, `django-upgrade --target-version`, `bump-pydantic`),
   derived moves, constraints ("do not change values the project set; declare packages, don't
   install globally"), and **verification = expected post-move plan**. The agent writes its own
   progress notes; Forge's Stop check reports whether the expected plan is reached.

4. **Plan-vs-actual review comment on the PR** — after the agent (or person) does a move, Forge
   posts: rules expected to activate / did activate; setups expected to stop waiting / did;
   **project values changed** (explicitly listed for human eyes: line-length, ignores, pins);
   **new suppressions added**; residual TODO markers. This is Forge's unique review aid: facts,
   not a score.

5. **Move ladder view** — for release moves (Django 4.2→5.0→5.1→5.2, ESLint 8→9, pydantic 1→2),
   show the rungs from the project's version to the verified one, with what each rung activates
   (rules, codes that need a newer release) and its doc link. Current rung highlighted; next rung
   is the only one actionable.

6. **Dual-run readiness meter** — during a legacy→preferred move, run the preferred tool in
   advisory mode at Stop/CI and show "ty: 37 findings mypy didn't report, 4 it misses" or
   "ruff format would change 3 files vs black". Lets the person decide with evidence, before
   committing to the switch. Shown only when the person opts into the move.

7. **Toolyear badge + trend** — a single factual number (sum of version gaps to verified
   releases, plus pending moves) for README badges and a sparkline from git history of plan
   outputs. Always rendered with its breakdown on hover/expand, never alone.

8. **"Decided to stay" as a first-class state** — the person records "we keep mypy" (in their
   config, with a reason). Forge moves it out of the pending list into a quiet section, still
   showing what the project forgoes (e.g. "codes X, Y need ty"), and re-surfaces only when a fact
   changes (legacy tool leaves its span / loses support date). Cures nag fatigue structurally.

9. **IDE gutter / status bar for waiting setups** — VS Code/JetBrains status item "Forge: 2
   waiting" opening a panel like Copilot's Tasks tree: one task per move; "Ask Claude" button
   pre-fills the migration brief in Claude Code. Inline code lens on `pyproject.toml`
   `[tool.black]` saying "preferred: ruff format — see move".

10. **Monorepo milestone board** (Soundcheck/DevCenter, only when >1 project) — parliament chart
    of subprojects by distance per move; optional milestone ("all services on ruff by Q1")
    declared by the person in repo YAML; CODEOWNERS-based sharding so each owner sees their slice
    and can hand it to the agent separately.

### Key challenges to design around
- **Actor clarity**: every action in every UI must say whether *Forge*, *you*, or *the agent*
  acts. Forge itself only plans, guides, guards and verifies.
- **No new state store**: history from git, decisions in project config, dashboards
  re-rendered. Otherwise Forge becomes a service.
- **Determinism**: risk/confidence labels must be pack-declared or fact-derived, never inferred.
- **Fatigue**: cap visible moves, show one next action, respect "decided to stay".
- **Verification scope**: Forge verifies setup and rules, not behaviour; wording must not
  overclaim.
