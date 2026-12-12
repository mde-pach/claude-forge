# Games, progression design and visual metaphors: research for a Forge UI

Scope: what game progression systems and engaging visualizations do, what transfers to Forge, and a challenge of the "tech tree + achievements" idea itself.

Forge vocabulary used below: **pack** (knowledge per technology, nested), **reason tree** (why a pack applies here), **rule** (enforced with a real tool), **rule state** (enforced, or one typed reason it is not: tool missing, version outside span, setup declined, project config lacks Forge's settings, setup waiting for dependencies, undecided), **preferred chain** (black→ruff, mypy→ty, pip→uv, pydantic 1→2) with a **migration guide**.

Research date: 2026-12-12. Sources are marked by quality. A designer's or vendor's own account is primary. Forum threads and fan wikis show what players want, not settled facts.

---

## 1. Tech trees and research systems

### Factorio: research GUI and the research queue that was removed
- FFF #238, The GUI update (Part II): https://cf-www.factorio.com/blog/post/fff-238
- FFF #254, No research queue for you: https://factorio.com/blog/post/fff-254

**What works**
- The goal is a "neutral and sober look" that keeps the eye on what matters, with decoration deferred. Contrast follows WCAG, and the font is bigger and adjustable.
- The state shows on the element itself. Progress lives on the tech's card in the tree, and the detail frame sits next to the tech, not in a separate popup. Their principle is that the GUI uses "the actual element it refers to, not a representation of it in another frame".
- Four state colors: yellow = available, orange = queued, red = unavailable, green = researched.
- The team removed a research queue after building it. They found that newly unlocked recipes "might be overlooked", that queuing removes the moment of seeing a result and choosing the next one, that it turns into a to-do list chore, and that "the queue has to be changed a lot as priorities change".

**Transfer to Forge**
- Show the state on the rule or pack itself, not in a separate legend panel.
- Use a small, fixed set of state colors. Forge's typed reasons are richer than four colors, so use a color family plus a glyph per reason.
- The removed queue is a direct warning against a pre-planned list of "next upgrades". The valuable moment is when an unlock lands and the user sees what it switched on (+N rules now enforced). Do not batch it away.

### Civilization VI: Eureka and Inspiration boosts
- Overview: https://theahura.substack.com/p/on-towards-the-stars-eurekas-and
- Community debate: https://forums.civfanatics.com/threads/do-people-actually-like-eurekas-inspirations.632904/page-7

**What works.** Doing a related thing in the world pre-pays 40% of a tech, so the tree reacts to what you actually do. The boost condition is shown on the tech node, which tells you how to get it cheaply. The criticism is that the link between boost and tech must make sense, and arbitrary links feel like busywork.

**Transfer to Forge.** This is the closest game analogue to Forge's reason tree. Facts in the repo, such as a `pyproject.toml` that declares Django, activate packs without anyone choosing them. A Forge "boost" is a fact the repo already has. The UI can show next to a pending item which existing fact already half-satisfies it: "ruff is installed; only the config lacks Forge's settings". This fits *rules are structural*, because the boost is a deterministic fact, never a judgement.

### Stellaris: three random tech cards
- Dev Diary #11 (primary): https://admin-forum.paradoxplaza.com/forum/developer-diary/stellaris-dev-diary-11-research-technology.893377/
- Overview: https://www.pcgamesn.com/stellaris/tech-tree

**What works.** You never see the whole tree. You draw three options, pick one, and the rest return to the deck. Weights are hidden on purpose, and early cards are weighted so everyone gets a fair start. This sidesteps the problem of an overwhelming tree.

**Transfer to Forge.** Use a "next three moves" panel instead of the full tree. Forge's state is deterministic, so the three cards are not random: they are the three highest-yield actionable items, ranked by rules gained. Do not copy the hidden weights. Engineers distrust opaque ranking, so show "why this card" (the reason and the count).

### Satisfactory: HUB milestones plus the MAM
- Milestones: https://satisfactory.wiki.gg/wiki/Milestones
- MAM: https://satisfactory.wiki.gg/wiki/MAM

**What works.** There are two separate progression channels. Tiered milestones are the main spine: Tier 0 is sequential, then tiers open in groups gated by Space Elevator phases. MAM research trees are optional side branches outside the spine. Milestones cost real resources from your factory, so progress is proof of capability, not grinding.

**Transfer to Forge.** Keep two channels apart. The **spine** is required setup that makes the declared stack's rules enforce: tools present, configs carry Forge's settings. The **side research** is the preferred chains (move to ruff/ty/uv/pydantic 2), which are optional and each have a guide. Do not mix migrations into the "completion" count.

### Path of Exile: the passive tree (the overwhelm case)
- Official tree with search and "highlight similar": https://pathofexile.com/passive-skill-tree
- "Still absolutely overwhelming": https://www.pathofexile.com/forum/view-thread/3596912
- Planner and roadmap requests: https://www.pathofexile.com/forum/view-thread/3651997

**What fails.** With roughly 1,300 nodes, first-time players find it "overwhelming and dizzying". Veterans plan in external tools (Path of Building).

**What players ask for.** Search that highlights matches and greys out the rest. Bookmark a far node and see the path to it with the node count ("25 positions away"). Hide irrelevant nodes. A "next planned node" highlight.

**Transfer to Forge.** With about 720 rules and 260 packs, Forge is PoE-scale, and a full node graph will overwhelm. The remedies players ask for are exactly what Forge needs: search-to-highlight, dim everything not active here, "path to this rule" (which decisions or installs stand between here and enforced), and a count of steps.

### Hades: Mirror of Night
- Meta-progression: https://saschb2b.github.io/game-mechanics/games/hades/meta-progression
- Guide: https://hades.wiki.fextralife.com/Mirror+of+the+Night

**What works.** Each mirror slot has two mutually exclusive variants (red and green). You can swap or refund everything at any time, so the choice is reversible. A commentator's observation: getting the currency is not the challenge, choosing is.

**Transfer to Forge.** Preferred chains are slots with two variants: the formatter slot is black or ruff format, the type checker slot is mypy or ty. Forge keeps legacy tools supported (*preferred tools direction*), so a "slot" UI that shows both variants and what each enforces respects that choice better than a tree where black is a lower node to grow out of. Declining setup is a valid, reversible slot setting, not a failure.

### Slay the Spire: branching DAG map
- Pattern write-up: https://saschb2b.github.io/game-mechanics/concepts/branching-dag-map
- Map and nodes: https://saschb2b.github.io/game-mechanics/games/slay-the-spire/map-and-nodes
- arXiv study of path entropy: https://arxiv.org/html/2504.03918v1

**What works.** A small vocabulary of node types (about 7) with a one-screen legend. Partial or whole visibility lets you plan the route before committing. Each choice is a visible trade-off.

**What fails.** A dominant node type or an always-best path makes the choice fake.

**Transfer to Forge.** Forge's "choices" are few: setup accept or decline, preferred move yes or no. Most state is not a choice at all but a fact (tool missing). A map of choices would therefore be mostly empty corridors. The useful takeaways are the small node-type vocabulary with a legend, which maps to the six typed reasons, and "show the trade-off before commit", which maps to a migration's guide, rule delta and touched files.

### Skill tree critique in general
- Game Maker's Toolkit, "Building Better Skill Trees" (transcript): https://amara.org/videos/jBBCGG1NrHDT/en/3100762
- Tampere thesis on skill-tree design: https://www.scribd.com/document/601208618/Orava-Santeri

Key critiques:
1. Many nodes are boring filler (+2%).
2. Trees should not lock things that should be on by default.
3. Points earned "simply for playing the game normally" are a missed opportunity.
4. Unrelated prerequisites ("chopping before double jump") feel arbitrary.

**Transfer.** Points 2 and 4 are the risk. Forge's dependencies are real (a rule needs its tool). An "unlock" framing, however, implies the user is *denied* rules until they "earn" them. In fact Forge would enforce them as soon as the facts allow. The tree must only show real edges: pack activation from reason trees, and rule enforcement from tool and config facts. It must never invent tiers.

---

## 2. Quest logs and journals

- Quest logs essay: https://greglobanov.substack.com/p/game-musings-quest-logs
- Quest tracking concept: https://giantbomb.com/wiki/Concepts/Quest_Tracking
- BotW UI/UX analysis: https://gamedeveloper.com/art/a-ui-ux-analysis-of-zelda-breath-of-the-wilds
- "Ditch quest logs, replace with just logs" discussion: https://libreddit.winscloud.net/r/gamedesign/comments/1gqbt6i/ditch_quest_logs_replace_with_just_logs
- Quest logs after a break: https://consolepulse.com/the-pulse/quest-logs-after-a-break

**What works**
- The Witcher 3 gives each quest a mini-checklist of objectives. One tracked quest is shown on the HUD, and the minimap points at it.
- BotW keeps main objectives broad and relies on curiosity, with map markers as reminders.
- The "just logs" argument says to record what happened (meaningful actions) rather than prescribe tasks.
- Logs are most valuable "after a break": coming back and knowing where you were.

**What fails.** Morrowind's journal was pages of disordered chronological text.

**Transfer to Forge.** A quest is a migration guide (black→ruff), with objectives drawn from facts Forge can check: ruff present, config carries the settings, black's rules step aside. Forge can verify each objective, so the checklist ticks itself and nobody ticks boxes by hand. The "log" form is valuable for an AI agent and a human returning after a break: a dated record of what changed in enforcement ("2026-12-10: ty installed, 41 rules now enforced"). Show one tracked quest at a time.

---

## 3. Achievements

- Lucas Blair, "The Cake Is Not a Lie": https://www.gamedeveloper.com/design/the-cake-is-not-a-lie-how-to-design-effective-achievements
- Part 2: https://icewyrmgames.github.io/research/how-to-design-effective-achievements-part-2
- Achievement Design 101: https://gamedeveloper.com/design/achievement-design-101
- What makes achievements fun: https://bugnet.io/blog/what-makes-achievements-fun
- Achievement analytics: https://www.gamedeveloper.com/design/how-to-judge-game-design-with-achievement-analytics
- Secret achievements: https://giantbomb.com/wiki/Concepts/Secret_Achievements
- Xbox/HyperDot community design: https://news.xbox.com/en-us/2020/01/31/how-community-influenced-hyperdot-achievement-design/

**What works**
- Achievements are planned during development, not bolted on afterwards.
- Hidden achievements avoid spoilers and create discovery, but missable ones should never be hidden.
- Rarity % is social proof and also analytics: it shows designers where players stop.
- The best achievements mark something the player did that was meaningful or surprising, not just elapsed time.

**GitHub achievements**
- Analysis: https://arxiv.org/abs/2303.14702v5 ("A Lot of Talk and a Badge")
- Spam reaction: https://Www.GitHub.com/orgs/community/discussions/106536
- Dislike post: https://dev.to/lubiah/why-i-dont-like-the-new-github-achievements-3edl
- The community found the meaning of achievements unclear.
- Badges triggered spam in Discussions, with people farming "Galaxy Brain" through low-quality answers. GitHub had to add penalties.
- This is the textbook case of a badge becoming the target.

**GitHub contribution graph and streaks**
- Streak removal study: https://arxiv.org/pdf/2006.02371v3.pdf
- Scott Hanselman, "Activity guilt and the coder's Fitbit": https://www.hanselman.com/blog/github-activity-guilt-and-the-coders-fitbit
- 2016 issue on harm to contributors: https://github.com/isaacs/GitHub/issues/627
- The study found that after GitHub quietly removed streak counters, long streaks, weekend work and single-commit days all dropped. Developers had been working *for the counter*.
- Hanselman's argument: the graph is incomplete (public only), comparing yourself to others is unhealthy, and using it in hiring raises equity problems.

**Transfer to Forge**
- Achievements as "milestones as facts" can survive only in the form Blair recommends: they mark a meaningful *state of the repo* that Forge can check. Examples: "every declared tool enforces", "no rule undecided", "on the preferred formatter".
- No rarity across projects (already decided: no cross-project leaderboard). Within one repo, "rarity" has no meaning.
- No streaks, ever. A streak rewards daily churn, and Forge state is a property of the repo, not of activity.
- Hidden achievements are pointless for a deterministic tool. Everything Forge knows should be inspectable.

---

## 4. Progression and onboarding checklists

- Duolingo path redesign (primary): https://blog.duolingo.com/new-duolingo-home-screen-design
- Interview, "decreasing confusion and increasing learning outcomes": https://www.nbcnews.com/tech/tech-news/duolingos-update-redesign-luis-von-ahn-interview-rcna44655
- Backlash, loss of freedom: https://piunikaweb.com/2022/12/16/duolingo-app-update-with-path-ui-faces-backlash-from-users/
- Apple "Behind the design": https://developer.apple.com/news/?id=jhkvppla
- Appcues checklist examples: https://www.appcues.com/blog/best-checklist-examples
- Progress bar psychology: https://userpilot.com/blog/progress-bar-psychology/
- Perceived progress, endowed progress effect: https://uxdesign.cc/the-power-of-perceived-progress-motivating-users-through-design-e91b1957266b
- SaaS checklist patterns ("show progress, keep it truthful"): https://www.saasui.design/blog/saas-onboarding-checklist-ux-patterns
- Pattern gallery: https://www.saasframe.io/patterns/onboarding-checklist
- Stripe account checklist (primary): https://docs.stripe.com/get-started/account/checklist

**Duolingo.** The tree let "two people [spend] the same hours … but end up in different places" and left learners unsure of the "correct" way. The path fixed that with one sequence, units with a guidebook, and descriptive labels ("get directions" instead of "Travel 2"). The cost was a loss of freedom and real backlash. The lesson is that a recommended path removes confusion, but forcing it removes autonomy.

**Checklists**
- Endowed progress: a card that starts 20% done gets finished about twice as often.
- Keep lists to 4–7 items, keep them visible (Zeigarnik effect), and keep progress truthful.
- Stripe's checklist is a plain go-live list.

**Transfer to Forge**
- Forge's equivalent of endowed progress is *honest*. On the first run, most rules are already enforced because the tools exist. Show that first ("612 rules enforced from day one") before the gaps. This is truthful, not a trick.
- Use descriptive labels (Duolingo's lesson): "Type-check with ty" rather than "python/ty".
- Recommend one path, but never force it. The preferred move stays a suggestion with a guide.

---

## 5. Gamification criticism and motivation theory

- Ian Bogost, "Gamification is bullshit" (primary): https://www.bogost.com/blog/gamification_is_bullshit.shtml
- MIT Tech Review, gamification as behaviorism: https://www.technologyreview.com/2024/06/13/1093375/gamification-behaviorism-npcs-video-games/amp/
- "Why gamification is malarkey": https://journals.library.mun.ca/index.php/mwatch/article/view/1741
- Overjustification and gamification: https://medium.com/gamification-curated/why-the-overjustification-effect-is-the-catch-22-of-gamification-5022a4e9ad79
- Yu-kai Chou, overjustification: https://yukaichou.com/gamification-analysis/overjustification-effect/
- Gamification spoiling learning (Duolingo case): https://arxiv.org/pdf/2203.16175
- "Shallow BPL gamification" as a failure source: https://doaj.org/article/f9c9ef1a863443c39bcf8cdbd4c0e398
- Goodhart's law: https://en.wikipedia.org/wiki/Goodhart%27s_law
- Self-determination theory: https://en.wikipedia.org/wiki/Self-determination_theory

**Key points**
- Bogost: gamification mistakes "incidental properties like points and levels for primary features". It is a "just add points" sales technique, which he calls "exploitationware".
- Margaret Robertson calls the same practice "pointsification".
- Deci, Koestner and Ryan's 1999 meta-analysis (128 experiments): tangible expected rewards lower free-choice intrinsic motivation, while *verbal or informational feedback raises it*.
- Positive, informative feedback boosts competence. Competition and performance-contingent rewards undermine it.
- Self-determination theory names three needs. **Autonomy**: I chose this. **Competence**: I can see I am capable and the feedback is informative. **Relatedness**: it connects to people I care about.
- Goodhart: when a measure becomes a target, it stops being a good measure. Scorecard's own README says its checks are heuristics, and "a low score is not a definitive indication of risk": https://redirect.github.com/ossf/scorecard/blob/main/docs/checks.md
- Vendor commentary on Goodhart and Scorecard: https://safeguard.sh/resources/blog/openssf-scorecard-v5-release
- "The mismeasure of open source": https://nesbitt.io/2026/05/09/the-mismeasure-of-open-source
- Lighthouse precedent for separating score from advice: only metrics count, while Opportunities, Diagnostics and Passed audits do not. https://developer.chrome.com/docs/lighthouse/performance/performance-scoring
- "How to hack your Lighthouse score" (gaming in practice): https://smashingmagazine.com/2024/06/how-hack-google-lighthouse-scores-2024

**Transfer to Forge.** Forge's feedback is *informational*: "rule X is enforced by ruff 0.8 here". That is exactly the kind of feedback self-determination theory says builds competence. Wrapping it in XP or badges risks turning information into a controlling reward. There is also a specific Goodhart trap for Forge: if "rules enforced" becomes the score, the cheapest way up is to accept every setup, even setups the team rightly declined. "Setup declined" must therefore count as a **resolved** state, not a gap.

---

## 6. Visualizations for hierarchical and dependency data

### Sunburst, icicle and treemap
- DaisyDisk (sunburst) vs WinDirStat (treemap): https://appmus.com/vs/windirstat-vs-daisydisk

**What works.** You read the size of things at a glance and drill down by click (DaisyDisk). WinDirStat's treemap is famous for making one huge file jump out.

**Transfer to Forge.** Packs nest (python → django → pytest-django), so a sunburst is a natural fit: the center is the repo, rings are pack depth, arc size is the rule count, and color is the share enforced. The pack that holds most of the unenforced rules shows as a big grey arc, the way the biggest folder shows in DaisyDisk. A treemap is better for "where are the gaps" across many packs at once. These answer "where is the gap?" better than a tree does.

### Dependency graphs
- Nx graph (primary): https://nx.dev/docs/features/explore-graph
- Affected-graph blog: https://nx.dev/blog/ci-affected-graph
- npmgraph: https://npmgraph.js.org

**What works.** Focus on one node shows its ancestors and descendants and dims the rest. Same-folder nodes collapse into composites. Include and exclude filters. An "affected" view for a change. JSON export.

**Transfer to Forge.** Focus mode on a rule shows its pack, why the pack is active (reason tree), the tool and version that enforce it, and the config that holds the settings. That is the honest "dependency" view of one rule. Collapse packs into composites by default.

### Tech Radar (adopt / trial / assess / hold)
- Build your own radar (primary): https://www.thoughtworks.com/insights/blog/build-your-own-technology-radar
- BYOR tool: https://www.thoughtworks.com/en-gb/radar/byor

**What works**
- Four rings with plain, opinionated meanings. "Hold" means "don't start anything new with this technology; there's no harm in using it on existing projects".
- Blips carry a description and an `isNew` flag. Quadrants group the blips.
- It is open source and can be self-hosted.
- Engineers already know it, so it is a serious, non-childish idiom.

**Transfer to Forge.** This is a near-perfect fit for **preferred chains**. ruff, ty, uv and pydantic 2 sit in Adopt. black, mypy, pip and pydantic 1 sit in Hold: still supported, and fine on existing projects. The radar can be *per repo*: each blip is a tool the repo uses, placed in the ring Forge's packs assign. The "move" arrow from Hold to Adopt links to the migration guide. Quadrants could be formatters/linters, type checkers, environment/packaging, and frameworks. A radar says "this is what we prefer" without scoring the team.

### Wardley maps
- Wikipedia: https://en.wikipedia.org/wiki/Wardley_map
- Evolution stages: https://www.wardleymaps.com/evolution

**What works.** Two axes: the value chain (visible to the user at the top, invisible plumbing below) and evolution (genesis → custom → product → commodity). Movement arrows show where a component is heading.

**Transfer to Forge.** The idea worth borrowing is the **movement arrow**. A preferred chain is a component moving along an axis. The full Wardley grammar is too strategic for a repo-health page.

### Metro map roadmaps
Use lines for tracks (python, js, infra), stations for states, and interchanges where tracks share a tool. This is legible, linear and non-childish. It could render preferred chains as lines ("Formatter line: black → ruff format"), with the "you are here" station marked.

### Code cities and Gource
- CodeCity controlled experiment (ICSE 2011): https://www.inf.unibz.it/~rrobbes/p/ICSE2011-codecity.pdf
- Wettel thesis and site: https://www.inf.usi.ch/faculty/lanza/PUBS/M/Wett2010a.pdf
- Gource: https://gource.io

**What they show.** CodeCity (classes as buildings, packages as districts) was validated as at least as effective as conventional tools on comprehension tasks. Gource is spectacular but serves as a demo or talk visual, not a working tool.

**Transfer to Forge.** A city of packs, with rule-count height and enforced/gap coloring, would be a memorable one-off "poster" view. It is not a daily driver. The Gource idea in small form could be useful: an animated replay of a repo's enforcement history over commits, for a README or a PR.

### Renovate Dependency Dashboard (the engineer's "quest log")
- https://docs.renovatebot.com/key-concepts/dashboard

**What works**
- One living issue in the repo. It groups pending work by typed reason: Rate-Limited, Pending Approval, Awaiting Schedule, Closed/Ignored, Deprecated/Abandoned with replacement.
- It exists because "without it, pending or blocked updates are essentially invisible unless you check logs".
- You act through checkboxes.
- Engineers like it. It is the closest existing product to Forge's typed-reason model.

**Transfer to Forge.** Forge's six typed reasons map 1:1 onto Renovate-style sections. "Deprecated, with replacement available" maps directly onto preferred chains. The dashboard can live where the team already looks (a file, a PR comment, an artifact page), with one action per item.

---

## Patterns to steal

1. **State on the element** (Factorio). Each rule or pack node carries its state glyph and color itself. No separate legend panel to cross-reference.
2. **Typed buckets of "not yet"** (Renovate). Group by *why* (missing tool, out of span, declined, config lacks settings, waiting for dependencies, undecided), each with its one action.
3. **Boost from facts** (Civ VI Eureka). Show which existing repo fact already half-satisfies a pending item. Progress comes from facts, never from clicking.
4. **Three next moves** (Stellaris cards, made deterministic and explained). A short ranked list with "why this" and the rule delta.
5. **Spine versus side research** (Satisfactory). Required enforcement and optional preferred migrations live in different visuals and different counts.
6. **Two-variant slots, reversible** (Hades mirror). Formatter: black | ruff. Type checker: mypy | ty. Both are valid, and you can see what each enforces.
7. **Search-to-highlight and "path to here"** (PoE requests, Nx focus). Dim everything else and show the chain of facts between the current state and "enforced".
8. **Rings with plain meanings** (Tech Radar). Adopt/Hold language for preferred chains, a serious idiom that engineers already know.
9. **Honest endowed progress** (checklists). Open with what is already enforced. It is usually most of it, and it is true.
10. **Descriptive labels** (Duolingo). "Type-check with ty", not "python/ty/T1".
11. **Score separate from advice** (Lighthouse). If any number is shown, make clear what counts and what is merely guidance.
12. **Event log for returning readers** (quest logs, "just logs"). A dated history of enforcement changes, useful to a human and to Claude after a break.

## Anti-patterns

- **Streaks and daily activity counters.** They change behavior toward the counter (GitHub study). Forge state is a repo property, not activity.
- **Badges for their own sake.** GitHub achievements produced spam and unclear meaning. Bogost's "just add points".
- **Cross-project leaderboard or rarity %.** Comparison crowds out intrinsic motivation, invites gaming, and repos with different stacks are not comparable.
- **Percent-complete as the headline.** Goodhart: "accept every setup" is the cheapest way to 100%, and declining is legitimate. Lighthouse and Scorecard both had to say that the score is not the verdict.
- **Invented tiers or arbitrary prerequisites.** The skill-tree "chopping before double jump" problem. Only draw edges Forge actually computes.
- **"Unlock" framing for things that are on by default.** Rules are not earned. They enforce as soon as the facts allow. Calling them unlocks implies Forge withholds them.
- **The full graph as home screen.** PoE-scale overwhelm with about 720 rules.
- **Pre-planned queues that hide outcomes.** Factorio removed its queue because unlocks went unnoticed and it felt like a chore.
- **Hidden achievements and hidden weights.** A deterministic tool must be fully inspectable.
- **Forcing the recommended path.** Duolingo's backlash. Legacy tools stay supported, so preferred moves are suggestions.
- **Childish chrome.** Confetti, XP bars, level-up sounds. Factorio, a game for engineers, deliberately chose a "neutral and sober look".

## Challenge: is the tech tree the right metaphor?

**What the tech tree gets right**
- It shows real dependencies: a rule needs a tool, a pack needs its parent pack.
- It makes a large space navigable.
- It makes "what does this move give me" visible: +N rules.
- The owner's instinct is about *progress toward a recommended setup*, and progress is a valid thing to show.

**Where it breaks for Forge**
1. **Most of Forge's state is not a choice.** A tech tree is a choice engine with scarce points and opportunity cost. Forge has almost no scarcity. You do not spend points to enforce pytest rules. Real choices are rare (setup accept or decline, preferred move), and the rest are facts to fix (install a tool, update config) or waits (dependencies). A tree whose nodes are mostly chores is the Factorio queue the developers removed: a to-do list in costume.
2. **The topology is not a tree.** Packs nest, but rule enforcement depends on a *conjunction* of facts: pack active AND tool present AND version in span AND config has the settings AND setup not declined. That is a checklist per rule, or a DAG at best. Drawing it as a tree invents a sequence.
3. **"Unlock" misstates the product.** Forge enforces whatever it can and explains the rest. Saying the user "unlocks" rules implies withholding, which contradicts Forge being an engine that applies its stack's knowledge automatically.
4. **Declining is legitimate.** In a tech tree, unresearched nodes are failure or not-yet. In Forge, "setup declined" and "stays on black" are valid end states. A tree that greys them forever shames a correct choice.
5. **Who reads it.** Both readers matter: the human, and Claude through the CLI. Claude needs the typed reason and the action, not the picture. The visual must be derived from the same facts the CLI prints. The picture is a view, never the model.

**When it becomes noise or childish.** When the UI rewards motion rather than informing (XP, levels, confetti), when numbers compare repos, when a badge appears for something Forge did on its own, or when the visual is decorative and slower than `forge status`.

**What serious engineers respond to**
- Honest, typed, actionable status: Renovate's dashboard, Lighthouse's opportunities, CI checks.
- Deltas: "this move enforces 38 more rules and retires 22".
- Provenance: why this rule applies here, which tool and version enforce it.
- An opinion with an escape hatch (Tech Radar Hold: "no harm on existing projects").
- Being left alone when nothing is wrong.

In self-determination terms this is competence through informative feedback, autonomy through valid declines and reversible slots, and no forced relatedness or leaderboard.

**Verdict.** Keep the *progression feeling*, which means visible deltas and a recommended direction. Drop the *tree as home screen* and the *unlock* verb. A tree or DAG is good as a **drill-down for one pack or rule** (focus mode), not as the overview.

## Alternative metaphors

| Metaphor | What it shows well | Forge mapping | Risk |
|---|---|---|---|
| **Dashboard with typed buckets** (Renovate) | Every "not yet" with its reason and one action | The six typed reasons as sections | Plain. This is the point. |
| **Tech Radar per repo** | Opinion with escape hatch; movement | Preferred chains: Adopt (ruff, ty, uv, pydantic 2) and Hold (black, mypy, pip, pydantic 1) | Only covers tools, not rules |
| **Sunburst of packs** (DaisyDisk) | Where the rules are and where the gaps are, at a glance | Nested packs; arc = rule count; fill = enforced share | Small packs become slivers |
| **Loadout or slots** (Hades mirror, RPG equipment) | Mutually exclusive tool choices, reversible | Formatter, linter, type checker, env manager, model library slots | Few slots for some stacks |
| **Metro map** | Linear migrations with "you are here" | Each preferred chain is a line; stations are versions and tools | Static and hand-laid out |
| **Instrument panel or preflight checklist** (aviation) | Go/no-go per system, nothing else | Each pack is a system with green / amber (typed reason) / off (declined) | Feels clinical, but engineers like clinical |
| **Building inspection report or certificate** | Per-item finding with reason and fix; dated | A dated snapshot of enforcement, shareable in PRs | Could become a compliance chore |
| **Field guide or bestiary** (Pokédex, Hollow Knight hunter's journal) | Discovering what the stack knows; entries fill in as encountered | Each pack's entry fills in as the repo makes it active; shows its rules and guides | Collection itch, but gentle and informational |
| **Map with fog of war** | What Forge knows versus what is undecided | Undecided rules and unknown versions as fog; facts lift it | Fog implies exploring is the action, when the action is often installing |
| **Changelog or event log** | What changed and when | Enforcement history per commit | Not an overview |

## New UI ideas for Forge

1. **"Status" page with typed buckets.** Like Renovate's dashboard, it opens with an honest headline: "612 of 720 active rules enforced here". Below that is one section per typed reason, each line naming its one action ("install ty ≥ 0.0.1", "add Forge's settings to `[tool.ruff]`"). "Declined" is shown as resolved, in a calm color, not as a gap. The same data comes from a `forge status --json`, so Claude reads the same thing.

2. **"Next three moves" cards.** Deterministic Stellaris cards: the three actionable items with the biggest rule delta, each showing "+N enforced / −M retired", the reason it is pending, and the fact that already half-satisfies it (the Civ boost line). No hidden weights. Each card has a "why this card" line.

3. **Stack Radar per repo.** A Tech Radar where blips are the repo's tools placed by the packs' preference (Adopt / Hold). A Hold blip shows an arrow to its preferred successor, labelled with the rule delta and linking to the migration guide. Hold uses Thoughtworks' wording: supported, no harm on existing code.

4. **Loadout panel for preferred chains.** Slots (formatter, linter, type checker, env/packaging, validation lib), each with the current tool, the preferred one, and a two-column diff of the rules each enforces. Switching is a reversible decision with a guide, as in the Hades mirror. Staying is a valid end state.

5. **Pack sunburst with focus mode.** The center is the repo, rings are pack nesting, and arc size is the rule count. Fill is enforced (solid), typed reason (hatched, glyph per reason) or declined (outline). Clicking a pack opens Nx-style focus: why the pack is active (reason-tree facts), its rules, and the tool and version per rule, with everything else dimmed.

6. **Rule provenance card ("path to enforced").** For any rule, a short vertical chain of the conjunction of facts: pack active ← reason; tool present; version in span; config carries settings; setup accepted. Each link is ✓ or the typed reason. This is PoE's "path to node with count", but the path is the honest checklist, not an invented tier.

7. **Milestones as facts, quietly.** A short fixed list of repo-state milestones Forge can check, shown as dated facts, not badges. Examples: "All declared tools enforce (since 2026-12-10)", "No rule undecided", "On preferred formatter". No rarity, no streaks, no notifications. They are lines in the status page and the log. The date is the only "reward".

8. **Enforcement log.** A quest log in the "just logs" style. One dated line per change ("ty 0.0.5 installed → 41 rules enforced; mypy rules stepped aside"), derived from snapshots per commit. Useful to a returning human and to Claude at session start. A compact sparkline of enforced count over commits can head it. This is a trend, not a streak.

9. **Migration quest card.** One tracked preferred move at a time, Witcher-style: a guide link plus objectives that Forge ticks itself from facts (successor installed → config migrated → legacy tool's rules step aside). Shows the before/after delta. The card can be pasted into a PR description.

10. **Poster view (optional, shareable).** A one-off CodeCity or Gource-like render of the repo's packs as districts, with height = rules and color = enforcement, or an animated replay of enforcement over history. Explicitly a celebration and README asset, never the working view. Good for the owner's "video game" impulse without polluting the daily tool.
