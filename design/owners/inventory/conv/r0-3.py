import json
C=[]
def add(concept, family, impls, what, severity):
    C.append({"concept":concept,"family":family,"implementations":impls,"what":what,"severity":severity})

add("project root of a call","paths-files",[
 "crates/forge-app/src/hook/scope.rs:107 resolve_at — owner per spec 09 'Project of a call': input cwd, else CLAUDE_PROJECT_DIR, else process cwd; nearest dir up to git root holding forge.lock, else forge.yaml",
 "crates/forge-app/src/project.rs:55 repository — copy (same_as hook/scope.rs:107): CLAUDE_PROJECT_DIR first, else cwd; plain git toplevel, never the nearest forge.lock/forge.yaml. Used by apply/status/diff/explain/remove/check/use/exec/activate/serve/types/pack/internal",
 "crates/forge-launcher/src/lib.rs:72 Situation::read + crates/forge-launcher/src/pin.rs:69 find_lock — copy: cwd.join(CLAUDE_PROJECT_DIR), nearest forge.lock, walk stops at a dir where `.git` exists"],
 "DUP, INV2. Three entry points (hooks and statusline, every other CLI command, the launcher) answer 'which project is this' differently: different start order (the hook prefers the event's cwd, the CLI and launcher prefer CLAUDE_PROJECT_DIR) and a different root rule (nearest forge.lock/forge.yaml vs git toplevel). Input: a monorepo /r with a nested project /r/svc holding forge.yaml and forge.lock, agent in /r/svc. The hooks plan /r/svc (RepoId of /r/svc, notes recorded under it). `forge status` / `forge exec` / `forge activate` / `forge serve types` plan /r (no forge.yaml there, different RepoId, so status never shows the hooks' notes, and exec/activate key launch.json/activation.json and the plan-cache key under /r while the hooks write /r/svc's). The type service socket (Place::of over the root) also differs between `forge serve types` (git toplevel) and the hook's SessionStart start (scope root). Input 2: agent cd's into a sibling repo while CLAUDE_PROJECT_DIR points at the main one: pre-tool scopes to the sibling, `forge exec` resolves in the main repo.",
 "defect")

add("packs, decisions, project facts and plan of a level","packs-loading-model",[
 "crates/forge-app/src/project.rs:107 catalog + :139 Loaded::load/:162 project/:197 decisions/:207 facts/:226 plan — owner for the CLI commands",
 "crates/forge-app/src/hook/runtime/planning.rs:71 catalog/:87 configs/:110 decisions/:121 facts/:146 plan — copy (same_as project.rs): re-reads forge.yaml + personal file, re-builds Decisions, RepoFiles+MemoryFile, ToolSpecs and Plan::build with its own error type",
 "crates/forge-cli/src/internal.rs:44 call — copy (same_as project.rs:107): Inputs::with_project(..).trusting_bundled() + Catalog::load, every repository error turned into bundled-only",
 "crates/forge-app/src/pack/mod.rs:30 inputs — copy (same_as project.rs:107) without trusting_bundled; NotInRepository|NoGit → bundled only"],
 "DUP, INV2, DR2. The steps that read a level (catalog → forge.yaml/personal → decisions → facts → plan) are written twice in full (Loaded for commands, Planning for the session) plus two more catalog loaders. They already differ: load errors render as every issue (AppError::Packs) in the CLI, the first 3 joined with '; ' in the hook (planning.rs:82), all lines joined in `forge internal`; outside a repository `forge internal` silently loads bundled-only on any error (NoGit included) where `forge check` fails. Nothing keeps a future change to one (e.g. a new input file) in the other.",
 "drift")

add("whether a tool is configured for a unit, as the plan asks it","tool-resolution-provision",[
 "crates/forge-app/src/wiring.rs:364 ToolsConfigured — owner",
 "crates/forge-app/src/hook/runtime/planning.rs:245 ToolsConfigured — copy (same_as wiring.rs:364) with a recording side channel (`asked`)"],
 "DUP. Two structs with the same name and the same two answers (configured / project_configures over forge_tools::config); the hook's adds recording of answers for the cache check. Drift risk: a change to the rule ('a tool forge-tools does not know counts as configured') must be made twice.",
 "drift")

