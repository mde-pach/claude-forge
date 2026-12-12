# Desired-state, plan/apply, drift UIs and config inspectors: research for Forge

Scope: how desired-state tools (GitOps, IaC, dotfiles, Nix, Ansible) and config inspectors / "why" explainers show desired versus live state, diffs, reasons, consent and ownership, and what transfers to Forge.

Forge concepts used below:
- **pack**: YAML knowledge for one technology.
- **applicability + reason tree**: which condition held and what was observed.
- **desired state**: what `forge apply` computes.
- **record**: `forge.lock`.
- **change set**: settings entries, owned files, include lines (setups), and the hook-manager block.
- **drift**: disk versus record (modified, missing, not Forge's, entry overridden).
- **stages**: per-pack decision (project/personal/off), setups one by one with diffs, consent for shared files, and up to 3 re-plan rounds.
- **tools**: resolved with provenance (repo, environment, pinned download, machine), driven per version span, with a config audit.

Pages were read during research (2026-12-12) where a URL is given. The rest comes from working knowledge of the tools and is marked *(knowledge)*.

---

## 1. GitOps / Kubernetes

### Argo CD UI
URLs: https://argo-cd.readthedocs.io/en/stable/user-guide/diffing/ , https://argo-cd.readthedocs.io/en/stable/user-guide/sync-waves/ , https://argo-cd.readthedocs.io/en/stable/user-guide/sync-options/

**On screen:**
- **Application tiles.** Each app has two independent badges:
  - **Sync status**: Synced / OutOfSync / Unknown. This compares desired with live.
  - **Health**: Healthy / Progressing / Degraded / Suspended / Missing. This asks whether the live thing works.
- **Application details as a resource tree.** The tree runs from the App through Deployment and ReplicaSet to Pod. Each node carries its own sync and health icons and a kind icon. There are alternative "network", "list" and "pods" views of the same tree.
- **Per-resource panel:**
  - SUMMARY, with the live manifest and the desired manifest.
  - DIFF, with "compact" and "inline" toggles. Fields managed by others and fields in `ignoreDifferences` are not shown as drift.
  - EVENTS and LOGS.
- **Sync panel.** It has a checkbox per out-of-sync resource for a selective sync, plus options: Prune, Dry run, Apply only, Force, Replace, Server-side apply. A "Sync" button runs it.
- **App-level DIFF.** It covers every out-of-sync resource at once.
- **Status icons for special cases:**
  - "Requires pruning": the resource is live but no longer desired.
  - Orphaned resources: live in the namespace but not tracked. These are hidden by default and can be warned about.
- **Sync operation view.** It shows the phase (PreSync / Sync / PostSync), the wave, and a per-resource result and message.
- **Refresh / Hard refresh.** One re-compares; the other also re-renders the desired state.
- **Self-heal and auto-prune switches.** They are set per app.
- **Ownership** is shown via the tracking label/annotation. A resource carrying another app's label is flagged as shared (`SharedResourceWarning`).

**Desired vs live:** this is the central idea. There are always two badges, and drift is defined *after normalisation* (ignoreDifferences, `managedFieldsManagers`, knownTypeFields). So an app can be "OutOfSync" for benign reasons, and the UI lets you declare those differences as not drift.

**Transfer to Forge:**
- Two orthogonal badges per pack/item:
  - **Sync**: disk vs desired vs record. Values: in sync / drifted (modified, missing) / needs pruning (recorded but no longer desired) / not Forge's (orphan).
  - **Health**: is the rule actually working? The tool resolved, the version is inside its span, the config audit passed, the last run succeeded.
- A **resource tree** maps naturally: repo, then scope (dir), then pack, then items (settings entries, owned files, setups, hook block). Each node gets both badges.
- **Selective sync with per-item checkboxes** corresponds to consent on individual setups and shared-file writes.
- **Phases/waves** correspond to Forge's stages: decisions, then setups, then shared-file consent, then re-plan rounds. A sync-operation timeline that shows the round number is directly useful.
- **ignoreDifferences** corresponds to "entry overridden" drift that the person accepts. Forge could show it as *acknowledged drift* rather than an error.

**CHALLENGE:**
- Argo's model assumes a controller that continuously reconciles (self-heal). Forge is run on demand and must never silently overwrite a person's edits to their own tool config.
- "Self-heal" is the wrong default. For Forge, drift is often a *signal from the person* ("I changed my ruff config"). It should be treated as input to re-plan, not as something to erase.
- The "health" axis also needs care. Under "rules are structural", health must be a deterministic fact (tool resolved, exit code), never a judgment.

### Flux UIs (Weave GitOps, Flux Operator, Capacitor) *(knowledge)*
URLs: https://fluxcd.io/flux/components/kustomize/kustomizations/ , https://github.com/gimlet-io/capacitor

**Background:** Weave GitOps was the reference Flux UI until Weaveworks closed in 2024. Its successors are the community UIs (Capacitor) and the Flux Operator's status reporting / web UI.

**On screen:**
- A list of sources (GitRepository, OCIRepository) and reconcilers (Kustomization, HelmRelease).
- Each entry shows:
  - Ready condition, message, and the last applied revision vs the last attempted revision.
  - Suspended flag.
  - **Inventory**: the list of objects this reconciler owns.
- Actions: Reconcile now, Suspend/Resume.
- Graph view: source, then kustomization, then objects.

**Transfer:**
- **"Last applied revision vs last attempted"** is a precise and cheap signal. Forge could show "record written at pack-set hash X; current plan computed from pack-set Y".
- **Inventory as an explicit owned-list** is exactly `forge.lock`. Make it browsable.
- **Suspend** corresponds to a pack set to "off" (or "personal").

**CHALLENGE:** the condition-message model (one opaque Ready string) is weaker than Forge's reason tree. Do not regress to a single status string.

### Crossplane UIs (Komoplane, Upbound console) *(partly knowledge)*
URL: https://github.com/komodorio/komoplane

**On screen:**
- Claims, then composite resources, then managed resources, shown as a relations graph.
- Each node shows its Synced and Ready conditions.
- Events, and the YAML of each layer.

**Transfer:** the layered "abstraction to concrete" chain matches pack, then rule/capability, then concrete written entries. Clicking a written line in `.claude/settings.json` should walk *up* to the pack item that produced it.

**CHALLENGE:** composition graphs get deep and unreadable. Forge's chain is short (pack, item, file location), so keep it to a breadcrumb, not a graph.

### Lens / Headlamp / k9s
URLs: https://headlamp.dev/ , https://k9scli.io/topics/commands/ *(knowledge)*

**On screen:**
- **k9s.** A TUI with `:resource` command-mode navigation and a table per kind with status colouring.
  - Single-key actions: `d` describe, `e` edit, `l` logs, `y` yaml, `ctrl-d` delete with confirm.
  - `:xray` gives a tree view; `:pulse` gives a live summary.
  - Popeye "sanitizer" scores with explanations.
- **Headlamp.** A web/desktop UI with a plugin system and a "Map" view of resource relations.
- **Lens.** A desktop IDE for clusters, with a catalog and hotspots.

**Transfer:**
- k9s's keyboard grammar is a strong TUI template. A `forge tui` could offer:
  - `:packs`, `:items`, `:drift`, `:tools`, `:setups`.
  - On a row: `d` explain (the reason tree), `y` show the pack YAML, `D` diff, `a` apply this, `x` remove/turn off.
- **Xray tree** matches pack, item and file.
- **Popeye-style score** matches a "tool config audit" summary per tool.

**CHALLENGE:** these tools browse *live* state with no plan step. Forge's core action is plan → consent → write. A TUI must put the pending change set first, not the live inventory.

---

## 2. Infrastructure as code: plan / apply

### Terraform CLI + HCP Terraform (Terraform Cloud)
URLs: https://developer.hashicorp.com/terraform/cloud-docs/run/states , https://developer.hashicorp.com/terraform/cloud-docs/workspaces/health

**On screen (CLI):**
- Action symbols: `+` create, `-` destroy, `~` update in place, `-/+` replace, `<=` read.
- A summary line: "Plan: 2 to add, 1 to change, 0 to destroy".
- The "# forces replacement" annotation on the attribute that causes the replace.
- `(known after apply)` placeholders.
- A separate **"Objects have changed outside of Terraform"** section, which is drift detected during refresh. It is shown *before* the plan, distinguishing "the world moved" from "you changed config".

**On screen (HCP):**
- A run pipeline with named stages: Pending, Fetching, pre-plan tasks, Plan, post-plan tasks, Policy check, Cost estimation, pre-apply tasks, Apply, post-apply tasks.
- The run pauses at "Needs Confirmation" or "Policy Override". Only a user with the right permission can Confirm & Apply or Discard. Policy failures are tiered: advisory, soft-mandatory (overridable), hard-mandatory.
- **Structured run output:** resources filterable by action (create/update/delete/replace), each expandable to an attribute-level diff. Sensitive values are masked.
- **Health:** scheduled drift detection and continuous validation (check blocks) mark the workspace "Drifted" or "Checks failed".
- Workspace list badges show the latest run state.

**Transfer:**
- **The action vocabulary.** Forge's change set should use exactly five verbs with fixed glyphs: create, update, remove (prune), adopt (take ownership of an existing matching file), leave (keep as is). A single summary line follows, for example "3 to write, 1 to update, 1 to remove, 2 setups need consent".
- **"Changed outside of Forge" section first, then "What Forge will do".** This maps one to one onto drift (disk vs record) versus plan (desired vs record). It is the single most transferable idea.
- **Why it changes.** Forge's re-plan reason is the analogue of "forces replacement". Example: "this include line is re-proposed because ruff moved from 0.4 to 0.6 and the span changed".
- **Tiered policy outcomes** map onto Forge's consent tiers:
  - personal/owned files: auto.
  - setups in shared tool configs: per-item consent (soft).
  - "not Forge's" conflicts: cannot proceed without the person (hard).
- **The run timeline** is Forge's stages and re-plan rounds, with round 1/2/3 shown explicitly.

**CHALLENGE:**
- The HCP model is multi-user with roles. Forge is one person at a laptop, with Claude Code as a second actor.
- The real "second approver" is the agent: Claude might call `forge apply`, and the human must consent to shared-file writes.
- Don't import role/permission machinery. Instead, model the actor ("proposed by Claude in session X", "consented by you").
- Plan files are snapshots. Forge's disk can change between plan and apply, so a saved plan needs a staleness check (hash of the inputs), like Terraform's "saved plan is stale".

### Pulumi (CLI preview/up + Pulumi Cloud)
URL: https://www.pulumi.com/docs/iac/cli/commands/pulumi_preview/

**On screen:**
- The `pulumi up` interactive prompt: **yes / no / details**. "details" expands the full diff inline before you answer, which is a three-way choice at the prompt.
- `--diff` gives a rich diff. `--show-sames` lists unchanged resources. `--show-replacement-steps` splits a replacement into its steps.
- `--expect-no-changes` fails CI on drift.
- `--save-plan` writes a constrained update plan; `up --plan` then refuses to do anything outside that plan.
- Pulumi Cloud adds:
  - an update timeline;
  - per-update resource changes;
  - a "diff" tab;
  - stack outputs;
  - Deployments, drift detection with optional remediation, and Insights (a resource search).

**Transfer:**
- The **yes / no / details** prompt is ideal for each setup in `forge apply`. Extend it to **yes / no / details / why**, where "why" prints the reason tree.
- **`--show-sames`** gives a "show unchanged items" toggle. Default off, so the change set stays short.
- **`--expect-no-changes`** gives `forge status --check` for CI and pre-commit: non-zero exit on drift.
- **Constrained plan (`up --plan`)**: the person reviews `forge plan > plan.json`, and `forge apply --plan plan.json` refuses anything not in it. This is a strong safety property when Claude runs apply.

**CHALLENGE:** Pulumi's diff is per resource property. Forge's changes are text edits inside files the person also edits, so a property diff is not always available. The diff must sometimes be a text hunk. That is acceptable, but present it scoped to the marked block or include line, never the whole file.

### Atlantis (PR comments)
URL: https://www.runatlantis.io/docs/using-atlantis

**On screen:**
- **Commands are typed in PR comments:** `atlantis plan -d dir`, `atlantis apply -p project`, `atlantis unlock`, `atlantis approve_policies`.
- **Plan comments:**
  - The bot posts the plan per project, collapsed under `<details>`.
  - Each comment has a summary and a footer giving the exact command to apply that project or to apply all.
- **Safety:**
  - Directory/workspace locks prevent two PRs from planning the same thing.
  - Apply requirements (approved, mergeable, undiverged) gate the apply.
  - Apply uses the saved plan, and flags given at apply time are ignored.

**Transfer:**
- A **Forge PR bot / GitHub Action** that comments on PRs whose diff changes Forge inputs:
  - **pack applicability inputs**: `pyproject.toml` deps, new `package.json`, ruff version.
  - **owned outputs**: someone hand-edited `.claude/settings.json` inside Forge's entries, which is drift arriving via PR.
- The comment carries:
  - the applicability delta ("pytest pack now applies to `services/api` because `pytest>=8` appeared in its `pyproject.toml`");
  - the change set;
  - copy-paste commands (`forge apply`, `forge explain pytest`).
- **"Footer with the next command"** is a nice small pattern for the CLI too: every `forge status` ends with the one command to run next.

**CHALLENGE:**
- Atlantis applies on the server. Forge writes into the working tree, which is per person, plus personal state.
- A PR bot can *report* and *propose a commit* (a suggested-changes block), but personal-scope decisions cannot be made in a PR.
- Locking is irrelevant.
- Avoid comment spam: one sticky comment, updated in place.

### Spacelift / env0
URLs: https://docs.spacelift.io/concepts/run/proposed , https://docs.env0.com/docs/drift-detection *(env0 from knowledge)*

**On screen:**
- **Spacelift:**
  - Proposed runs on non-tracked branches only preview and report.
  - Tracked runs apply.
  - A **run delta** (+N ~N -N) is posted as commit status and PR comment.
  - Plan policies (OPA/Rego) can deny or warn. A warning plus approval policies puts the run into "pending review", which waits for named approvers.
  - Run states: Unconfirmed → Confirmed/Discarded.
- **env0:**
  - Approval policies.
  - Scheduled drift detection with drift notifications and a drift "cause" view.
  - Environments as first-class cards with TTL and cost.

**Transfer:**
- **"Proposed" vs "tracked" maps to `forge plan` vs `forge apply`.** Forge should keep "proposed" visible as a state, not just ephemeral output. A pending change set persisted in a file means a UI can show "3 proposals waiting for you" and Claude can see the same thing.
- **Delta badge (+3 ~1 -1)** is a compact status for an editor status bar or Claude Code statusline.
- **Warn vs deny policies**: Forge's own rules have the same tiering.

**CHALLENGE:** Rego-style policy engines are exactly what "rules are structural" forbids for deciding *whether* a rule applies. Steal the presentation of verdict tiers, not the programmable judgement.

### Rover / Inframap
URLs: https://github.com/im2nguyen/rover , https://github.com/cycloidio/inframap

**On screen:**
- **Rover:**
  - A local web server on :9000, or a standalone static zip / SVG.
  - Explorer tree on the left, graph in the centre, resource detail on the right.
  - Nodes are coloured by plan action (create/update/delete/replace).
  - Modules are shown as nested boxes.
  - It can be exported as a static bundle.
- **Inframap:**
  - It reads state/HCL and draws a provider-aware graph.
  - It deliberately *drops* uninteresting nodes and keeps only meaningful connections.
  - Output is DOT.

**Transfer:**
- **Rover's static, offline export** fits Forge well. `forge status --html > forge.html` would give a self-contained page (explorer of repo → scope → pack → item, colour = action/drift), with no server or account. The same data powers a live mode.
- **Inframap's "prune uninteresting nodes" lesson:** a graph of every pack × every directory is noise. Show only nodes with a change, drift, or failing health by default.

**CHALLENGE:** graph views are pretty but rarely used to *decide* anything. Forge's decisions are per item, so the primary view must be a list/table; the graph is secondary, for the applicability map only.

---

## 3. Dotfiles / Nix / Ansible

### chezmoi
URLs: https://www.chezmoi.io/user-guide/command-overview/ , https://www.chezmoi.io/reference/commands/apply/

**On screen:**
- **`chezmoi status`**: two-column codes (like `git status`). The first column is the difference between last written and actual; the second is between actual and target. Letters: A added, D deleted, M modified, R run.
- **`chezmoi diff`**: the patch that apply would make.
- **`chezmoi apply`**: if a target "has changed since chezmoi last wrote it", it prompts per file. *(knowledge)* The options are diff / overwrite / all-overwrite / skip / quit.
- **`chezmoi merge`**: opens a three-way merge tool (source, target, destination).
- **`chezmoi managed` / `unmanaged`**: lists owned vs not-owned files.
- **`chezmoi verify`**: exits non-zero if anything differs.
- **`chezmoi add` / `re-add`**: pulls live edits back into the source.

**Transfer:**
- This is **the closest analogue to Forge**. It is a three-state model, recorded vs actual vs target, and it is literally Forge's record / disk / desired.
- **Two-column status letters** are a compact and precise drift display: column 1 is record vs disk (drift), column 2 is disk vs desired (plan).
- **Per-file prompt with diff / overwrite / skip / all** is the right consent UX for a shared file Forge previously wrote and the person then modified.
- **`merge` (three-way)** would let Forge reconcile an include line the person edited.
- **`re-add`** has a Forge counterpart: "keep the person's change" by marking the item as overridden in the record and not re-proposing it.
- **`managed` / `unmanaged`** corresponds to `forge owned` vs files in scope that Forge touches but does not own.

**CHALLENGE:**
- chezmoi owns whole files. Forge mostly owns *fragments* (settings entries, include lines, a marked block), so "overwrite" must be scoped to the fragment.
- chezmoi's source of truth is a repo the person edits. Forge's desired state is *computed* from packs. "Re-add" therefore cannot write back into a pack; it can only record an override.

### Nix: nvd, nix-diff, home-manager
URLs: https://gitlab.com/khumba/nvd , https://github.com/Gabriella439/nix-diff *(knowledge for formats)*

**On screen:**
- **nvd diff:**
  - "Version changes" lines like `[U.] #1 firefox 120.0 -> 121.0`. U = upgrade, D = downgrade, C = changed; a second column marks whether the package is in the explicitly selected set.
  - "Added packages" and "Removed packages" sections.
  - A closure-size delta.
- **home-manager switch** prints the nvd diff of the generation.
- **nix-diff:**
  - Explains *why* two derivations differ.
  - It recurses into the inputs and stops at the first differing leaf (an env var, a source hash, a build flag).
  - Its colour diff of argument strings is the "root cause" of a rebuild.
- **Generations:** every switch is a numbered generation, with rollback.

**Transfer:**
- **"Selected vs transitive" marker** matches items from packs the person chose ("project") vs items pulled in by applicability. A good column for the change set.
- **nix-diff's "explain the difference by recursing to the leaf input"** gives a `forge explain --diff <old-lock> <new>` that says "this hook block changed because pack `ruff` went 3→4, *because* `ruff` resolved 0.6.9 (environment) instead of 0.5.7 (pinned)". The reason tree becomes a *diff of reason trees*.
- **Generations / rollback**: each apply writes a lock generation, so `forge apply --to <generation>` or a "revert last apply" is just applying an older desired state.

**CHALLENGE:**
- Rollback in Nix is cheap because outputs are immutable store paths. Forge's outputs live in mutable shared files.
- Rolling back means re-diffing against the current disk, and could clobber person edits made since. A rollback is therefore a *plan*, never a blind restore.

### Ansible check / diff mode
URL: https://docs.ansible.com/ansible/latest/playbook_guide/playbooks_checkmode.html

**On screen:**
- Per task, a status: `ok` (already in desired state), `changed`, `skipping`, `failed`.
- A final PLAY RECAP per host.
- `--check` simulates; `--diff` adds before/after per file. Diff can be turned off per task with `diff: false` for sensitive content.
- **Limitation:** tasks whose conditions depend on earlier results cannot be simulated.

**Transfer:**
- **Idempotence vocabulary (`ok` / `changed` / `skipping`).** "skipping" with the condition shown is the analogue of a pack item that doesn't apply.
- **PLAY RECAP** corresponds to a per-scope recap at the end of `forge apply`.
- **"Check mode cannot see later rounds."** Forge has the same issue with re-plan rounds: a setup accepted in round 1 changes what round 2 proposes. The UI must say "further changes may be proposed after these are accepted (round 1 of up to 3)" rather than promising a complete preview.

**CHALLENGE:**
- Ansible's output is a log stream, and it scrolls away.
- Forge must not be a log. It should end in a structured summary that can be revisited (`forge status` reads the record).

---

## 4. Config inspectors

### ESLint Config Inspector
URLs: https://eslint.org/blog/2024/04/eslint-config-inspector/ , https://github.com/eslint/config-inspector

**On screen:**
- `eslint --inspect-config` opens a local web app on :7777. It hot-reloads when the config file changes.
- **Configs tab:**
  - Each flat-config object in order, with its name, `files`/`ignores` globs, plugins, and the rules it sets.
  - Each object can be expanded.
- **File-path matcher:** type a path to see which config objects match it, highlighted, plus a toggle for the final **merged** rule set for that file.
- **Rules tab:**
  - Every available rule from the installed plugins, each with on/off/severity state in your config.
  - Filters for "deprecated but in use" and "recommended but not enabled".
- **Static build:** a snapshot SPA you can deploy or diff.

**Transfer:**
- This is **the template for a Forge "pack inspector".**
  - **Packs tab:** every pack Forge knows, its applicability conditions, and where it applies.
  - **Path matcher:** type `services/api/app.py` to see which packs apply there, *why* (the reason tree), and the final merged set of rules/policies/capabilities Claude gets for that file.
  - **Rules tab** with filters:
    - "available but off";
    - "applies but tool unresolved";
    - "rule stepped aside because codes newer than the project's tool";
    - "preferred tool available (move guide exists)".
- **Hot reload on pack/config edits** matters because pack authors are a real audience.
- **Static snapshot** gives the shareable HTML report from section 2 (Rover).

**CHALLENGE:**
- ESLint's merge is a simple ordered cascade. Forge's applicability has conditions with observations (file present, dependency version in span, tool resolved), which makes it richer and harder to show.
- The path matcher must show *failing* conditions too. A pack that "almost" applies is the interesting case, and ESLint doesn't do that.

### Ruff playground / Biome playground
URLs: https://play.ruff.rs/ , https://biomejs.dev/playground/ *(knowledge)*

**On screen:**
- **Ruff:**
  - Split panes: source editor, settings (`pyproject`/`ruff.toml` as JSON/TOML), and an output panel with diagnostics, format, AST, tokens and comments tabs.
  - A version selector.
  - The share URL encodes the state.
- **Biome:** similar, with settings toggles as form controls, an IR / CST view, and a formatter diff.

**Transfer:**
- **A "rule playground" for pack authors:** given a pack, a fake repo tree (files + versions) and the tool version, show applicability, the generated settings/hooks, and the rule's actual findings. This mirrors Forge's real-tool tests.
- **Version selector** corresponds to Forge's per-version-span config: pick ruff 0.4 vs 0.8 and watch codes step aside.
- **State-in-URL sharing** makes bug reports reproducible.

**CHALLENGE:**
- The playgrounds run WASM builds of the tool. Forge drives real binaries resolved on the machine, so a browser playground can't run them faithfully.
- A local web UI is fine; a hosted one would need sandboxes and is far from "single binary". Keep it local.

### TypeScript `--explainFiles` / `--showConfig`
URL: https://www.typescriptlang.org/tsconfig/#explainFiles

**On screen:**
- `--showConfig` prints the fully resolved config after `extends`.
- `--explainFiles` lists each file with indented reasons, e.g. "Matched by include pattern 'src/**/*' in tsconfig.json", "Imported via './utils' from file index.ts", "Default library for target es2016".

**Transfer:**
- **`forge show-config <path>`:** the resolved desired state for a scope, after all packs are merged.
- **Explain-files style:** "for each written item, one line per reason". That suits a terse `forge explain --all`.

**CHALLENGE:** the reason phrases are only good because they are generated from a closed set of reason kinds. Forge's reason tree must keep a closed vocabulary of condition kinds, or explanations become prose soup.

### Nx project graph / Turborepo graph / Bazel query
URLs: https://nx.dev/docs/features/explore-graph , https://turborepo.com/docs/reference/run#--graph , https://bazel.build/query/guide *(Turbo/Bazel from knowledge)*

**On screen:**
- **Nx:**
  - Project graph with focus, proximity, group-by-folder and search.
  - **Trace a path** between two projects. Clicking an edge shows "which file(s) created the dependency".
  - **Project Details View:** each target with a **source map** of where each target/option came from (e.g. inferred from `vite.config.ts` by the Vite plugin vs declared in `project.json`).
  - Task graph per command; clicking a task shows its executor and cache inputs.
- **Turborepo:**
  - `--graph` gives DOT/HTML.
  - `--dry=json` shows each task's hash, inputs, env vars and dependencies, which explains cache hits and misses.
- **Bazel:** `query`/`cquery`/`aquery` with `somepath(a,b)` / `allpaths` to answer "why does X depend on Y"; `--output graph`.

**Transfer:**
- **Nx's per-value source map is the strongest single idea for `forge explain`.** Every written value in the change set links back to the pack file and line, the condition that enabled it, and the observation (file + line in `pyproject.toml`). Inferred vs declared corresponds to "applies because detected" vs "the person turned it on".
- **"Which file created this edge"** matches "which file made this pack apply".
- **Turbo's dry-run JSON (inputs + hash)** suggests `forge plan --json` include an *inputs hash* per item. A UI can then say "unchanged since last apply because none of its inputs (list) changed".
- **`somepath`** gives `forge why <item>` / `forge why-not <pack> <path>`.

**CHALLENGE:** Nx's inference is plugin code. Forge's equivalent must stay declarative pack data, and the explainer must not require reading Rust. The source map should point into pack YAML, never engine source.

### Renovate config validator + Dependency Dashboard
URLs: https://docs.renovatebot.com/config-validation/ , https://docs.renovatebot.com/key-concepts/dashboard/ *(knowledge)*

**On screen:**
- `renovate-config-validator` checks the config and migrates deprecated options.
- The **Dependency Dashboard** is a GitHub issue that Renovate keeps updated. It has sections such as "Pending Approval", "Rate-Limited", "Open", "Ignored or Blocked" and "Detected dependencies", with **checkboxes**. Ticking a box tells the bot to create a PR. `dependencyDashboardApproval` makes every update wait for a tick.
- Each config can also print the resolved config in debug logs.

**Transfer:**
- **Dashboard-as-issue with checkboxes is an asynchronous consent channel.** For Forge in a team repo, one issue (or one section in a markdown file in the repo) lists the pending setups; ticking one approves it. Claude Code can read and act on it too.
- **"Detected dependencies" section** maps to "Detected stack": every pack that applies and where, which is valuable on its own.

**CHALLENGE:**
- The model needs a bot with repo write access and a server; Forge has none.
- A file-based equivalent (a pending-consents markdown in `.claude/` that the person edits) avoids the server, but it is a second source of truth next to `forge.lock`. Keep it derived and regenerable, never authoritative.

---

## 5. "Why is X (not) applied" explainers

### Firefox DevTools: inactive CSS and overridden declarations
URL: https://source.firefox.dev/docs/devtools-user/page_inspector/how_to/examine_and_edit_css/index.html

**On screen:**
- An inactive declaration (valid CSS, but it has no effect in this context, e.g. `width` on an inline element) is **greyed** with an info icon. Clicking it gives "X has no effect on this element because Y. Try adding Z" *(the fix hint is from knowledge)*.
- **Overridden** declarations are struck through. A **funnel icon** filters the Rules view to every rule that sets the same property, which shows the full cascade for that property.
- Each rule has a source link (file:line); user-agent styles get a different background.

**Transfer:** this distinguishes three states, and Forge has all three:
- **active** (applied and in effect);
- **overridden** (Forge wrote it, but a later/higher entry wins: a project `settings.local.json` overrides Forge's entry, i.e. drift "entry overridden");
- **inactive** (written, but with no effect here: e.g. a rule whose tool is unresolved, or codes stepped aside because the tool version is too old).

The UI pattern: grey + info icon carrying the *reason and the fix* ("ruff 0.3 in repo is older than this rule's span 0.5+; the move guide to ruff 0.6 is …"). The funnel corresponds to "show every source that sets this setting key" (user, project, local, Forge-owned).

**CHALLENGE:**
- CSS cascade order is a fixed spec. Claude Code settings precedence (managed / user / project / local) is Anthropic's and may change.
- Forge must compute "overridden" from deterministic precedence knowledge it holds as data, and say so when unsure. It must never guess.

### Chrome DevTools: computed styles
URL: https://developer.chrome.com/docs/devtools/css/reference

**On screen:**
- The Computed tab shows final values only. "Show all" adds inherited and default ones; "Group" categorises them.
- Expanding a property lists every declaration that set it, with the winning one first and links to source.
- The Styles pane marks invalid / overridden / inactive differently and shows inline hints.

**Transfer:**
- **"Computed" view = the effective Claude Code configuration for this repo/path,** with each value expandable to its contributors (Forge pack item, person, other).
- This answers "what will Claude actually be told / allowed here?", which is arguably the person's top question.

**CHALLENGE:** Forge doesn't own the effective config; Claude Code does. Showing "computed" means re-implementing Claude Code's merge, which is fragile. Restrict it to the keys Forge writes and label it "as Forge understands precedence".

### `npm explain` / `yarn why` / Gradle `dependencyInsight` / `git check-ignore -v`
URLs: https://docs.npmjs.com/cli/v10/commands/npm-explain , https://docs.gradle.org/current/userguide/viewing_debugging_dependencies.html , https://git-scm.com/docs/git-check-ignore

**On screen:**
- **npm explain:** the package@version and its location, then indented "required by" chains up to the root, each with the requested range (`glob@"^7.1.4" from the root project`). Duplicates show separate chains. `--json` is available.
- **Gradle dependencyInsight:**
  - requested → selected (`1.6 -> 1.7`);
  - a **"Selection reasons"** list from a closed set: Was requested (with a `because` note), By conflict resolution "between versions 1.7 and 1.6", By constraint, By ancestor, Selected by rule, Rejection, Forced;
  - the paths back to the root.
  - Build Scan offers the same data as an interactive "Required By" tab.
- **git check-ignore -v:** `source:line:pattern<TAB>path`. It reports the *last matching* pattern, including a negation that un-ignores. `-n` also prints non-matching paths with empty fields; exit codes are meaningful.

**Transfer:**
- **Requested → selected with a closed reason vocabulary (Gradle) fits Forge's tool resolution exactly.** For example, "ruff: requested by pack span >=0.5 ; selected 0.6.9 ; provenance: environment (`.venv`) ; reasons: found in repo env, within span; rejected: machine ruff 0.4.1 (outside span)".
- **check-ignore's one-line `source:line:pattern path`** is the ideal *terse* format for `forge why <path>`. Example: `packs/python/ruff.yaml:12:when files '**/*.py'   src/app.py`. Use the same with `-n` for "no pack matched" lines.
- **"Last match wins" with negation** says that `explain` must show the *decisive* condition, not only the first one.
- **npm's chain to the root** shows the reason tree as an indented chain ending at an observed fact.

**CHALLENGE:**
- These tools explain a single resolved graph. Forge's applicability is per directory scope, so `why` always needs a path *and* an item.
- The "not applied" case is harder: you must enumerate the failed conditions of every candidate. Cap it to the packs that *nearly* applied (all but one condition held). Otherwise the output is a wall.

---

## Patterns to steal

1. **Two orthogonal badges** (Argo): *sync* (disk/desired/record agree?) and *health* (tool resolved, in span, audit clean, last run ok). Never merge them into one colour.
2. **Three-state model shown as two columns** (chezmoi status): record↔disk (drift) and disk↔desired (plan). Letters A/M/D/R plus O (overridden) and N (not Forge's).
3. **"Changed outside Forge" before "Forge will do"** (Terraform). Drift is an input to the plan, shown first.
4. **A fixed action vocabulary with glyphs plus a one-line summary** (Terraform/Pulumi/Spacelift delta): `+ create  ~ update  - remove  ⇐ adopt  · keep`; "Plan: 3 to write, 1 to update, 2 need consent".
5. **yes / no / details / why prompts per setup** (Pulumi, chezmoi). "all" and "quit" are included, and "why" prints the reason tree.
6. **Per-value source map** (Nx project details): every written value links to pack file:line, the condition, and the observation.
7. **Inactive / overridden / active** (Firefox): grey + info with reason and fix; strike-through + funnel to all contributors.
8. **Requested → selected with closed reason codes** (Gradle) for tool resolution and provenance.
9. **Terse `source:line:pattern path`** (git check-ignore -v) for `forge why`, plus `-n` for non-matches and meaningful exit codes.
10. **Path matcher + merged view** (ESLint inspector): type a path, see the matching packs and the final merged result.
11. **Explain a change by recursing to the leaf input** (nix-diff): a diff of reason trees between two locks.
12. **Constrained plan file** (Pulumi `--plan`, Atlantis saved plan): apply refuses anything not reviewed, plus a staleness hash.
13. **Proposed state persisted** (Spacelift proposed runs, Renovate pending approval) so UIs and Claude see the same pending set.
14. **Static self-contained export** (Rover zip, ESLint static build) as the cheapest web UI.
15. **Show only interesting nodes** (Inframap); `--show-sames` toggles unchanged items in.
16. **Footer with the next command** (Atlantis).
17. **Keyboard grammar for a TUI** (k9s): `:view`, single-key actions on a row.

## Anti-patterns

- **Auto self-heal of drift** (Argo self-heal, Flux reconcile loops). In Forge, drift is often the person's intent; erasing it silently breaks trust. Drift should start a conversation (keep / restore / merge), never an automatic revert.
- **Single opaque status string** (Kubernetes Ready condition message). This throws away the reason tree.
- **Log-stream output as the only record** (Ansible). It scrolls away. Always end in a structured, re-queryable summary backed by the record.
- **Whole-file diffs for fragment ownership.** Showing all of `pyproject.toml` when Forge owns one include line hides the change and exaggerates Forge's footprint.
- **A programmable policy engine deciding applicability** (OPA/Sentinel). This violates "rules are structural". Copy the verdict tiers, not the engine.
- **Graph-first UIs** (Rover, Nx as the landing page). Beautiful, but decisions are per item. The list comes first and the graph is opt-in.
- **Role/permission machinery** (HCP, Spacelift approvers) for a single-person tool. Model actors (you vs Claude) instead.
- **Hosted playgrounds running WASM builds.** These contradict "real tools, resolved locally".
- **Why-not explanations that enumerate everything.** Cap them to near-misses.
- **Comment spam** from PR bots. Use one sticky comment, edited in place.
- **Previews that promise completeness** when later rounds can add proposals (the Ansible check-mode limitation applies to re-plan rounds).

## New UI ideas for Forge

1. **`forge status`, Terraform-shaped.** Three sections in fixed order:
   - **Changed outside Forge**: drift from the record, chezmoi two-column letters.
   - **Forge would do**: the change set, with glyphs and a summary line.
   - **Health**: per tool, with provenance and span. Unhealthy entries are greyed with an info line.
   
   It ends with the next command (Atlantis footer). `--check` exits non-zero for CI and pre-commit.

2. **Interactive `forge apply` prompts per setup and shared file:** `[y]es [n]o [d]etails [w]hy [a]ll [q]uit [m]erge`.
   - `w` prints the reason tree.
   - `m` opens a three-way merge (record / disk / desired) for an include line or marked block the person edited.
   - "Round 1 of up to 3: accepting may reveal more proposals" is printed at the top.

3. **Forge Inspector (local web, ESLint-inspector style):** `forge inspect` serves localhost and hot-reloads on pack, lock or repo changes. `--static` writes one HTML file. Tabs:
   - **Packs**: applicability by scope, with the reason tree.
   - **Path**: type a path to see the matching packs, near-misses with the failing condition, and the merged policies/rules/capabilities Claude gets there.
   - **Changes**: the change set with fragment-scoped diffs.
   - **Tools**: requested → selected, provenance, and rejected candidates (Gradle).
   - **Owned**: an inventory browser of `forge.lock`.

4. **Computed view with contributor drill-down (Chrome Computed + Firefox funnel).** For each Claude Code settings key Forge writes, show the effective value and every contributor (user, project, local, Forge pack item). Each value is styled active, overridden (strike) or inactive (grey + reason + fix).

5. **`forge why <path|item>` / `forge why-not <pack> <path>`, git-check-ignore terse format:** `pack.yaml:line:condition<TAB>observed@file:line<TAB>target`. `-n` prints non-matches; exit codes are meaningful; `--json` is the shared contract for every UI.

6. **Reason-tree diff between locks (nix-diff).** `forge explain --since <lock|git-ref>` recurses from a changed output to the leaf input that changed. It is shown in the PR bot and in the inspector's "why did this change" panel.

7. **Persisted proposals and a constrained plan.** `forge plan` writes `.forge/plan.json` with an inputs hash. Every UI (TUI, web, PR comment, Claude itself) reads that one pending set; `forge apply --plan` refuses unreviewed or stale items. This also covers the Claude-as-actor case: Claude proposes and the person consents to exactly that.

8. **Sticky PR comment / GitHub check (Atlantis + Spacelift delta).** On PRs that change applicability inputs or Forge-owned outputs, one comment is edited in place. It contains:
   - the applicability delta ("pytest pack now applies to services/api because …");
   - the delta badge `+2 ~1 -0, 1 setup needs consent`;
   - the collapsed fragment diffs;
   - the commands to run locally.
   
   Personal-scope decisions are explicitly excluded.

9. **`forge tui` with a k9s grammar.** `:packs :drift :tools :setups :owned`; rows carry both badges; `d` why, `y` pack YAML, `D` diff, `a` apply item, `o` set off, `p` personal. An xray tree goes from scope to pack to item to file location.

10. **Statusline / editor gutter badges.** A Claude Code statusline segment `forge ✓` / `forge ~2 !1`. In the IDE, gutter marks on lines Forge owns inside `pyproject.toml`, `.pre-commit-config.yaml` and `settings.json`, with a hover showing the source map (pack:line, condition, observation) and the drift state of that fragment. The fragment's provenance stays visible exactly where the person might edit it.
