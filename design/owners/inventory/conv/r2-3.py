import json
C=[]
def c(concept, impls, what, sev): C.append({"concept":concept,"implementations":impls,"what":what,"severity":sev})

c("project root of a working directory",
 ["crates/forge-app/src/project.rs:55-60 repository(): CLAUDE_PROJECT_DIR else cwd, then git toplevel (kind: owner for CLI commands: apply/status/diff/explain/check/use/exec/activate/types/serve/internal)",
  "crates/forge-app/src/hook/scope.rs:95-123 nearest()+resolve_at(): envelope cwd else CLAUDE_PROJECT_DIR else cwd, git toplevel, then the NEAREST dir under it holding forge.lock, else forge.yaml (kind: copy, same_as project::repository; used by every hook and by statusline)",
  "crates/forge-launcher/src/pin.rs:74-86 find_lock(): nearest forge.lock walking ancestors until a dir with .git exists (kind: copy) with start from crates/forge-launcher/src/lib.rs:72-76 (CLAUDE_PROJECT_DIR joined to cwd)"],
 "DUP/INV2/DR2 family paths-files, modality entry points. Three entry points (CLI commands, hooks, launcher) decide the repository root differently. DIFFERENCE input: repo /r with no /r/forge.yaml but /r/sub/forge.yaml, run from /r/sub: hooks use root=/r/sub (its .forge, its record, its plan cache, its type-service socket via Place::of(root)); forge check/apply/status use /r. Consequence: hook SessionStart spawns `forge serve types` with cwd=/r/sub (hook/runtime/types.rs:99) but serve recomputes root=/r (servers.rs:44 repository()) so it binds the /r socket while the hook waits on the /r/sub socket and notes 'did not answer'. Second input: CLAUDE_PROJECT_DIR set (any process under Claude Code, e.g. `forge pack test` run by the agent, or a detached `forge serve types` spawned with cwd=<case repo>, env inherited via proc.rs:270): repository() prefers CLAUDE_PROJECT_DIR over the cwd it was spawned in, so the server binds the person's project, not the case repo (pack/test.rs:61-63 comment says the service finds its repo by its working directory). Third: launcher picks a nested forge.lock under the git root while apply/upgrade_refusal read <toplevel>/forge.lock.",
 "defect")

c("packs loaded for the working repository (catalog of a command)",
 ["crates/forge-app/src/project.rs:108-115 catalog(): with_project(root) or bundled_only, trusting_bundled (owner)",
  "crates/forge-app/src/pack/mod.rs:30-39 inputs(): falls back to bundled on NotInRepository|NoGit, propagates others, NOT trusting (copy)",
  "crates/forge-cli/src/internal.rs:44-52 call(): falls back to bundled on ANY repository() error (copy, logic in the composition root)",
  "crates/forge-app/src/hook/runtime/planning.rs:71-82 Planning::catalog(): with_project/bundled, trusting, errors truncated to 3 (copy)",
  "crates/forge-app/src/status.rs:131-138 explain(): bundled only on NotInRepository (copy)",
  "crates/forge-app/src/capability.rs:28-32 use_named(): NotInRepository -> 'not available' (copy)"],
 "DUP/DR2 family packs-loading-model; also forge-cli 'No logic of its own' broken by internal.rs. Six entry points each decide 'which packs load here, and what outside a repository means'. DIFFERENCE input: git not installed (NoGit): `forge pack dump`/`pack validate` load the bundled packs; `forge explain <bundled-id>` and `forge use <cap>` fail with 'git is not installed' exit 2; `forge internal <fn>` silently uses bundled packs. Input: no working directory (NoWorkingDirectory): internal -> bundled, pack dump -> error. Load-issue rendering also differs (hook keeps first 3 issues joined by '; ', internal joins all by newline, AppError::Packs one per line).",
 "defect")

