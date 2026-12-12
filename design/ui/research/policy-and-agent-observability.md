# Policy-as-code UIs and agent observability: research for Forge UIs

Date: 2026-12-12. Scope: web research only. Goal: find UI features that would help a person observe and tune Forge (rules, policies, norms, capabilities, catalogues, decisions, accepts, notes), and say where each one breaks Forge's principles.

The three Forge principles used as the CHALLENGE lens throughout:

- **P1, notes never reach the agent.** Anything the person sees about Forge's own health (missing tools, failures, noise) stays person-only.
- **P2, rules are decided by deterministic facts.** No UI may add a model-judged or a "the UI thinks so" switch on whether a rule applies.
- **P3, no second source of truth.** Packs, decisions and accepts live in files in the repo. A UI reads them and writes the same files, or it shows a command. It never holds its own state for anything that changes behaviour.

---

## Part A. Policy-as-code and guardrail UIs

### A1. Semgrep AppSec Platform: Policies, rule modes, triage, playground

URLs:
- https://docs.semgrep.dev/semgrep-code/policies (legacy Policies page; now "Unified Policies")
- https://docs.semgrep.dev/semgrep-code/triage-remediation
- https://semgrep.dev/docs/semgrep-code/editor (Playground / editor)
- https://docs.semgrep.dev/writing-rules/testing-rules

Concrete UI features:
- **Three rule modes per rule: Monitor, Comment, Block.** Monitor shows findings only in the platform (not to developers). Comment adds PR comments. Block fails CI. Docs explicitly recommend Monitor "for evaluating rules before enabling them for developers". This is a three-step promotion ladder with the audience widening at each step.
- **Policies page layout:** header (group by vulnerability class or flat, Rule Modes button that also edits notifications per mode, Add rules from Registry), filter pane (mode incl. Disabled, category, severity, confidence, source Pro/Community/Custom, available upgrades, ruleset, language, minimum findings count; same-type filters OR, cross-type AND), rule pane (name, labels, severity, confidence, source, ruleset, mode).
- **Per-rule effectiveness metrics:** open findings, **fix rate** (share fixed by code change), **ignore rate** (share triaged ignored or suppressed with `nosemgrep`), and hover shows ignore rate broken down by triage reason. This is the single best "is this rule noise?" signal in the space.
- **Bulk mode change** over a filtered set.
- **Triage states:** Open, Reviewing, Provisionally ignored (set by AI autotriage), To fix, Fixed, Ignored. Ignore reasons: False positive, Acceptable risk, No time, Duplicate, No reason, Ignored via nosemgrep. Comments optional. Triage from PR replies (`/fp`, `/ar`, `/other`, `/open`). Triage carries across branches on full scans.
- **"Removed" state:** findings excluded from counts when the rule is disabled/changed or the file is deleted. Keeps metrics honest.
- **No expiry** on ignores (gap).
- **Playground:** rule pane + test code pane, Run, matches panel showing matches and test results; annotations `ruleid:` / `ok:` above lines for match / no-match tests; "Turbo mode" reruns on each keystroke.

Transfers to Forge:
- Monitor/Comment/Block maps almost 1:1 onto a rule's journey: **off -> personal -> project**, and inside that, **advice -> error**. Forge already has the axes; the UI should show them as one ladder.
- Fix rate / ignore rate map to: findings the agent fixed in the next edit vs findings set aside by `accept` entries vs Stop blocks the person overrode. Forge has the raw events (hook outcomes) to compute these deterministically.
- Ignore reasons map to `accept` entries with a reason; reason categories could be a small fixed vocabulary in the accept file.
- The Playground maps to rule `match` / `no_match` tests: a page that shows each rule with its tests and lets you paste a snippet to see whether it matches, running the real tool.

CHALLENGE:
- "Provisionally ignored by AI" breaks P2 if it changes what blocks. It is acceptable only as a person-facing suggestion (a note) that never edits the accept file.
- Semgrep's platform holds triage state server-side: a second source of truth. For Forge, triage must write `accept` entries into repo files (P3), or the UI only prints the command.
- Fix rate needs attribution ("was this finding fixed?"). In Forge the agent fixing a finding is the normal loop, so a 100% fix rate does not mean the rule is valuable; it may mean the rule is trivial. Read fix rate together with cost (extra turns, time).

### A2. Open Policy Agent playground and Styra DAS