add("config notes of forge.yaml and the personal file, as lines","documents-config",[
 "crates/forge-app/src/project.rs:179 Loaded::unknown_ids — owner",
 "crates/forge-app/src/hook/runtime/planning.rs:201 session() closure `line` — copy (same_as project.rs:179), same `{file}: {pointer}: {message}` format re-written"],
 "DUP: the CLI and the session format the same ConfigNote lines with two copies of the format string.",
 "drift")

add("unit request of pack code","sdk",[
 "crates/forge-check/src/exec/action/code.rs:98 request — owner (enforcement actions)",
 "crates/forge-app/src/pipeline.rs:299 AppSetupRunner::extension — copy (same_as code.rs:98) for setup actions"],
 "DUP, INV2, INV5. The UnitRequest every pack code call receives is assembled twice and gives different answers for the same unit: (1) roles: setup passes facts.role_files_in() which are repository-relative (pipeline.rs:309), the run passes unit-relative paths (code.rs:115, unit.relative) as UnitRequest documents ('their files, unit-relative'); input: a setup extension declaring role `manifest` in unit pkg/a gets ['pkg/a/pyproject.toml'] instead of ['pyproject.toml'] and joins it onto unit_dir → pkg/a/pkg/a/pyproject.toml. (2) tools: setup always sends an empty `tools` map while `config` lists the declared tools, so req.tool(id) is Undeclared for a setup extension that declares a tool; the run resolves them. (3) settings and active_rules differ (see the next two candidates).",
 "defect")

add("pack settings handed to an extension","sdk",[
 "crates/forge-app/src/pipeline.rs:328 — config.settings[code.pack()] (the code entry's pack, as forge-sdk/src/action.rs:318 documents)",
 "crates/forge-check/src/run/unit_data.rs:33 — copy: settings of pack_of(rule), the rule's owner pack; a project-owned rule gets none"],
 "DUP with DIFFERENCE, DOC. Input: a project rule in .forge/ (Owner::Project) whose action is a pack extension (e.g. python/condor), with that pack's section in forge.yaml `settings`: in a run the extension reads `null` settings; the same pack's setup extension reads the section. Also a rule of pack A calling pack B's extension gets A's section. The UnitRequest doc says 'the code entry's pack's section'.",
 "defect")

add("rules active for a unit","sdk",[
 "crates/forge-app/src/pipeline.rs:332 — every planned rule placed in the unit",
 "crates/forge-check/src/run/plan.rs:42 + :63 — copy: only rules this run took (passed `--rules` selection, not advice-skipped by the run policy, not scratch-filtered) and whose gate is open"],
 "DUP with DIFFERENCE. 'The ids of the rules active for the unit' (UnitRequest.active_rules) is computed as 'placed' for setups and as 'selected in this run' for checks. Input: `forge check --rules python/lock-sync`: the lock-sync function (forge-check/src/functions/locks.rs:141) and condor (forge-extensions/src/python/condor.rs:167) see active_rules=[lock-sync] only, so a lock kept_by another active rule is treated as unkept; a turn-end run whose policy skips advice rules hides advice rules too. The same unit gets a different answer from a full report.",
 "defect")

add("declared data handed to pack code","sdk",[
 "crates/forge-app/src/wiring.rs:36 declared_data — owner (setups, sandbox values)",
 "crates/forge-check/src/exec/action/code.rs:106 inline loop — copy (same_as wiring.rs:36)"],
 "DUP: the same catalog.data(name).entries → DataSet conversion written twice (layer 4 and layer 5).",
 "drift")

