# Scorecards, maturity models and quality dashboards: research for Forge UIs

Date: 2026-12-12. Scope: web research only. For each inspiration: what is on screen, how it shows progress, how it handles "not applicable", how it deals with gaming, what transfers to Forge, and a challenge.

Forge vocabulary used below: **rule** (a deterministic check backed by a real tool), **pack** (YAML knowledge per technology), **reason tree** (why a pack/rule applies here), **decision** (project / personal / off with reason), **accept** (a finding set aside), **enforcement state** (enforced, or not enforced because: tool missing, version outside span, release can't do the operation, audit unsatisfied, setup declined, setup waiting), **preferred tool** (black→ruff, mypy→ty… with a guide), `forge.lock`.

---

## 1. Spotify Backstage: Soundcheck and Tech Radar

Sources:
- https://backstage.spotify.com/marketplace/spotify/plugin/soundcheck/
- https://backstage.spotify.com/docs/plugins/soundcheck/core-concepts/
- https://backstage.spotify.com/discover/blog/soundcheck-healthier-tech-culture/
- https://backstage.spotify.com/blog/how-soundcheck-improves-tech-health-pt-1
- https://backstage.spotify.com/marketplace/spotify/plugin/techradar/
- https://www.thoughtworks.com/radar/faq

**UI features**
- **Checks** are pass/fail. A failed check says why it failed and how to pass.
- **Tracks** are long-term health programmes (e.g. "Golden State for Backend", "Test Certified"). A track is made of **levels**, each a group of checks. Passing every check in a level earns a **certification**, shown on the component page with medal emojis (bronze, silver, gold). Finishing a certification "unlocks a fun surprise".
- **Campaigns** are time-boxed efforts aimed at specific entities. They sit next to tracks, which are permanent.
- **Filters** limit where a check, track or campaign applies, picked from Software Catalog attributes. This is how "not applicable" works: the entity is out of scope, not failing.
- **Fact collectors** gather raw facts and checks judge those facts. Data and judgement are kept apart, much like Forge's deterministic facts.
- Views: an entity page (one component's health), an Overview grid (the components a group owns), Tech Health (aggregates and trends, with Checks/Tracks/Entities/Teams tabs and CSV export), and Check, Track and Campaign Insights. There is also a "Tech Insights" view for executives.
- **Check Dry Run** and a Fact Explorer let authors test a check before it goes live.
- **Golden Path / Golden State**: "Golden technologies" are expected for production. Missing one needs an exception approved by the architecture group. A leadership board sets adoption goals, and teams reach them through "healthy competition". Spotify's stated lesson: if an internal tool's adoption is under 90%, the team doesn't yet understand users' needs.
- **Tech Radar**: four quadrants and four rings, Use/Adopt, Trial, Assess, Hold. ThoughtWorks says the rings drive the discussion and the quadrants hardly matter.

**Transfers to Forge**
- Tracks and levels map onto **pack groupings**. One "Python baseline" level could be: ruff rules enforced, type checker enforced, pre-commit check installed. The level is a lens over rules Forge already has, not new knowledge.
- Fact collectors and checks are Forge's facts and rules. The "failed check says how to pass" pattern fits each **not-enforced reason**. Every reason has one obvious next step: install the tool, include Forge's config, accept the setup, wait for a dependency.
- Tech Radar rings fit the **preferred-tools** direction well. Per project: ruff sits in Use, black in Hold with a move guide, mypy in "Hold → ty". A radar per repo, built from the packs, shows which of the project's tools Forge prefers, tolerates or moves away from.
- Dry Run maps to `forge diff`. Show what `apply` would change before it changes anything.

**Challenge**
- Soundcheck is built for **org governance**: architecture groups, exceptions approved by a board, adoption targets, competition between teams. Forge's decisions belong to one person (project/personal/off), and Forge never decides for the person. Exceptions that need approval would clash with "the person decides per rule".
- Medals and "fun surprises" reward the number of checks passed. A team could switch rules *off* (with a throwaway reason) to "complete" a level. Any level Forge shows must count off/accept as **declared**, never as passed.
- Spotify's own posts report no downsides. Treat them as marketing.

---

## 2. Cortex: scorecards, ladders, initiatives, action items

Sources:
- https://docs.cortex.io/standardize/scorecards
- https://docs.cortex.io/improve/initiatives
- https://www.cortex.io/post/cortex-initiatives-when-scorecards-need-a-deadline

**UI features**
- **Scope**: an entity type, narrowed by groups or a CQL expression (e.g. tier-1 services only).
- **Rules**: pass/fail, picked from integration presets or written in CQL. A failure message can link to a runbook or a **Workflow** that fixes the problem. A rule can have a **scheduled start date**, so it is announced before it counts.
- **Ladders/levels** (Bronze/Silver/Gold) are **gated**: reaching a level means passing every rule in it and in every level below. A rule cannot repeat across levels, but thresholds can tighten (latency < 5s at Bronze, < 2s at Gold).
- **Points**: weighted rules, not gated. They can be mixed with levels.
- **Rule filters** apply a rule to only part of the scorecard's entities.
- **Exemptions** take one rule off one entity. Exempt entities are **neither passing nor failing**, a third state.
- Re-evaluation every 4h, and at once when the scorecard is edited.
- **Initiatives**: a target (a level, or one rule) plus a deadline and owners. Reminders arrive 7 days and 1 day before the deadline. Progress is pass/fail per entity plus a completion %. Jira/GitHub issues can be created, one parent with a subtask per action item.
- **Action items** on the developer homepage list entity, failing rule, scorecard/initiative, due date, and priority taken from the rule's level.
- Reports: Bird's eye (entities × rules heatmap), Progress (over time), Report card.

**Transfers**
- **Gated levels with rising thresholds** fit Forge's *version spans* and *codes per version*. "Level 1: ruff with the base rules; Level 2: ruff ≥ X with the stricter codes." The gate also gives a clear "next step".
- **Exemption = neither pass nor fail** is exactly Forge's `off with reason` and `accept`. The UI should show three counts: enforced, not enforced (with reason), and declared off/accepted. Off/accepted rules never count towards a score.
- **Scheduled start date** suits a new pack release that adds a rule. The rule can appear as "coming" (proposed, not yet blocking) before the person opts in.
- The **Action items list** suits a personal "what to do next in this repo" view. Its priority would come from the enforcement reason (tool missing beats audit unsatisfied) rather than from a level.
- Issue creation: "create a GitHub issue per not-enforced rule" works because Forge proposes and the person acts. Better still, hand the item to *the agent* as a task ("make the project config include Forge's ruff settings").

**Challenge**
- Initiatives with deadlines and reminders need an org, an owner and a central server. Forge is one CLI binary per repo with no service, so deadlines don't fit. At most, a project-level `target:` in the lock could mean "we aim for level 2".
- Points sums are exactly what OpenSSF warns about: many ways to reach the same score, and the number hides what is actually missing.
- Ladders assume every entity *can* climb. In Forge, many rules are unenforceable for reasons the person doesn't control (the release can't do the operation, waiting for a dependency). A gated level would then be **blocked by the environment**, not by effort, and that feels unfair. Levels must mark such rules "can't apply here" (not applicable), not failing.

---

## 3. OpsLevel: rubric, maturity report, campaigns

Sources:
- https://docs.opslevel.com/docs/getting-started-with-rubrics
- https://docs.opslevel.com/docs/maturity-report
- https://opslevel.com/resources/how-and-when-to-use-campaigns
- https://opslevel.com/product/maturity/rubric-and-scorecards

**UI features**
- **Rubric matrix**: categories as rows (Security, Reliability, Ownership…), levels as columns (Bronze/Silver/Gold), and checks inside the cells. This one 2-D grid is the whole maturity model on one screen.
- Level rule: pass every check of the level and of all lower ones. One failing Gold Security check holds Security at Silver, and the overall level stays below Gold.
- **Maturity report** tab per service: a "Current level" card, a **progress bar through the levels**, checks grouped by level as passing/failing, and the category × level matrix (hover a cell to see the per-category level).
- **Filter toggles**: switch categories or scorecards on and off to see how the level would change. This is a quick what-if.
- **"Fix This" button** on tool-usage checks adds the tool right from the report. Repo-file checks carry notes describing the code change.
- Checks can be **disabled** or **"Enable later"** (they count from a future date).
- **Campaigns**: time-bound pushes to get teams to a level. A campaign can become a permanent check, and the reverse.

**Transfers**
- The **category × level matrix** maps neatly to **packs × enforcement depth**. Rows: python, django, pytest, ruff, eslint… Columns: *detected* → *norms written* → *rules enforced at edit* → *enforced at Stop/pre-commit* → *preferred tool*. One cell per pack per stage, hover for the reason. This is a compact replacement for the text of `forge status`.
- The **what-if toggle** maps to a "what if I accept this setup / switch this rule to personal" preview, backed by `forge diff`.
- "Fix This" maps to **one-click proposals**. Each not-enforced reason has an action: run `forge apply`, copy the config include, open the move guide, or "ask Claude to do it". It must never install anything itself.
- "Enable later" maps to setup waiting for dependencies, which shows as a pending cell, not a failing one.

**Challenge**
- The rubric is designed by a central platform team for many services. In Forge the "rubric" comes from the packs, so no one in the project designed it. Calling it Bronze/Silver/Gold suggests a judgement the project never agreed to. Use neutral, descriptive stage names.
- "Category level = weakest check" is harsh. One rule waiting on a dependency holds the whole python row down, which pushes people to switch it off just to see green.

---

## 4. Port: scorecards on a catalog

Sources:
- https://docs.port.io/scorecards/overview

**UI features**
- Rules with conditions and a `level` property. **Level names are free-form** (Basic/Bronze/Silver/Gold, Low…Critical, Red/Orange/Yellow/Green, A–F).
- Shown on the entity page. Scorecard groups bundle related scorecards. Results can trigger Port actions and automations.

**Transfers**
- Free-form level names point to **domain-meaningful stages** instead of medals. For Forge: "Known / Guided / Checked / Guarded".
- Results that trigger automations: Forge's equivalent is the agent. A not-enforced reason can turn into a ready-made prompt for Claude.

**Challenge**
- Port is essentially a generic catalog plus a rules engine. Its flexibility belongs in Forge's packs, not in the UI. A UI that lets people define their own levels would bring domain logic into the person's hands and blur "Forge is the engine".

---

## 5. GetDX (DX): scorecards and maturity models

Sources:
- https://getdx.com/blog/service-scorecard-operational-maturity-models/

**Recommendations worth keeping**
- **Three states, Pass / Warn / Fail**, rather than binary. Warn shows partial progress.
- **Show the real value next to the status** (e.g. MTTR), so people can prioritise.
- **Start small**: one or two standards first.
- **Put results where people already work** (portal, PR, IDE), not in a new tool.
- **Scorecards start conversations, they aren't report cards.** A Warn means "needs support".
- **Don't confuse maturity levels (progress over time) with scorecards (current state).**
- Self-reporting and periodic audits don't scale, and teams game them.

**Transfers**
- Forge's enforcement states are already richer than Pass/Warn/Fail. The lesson: **show the concrete value** (e.g. "ruff 0.4.2 installed, Forge supports ≥0.5") rather than only "not enforced".
- "Where people already work" means PR comments, a status line in Claude Code, the IDE, and the end-of-turn message. A separate web dashboard comes last.
- Keep "current state" (status) and "progression" (a journey towards preferred tools) as **two different views**.

**Challenge**
- DX is survey- and outcome-based (MTTR, deploy frequency). Forge has no outcome metrics and shouldn't make them up. A "Forge score" would be pure input compliance, the weakest kind of metric.

---

## 6. OpenSSF Scorecard and its viewer

Sources:
- https://github.com/ossf/scorecard
- https://github.com/ossf/scorecard/blob/main/docs/checks.md
- https://scorecard.dev/viewer/?uri=github.com/ossf/scorecard

**UI features**
- Each check scores 0–10, with a table of SCORE, NAME, REASON, DOCUMENTATION/REMEDIATION. `?` marks inconclusive checks (internally −1). These are **excluded from the aggregate**, not counted as 0.
- **Risk weights** (Critical 10, High 7.5, Medium 5, Low 2.5) feed a weighted-average aggregate (e.g. 7.9/10).
- **Tiered scoring** within a check (Branch-Protection): tier 1 = 3/10, tier 2 = 6/10 … tier 5 = 10/10, and "a tier must be fully satisfied before you can earn points from the next". This is gating inside a single check.
- `--show-details` adds per-finding Info/Warn lines. **`--show-annotations` shows maintainer-written context** when the tool's assessment is incomplete, i.e. the person explains why a check doesn't apply.
- The viewer is a public URL per repo, plus a README **badge** that updates on its own.
- The project is frank about its limits: the aggregate "tells you nothing about what individual behaviors a repository is or is not doing", there are many ways to reach a score, checks are heuristics, and weights are opinions.

**Transfers**
- **Inconclusive ≠ 0** is exactly the principle Forge needs for "tool missing on this machine" and "release cannot do the operation". These show as `?`/not-assessable, never as failing.
- **Maintainer annotations** = Forge's `off with reason`. The reason is shown *next to* the check, in the same row, for every reader.
- **Remediation link per row**: Forge already has `forge explain <id>`. Every row in any UI should link to it.
- A **badge** is tempting ("Forge: 14 rules enforced"). See the challenge.

**Challenge**
- Forge rules are deterministic, but **applicability varies per person**: one dev has ruff, another doesn't, so enforcement differs per machine. A public badge would be different for each person who builds it. Anything shared must use only facts true for the *project* (decisions in forge.lock, project config audits), not machine facts.
- An aggregate number invites tuning to the checks. In Forge the cheapest way to raise a number is to switch rules off. **No single aggregate score.**

---

## 7. SonarQube / SonarCloud: quality gates and Clean as You Code

Sources:
- https://docs.sonarsource.com/sonarqube-server/latest/user-guide/about-new-code/
- https://docs.sonarsource.com/sonarqube-server/latest/instance-administration/analysis-functions/quality-gates/

**UI features**
- Project summary has **New Code / Overall Code tabs**. The same metrics can differ (Overall A, New B).
- **New code period**: previous version (default), last N days, a specific analysis, or a reference branch. For PRs, new code = the diff against the target.
- The built-in "Sonar way" **quality gate applies only to new code**. Changes often touch old code, so cleaning new code slowly cleans the whole project.
- **Fudge factor**: coverage and duplication conditions are ignored on changes under 20 new lines, so small PRs don't fail for statistical reasons.
- Issues can be marked Accepted or False positive. That is the person's decision, recorded and shown.

**Transfers**
- **Clean as You Code is Forge's natural progression model.** Forge's hooks already check *each edit* and block the end of a turn only for broken rules. The UI should say: "this session/PR touched 12 files; on them, all active rules pass" (**new code**) next to "the repo has 340 pre-existing findings, which are set aside or not yet addressed" (**overall**). Two tabs, like Sonar.
- `accept` entries are Sonar's "Accepted". Show them in both tabs as a separate count, never mixed with passing.
- A PR-comment "gate" that reports *only on changed files* fits teams who don't want old debt in their way.

**Challenge**
- Sonar defines "new" by version or date. Forge's "new" would come from the turn/session (hook-time) or the PR diff. These differ: a session can edit a file whose old findings Forge already blocks at Stop. The UI must be clear about which scope a number refers to.
- Quality gates are pass/fail for a whole project, a social tool for CI. Forge already gates the *agent* in real time, and a second gate in CI could duplicate the pre-commit check. Keep the PR view **informational** (Codecov style) unless the project asks otherwise.

---

## 8. CodeScene: code health, hotspots, delta analysis

Sources:
- https://codescene.io/docs/guides/technical/code-health.html
- https://codescene.io/docs/guides/technical/hotspots.html

**UI features**
- Code Health per file, built from 25+ factors, shown as Green/Yellow/Red. KPIs: **Hotspot Code Health** (health weighted by development activity) and **Average Code Health** (weighted by LOC).
- **Hotspot map**: zoomable nested circles (folders hold files). Colour density shows the chosen aspect (hotspots, low health, defects, costs). Hover shows change-coupling peers. Breadcrumbs, a sidebar and a team/developer filter.
- **Prioritised Technical Debt** card: files to refactor, components to refactor, files impacted.
- Alerts: declining health, predicted decline, a file climbing the hotspot ranking, improved files. These are trend-based, not threshold-based.
- PR **delta analysis**: reviews only the change, warns on decline, and uses supervised goals on hotspots ("supervise / plan refactoring / no problem"). The person can mark a hotspot "no problem", which is a recorded acceptance.

**Transfers**
- **Weight by activity.** Forge findings in files the agent edits often matter more than findings in dormant code. A "hot rules" view could rank not-enforced or accepted rules by how often they fired, were denied or blocked in recent sessions.
- **The repo map as nested circles** (or a treemap) is a strong fit for the **reason tree**. Packs apply *where* in the repo: `backend/` gets python+django+pytest, `web/` gets node+eslint. A zoomable map coloured by applied packs or enforcement state shows Forge's mental model of the repo directly.
- **Improvement alerts** ("2 rules became enforced this week because ruff was upgraded") give positive feedback without a score.
- **Goals on hotspots** map to per-path decisions. The person can "accept" a directory (legacy/) and the map greys it out as a deliberate choice.

**Challenge**
- Code Health is a CodeScene-owned opinion score. Forge's principle is "rules decided by deterministic facts; the engine never decides if a rule applies". A composite health number would be exactly the engine judging. Use activity only to **order** items, never to **score** them.
- Activity ranking needs session history. Forge would need an event log; check whether hooks already record denials and blocks, before inventing storage.

---

## 9. Codecov: patch vs project coverage

Sources:
- https://about.codecov.io/blog/why-patch-coverage-is-more-important-than-project-coverage/
- https://community.codecov.io/t/informational-true-check-is-marked-as-failng/2428

**UI features**
- The PR comment reports **patch coverage** (changed lines) and **project coverage** (whole branch), with a diff table per file and a sunburst/treemap on the site.
- Codecov argues that **patch coverage is the actionable metric**: aim for 100% patch, not a project target.
- `informational: true` shows the status without blocking the PR. Many projects use it.
- Known pitfall: project coverage on a PR can be misleading when the base moved, which confuses people.

**Transfers**
- **Patch vs project = per-session/per-PR vs whole repo**, the same split as Sonar. A PR comment along the lines of "Forge on this PR: 0 broken rules in changed files · 3 rules newly enforced · 1 decision changed (ruff/E501 → off: 'line length handled by formatter')".
- **Decision changes in the PR comment** are what make Forge observable to reviewers: a teammate switching a rule *off* in the project shows up in review with its reason, not silently in forge.lock.
- Informational by default.

**Challenge**
- Codecov comments are famously noisy. Forge's PR comment must be **silent when nothing changed**: no comment, or a one-line edit of the existing comment.
- In Forge, the meaningful PR events (decision changes, forge.lock diffs, config includes) are about *setup*, not findings. The pre-commit check already handles findings, so a findings table in the PR adds little.

---

## 10. Google Lighthouse

Sources:
- https://developer.chrome.com/docs/lighthouse/performance/performance-scoring
- https://developer.chrome.com/docs/lighthouse/overview
- https://github.com/GoogleChrome/lighthouse
- https://support.contentsquare.com/hc/en-us/articles/47114237747601/ (estimated savings)

**UI features**
- Category **gauges** (0–100; red 0–49, orange 50–89, green 90–100). "Aim for 90+, 100 isn't expected."
- The performance score is a weighted average of metrics (LCP 25%, TBT 30%, CLS 25%, FCP 10%, SI 10%), mapped through a log-normal curve. A **scoring calculator** shows how each metric adds to the score, and **variability** is documented ("treat it as a distribution").
- The report has fixed sections:
  - Opportunities/Insights with **Estimated Savings** (ms/KiB), sortable. They don't affect the score directly.
  - Diagnostics.
  - **Additional items to manually check**: what the tool *cannot* verify, stated honestly.
  - **Passed audits**: collapsed, with a count.
  - **Not applicable**: collapsed, with a count.
- **Metric filter chips** ("Show audits relevant to: All / FCP / LCP / TBT / CLS") link each opportunity to the metric it would improve.
- **Stack packs**: platform-specific advice (WordPress, React…) curated by community experts and shown when Lighthouse detects the stack.
- Plugins add categories.

**Transfers (the strongest single model for a Forge report page)**
- **Fixed sections that correspond to enforcement states**:
  - *Opportunities* = not-enforced rules the person can fix, each with an "estimated gain" (e.g. "include Forge's ruff config → 23 rules become enforced at edit time").
  - *Diagnostics* = environment facts (tool versions, spans).
  - *Manual / not assessable here* = tool missing on this machine, release can't do the operation.
  - *Passed* = enforced rules, collapsed with a count.
  - *Not applicable* = packs detected but rules out of scope, or declined/off, collapsed with reasons.
- **Estimated savings → "unlocks N rules"**. This is a deterministic, honest number Forge can compute: how many rules move to enforced if this action is taken. Sorting proposals by it gives a clear "do this first".
- **Filter chips** by pack (python, django, ruff) or by enforcement moment (deny/ask, edit check, Stop, pre-commit).
- **Stack packs are Forge packs.** Lighthouse already proves that "advice selected by detected stack" is understood and welcome.
- The **calculator** maps to a "why" panel. Show exactly how a stage or count was reached, which is the reason tree.

**Challenge**
- The gauge invites chasing 100. Lighthouse itself has to say "100 isn't expected". Forge should **skip gauges** and use the section counts. If any number is shown, it should be "unlocks N", not a total.
- Lighthouse runs are one-shot snapshots on a single machine. Forge status also depends on the machine, which is fine locally but misleading when shared (see OpenSSF).

---

## 11. GitHub security overview and Snyk

Sources:
- https://docs.github.com/en/code-security/how-tos/view-and-interpret-data/analyze-organization-data/assessing-adoption-code-security
- https://github.blog/changelog/2022-11-10-risk-and-coverage-views-on-the-security-tab-for-organizations-public-beta/
- https://learn.microsoft.com/en-us/azure/devops/repos/security/github-advanced-security-security-overview
- https://docs.snyk.io/scan-fix-and-prevent/scan-with-snyk/snyk-open-source/manage-vulnerabilities/vulnerability-fix-types
- https://docs.snyk.io/manage-issues/issue-management/priority-score

**UI features**
- GitHub keeps **separate views**. **Risk** covers alerts and exposure. **Coverage / Enablement** covers which features are switched on per repo, and lists *every* repo whatever its enablement state, with a hover link to enable. **Enablement trends** shows adoption over time.
- Caveat: "enabled" = a SARIF upload once succeeded; recency is ignored. That kind of stale "enabled" misleads.
- Snyk: **Fixable / Partially fixable** labels, an upgrade path per issue, a "Fix this vulnerability" button that opens a PR, and a **Priority Score** (0–1000) mixing severity, reachability, exploit and trend. Suggested triage: 900+ first, then the Fixable filter for quick wins.

**Transfers**
- **Coverage vs Risk split** = Forge's **"is it enforced?"** (coverage: enforcement states) vs **"is it broken?"** (findings). These are different questions with different screens. Most of Forge's unique value is on the coverage side.
- **Fixable label** = whether the not-enforced reason can be fixed in this repo (audit unsatisfied, setup declined) or is out of the person's hands (release can't do it, waiting for dependency). A "Fixable" filter gives the quick wins.
- **Upgrade path** = **preferred-tool move guide** (black→ruff): current version, target, steps, and what Forge enforces after the move.
- Stale "enabled" is a warning: Forge should show *when* each fact was last observed (e.g. tool version probe), or recompute live.