c("forge.yaml and personal file of a level, parsed with their config notes",
 ["crates/forge-app/src/project.rs:153-183 Loaded::project (owner for commands)",
  "crates/forge-app/src/hook/runtime/planning.rs:85-105 Planning::configs (copy)",
  "crates/forge-app/src/project.rs:186-190 Loaded::unknown_ids line format '{file}: {pointer}: {message}' (owner)",
  "crates/forge-app/src/hook/runtime/planning.rs:199-210 session plan config_notes, same format re-built (copy)"],
 "DUP family documents-config: commands and hooks read forge.yaml/personal file, build Decisions, facts (ls_files TrackedAndUntracked + MemoryFile) and the Plan through two parallel code paths (project.rs:199-237 vs planning.rs:107-155). Same answers today; nothing ties them (drift). Error kinds differ: AppError::Config(Vec) vs HookError::Config(String).",
 "drift")

c("whether a tool is configured for a unit (ToolConfigs port)",
 ["crates/forge-app/src/wiring.rs:362-384 ToolsConfigured (owner, commands)",
  "crates/forge-app/src/hook/runtime/planning.rs:242-268 ToolsConfigured (copy, same name, adds answer recording)"],
 "DUP/NAME family tool-resolution-provision: two structs with the same name and the same two answers (`specs.get(tool).is_none_or(config::configured)` / `is_some_and(project_configures)`). Same answers; drift. The hook one could wrap the wiring one.",
 "drift")

c("rules new since the last apply (bound by their pack's decision)",
 ["crates/forge-app/src/apply/tour.rs:53-60 rules_stage is_new (copy)",
  "crates/forge-app/src/apply/ask.rs:119-144 review_new_rules (copy)"],
 "DUP family apply-writing: apply with the tour and apply without it decide 'new rule' twice: recorded non-empty, id not in record.meta.rules, ProjectSays decided by a Decidable::Pack. Same answer today; drift.",
 "drift")

c("default reason of a declined/off answer at apply",
 ["crates/forge-cli/src/tour.rs:30,735-741 OFF='off at forge apply' for a rule/pack Off without typed reason (copy, decision in the composition root)",
  "crates/forge-app/src/forge_yaml.rs:13 DECLINED='declined at forge apply' used by apply/round.rs:58-61,76,273 (owner)"],
 "DUP/LIT family apply-writing: the text recorded in forge.yaml when the person gives no reason is decided in forge-cli for rules and in forge-app for setups; forge-cli holds apply logic (default reason, parent inheritance pack_bind tour.rs:121-127 'Project (default)') against its 'no logic' boundary. Input: tour Off without reason writes 'off at forge apply'; a setup skip writes 'declined at forge apply'.",
 "smell")

c("refusal of apply --upgrade when the pin is newer than the installed Forge",
 ["crates/forge-launcher/src/lib.rs:174-183 upgrade() -> Refusal::PinNewerThanInstalled (owner)",
  "crates/forge-app/src/apply/ask.rs:59-77 upgrade_refusal (copy, identical message text)"],
 "DUP family cli-composition: the launcher already refuses this before apply runs (main.rs:130 launch for non-user commands), so the app copy is reached only when the launcher read a different lock: launcher reads the nearest forge.lock from CLAUDE_PROJECT_DIR/cwd (pin.rs:74), the app reads read_lock_state(<git toplevel>). Input: subdir with its own forge.lock pinning newer + root lock pinning older: launcher refuses, or vice versa the app refuses. Two owners of one decision.",
 "drift")

c("command named by an argument list",
 ["crates/forge-cli/src/cli.rs:23-71,269-285 clap Command + at_user_level/renders_a_report (owner)",
  "crates/forge-launcher/src/command.rs:38-47 Command::classify from raw args (copy: exempt words exec/internal/serve/types/self, 'hook' + 'session-start', 'apply' + any '--upgrade')",
  "crates/forge-cli/src/main.rs:47-50 is_hook() from raw args (copy)",
  "crates/forge-app/src/check.rs:53 AGENT_COMMANDS list of first words (copy of the command set)"],
 "DUP family cli-composition: the launcher re-parses argv instead of receiving the parsed Command; the exempt list is a second list of hidden commands that can drift from cli.rs (e.g. 'activate', 'statusline', 'reap' are not exempt; reap is special-cased in main.rs:102 before the launcher). DIFFERENCE input: `forge apply -- --upgrade`/an argument equal to '--upgrade' anywhere -> launcher treats as ApplyUpgrade while clap does not; `forge hook --user session-start` main skips the launcher via at_user_level but classify would say SessionStart.",
 "drift")