add("declared dependencies and known facts of a unit, as pack code receives them","sdk",[
 "crates/forge-check/src/run/unit_data.rs:49 Check::dependencies and :68 unit_listing (known facts) — owner for runs",
 "crates/forge-app/src/pipeline.rs:310 (facts_map) and :318 (dependencies) — copies (same_as unit_data.rs:49/:68)"],
 "DUP: identical name→version-by-ecosystem map and Known-facts filter re-written in the setup runner.",
 "drift")

add("declared tools port handed to pack code","sdk",[
 "crates/forge-check/src/exec/action/code.rs:79 pack_tools — PackTools over the run's resolutions (owner)",
 "crates/forge-cli/src/internal.rs:54 — NoTools",
 "crates/forge-app/src/servers.rs:46 serve → ServeWorld{tools:&NoTools} → crates/forge-services/src/types/service/host.rs:368 Ports::of(world, NoTools) for type-service pack code",
 "crates/forge-app/src/pipeline.rs:366 setup extension — NoTools",
 "crates/forge-app/src/wiring.rs:63 sandbox values — NoTools"],
 "DUP with DIFFERENCE: what `ports.tools` answers depends on the entry point. Input: the same extension (forge-extensions support/tools.rs:12 read_tool) called in a `forge check` run reads its tool; called through `forge internal <name>` it gets SdkError::Undeclared for the tool it declared. Type-service pack code and setup extensions likewise can never run a declared tool, though their requests may declare tools (setup config lists them).",
 "defect")

add("calling an engine function or pack check by name","sdk",[
 "crates/forge-check/src/exec/action/code.rs:22 function / :40 extension — owner (in a run)",
 "crates/forge-cli/src/internal.rs:44 call (`forge internal <function>`) — copy reached by no product code and no test"],
 "DEAD, DUP, DOC. `forge internal <function>` has no caller (grep: only `internal download-forge` is spawned; forge-tests never call it) and re-decides the call differently: it skips the check entry's `runs` trigger gate (code.rs:48, 08.66), has no catch_unwind (an extension panic aborts the process instead of 'the extension broke'), uses an empty ApprovedTests (test-edits ignores the session's approvals) and NoTools. crates/forge-sdk/src/registry.rs:222 says the name 'comes from the command line and was checked against the Catalog' but internal.rs never checks it.",
 "drift")

add("starting the type service when none answers","servers",[
 "crates/forge-services/src/start.rs:131 Starter::ensure + :179 spawn — owner (supervision record, lifecycle Supervisor::drive, start lock, ready check on fingerprint)",
 "crates/forge-app/src/hook/runtime/types.rs:91 start — copy (same_as start.rs:131): own StartLock + spawn_detached + poll loop, ready = register succeeds",
 "crates/forge-app/src/servers.rs:111 ensure_types and crates/forge-services/src/serve.rs:105 — delegates"],
 "DUP, INV2, DR10. SessionStart starts the service outside the one lifecycle: it never reads or writes the supervision record, so a service in GaveUp/Failed-awaiting-retry is spawned again by every session start while `forge check` and `forge serve lsp` refuse; restarts it causes are not counted against the restart window; no fingerprint check (a stale service of another Forge version answering `register` is accepted). Input: the type service crashed past the restart limit (GaveUp): `forge check` reports gave-up, each new session spawns it again.",
 "defect")

add("shell quoting of a word","guard-commands",[
 "crates/forge-core/src/shell.rs:4 quote — owner",
 "crates/forge-app/src/servers.rs:441 shell_word — copy (same_as shell.rs:4) with a different safe set",
 "crates/forge-app/src/exec.rs:93 closure `quoted` — copy, always quotes",
 "crates/forge-app/src/activate.rs:171 quoted — copy, always quotes"],
 "DUP with DIFFERENCE: input `a%b`: core quote leaves it bare, servers::shell_word quotes it; `abc`: core bare, exec/activate quote. Four answers to one question.",
 "drift")