**Challenge**
- Snyk's opaque priority score (0–1000) is a judgement by the engine. Forge should rank by deterministic, explained keys (reason class, rules unlocked), never by a blended score.
- "Fix" buttons that open PRs are fine for Snyk. For Forge, the equivalent must stay a *proposal*: the person or the agent acts, and Forge never edits project values itself.

---

## 12. Renovate Dependency Dashboard (an alternative paradigm)

Source: https://docs.renovatebot.com/key-concepts/dashboard/

**UI features**
- A **single GitHub issue** per repo, kept up to date by the bot. Sections: deprecated deps, pending, awaiting approval, closed/ignored.
- **Markdown checkboxes are the controls**: ticking one creates the PR, or reopens an ignored update. Approval mode for majors means nothing happens until a person ticks the box.

**Transfers**
- A **"Forge dashboard issue"** needs no server, runs in the repo, and the whole team sees it. Sections: *Proposed* (packs detected, not applied), *Waiting* (setup waiting for deps), *Not enforced here* (fixable / not fixable), *Preferred tools* (moves available, with guide links), *Decisions* (rules off with reasons, accepts). A ticked checkbox = "agent, please do this", picked up by a CI job or the next session.
- It matches Forge's ethic: **propose; the person approves; someone else acts**.

**Challenge**
- It needs GitHub issues plus a bot or CI job, which is infrastructure Forge doesn't have, and a checkbox-to-action loop needs a runner with write rights. Personal decisions (per-person rules) must not show there, only project facts.

