# Forge UI conception

Discussion material only: no engine change is decided here.

- `portfolio.html`: the consolidated portfolio (published: https://claude.ai/artifact/4xGjdrsxiZscyQcBZA1VhF).
  Open it in a browser or read the concept data in its `<script>`.
- `rendering-map.html`: THE design to settle before any trial: rules, surfaces, next steps, statusline grammar, 38 use cases mapped, components, contract, Forge changes F1–F9, open questions Q1–Q6, trial plan. Terminal and Claude Code only.
- `realistic.html`: six terminal/Claude Code scenes, today vs a realistic next step from existing Forge output and documented Claude Code surfaces (statusline, mods, systemMessage, statusMessage). Owner: terminal and Claude UI scenes feel right; PR/CI later (new features, not renderings).
- `scenes.html`: eight animated scenes of real use, each with the scoped interface it reads (published: https://claude.ai/artifact/7p3FQDBnRBfxbeH7Z2JFWM).
- `report-mock.html`: clickable mock of `forge report --html`. Owner verdict: it fails, everything dropped at once with no guidance. Kept as a counter-example.
- `research/`: raw notes of the research tracks, each tool with its UI features, what transfers to Forge and a challenge.
  - `scorecards.md`: Backstage/Soundcheck, Cortex, OpsLevel, Port, OpenSSF Scorecard, Sonar, CodeScene, Codecov, Lighthouse
  - `desired-state-and-inspectors.md`: Argo CD, Flux, Terraform/Pulumi/Atlantis, chezmoi, Nix, ESLint config inspector, Nx, "why" explainers
  - `upgrades-and-migrations.md`: Renovate, Dependabot, Moderne, Codemod, ng update, Sourcegraph Batch Changes, AI migration tools
  - `policy-and-agent-observability.md`: Semgrep, OPA/Styra, Kyverno, GitHub rulesets, LaunchDarkly, LangSmith/Langfuse, Claude Code hooks dashboards
  - `games-and-visual-metaphors.md`: tech trees, achievements, gamification critique, radar, treemaps, alternative metaphors
  - `in-flow-surfaces.md`: Claude Code statusline/mods/hooks routing, VS Code, PR surfaces, TUIs, doctor checklists, served UIs
  - `authoring-studios.md`: Semgrep editor, ast-grep, CodeQL, OPA playground, Promptfoo, rule previews
  - `critique-v2.md`: independent review of portfolio v2 against the spec
  - `onboarding-fleet-ai-native.md`: DeepWiki, Backstage TechDocs, fleet views, generative UI (A2UI)

## Main conclusions (v3, after the independent review in research/critique-v2.md)

1. One report, many renderers; every output tagged with its audience (person / agent).
2. Checklist and plan are the core metaphors; the tech tree is a drill-down; no score, no badges, no ranking.
3. Every action names who acts (you, the agent, Forge); Forge never changes code itself.
4. Static first (`forge report --html`), served page only if needed.
5. Minimal product: status re-laid out (+ doctor view), explain by id or path, a moves section, a static report outside the repo, a PR renderer (summary, decision review, Forge update review).
6. Moves already reach the agent (05.107); staying = `off` on the move's migrate capability.
7. Open governance question: a pack-level decision silently binds rules a later Forge version adds (07.10).
8. Engine asks, each awaiting a go: moves section, explain by path, plan before/after comparison, saved plan, optional event log.