add("shell export line of an environment variable or PATH entry","hooks-session",[
 "crates/forge-app/src/activate.rs:152 lines — quotes PATH and values (activate::quoted)",
 "crates/forge-app/src/activate.rs:37 Activated::exports — copy: `export PATH={bin}:$PATH` with bin unquoted",
 "crates/forge-app/src/hook/decide/events.rs:61 launch dirs — copy: `export PATH={dir}:$PATH` unquoted",
 "crates/forge-app/src/hook/decide/events.rs:72 personal layer — copy: `export {var}='{path}'` without escaping a single quote"],
 "DUP with DIFFERENCE. Input: a project at `/Users/me/My Projects/app` (space) with no CLAUDE_ENV_FILE: SessionStart tells `export PATH=/Users/me/My Projects/app/.venv/bin:$PATH`, which a shell splits; `forge activate` for the same environment prints a correctly quoted line. A personal layer path containing `'` yields a broken export line.",
 "defect")

add("unit holding a repository path","units-placement",[
 "crates/forge-model/src/units.rs:119 Units::of_path — owner (deepest unit containing the path)",
 "crates/forge-tools/src/launch.rs:172 Launches::unit_of — copy (same_as units.rs:119)",
 "crates/forge-app/src/exec.rs:81 `units.owning(rel)` — wrong question: owning() is 'unit whose dir equals', applied to the agent's cwd"],
 "DUP with DIFFERENCE, defect in `forge exec`. Input: unit at pkg/a, agent runs the launcher from pkg/a/src. First call: make() asks owning('pkg/a/src') → root unit, so the tool resolves in the root unit (wrong environment/config), and the launch is stored under (tool, ''). Every next call: kept.unit_of('pkg/a/src') → 'pkg/a', key not found → re-plans the whole project on every call and again resolves at the root.",
 "defect")

add("repository path of an absolute path","paths-files",[
 "crates/forge-core/src/relpath.rs:7 relative_to — owner (lexical)",
 "crates/forge-app/src/capability.rs:15 reach_dir — copy: canonicalizes both, strip_prefix",
 "crates/forge-app/src/exec.rs:51 — copy: raw strip_prefix of cwd, failure → '' (root) silently",
 "crates/forge-app/src/hook/runtime/planning.rs:230 — delegate, failure → '' silently",
 "crates/forge-guard/src/permission.rs:161, crates/forge-guard/src/context.rs:66, crates/forge-guard/src/decider/discard.rs:49, crates/forge-tools/src/served.rs:35 — copies via strip_prefix"],
 "DUP, ERR. `forge use` resolves symlinks, `forge exec` and the guard compare lexically. Input: a cwd reached through a symlink to the repository (or /tmp vs /private/tmp on macOS with a non-physical CLAUDE_PROJECT_DIR): `forge use <catalogue>` lists the right directory, `forge exec` silently falls back to the root unit, the guard's 'policy placed where the call is made' (planning.rs:230) falls back to the root.",
 "drift")

add("session plan cache file and its key","state-cache",[
 "crates/forge-app/src/hook/cache.rs:406 PlanCache::in_dir/:413 fresh/:432 store — owner",
 "crates/forge-app/src/exec.rs:67 plan_key — copy: re-derives the file name `plan/project.json` and reads its `key` as an untyped Value (used by exec and activate.rs:110)"],
 "DUP, DR9 (second reader of an on-disk format). It also differs: it takes whatever key is cached without the freshness check of PlanCache::fresh. Input: forge.yaml changes a tool between two hooks; `forge exec`/`forge activate` still find the old key equal and reuse launch.json/activation.json made under the old plan until some hook re-plans.",
 "drift")

add("machine record path of a repository","state-cache",[
 "crates/forge-core/src/world/home.rs:249 Home::machine_record — owner",
 "crates/forge-app/src/remove.rs:40 other_records — copy: literal `record.toml` under each state dir"],
 "DUP, LIT. remove re-states the file name instead of asking Home; renaming the record in Home breaks the reviewer-sharing check silently.",
 "drift")