---

## 13. DORA / Four Keys dashboards (brief)

Sources:
- https://dora.dev/guides/dora-metrics-four-keys/
- https://buttondown.com/hillelwayne/archive/goodharts-law-in-software-engineering

DORA dashboards show deploy frequency, lead time, change failure rate and time to restore, on trend lines with "elite/high/medium/low" bands. Hillel Wayne calls them "a proxy of a proxy of a goal" and notes Goodhart applies even to metrics a team sets for itself.

**Transfer**: little directly. The **trend-band** idea could be used for "agent friction" (denials/asks/Stop blocks per session) to show whether Forge's setup is getting smoother.
**Challenge**: friction counts are easy to "improve" by switching rules off. Pair them with a counter-metric (rules active), as the Goodhart literature advises.

---

## Patterns to steal

1. **Three-plus states, never binary** (Cortex exemptions, OpenSSF `?`, Lighthouse N/A, DX Warn). Forge's states: *enforced* / *not enforced – fixable* / *not enforced – out of reach* / *declared (off, accepted)* / *not applicable*. Only the first two take part in "progress".
2. **Every non-passing row carries its next action** (Soundcheck feedback, Cortex runbook link, OpsLevel "Fix This", OpenSSF remediation). Forge: every not-enforced reason maps to one action (a command, a config include, a guide, a prompt for Claude).
3. **Estimated gain per action** (Lighthouse savings). Forge's version, "unlocks N rules", is deterministic and honest.
4. **Fixed report sections with collapsed Passed / Not applicable counts** (Lighthouse). Calm and complete.
5. **Category × stage matrix** (OpsLevel rubric). Packs × enforcement moments on one screen.
6. **New code vs overall** (Sonar, Codecov). Session/PR scope vs repo scope.
7. **Coverage vs risk as separate views** (GitHub). "Is Forge enforcing?" vs "what is broken?".
8. **Annotations next to the score** (OpenSSF), i.e. reasons for off/accept inline.
9. **Scheduled / enable-later rules** (Cortex, OpsLevel), i.e. "coming" rules from a new pack release, and waiting setups.
10. **Radar rings** (Tech Radar). Preferred, tolerated and moving-away tools per project.
11. **Dashboard-as-issue with checkboxes** (Renovate). Serverless, team-visible, consent by ticking.
12. **Improvement alerts rather than scores** (CodeScene), e.g. "3 rules became enforced since last week".
13. **What-if toggles** (OpsLevel filters) backed by `forge diff`.