URLs:
- https://play.openpolicyagent.org/
- https://docs.styra.com/observability-and-audit/decision-logs/overview
- https://docs.styra.com/observability-and-audit/decision-logs/log-replay
- https://docs.styra.com/policies/policy-authoring/test-policies
- https://docs.styra.com/das/systems/custom/tutorials/view-decision

Concrete UI features:
- **OPA Playground:** three panes (policy, input, data) and output; Evaluate (whole policy or selection); **Coverage** toggle paints evaluated expressions green and never-evaluated red; Strict mode linting; Rego version switch; share via public gist.
- **Styra DAS decision log:** every decision (input, result, policy version, timestamp) is searchable; you open one decision and see why. Searchable for 72 h, retained longer.
- **Impact analysis / log replay ("Validate"):** reruns recent real decisions against a draft policy and lists **the decisions that would change** (e.g. "was deny, now allow"). For shared policies, lists all affected systems first.
- **Preview:** evaluate the draft against a hand-written input.
- Draft vs published policy: changes are staged, validated against history, then published.

Transfers to Forge:
- **Decision log = Forge's hook event log.** Each guard decision (deny/ask/allow, which policy, the command), each edit check (which rules ran, which findings), each Stop block. Person-only. Opening one shows the deterministic facts that made it fire (pattern matched, tool output, file, version span).
- **Impact analysis = "what would this change do?" for packs and decisions.** Replay the recorded commands of past sessions against the edited guard policies and list commands whose outcome flips (allow -> ask, ask -> deny). Replay the current tree against an edited rule and list findings that appear/disappear. Both are deterministic: same inputs, real tools. This is the strongest single idea in this domain for Forge.
- Coverage maps to: which rules in active packs have never fired in N sessions (dead rules), and which match/no_match tests exercise which parts of a pattern.

CHALLENGE:
- Replaying guard decisions is pure (command string + policy). Replaying edit rules is not: it needs the files as they were. Use the current tree (or a git ref), not a recording of past file states, or the UI becomes a time machine Forge does not need.
- Styra's draft/published workflow is a second source of truth. In Forge the "draft" is the working tree and "publish" is a commit; the UI must not add its own staging area.
- Logs of every command the agent ran are sensitive (secrets in command lines). Keep them local, redact, short retention, never committed.

### A3. Kyverno policy reports and Policy Reporter UI

URLs:
- https://kyverno.io/docs/policy-types/cluster-policy/validate (failureAction Audit / Enforce, failureActionOverrides)
- https://release-1-8-0.kyverno.io/docs/policy-reports/
- https://kyverno.github.io/policy-reporter/
- https://github.com/kyverno/policy-reporter-ui

Concrete UI features:
- **Per-rule `failureAction: Audit | Enforce`**, plus `failureActionOverrides` to enforce only in some namespaces. Audit lets the request through and records the violation; Enforce rejects.
- Under Enforce, **existing violators can still be updated** so live workloads are not broken: an explicit grandfathering mechanism.
- PolicyReport resources (pass / fail / warn / error / skip per resource per rule) are standard objects with RBAC separating "who edits policies" from "who reads reports".
- Policy Reporter UI: dashboards by resource and by policy, custom boards, multi-cluster, notifications to Slack/Loki/etc. on new violations only.
- PolicyException objects: separate, reviewable resources that exempt specific resources from specific rules.

Transfers to Forge:
- Audit vs Enforce per rule with overrides per scope maps to **advice vs error** and **personal vs project**. Kyverno's namespace override is a hint: severity could differ per path, but only if expressed in the pack/decision file.
- Grandfathering maps to: a new rule on an existing repo should judge **the change**, not the whole tree. Forge's per-edit check is already change-scoped; the UI should show "findings in lines you touched" vs "pre-existing" so the person does not mistake legacy debt for noise.
- Report per resource vs per policy = two pivots of the same table: per file and per rule.
- PolicyException as a reviewable object = Forge `accept` entry, in a file, reviewed via PR.
- "Notify on new violations only" = show deltas, not totals.

CHALLENGE:
- Kyverno's report objects are themselves state. Forge must not write a "report" file that people then edit; reports are derived, regenerated, never committed.
- Severity per path is attractive but pushes complexity into decisions; keep it out unless a real case needs it.

### A4. Checkov / Prisma Cloud / Cortex Cloud suppressions