add("whether a level is applied (its record exists)","state-cache",[
 "crates/forge-apply/src/record.rs:406 Record::read → Stores — owner of reading records",
 "crates/forge-app/src/hook/scope.rs:117 — copy: is_file() of forge.lock or the machine record; :124 user record is_file()",
 "crates/forge-app/src/remove.rs:94 — Stores::None|Machine means nothing to remove"],
 "DUP, DR9 ('a file's existence never carries meaning by itself'). Input: a checkout with the machine record but no forge.lock: every hook treats the project as applied and enforces; `forge remove` answers 'no forge.lock; nothing to remove' and exits 1. An unreadable/empty forge.lock counts as applied for the hook and fails Record::read for the CLI.",
 "drift")

add("Forge version the lock pins","state-cache",[
 "crates/forge-apply/src/record.rs:434 Record::applied_with (meta.forge, full TOML reader) — owner of forge.lock",
 "crates/forge-launcher/src/pin.rs:89 read_pin — copy: line reader of the first key"],
 "DUP, DR9 (one reader per on-disk format). The comment at pin.rs:3 justifies it, but the two answer differently: input forge.lock whose first key is not `forge` (keys reordered by hand or by a TOML formatter): Record::read reads the pin, the launcher reports BadLock and runs the installed version.",
 "drift")

add("why an item is inactive, as text","report-status",[
 "crates/forge-app/src/report/sources/rules.rs:238 — owner for `forge status`/`explain`",
 "crates/forge-app/src/report/sources/machine.rs:89 — copy for capabilities",
 "crates/forge-app/src/pack/judge.rs:36 inactive — copy for `forge pack test`"],
 "DUP with DIFFERENCE, DR2. The same Placement renders three ways: PackInactive → 'pack X is not active' (status) vs 'its pack X is not active' (pack test) vs nothing (capabilities); Condition → the failing branch via because() (status) vs the fixed 'its pack's condition holds in no unit' (pack test, which also misattributes a rule's own condition to its pack); Replaced → 'replaced by …' (capabilities) vs 'items replacing it cover every unit' (pack test). The reason should be carried by the placement value (DR2: 'its output carries the reason').",
 "drift")

add("MCP servers a project runs","servers",[
 "crates/forge-app/src/servers.rs:258 ProjectServers::mcp_holding — owner (active tools whose serve.mcp has a holding language; what apply writes to .mcp.json)",
 "crates/forge-app/src/report/sources/machine.rs:180 servers — copy: tools present in the report's tool table that have serve.mcp"],
 "DUP with DIFFERENCE. The tool table (pipeline.rs:215) holds enforcement and formatter tools only, so `forge status` lists a server only when a rule also runs its tool. Input: an MCP tool set up by apply because its language holds, with no rule enforcing through it: apply writes it to .mcp.json, `forge status` shows no server line (its failures/gave-up never reported). Conversely a rule tool with a serve.mcp facet whose languages do not hold gets a status line though no server is set up.",
 "defect")

add("whether an edited file is judged","git-change-turn",[
 "crates/forge-check/src/change.rs:214 Ground::judged — owner",
 "crates/forge-app/src/hook/decide/post.rs:66 judged — copy (same_as change.rs:214): !is_forges_own && !excluded"],
 "DUP: the session and the run each decide which edited files are project files to judge; the hook's `excluded` port (runtime/mod.rs:459) also turns a facts failure into 'not excluded' (ERR).",
 "drift")

add("version of an installed package from its manifest","tool-resolution-provision",[
 "crates/forge-app/src/wiring.rs:113 FactsUnit::manifest_version — Version::parse",
 "crates/forge-app/src/servers.rs:365 ProjectServers::installed — copy: Version::coerce"],
 "DUP with DIFFERENCE: both read Installed::version(text, pkg) from the ecosystem's installed manifest. Input: node_modules/typescript/package.json version '5.0.0-beta.2': tool resolution keeps 5.0.0-beta.2 (prerelease excluded by ranges), the type service/MCP `version` gate reads 5.0.0 and holds. A version like '1.2' fails parse (None) but coerces to 1.2.0.",
 "drift")