## Anti-patterns

- **A single aggregate score / gauge / badge.** OpenSSF admits the aggregate "tells you nothing" about behaviour, and Lighthouse has to tell people not to chase 100. In Forge, the cheapest way to raise any ratio is switching rules off.
- **Counting off/accept as passing**, or as failing. Both distort. Declared decisions are their own category, shown with their reasons.
- **Gated levels blocked by the environment.** A release that cannot do an operation, or a missing tool on one laptop, must not hold a "level" down.
- **Medals, leaderboards, cross-team ranking** (Soundcheck competition, New Relic leaderboards). Forge has no org layer, and a ranking across repos would compare different stacks and different packs, which is meaningless and breeds resentment.
- **Opaque blended priority scores** (Snyk 0–1000, CodeScene health). They break "the engine never decides". Rank by explained, deterministic keys only.
- **Deadlines/initiatives in the product.** Forge has no server, no owners and no notifications. Leave deadlines to the issue tracker.
- **Machine-specific facts in shared views** (badges, PR comments). One dev's missing ruff isn't a project fact.
- **Stale "enabled" state** (GitHub SARIF). Show when each fact was observed, or recompute.
- **Noisy PR comments** (Codecov). Silent when nothing changed.
- **Medal names that suggest a judgement** the project never agreed to (Bronze/Silver/Gold). Use descriptive stage names.