c("exit code of a run status",
 ["crates/forge-check/src/policy.rs:175-181 RunStatus::exit_code (owner)",
  "crates/forge-app/src/check.rs:118-122 match RunStatus -> Exit (copy)",
  "crates/forge-app/src/check.rs:433-437 status word pass/fail/not-run (local)"],
 "DUP family report-status: `forge check` maps the status to its process exit itself while its JSON 'exit' field uses r.exit_code(); same values today, drift.",
 "drift")

c("executable of a name on PATH",
 ["crates/forge-core/src/world/env.rs:127-130 Env::find_executable (owner) + crates/forge-core/src/fs.rs:58-60 is_executable",
  "crates/forge-app/src/exec.rs:112-126 on_path + is_executable (copy; also excludes Forge's launch root)",
  "crates/forge-app/src/wiring.rs:298-300 inherited PATH minus launch root (copy of the launcher exclusion)",
  "crates/forge-app/src/apply/ask.rs:40 claude_code_refusal: path_dirs().join(\"claude\").find(is_file) (copy, no execute bit)",
  "crates/forge-guard/src/context.rs:30-33 Surroundings::is_executable default (copy of is_executable, std::fs in a 'pure' crate)"],
 "DUP/INV2/INV4 family paths-files/tool-resolution: 'which binary runs' decided outside ToolResolver; the 'claude' tool name is a literal in forge-app outside host (INV7/INV4). DIFFERENCE input: a non-executable file named claude earlier on PATH than the real one: apply runs it, gets an error, and refuses with 'Claude Code not found'; find_executable would skip it. Forge's own launcher dir on PATH named claude would also be picked by ask.rs but not by exec.rs.",
 "defect")

c("version in a tool's --version output",
 ["crates/forge-tools/src/versions.rs:149-155 version_in (owner: first x.y or x.y.z)",
  "crates/forge-core/src/version.rs:33-52 Version::coerce (copy)",
  "crates/forge-app/src/apply/ask.rs:22-32 first_version (copy: first x.y.z only)"],
 "DUP family tool-run: three parsers of a version in text. DIFFERENCE input 'Claude Code 2.1 (build 2.1.30)': first_version -> 2.1.30, version_in -> 2.1.0, coerce -> 2.1.0. The Claude Code minimum check thus compares a different version than tool resolution would.",
 "defect")

c("shell quoting of a word",
 ["crates/forge-core/src/shell.rs:4-11 quote (owner)",
  "crates/forge-app/src/servers.rs:440-446 shell_word (copy; safe set lacks '%')",
  "crates/forge-app/src/exec.rs:93 quoted closure (copy, always quotes)",
  "crates/forge-app/src/activate.rs:170-173 quoted (copy, always quotes)",
  "crates/forge-guard/src/line/mod.rs:151-166 text_from (copy without escaping)"],
 "DUP family notes-text-output: five quoters. DIFFERENCE inputs: '50%' -> core keeps it, servers.rs quotes it; \"it's a\" -> guard text_from prints 'it's a' (broken quoting, shown to the agent as a command).",
 "drift")

c("shell export lines for the session (PATH and variables)",
 ["crates/forge-app/src/activate.rs:37-39 Activated::exports ('export PATH={bin}:$PATH' unquoted, var quoted)",
  "crates/forge-app/src/activate.rs:152-168 lines() (PATH fully quoted via quoted())",
  "crates/forge-app/src/hook/decide/events.rs:61-62 launch dirs 'export PATH={dir}:$PATH' unquoted",
  "crates/forge-app/src/hook/decide/events.rs:74 personal layer 'export {var}='{path}'' quoted without escaping"],
 "DUP family hooks-session: SessionStart (env file / told lines) and `forge activate` write the same export lines through different code. DIFFERENCE input: HOME or FORGE_HOME with a space ('/Users/A B'): events.rs and Activated::exports emit `export PATH=/Users/A B/...:$PATH` which the shell splits (broken PATH), activate::lines quotes correctly; a personal layer path containing a single quote breaks events.rs:74.",
 "defect")