URLs:
- https://checkov.io/2.Basics/Suppressing%20and%20Skipping%20Policies.html
- https://cortex-docs.paloaltonetworks.com/application-security/code-security/developer-suppressions
- https://docs.prismacloud.io/content-collections/application-security/risk-management/monitor-and-manage-code-build/suppress-code-issues
- https://apis.io/schemas/palo-alto-networks/prisma-cloud-code-security-api-suppression/ (suppression schema: justification, expiration date nullable)

Concrete UI features:
- Two exception tiers: **developer suppressions** (inline comment `skip=<rule>:<reason>`, scoped to the smallest element, shown as "Suppressed" in scan output, not hidden) and **policy exceptions** (central, with approval and optional end date).
- Suppression objects carry **justification** and **expiration date** (null = never).
- A suppression in a PR does not apply to the main-branch scan until merged.

Transfers to Forge:
- Two tiers = `accept` entries (narrow, a finding, with reason) vs decision `off` (a whole rule, with reason). Forge already has both; the UI should show them side by side with the same columns: who, when (git blame), reason, scope, and optional **until** date.
- "Suppressed, still visible" = the UI should list accepted findings greyed, not drop them, so the person can see what is set aside.
- Merge-scoped exceptions = Forge's files in git already behave this way.

CHALLENGE:
- Expiry is a time-based fact. Deterministic, but it makes Forge's behaviour change without a commit (a Stop starts blocking on a date). Safer: the expiry never changes enforcement; it only produces a person-facing note "this accept expired on X; renew or remove". Enforcement changes only through a file edit.
- Approval workflows belong to code review (PR on the accept file), not to a Forge UI.

### A5. GitHub rulesets: Evaluate mode and Rule insights

URLs:
- https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/managing-rulesets-for-a-repository
- https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/about-rulesets

Concrete UI features:
- **Enforcement status: Active, Evaluate, Disabled.** Evaluate never blocks but records what would have failed, marked with an "evaluate" label in insights.
- **Rule insights:** timeline of actions with outcome pass / fail / bypass; filters by ruleset, branch, actor, time; expand a row to see which rule failed or was bypassed.
- Insights dashboard (Team/Enterprise): charts of successes / failures / bypasses over time, **"Top bypassers"**, every chart deep-links to the filtered list.
- Bypass list: specific roles/apps can bypass; each bypass is logged.

Transfers to Forge:
- **Evaluate = a "shadow" decision value.** Forge has project / personal / off. Personal is already a way to shadow a rule on one person. A true Evaluate would run the rule, record would-be findings as notes, and never return them to the agent nor block Stop. It is the cleanest way to measure a rule before promoting it.
- Pass / fail / bypass outcomes = Forge's: rule passed, finding returned and fixed, finding returned and accepted, Stop blocked, guard ask approved by person/reviewer.
- Charts that deep-link to the filtered event list: every number on a Forge page should be clickable to the events behind it.

CHALLENGE:
- "Top bypassers" is a surveillance ranking of people. For Forge (single person, own repo, or small team), rank **rules** and **policies** by friction, never people.
- Evaluate mode as a new decision value touches the engine (new state). Check first whether "personal for one person + a person-only view" already covers it before proposing a new value (say-before-changing-the-engine).

### A6. GitLab Compliance center

URLs:
- https://docs.gitlab.com/user/compliance/compliance_center
- https://docs.gitlab.com/user/compliance/compliance_center/compliance_status_report/

Concrete UI features:
- Reports: overview dashboard, compliance status (which projects do not meet framework requirements), violations (filter by project, check type, standard; sort by severity), frameworks, projects; CSV export.
- Frameworks are labels attached to projects that pull in required checks.

Transfers to Forge:
- "Framework attached to a project pulls in checks" = packs activated by the stack. A **status page per pack**: which of its rules/policies/norms are active, which wait on a missing tool (a note), which are off with reason.

CHALLENGE:
- Compliance dashboards drift into scorecards ("87% compliant") that reward turning rules off. Forge pages should not show a single score.

### A7. Feature flags: LaunchDarkly staged and guarded rollouts, flag lifecycle

URLs:
- https://launchdarkly.com/docs/home/releases/guarded-rollouts
- https://launchdarkly.com/docs/home/releases/managing-guarded-rollouts
- https://launchdarkly.com/docs/home/flags/flag-status
- https://launchdarkly.com/docs/guides/flags/technical-debt