## New UI ideas for Forge

1. **"Forge report" page, Lighthouse-style** (`forge report --html`, or the same model in a TUI). The header shows counts by state, not a score. Then: *Opportunities* sorted by "unlocks N rules" (e.g. "Include Forge's settings in pyproject `[tool.ruff]` → unlocks 23 edit-time rules"), *Environment* (tool versions vs spans), *Not assessable on this machine*, *Decisions* (off/accept with reasons), and *Enforced* and *Not applicable* collapsed. Filter chips by pack and by enforcement moment (deny/ask · edit · Stop · pre-commit). Each row links to `forge explain <id>`.

2. **Pack × stage matrix ("stack rubric")**. Rows are the packs that apply (python, django, pytest, ruff, ty, eslint). Columns are the stages *detected → norms → edit checks → Stop gate → pre-commit → preferred tool*. A cell is filled, partly filled with a reason glyph (missing tool, version, audit, declined, waiting), or blank for N/A. Hover shows the reason tree. In the TUI, this is the default `forge status` view.

3. **Repo map of where packs apply** (CodeScene-style zoomable treemap or circles). Folders are coloured by the packs applied there and outlined by enforcement state. Clicking a folder shows the reason tree for "why django applies here". It makes the per-path model visible and catches wrong detection early.

4. **Stack radar per project** (Tech Radar rings, filled from packs). Each detected tool is placed in *Preferred*, *Supported*, or *Moving away* (black, mypy, pip, pydantic 1). Clicking a "moving away" blip opens its move guide with a before/after of which rules become enforced. This is the visual home for the upcoming preferred-tools work. It shows the project's own tools on Forge's map, not a judgement of the team.