c("unit holding a working directory (forge exec)",
 ["crates/forge-model/src/units.rs:119-135 Units::of_path (deepest unit dir strictly containing a path) / owning (exact dir else root) (owner)",
  "crates/forge-app/src/exec.rs:81 make(): units.owning(rel) (delegate to the WRONG owner function for a path)",
  "crates/forge-tools/src/launch.rs:171-178 Launches::unit_of (copy of of_path, but includes rel == dir)",
  "crates/forge-app/src/hook/cache.rs:47-52 Placed::covers (copy, includes path == dir)"],
 "DUP/defect family units-placement. DIFFERENCE input: unit 'pkg', agent runs a tool from cwd <root>/pkg/src: first call make() resolves in owning('pkg/src') = ROOT unit and stores key 'tool '; the next call computes unit_of('pkg/src') = 'pkg', key 'tool pkg' is absent, so it re-plans and again resolves in the root unit: every call re-plans (launch.json never hits) and runs the root unit's tool, not pkg's (module doc says 'resolves in the unit of the working directory'). Also of_path('pkg') -> ROOT while unit_of('pkg') -> 'pkg' and Placed::covers('pkg') -> true.",
 "defect")

c("repository path of the working directory",
 ["crates/forge-core/src/relpath.rs:7-12 relative_to (owner, lexical)",
  "crates/forge-app/src/exec.rs:50-51 cwd.strip_prefix(root) unwrap_or_default (copy)",
  "crates/forge-app/src/capability.rs:15-23 reach_dir: canonicalize both then strip (copy)",
  "crates/forge-app/src/hook/runtime/planning.rs:230 relative_to(scope.root(), scope.cwd) unwrap_or_default (delegate; root canonicalized, cwd not)"],
 "DUP family paths-files. DIFFERENCE input (macOS): repo at /tmp/r (symlink to /private/tmp/r), cwd /tmp/r/sub: git toplevel gives /private/tmp/r; exec.rs -> '' (root unit), use -> 'sub', hook guard -> '' so policies placed only in 'sub' are not applied (scope.rs:113-114 canonicalizes root but keeps the raw cwd).",
 "defect")

c("reading the session plan cache key",
 ["crates/forge-app/src/hook/cache.rs:406-407 PlanCache::in_dir('{level}.json') (owner of the on-disk format)",
  "crates/forge-app/src/exec.rs:66-71 plan_key: reads <plan_cache_dir>/project.json and its 'key' as raw JSON (copy)"],
 "DUP/DR9 family state-cache: a second reader of the plan cache format, used by `forge exec` and `forge activate` (activate.rs:110). Renaming the level file or the key field breaks exec/activate silently (unwrap_or_default -> '' -> every launch/activation recomputed): ERR.",
 "drift")

c("starting the type service when none answers",
 ["crates/forge-services/src/start.rs:118-200 Starter::ensure/spawn through Supervisor lifecycle (owner, used by forge check, pack test, serve lsp)",
  "crates/forge-app/src/hook/runtime/types.rs:91-121 start(): StartLock + ping + spawn_detached(forge serve types) + register polling (copy)",
  "crates/forge-services/src/types/client.rs:255-259 ensure doc says the Stop hook and SessionStart use it (DOC)"],
 "DUP/DR10/INV2 family servers: SessionStart starts the type service outside the one lifecycle: no supervision record read or written, no fingerprint check, FORGE_SERVERS re-checked locally. DIFFERENCE input: supervision record in GaveUp (or Failed within the retry wait): forge check refuses with GaveUp/Failed, every SessionStart spawns it again; a running stale service (other fingerprint) is kept by SessionStart but replaced by check. HOOK_WAITS literals 300 ms/2 s (types.rs:30) are LIT outside policy.",
 "defect")