add("packages a unit declares","project-facts",[
 "crates/forge-app/src/wiring.rs:263 declared — owner (unit and its project root, 06.20)",
 "crates/forge-app/src/pipeline.rs:268 AppSetupRunner::missing_packages — copy: the unit's own dependencies only"],
 "DUP with DIFFERENCE. Input: workspace member pkg/a whose project root declares the dev package `ruff`: tool resolution treats ruff as declared for pkg/a (06.20), while a setup asking missing_packages for pkg/a gets ruff as missing and proposes adding it to pkg/a's manifest.",
 "defect")

add("Forge's program name in generated text","other",[
 "crates/forge-core/src/lib.rs:38 PROGRAM — owner",
 "crates/forge-app/src/servers.rs:413, crates/forge-apply/src/desired/commit.rs:12 and :18, crates/forge-apply/src/diff/blocks.rs:10, crates/forge-apply/src/desired/mod.rs:119, crates/forge-app/src/catalogue.rs:158, crates/forge-app/src/report/text.rs:178, crates/forge-app/src/report/sources/machine.rs:248, crates/forge-app/src/apply/round.rs:87, crates/forge-app/src/apply/tour.rs:151 and :155, crates/forge-packs/src/load/migrations.rs:168 — copies as bare `claude-forge` literals"],
 "LIT, DUP: host/hooks.rs:132 builds its wrapper from PROGRAM, the MCP entry, the pre-commit hook, the blocks matcher (diff/blocks.rs:10 recognises Forge's block by this text) and the USE_ALLOW permission spell it by hand.",
 "drift")

add("shell line that runs Forge when installed, else a fallback","apply-writing",[
 "crates/forge-app/src/host/hooks.rs:122 wrapper — hook entries (uses PROGRAM)",
 "crates/forge-app/src/servers.rs:388 mcp_entry — .mcp.json entry (literal claude-forge)",
 "crates/forge-apply/src/desired/commit.rs:12 CHECK and :18 — pre-commit hook and hook-manager block (literal claude-forge)"],
 "DUP: three hand-built `command -v … || …; exec …` shell snippets for the same 'Forge if installed' decision, each quoting differently (wrapper escapes JSON with \\047, mcp_entry uses shell_word, commit uses none).",
 "drift")

add("placeholder filling of a template","other",[
 "crates/forge-core/src/template.rs:75 render/:83 fill/:89 per_value — owner",
 "crates/forge-services/src/launch.rs:102 fill — delegate (forge serve mcp)",
 "crates/forge-app/src/servers.rs:405 mcp_entry fill (fold of replace) and :421 project_files (`{languages}` per line = per_value, `{name}` replace) — copies (apply's .mcp.json and server files)",
 "crates/forge-apply/src/setup/propose.rs:118/:186/:212, crates/forge-app/src/audit.rs:299, crates/forge-app/src/environments.rs:340, crates/forge-app/src/pack/project.rs:57/:165, crates/forge-apply/src/desired/commit.rs:45, crates/forge-check/src/exec/files/pair.rs:173, crates/forge-tools/src/config/mod.rs:354 — copies via chained replace"],
 "DUP with DIFFERENCE: `forge serve mcp` fills the server's words in one pass (template::render), apply fills `start.without_forge` with a fold of replace, which substitutes again inside values. Input: propose.rs:118 `t.replace(\"{path}\", path).replace(\"{dir}\", &dir)` with a path containing `{dir}` (or a package/version value containing `{tool}` in mcp_entry) is rewritten twice; template::fill would keep it.",
 "drift")