Concrete UI features:
- **Guarded rollout:** traffic shifts in steps; each guard metric is a tile with a difference chart (new vs old); a regression highlights the tile and can auto-roll back.
- **Flag lifecycle statuses:** New, Active, Launched, Inactive; "Ready for code removal", "Ready to archive"; stale = temporary, old, launched/inactive. Code references show where a flag is used.
- Archive (keeps history) preferred over delete.

Transfers to Forge:
- Rollout of a rule: **off -> personal (me) -> personal (a few people) -> project advice -> project error.** Each stage has guard metrics: findings per session, fix rate, accepts added, Stop blocks, extra turns/time. A rule page could show these as tiles per stage.
- Lifecycle statuses for rules: **never fired**, **firing**, **noisy** (high accept rate), **settled** (fires rarely, always fixed). "Ready to archive" ~ a rule that has not fired in N sessions and whose tool is gone.
- Code references = which files a rule's findings cluster in; which `accept` entries point at code that no longer exists (stale accepts).

CHALLENGE:
- **Auto-rollback breaks P2 and P3**: a metric changing enforcement without a file change. In Forge, a regression yields a note and a suggested decision edit; the person commits it.
- Percent-of-traffic rollouts have no analogue: a rule either applies in a session or not, by decision file. Do not invent sampling.
- Statistical tiles need volume. A single developer has tens of sessions, not millions of requests; show counts and examples, not significance.

### A8. CODEOWNERS and ownership insights

URL: https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/about-code-owners

Features: CODEOWNERS file in repo, owners auto-requested on PRs, errors in the file shown in the GitHub UI (invalid owners/lines highlighted when viewing the file).

Transfers to Forge:
- **Inline validation of the config file when viewed**: a pack or decision file rendered with errors and warnings beside the lines (unknown rule id, accept pointing to a missing file, decision for a rule no pack provides). The file stays the only truth; the UI annotates it.
- Ownership of decisions: `git blame` on decision/accept lines gives "who decided, when" for free.

CHALLENGE: none major; this is the model for P3.

### A9. Shadow mode / dry-run enforcement in WAFs

URLs:
- https://developers.cloudflare.com/firewall/cf-firewall-rules/actions (Log action)
- https://developers.cloudflare.com/ruleset-engine/managed-rulesets/override-managed-ruleset/
- https://developers.cloudflare.com/waf/change-log/ (new rules ship in Log first, switch to default action next release)
- https://docs.aws.amazon.com/waf/latest/developerguide/web-acl-testing-prep.html (Count mode)
- https://docs.aws.amazon.com/en_en/waf/latest/developerguide/web-acl-testing-view-sample.html (sampled requests)

Concrete UI features:
- **Log / Count action**: rule matches recorded in analytics and logs, request untouched. Recommended before Block.
- **Vendor's own rule changes go out in Log first**, then switch to the real action a week later. Changelog lists each rule with "previous action / new action".
- Overrides at ruleset, tag or rule level; exceptions take precedence over overrides.
- Sampled requests per rule (last 3 h) let you eyeball what matched.
- Caveat noted by Cloudflare: if another rule takes a terminal action first, the logging rule may not see the request. Shadow data is incomplete when ordering matters.

Transfers to Forge:
- **Pack updates ship rules in shadow first.** When a Forge pack release adds or changes a rule, the first sessions run it in shadow (notes only), and a "pack changelog" view lists new/changed rules with their would-be findings on this repo. The person then promotes. This is how Cloudflare manages its own managed rules and it maps cleanly to Forge packs.
- Sampled examples per rule: show 3 to 5 concrete findings (file, line, message) per rule rather than counts only.
- Ordering caveat applies to Forge's guard: if a deny policy fires first, a shadow policy on the same command never sees it. A replay tool must evaluate all policies independently.

CHALLENGE:
- Shadow by default for new pack rules is a policy about defaults, which might conflict with "the pack is the truth". Prefer: the decision file records "shadow" (or personal) explicitly when a pack update arrives; nothing implicit.

---

## Part B. AI agent observability

### B1. LangSmith

URLs:
- https://docs.langchain.com/langsmith/online-evaluations
- https://docs.langchain.com/langsmith/online-evaluations-multi-turn
- https://docs.smith.langchain.com/monitoring/quickstart

Features: tracing projects; run tree per trace (nested LLM/tool calls with inputs/outputs, latency, tokens, cost); **threads** group traces into conversations; feedback on runs; **online evaluators** at run or thread level, with **backfill** over past data and a Logs view per evaluator; Monitoring tab charts (latency, tokens/s, cost, feedback); automations route traces matching filters to datasets/annotation queues.