c("Claude Code hook event word and its Claude Code event",
 ["crates/forge-app/src/hook/event.rs:14-56 EventName (strum kebab words + claude props) (owner)",
  "crates/forge-app/src/host/hooks.rs:51-79 ROWS (event text + hook word text), 127 'session-start', 139-147 spinner by word (copy)",
  "crates/forge-launcher/src/command.rs:7 SESSION_START='session-start' (copy)"],
 "DUP family hooks-session: the entries apply writes (host/hooks.rs) and the dispatcher (EventName) name the same events through separate string tables; nothing checks that a ROWS hook word parses as an EventName or that its Claude event equals the EventName's claude prop. Drift.",
 "drift")

c("whether a capability trigger listens to a hook call",
 ["crates/forge-capabilities/src/triggers.rs:220-224 Trigger::listens_to (owner, private)",
  "crates/forge-app/src/hook/runtime/mod.rs:420-422 trigger() reads closure (copy, identical)"],
 "DUP family capabilities: identical predicate copied because the owner is private; drift.",
 "drift")

c("session directory from Claude Code's input",
 ["crates/forge-app/src/host/wire.rs:222-223 envelope cwd = input.cwd if absolute (owner, host module)",
  "crates/forge-app/src/hook/statusline.rs:17-22 v['workspace']['current_dir'] else v['cwd'] (copy outside host)"],
 "DUP/INV7 family hooks-session: statusline parses Claude Code JSON outside the host module and with a different precedence (workspace.current_dir first). Input with both fields differing: statusline resolves another scope than the hooks of the same session.",
 "drift")

c("MCP tool name of a server (mcp__<server>)",
 ["crates/forge-app/src/host/hooks.rs:95 format mcp__{server}__{tool} (owner, host)",
  "crates/forge-app/src/host/wire.rs:73-77 server_tool parse (owner, host)",
  "crates/forge-apply/src/desired/mod.rs:334 permissions.allow 'mcp__{name}' (copy outside host)",
  "crates/forge-guard/src/permission.rs:5 mcp__<server> covers its tools (copy outside host)"],
 "INV7/DUP family hooks-session: Claude Code's tool naming known in forge-apply and forge-guard. Drift.",
 "smell")

c("pack code call made through `forge internal` vs inside a run",
 ["crates/forge-check/src/exec/action/code.rs:21-64 function()/extension(): declared data/roles/tools only, `runs` gate, catch_unwind, PackTools (owner)",
  "crates/forge-cli/src/internal.rs:44-57 call(): Engine::call directly with NoTools, empty ApprovedTests, no runs gate, no catch_unwind (copy)"],
 "DUP family extensions/cli-composition: internal.rs doc says 'as a run calls it' (DOC). DIFFERENCE inputs: an extension declaring a tool gets an Unavailable slot through internal but the resolved tool in a run; an extension whose code entry `runs` excludes the request's trigger runs through internal but finds nothing in a run; a panicking extension aborts `forge internal` (exit 101) instead of becoming Forge's failure.",
 "defect")

c("unit request given to pack code (UnitRequest)",
 ["crates/forge-check/src/exec/action/code.rs:98-166 request() (owner for checks)",
  "crates/forge-app/src/pipeline.rs:299-366 extension() SetupRequest.at (copy for setup actions)",
  "crates/forge-app/src/wiring.rs:36-50 declared_data (owner of declared data) vs code.rs:106-111 inline copy"],
 "DUP family sdk: two builders of the SDK UnitRequest. DIFFERENCE input: setup action in unit 'pkg' declaring role r with file pkg/x.py: setup request roles {r:[\"pkg/x.py\"]} (repository-relative, pipeline.rs uses role_files_in) while the SDK contract (forge-sdk/src/action.rs:295) and the check request give unit-relative ['x.py']; a setup action declaring a tool gets `tools: {}` (no ToolSlot) though its config places are filled.",
 "defect")

c("whether a planned item binds someone here",
 ["crates/forge-model/src/plan.rs:258-260,408 units empty when binding is Nobody (owner)",
  "crates/forge-app/src/hook/runtime/types.rs:175, hook/runtime/mod.rs:324, hook/cache.rs:209,222, report/sources/rules.rs:118, catalogue.rs:21, crates/forge-capabilities/src/gates.rs:43 `binding.audience() != Audience::Nobody` (copies)"],
 "DUP/DR2 family units-placement: the plan says no run/hook/report needs to filter again, yet seven places re-derive it (and policies/catalogues/capabilities carry no pre-filtered form, so every consumer re-filters). Drift.",
 "drift")