add("Claude Code's tool names, JSON and permission rules","hooks-session",[
 "crates/forge-app/src/host/wire.rs:75 and crates/forge-app/src/host/hooks.rs:95 — owner (mcp__<server>__<tool>)",
 "crates/forge-apply/src/desired/mod.rs:116, :119 and :334 — copy: permission rules `Edit(forge.yaml)`, `Bash(claude-forge use *)`, `mcp__{name}`",
 "crates/forge-app/src/hook/statusline.rs:17 — copy: parses Claude Code's status line JSON (`workspace.current_dir`, `cwd`, `session_id`)",
 "crates/forge-app/src/hook/event.rs:18 — Claude Code event names (`SessionStart`, `PreToolUse`, …) outside host"],
 "INV7, DUP. Claude Code's tool names, hook JSON and permission syntax are known outside forge-app's host module: the statusline entry parses Claude Code input itself instead of through host::wire; forge-apply spells Claude permission rules and the mcp__ prefix; also the Edit(forge.yaml)/Edit(forge.lock) literals duplicate PROJECT_FILE/SHARED_RECORD.",
 "drift")

add("units of a level made ready (tool base, machine, environments)","cli-composition",[
 "crates/forge-app/src/check.rs:157 ready — owner ('the one way a level is read', analysis.rs:63)",
 "crates/forge-app/src/hook/runtime/mod.rs:490 Live::activations — copy: builds ToolBase::new + wiring::machine + FactsUnits::of itself"],
 "DUP: SessionStart's activations bypass `ready` (no WithEnvironments, no resolver.finish), while `forge activate` (activate.rs:136) goes through `checking`→`ready` for the same answer.",
 "drift")

add("whether downloads may happen","tool-resolution-provision",[
 "crates/forge-tools/src/provision.rs NetPolicy::decide (called at crates/forge-app/src/wiring.rs:302) — owner",
 "crates/forge-launcher/src/lib.rs:209 missing — copy (`downloads == Off`)",
 "crates/forge-app/src/self_update.rs:69 — copy (`!= Switch::On`)",
 "crates/forge-app/src/apply/mod.rs:195 provision — copy (`== Switch::Off`)"],
 "DUP: each entry (launcher, self update, apply's provisioning, tool resolution) re-decides the FORGE_NO_DOWNLOAD policy with its own comparison and message.",
 "smell")

add("which command the arguments name","cli-composition",[
 "clap in crates/forge-cli/src/cli.rs — owner",
 "crates/forge-cli/src/main.rs:48 is_hook — copy: first non-dash word == hook",
 "crates/forge-launcher/src/command.rs:38 Command::classify — copy: first non-flag word, `--upgrade` anywhere"],
 "DUP: argv is classified three times. Input: `forge apply --dry-run --upgrade` vs `forge check --rules --upgrade` style values; `classify` sees `--upgrade` anywhere in argv (any(|a| a == \"--upgrade\")), so `forge exec tool name --upgrade` is fine only because exec is exempt; a value that starts with `-` shifts both hand parsers.",
 "smell")

add("hook settings read from the environment","hooks-session",[
 "crates/forge-app/src/hook/mod.rs:61, :62, :95"],
 "ERR: FORGE_ASK_REVIEW, FORGE_EDIT_TYPECHECK and FORGE_SNAPSHOT_TIMEOUT with an invalid value (EnvError) are silently replaced by the default; no note, no other entry point reports them.",
 "smell")

add("kept launch and activation state","state-cache",[
 "crates/forge-app/src/exec.rs:47 and :62",
 "crates/forge-app/src/activate.rs:111 and :117"],
 "ERR: an unreadable launch.json / activation.json is read as default and a failed write is dropped (`let _ = write_json`), so a broken state file makes every `forge exec`/`forge activate` re-plan the project silently.",
 "smell")

add("waits of a type service question","servers",[
 "crates/forge-services/src/policy.rs WAITS / SUPERVISION — owner",
 "crates/forge-app/src/hook/runtime/types.rs:30 HOOK_WAITS — bare 300 ms / 2 s",
 "crates/forge-app/src/pack/judge.rs:31 TYPES_LOADED_WAIT 180 s and the 500 ms sleep in wait_loaded"],
 "LIT, DR13: durations decided outside the policy tables (Budgets, Waits) by the hook and the pack test entries.",
 "smell")

data={"modality":"entry points","candidates":C}
json.dump(data,open("/private/tmp/claude-503/s/086674814698/scratchpad/inv/conv/r0-3.json","w"),indent=1)
print(len(C))