Transfers to Forge:
- Run tree = a session's hook events nested by turn: prompt -> tool calls -> guard decision -> edit -> findings -> Stop decision.
- **Backfill over past data = impact analysis** (A2): evaluate a new rule/policy over recorded sessions.
- Feedback on runs = the person marking a finding "useful / noise" from the UI, which writes... nothing to the engine; it can draft an accept entry or a decision change.

CHALLENGE:
- LLM-as-judge evaluators are model judgments; any such score must stay person-only and never gate (P2).
- LangSmith captures full prompts/responses. Forge does not need the agent's text to explain its own decisions; capturing it adds sensitivity with little gain. Record Forge's inputs and outputs only (tool call, decision, findings).

### B2. Langfuse

URLs:
- https://langfuse.com/docs
- https://langfuse.com/changelog/2025-02-14-trace-graph-view
- https://langfuse.com/docs/evaluation/evaluation-methods/annotation-queues
- https://langfuse.com/docs/evaluation/evaluation-methods/scores-via-ui

Features: sessions (traces sharing a session id) shown as a top-to-bottom replay; trace detail with **Tree / Timeline / Graph** tabs (graph = agent step graph); scores via an Annotate form on trace/session/observation; **annotation queues** for domain experts to review items.

Transfers to Forge:
- Timeline (Gantt of tool calls with Forge's checks as nested bars) reveals where Forge costs time (slow tool runs, served tool startup).
- **Annotation queue = a review queue of Forge decisions the person has not looked at**: guard asks resolved by the reviewer subagent while unattended, accepts added during the session, Stop blocks. The person goes through them after the fact. Fits Forge's unattended mode well.

CHALLENGE: queues create chores; must be short and optional, and empty most days.

### B3. Arize Phoenix and Helicone

URLs:
- https://arize.com/docs/phoenix (Phoenix docs; OpenTelemetry/OpenInference tracing, evals, datasets, experiments)
- https://www.helicone.ai/blog/the-complete-guide-to-LLM-observability-platforms
- https://docs.helicone.ai/features/sessions

Features: Phoenix is self-hosted, OTel-based spans, evals, datasets/experiments (rerun a dataset against a change and compare). Helicone is a proxy with cost and latency dashboards, sessions (path-based grouping of requests), custom properties for slicing cost.

Transfers to Forge:
- **Experiments = run the rule suite over a fixed set of past changes** (or bench tasks) before/after a pack change and compare outcomes. Forge already has the bench (swe-atlas-forge); a UI page could show per-rule deltas between two pack versions.
- Custom properties for slicing: slice Forge time/cost by pack, rule, tool.
- OTel as an export format: Forge could emit its events as OTel spans so existing tools (Phoenix, Langfuse) render them, instead of building a timeline UI. Least code.

CHALLENGE: emitting OTel puts Forge data in a third-party store, which is a second place people look; fine for observation, never for decisions.

### B4. disler/claude-code-hooks-multi-agent-observability

URL: https://github.com/disler/claude-code-hooks-multi-agent-observability

Features: all 12 Claude Code hook events (PreToolUse, PostToolUse, PostToolUseFailure, PermissionRequest, Notification, UserPromptSubmit, Stop, SubagentStart, SubagentStop, PreCompact, SessionStart, SessionEnd) POSTed by a `send_event.py` to a Bun server -> SQLite (WAL) -> WebSocket -> Vue client. Live event timeline with emoji per event and tool, multi-select filters (app, session, event type), **dual color bars** (app + session), canvas **live pulse chart** (1/3/5 min windows, bars colored by session), chat transcript modal captured on Stop, some hooks also block (e.g. `rm -rf`).

Transfers to Forge:
- Proof that a hooks-fed local event stream + SQLite + live page is cheap. Forge is already the hook; it can append its own decisions to a local log and serve a page.
- Multi-agent lanes: subagents (reviewer subagent, task subagents) as separate lanes; reviewer verdicts on asks become visible.
- Pulse chart: Forge interventions per minute; spikes show a rule looping with the agent.

CHALLENGE:
- A separate server process per machine is a moving part. Forge's "servers are shared resources" idea suggests the UI should attach to the one Forge already runs (if any), not start another.
- Emoji-dense live feeds are fun but are a "watching the agent" surveillance view; Forge's person wants answers ("why was this blocked?"), not a ticker.

### B5. ccusage and Claude Code statusline projects

URLs:
- https://github.com/ryoppippi/ccusage
- https://code.claude.com/docs/en/statusline

Features: ccusage reads local Claude Code JSONL logs and reports daily / weekly / monthly / per-session / 5-hour billing-block usage and cost; active block monitoring; statusline integration showing cost/usage inline.

Transfers to Forge:
- **Zero-infrastructure model**: read the local logs that already exist and compute reports. Forge can do the same over its own note/event files.
- **Statusline = the smallest Forge UI**: one line in Claude Code's status bar, e.g. `forge: 2 findings open · 1 ask pending · 1 note`. Person-only by construction (the statusline is not sent to the model). Fits P1 perfectly.

CHALLENGE: a statusline that changes every second is noise; show only state that needs the person (pending notes, a Stop block, a missing tool).

### B6. Claude Code's own /permissions, /hooks, /context

URLs:
- https://code.claude.com/docs/en/permissions
- https://code.claude.com/docs/en/hooks
- https://code.claude.com/docs/en/context-window
- https://dannywillems.github.io/2026/01/16/claude-code-context-command.html

Features:
- `/permissions` lists every rule **with the settings file it comes from**; add/remove applies from the next tool call; tabs incl. Auto mode classifier rules. Permission prompts offer "Yes, and don't ask again" which writes a rule to `.claude/settings.local.json`; Tab adds a note to Claude with the answer.
- `/hooks` menu lists configured hooks per event and their source.
- `/context` renders a colored grid of context use by category (system, tools, MCP, memory files, skills, messages) with the top consumers and suggestions.

Transfers to Forge:
- **"Show the source file for every effective item"** is the P3 pattern: Forge's effective-config view should list each rule/policy/norm with the pack file and the decision line that made it active.
- **"Yes, and don't ask again" writes a file**: the Forge equivalent is "accept this finding" or "make this rule personal" from a prompt, writing to the decision/accept file. The write is the action; the UI holds nothing.
- `/context` grid -> **Forge context budget view**: how many tokens Forge's norms, catalogues and injected capabilities take in the agent's context, per pack. This is a real cost the person cannot see today.

CHALLENGE: Claude Code's dialogs are TUI. Forge could ship the same as `forge` subcommands with rich text, before any web UI.

### B7. Cursor rules, Cline rules, GitHub Copilot custom instructions, AGENTS.md

URLs:
- https://cursor.com/docs/context/rules
- https://docs.cline.bot/features/cline-rules
- https://cline.bot/blog/cline-3-13-toggleable-clinerules-slash-commands-previous-message-editing
- https://docs.github.com/en/copilot/how-tos/configure-custom-instructions-in-your-ide/add-repository-instructions-in-your-ide
- https://agents.md/

Features:
- Cursor: rule types Always / Auto Attached (glob) / Agent Requested (model reads description) / Manual (@mention); a Rules settings page lists them; types set by frontmatter. Forum threads show confusion over which type a rule is and whether it applied.
- Cline: a **rules popover under the chat input** with a toggle per rule file (global and workspace); toggling off removes it from context but keeps the file; toggle overrides path conditions.
- Copilot: when instructions were included, **`.github/copilot-instructions.md` appears in the response's References list**, clickable. Path-specific `*.instructions.md` with `applyTo` globs; precedence path-specific > repo-wide > AGENTS.md.
- AGENTS.md: one plain file, no UI.

Transfers to Forge:
- Cursor's four types mirror Forge's kinds: norms (Always), rules scoped by file patterns (Auto Attached, but enforced), capabilities (Agent Requested, but Forge's selector chooses), manual (none). The UI should state for each item **why it is in or out of this session**: always / matched file / selector chose / not selected.
- **"References" for the person**: after a turn, show which norms, capabilities and catalogues were given to the agent and which rules ran. Answers the most common forum complaint ("was my rule even applied?").
- Cline's toggle writes to its own state (a second source of truth). For Forge, a toggle must write a personal decision line.

CHALLENGE:
- Cursor's "Agent Requested" is model-judged applicability. Forge keeps that only for capabilities (selector), and the UI must keep them visually separate from rules, which are deterministic (P2).
- Toggles in a popover invite flipping rules off to make the agent "go faster", with no reason recorded. Forge requires a reason for off; the UI must ask for it.

### B8. OpenHands trajectories, Devin session insights, Codex cloud tasks

URLs:
- https://github.com/OpenHands/trajectory-visualizer
- https://docs.devin.ai/product-guides/session-insights
- https://developers.openai.com/codex/cloud

Features:
- OpenHands: export a trajectory (download button next to thumbs up/down), upload to a visualizer with a timeline; a ReplayManager re-executes saved actions (docs warn results differ if state differs).
- **Devin Session Insights** (after a session): metrics (compute used, user messages, session size XS-XL with L/XL flagged unhealthy, category), **issue timeline** of detected problems each with label + impact + description, color-coded event timeline, and **actionable feedback**: an improved prompt with highlighted diffs, and suggested repo/machine setup changes.
- Codex cloud: task list (active/completed), per-task logs and diff, apply locally or open PR.

Transfers to Forge:
- **Session report after the fact** (Devin-like), but deterministic: per session, the Forge events that mattered: Stop blocks and how they ended, guard denies/asks and who answered, findings returned and whether fixed in the next edit, notes raised (missing tool, failed tool run, timeouts), time spent in Forge checks. Plus **suggested actions** that are file edits: install tool X (or declare it), add accept, change a decision, add a catalogue entry.
- Devin's "suggested setup changes" is exactly Forge's notes about missing tools and setup needs; the report is a natural home.
- Codex's task list / diff / apply is the model for "apply suggested change": the UI shows the diff to the Forge files and the person applies it.

CHALLENGE:
- Devin's issue detection and prompt rewriting are model-generated. For Forge, issues must come from recorded facts. A model summary could exist only as clearly labelled person-only text.
- Session "health" labels (L/XL unhealthy) judge the person's work; keep the report about Forge's behaviour, not the person's.

---

## Patterns to steal

1. **The promotion ladder made visible** (Semgrep Monitor/Comment/Block, Kyverno Audit/Enforce, GitHub Evaluate/Active, WAF Log/Block, LaunchDarkly rollout). Forge: off -> personal -> project; advice -> error. One control, one place, written to the decision file.
2. **Impact analysis before enforcing** (Styra log replay, LangSmith backfill, Phoenix experiments). Forge: replay recorded guard inputs against edited policies; run edited rules over the current tree or a git range; list what flips.
3. **Per-rule noise metrics with reasons** (Semgrep fix rate / ignore rate by reason). Forge: findings returned, fixed next edit, accepted (by reason), Stop blocks, time cost, last fired.
4. **Every effective item names its source** (Claude Code `/permissions`, Copilot References, CODEOWNERS errors inline). Forge: each rule/policy/norm shows pack file + decision line; each session shows what the agent was given.
5. **Exceptions are visible, reasoned, reviewable, and can carry an end date** (Checkov suppressions, Kyverno PolicyException, Prisma expiration). Forge: accepts and offs listed with reason, `git blame` author/date, optional until-date that raises a note only.
6. **Numbers deep-link to the events behind them** (GitHub rule insights).
7. **Vendor rule updates land in shadow first, with a changelog of action changes** (Cloudflare managed rules). Forge: pack update view with new/changed rules and their would-be findings on this repo.
8. **Read existing local logs, no server** (ccusage). Forge: reports over its own local event/notes files.
9. **Smallest surface first: the statusline** (ccusage statusline, Claude Code statusline).
10. **After-the-fact review queue** (Langfuse annotation queues): what was decided while the person was away.

## Anti-patterns

- **Auto-rollback / auto-triage that changes enforcement** (LaunchDarkly auto-rollback, Semgrep provisionally ignored). Breaks P2/P3; Forge turns these into notes plus a proposed file edit.
- **UI-held state**: triage status, toggles, drafts kept in the UI or a DB (Semgrep platform, Cline toggles, Styra drafts). Second source of truth.
- **People leaderboards** ("Top bypassers"). Surveillance feel; rank rules, not people.
- **Compliance percentages**: one score that rewards turning rules off.
- **Live tickers as the main view** (pulse charts, emoji feeds): fun, but alert fatigue and "watching the agent" instead of answering questions.
- **Totals instead of deltas**: notify on new things only (Policy Reporter).
- **Capturing prompts and model output** to explain Forge's own decisions: not needed, and sensitive.
- **Model-judged applicability shown alongside deterministic rules** without a visual distinction (Cursor Agent Requested).
- **Statistics without volume**: significance tiles for a handful of sessions mislead.
- **Expiry that silently changes behaviour on a date**.
- **Anything about Forge's health leaking to the agent** via the same channel as findings (P1): notes go to person surfaces only.

## New UI ideas for Forge

1. **Rule ladder page (per rule).** Header: where the rule stands (off / personal / project, advice / error) with the decision line and pack file it comes from. Body: tiles for last 30 sessions: fired, fixed next edit, accepted (by reason), Stop blocks caused, median time added, last fired; 3 to 5 sample findings. Actions: "promote", "demote", "off with reason", each producing a diff to the decision file (or the `forge` command), never applied silently. Steals: Semgrep, LaunchDarkly, GitHub insights.

2. **What-would-change preview (impact analysis).** Two inputs: edited packs/decisions in the working tree vs HEAD. Guard part: replays recorded tool calls of the last N sessions against both, lists commands whose outcome flips (allow/ask/deny). Rules part: runs both rule sets on the current tree (or the files touched in a git range) with real tools, lists findings added/removed. Deterministic, local, no new state. Also usable as `forge diff-impact` in CI on PRs that touch packs. Steals: Styra log replay.

3. **Shadow decision (Evaluate).** A rule can be put in shadow for the person: it runs, its would-be findings go to notes (person-only), never to the agent, never block Stop. After K sessions the rule page shows what it would have done. Needs a decision value or reuse of personal + a flag; this touches the engine, so propose before building. Steals: GitHub Evaluate, WAF Log/Count, Semgrep Monitor.

4. **Pack update review.** When pack versions change, a page lists new/changed/removed rules and policies (like Cloudflare's "previous action / new action" changelog), each with would-be findings on this repo via idea 2. The person decides per item; decisions written to files. Steals: Cloudflare managed rule rollout.

5. **Session report (after the fact).** Per Claude Code session: timeline of Forge interventions only (guard deny/ask and who answered, reviewer verdicts when unattended, findings returned and fixed or accepted, Stop blocks and how they cleared), notes raised (missing tool, tool failure, timeout), time spent in Forge, tokens Forge added to context. Ends with "suggested file edits" (install/declare tool, add accept, change decision). Steals: Devin Session Insights, Langfuse timeline, disler hooks dashboard.

6. **Exceptions ledger.** One table of all accepts and all offs: rule, scope (file/line/finding), reason category + text, author and date from `git blame`, optional until-date, and whether the accept still matches anything (stale accepts flagged). Expired or stale entries produce notes; enforcement never changes by date. Steals: Checkov/Prisma suppressions, Kyverno PolicyException, LaunchDarkly "ready to archive".

7. **Effective config with sources ("why is this here?").** For the current repo and person: every active rule, policy, norm, capability, catalogue, each with the pack file and decision line; inactive ones with the reason (off with reason, tool missing, version outside span, not selected). Inline errors on the files (unknown ids, decisions for rules no pack has). Steals: Claude Code `/permissions`, CODEOWNERS inline errors, Copilot References.

8. **Forge statusline.** A Claude Code statusline segment: open Stop block, pending notes count, missing tools, shadow rules active. Nothing when all is calm. The smallest UI, person-only by construction. Steals: ccusage statusline.

9. **Context budget view.** A `/context`-style breakdown of what Forge puts in the agent's context per session: norms per pack, catalogue entries, capabilities given by the selector (with which task triggered them). Lets the person see cost and trim. Steals: Claude Code `/context`.

10. **OTel export instead of a custom trace UI.** Forge emits its hook decisions as OpenTelemetry spans (opt-in, local endpoint), so people who already run Langfuse/Phoenix see Forge inside their agent traces. Forge builds only the Forge-specific pages (1, 2, 6, 7). Least code. Steals: Phoenix/OpenInference.

Alternative UI paradigms seen (to weigh against each other):
- **Policy console** (Semgrep, GitHub rulesets): list of rules with modes and metrics. Good for tuning.
- **Decision log + replay** (Styra): event-first, "why" per decision, plus "what if". Good for trust and changes.
- **Report objects** (Kyverno): derived results as data, rendered by any viewer. Good for least code.
- **Rollout dashboard** (LaunchDarkly): one item moving through stages with guard metrics. Good for promoting a rule.
- **Live stream** (disler, Helicone): real-time feed. Good for demos, poor for answers.
- **Session retrospective** (Devin, Langfuse sessions): one page per session after the fact. Good for unattended runs.
- **In-flow inline** (Claude Code prompts, Copilot References, statusline): the UI lives inside the agent tool. Good for P1 and least friction.
- **Annotated source file** (CODEOWNERS errors): the config file itself is the UI. Strongest for P3.