5. **"Next step" card / action queue** (Cortex action items + OpsLevel "Fix This"). A short ordered list. Fixable items come first, ranked by rules unlocked. Each item has three buttons: *copy command*, *open guide*, *ask Claude to do it* (which sends a prepared prompt into the session). Forge never acts itself. Items out of reach show what they wait for (e.g. "waiting for django-stubs in the lock") and are left out of the queue.

6. **Two tabs: "This session / PR" vs "Whole repo"** (Sonar new code + Codecov patch). The session tab shows denials, asks, edit findings fixed, and Stop blocks, plus "0 rules broken in touched files". The repo tab shows pre-existing findings, accepted entries and enforcement coverage. Also a short Claude Code status-line summary: `forge ✓ 41 enforced · 3 fixable · 2 waiting`.

7. **Setup-change PR comment, silent by default.** It appears only when forge.lock, decisions, or config includes change. It shows each rule decision change with its reason, newly enforced or dropped rules, and packs added or removed. It never shows machine-specific state. Its job is to make *people's decisions* reviewable, which is the social side Forge lacks today.

8. **Forge dashboard issue** (Renovate-style, optional CI job). One living issue with sections Proposed / Waiting / Fixable / Preferred moves / Decisions, where checkboxes mean "do this". A ticked box is picked up by the next `forge` run or agent session as a task. It is serverless, team-visible and consent-based.

9. **Progress journal instead of score** (CodeScene improvement alerts). A timeline read from forge.lock git history: "Mar 3 ruff pack applied · Mar 5 ty enforced (span reached) · Mar 9 black → ruff move done · Mar 12 E501 switched off: 'formatter handles it'". Progress is shown as *events that happened*, which can't be gamed into a number. Rules switched off appear as events too, visible but not penalised.

10. **What-if preview** (OpsLevel toggles + `forge diff`). In the matrix or report, toggling a decision (project → personal, accept setup, include config) shows the projected cells and the exact diff before anything is written.

## Alternative paradigms worth noting

- **Dashboard-as-issue** (Renovate): the repo's own tracker *is* the UI, and checkboxes are the API.
- **Radar** (Tech Radar): position on rings shows recommendation strength, with no score.
- **Report with fixed honest sections** (Lighthouse): "manually check" and "not applicable" are named sections, which matches Forge's "why not enforced".
- **Spatial map** (CodeScene): repo topology as the main navigation, fitting Forge's per-path reason trees.
- **Timeline / journal** (none of the above do it well): progress as an event log from forge.lock history, Forge's best defence against Goodhart.