c("where a level's record is, and whether a level is applied",
 ["crates/forge-apply/src/place.rs:200-210,225-227 Bases::shared_record/machine_record (owner); crates/forge-core/src/world/home.rs:249-250 machine_record",
  "crates/forge-app/src/hook/scope.rs:117-121,124-127 applied = forge.lock OR machine record exists; user = config/forge-user.lock exists (copy)",
  "crates/forge-app/src/hook/runtime/planning.rs:170 config.join(USER_RECORD) (copy)",
  "crates/forge-app/src/hook/runtime/mod.rs:470-476 records list (copy)",
  "crates/forge-app/src/remove.rs:38-43 scans state_root/*/record.toml (copy of the machine-record layout), 79-82 applied only when the shared record exists"],
 "DUP/DR9 family state-cache: record paths re-joined outside Bases, and 'applied' decided by file existence differently per entry point. DIFFERENCE input: forge.lock absent (branch without it) but machine record present: hooks treat the project as applied and enforce; `forge remove` says 'no forge.lock; nothing to remove' exit 1.",
 "defect")

c("program name in generated commands",
 ["crates/forge-core/src/lib.rs:38 PROGRAM (owner), used by host/hooks.rs:135",
  "crates/forge-app/src/servers.rs:413, crates/forge-apply/src/desired/commit.rs:12-19, crates/forge-apply/src/diff/blocks.rs:10, crates/forge-apply/src/desired/mod.rs:119, crates/forge-app/src/catalogue.rs:158, apply/tour.rs:151,155, apply/round.rs:87, report/text.rs:178, report/sources/machine.rs:248 literal 'claude-forge' (copies)"],
 "LIT/DUP family notes-text-output: generated entry points (mcp entry, pre-commit hook, settings allow, notes) hard-code the name instead of PROGRAM; activate/launchers use ctx.exe instead. Drift.",
 "smell")

c("shared record pin read (forge.lock first key)",
 ["crates/forge-apply/src/record.rs Record::read (owner of forge.lock) and place.rs:225 SHARED_RECORD",
  "crates/forge-launcher/src/pin.rs:13-16,88-113 own LOCK_FILE/PIN_KEY and line reader (copy)"],
 "DUP/DR9 family state-cache: two readers and two constants for forge.lock; the comment defends it as deliberate (the bar says no excuses). Drift.",
 "drift")

c("launcher script of a tool",
 ["crates/forge-app/src/exec.rs:92-109 write_launchers (atomic, 0755, skip if same) for the agent's PATH",
  "crates/forge-check/src/exec/shell.rs:242-253 launcher (std::fs::write + set_permissions, non-atomic) for a shell action's PATH"],
 "DUP family tool-run: two writers of '#!/bin/sh exec ...' tool launchers; the agent's call goes through Launch::call (op value words, 06.150) while a rule's shell action runs resolved.argv only, so the same tool called by the same words gets different argv depending on the entry. Drift.",
 "drift")

c("notes meaning a rule is not covered here",
 ["crates/forge-app/src/check.rs:391 MissingTool|NotEnforced|ForgeFailure",
  "crates/forge-app/src/hook/statusline.rs:33-37 MissingTool|NotEnforced"],
 "DUP family report-status: the full report and the status line group note kinds separately. Drift.",
 "smell")

c("hook event of a hook wrapper command (test harness)",
 ["crates/forge-tests/src/session.rs:455-464 forge_hook_of (first word after event)",
  "crates/forge-tests/src/fixtures.rs:467-474 hook_event_of (whole rest)"],
 "DUP family test-harness. DIFFERENCE input: command ending 'claude-forge hook stop extra': session.rs -> 'stop', fixtures.rs -> 'stop extra'.",
 "drift")

out={"modality":"entry points","candidates":C}
json.dump(out,open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/conv/r2-3.json','w'),indent=1)
print(len(C))
