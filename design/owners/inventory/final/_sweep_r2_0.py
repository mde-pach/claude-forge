import json
G="value-flow"
F=[]
def f(code,family,concept,at,others,what,evidence,severity,input=None):
    d={"code":code,"family":family,"concept":concept,"at":at,"others":others,"what":what,"evidence":evidence,"severity":severity,"verdict":"confirmed","gap":G}
    if input: d["input"]=input
    F.append(d)

f("DUP","packs-loading-model","placeholder names of a template","crates/forge-packs/src/model/values.rs:240",
  ["crates/forge-core/src/template.rs:16","crates/forge-packs/src/load/checks.rs:235","crates/forge-packs/src/load/checks.rs:117","crates/forge-check/src/exec/shell.rs:164"],
  "Two readers of `{name}` placeholders. The loader's own `placeholders` (values.rs) does not know the `{{…}}` literal span that forge_core::template::parts (the one renderer) skips, so the load-time checks (04.69 files action receives files, 04.59 companion templates, 06.51 served {op:}) judge placeholders the run never fills.",
  "values.rs:240 loops `rest.find('{')` with no `{{` case; template.rs:21 `if template[s..].starts_with(\"{{\") { i = ...; continue; }`",
  "defect","a run enforcement `files: {shell: \"echo {{files}}\"}`: checks.rs:235 sees placeholder `files` and accepts the files action (04.69); at run time shell::expand renders `{{files}}` as literal text, so the command never receives the files.")

f("GAP","pack-data","shell placeholder {setting.<key>} validated against the pack's settings shape","crates/forge-packs/src/load/items/rule.rs:33",
  ["crates/forge-check/src/exec/shell.rs:186","spec/04-rules-and-policies.md:292"],
  "Spec 04.73: in `{setting.<key>}` 'a key the pack's settings Shape does not declare is refused at load'. The loader converts a shell action without reading its placeholders against the pack's `settings` shape; at run time an undeclared key expands to the empty string. Unknown placeholders (`{foo}`) are likewise not refused and pass through literally.",
  "rule.rs:33-38 `wr::Action::Shell(s) => { ... Some(Action::Shell { script: s.shell.clone(), tools }) }` (no placeholder check); shell.rs:186-191 `Some(serde_json::Value::Null) | None => String::new()`",
  "defect","pack with settings shape {properties:{word:{type:string}}} and a shell `[ \"{setting.wrod}\" = hello ]`: the pack loads without an issue and the check always compares the empty string.")

f("DUP","state-cache","file is watched by a type server (serve.types.watch)","crates/forge-tools/src/served.rs:52",
  ["crates/forge-check/src/run/base.rs:201","crates/forge-services/src/types/service/mod.rs:410","crates/forge-packs/src/model/tool_serve.rs:195"],
  "`serve.types.watch` is interpreted three times. The model documents an empty list as 'any' and the type service treats it so (`watch.is_empty() ||`), but served.rs and base.rs treat an empty list as 'no file': overlays are filtered out, a stdin operation is never answered by the server, and base.rs `shown` is false.",
  "tool_serve.rs:195 `/// The extensions a changed file must have to be re-sent (empty: any).` `#[serde(default)] pub watch`; mod.rs:413 `watch.is_empty() || ext.is_some_and(...)`; served.rs:52 `.is_some_and(|e| types.watch.iter().any(|w| w == e))`",
  "defect","a tool file with `serve.types` and no `watch`, and an operation `served` with stdin: true (format of one file): the type service re-sends every changed file, but served::ask returns None (`if !watched(file) { return None; }`), so the operation always runs its command line instead of asking the running server.")

f("DUP","documents-config","format of a file by its name","crates/forge-packs/src/load/cond.rs:322",
  ["crates/forge-check/src/exec/files/sets.rs:255","crates/forge-check/src/exec/keys/tree.rs:102","crates/forge-packs/src/model/tool_config.rs:40","crates/forge-packs/src/model/values.rs:315","packs/code/data/config-formats.yaml"],
  "Four answers to 'what format is this file in': a condition's key atom uses DataFormat::from_extension (`.json` strict JSON); files sets' key_value maps `.json` to JSONC; keys enforcements read the pack data `config-formats` (`*.json: jsonc`, `*.json5`, `.npmrc`); tool config uses DialectKind::of_file (json|jsonc -> JSON with comments, no ini). The engine hardcodes extension tables that pack data already declares.",
  "cond.rs:322 `k.format.or_else(|| DataFormat::from_extension(&file))`; sets.rs:256 `DataFormat::Json => DataFormat::Jsonc`; config-formats.yaml `\"*.json\": jsonc`",
  "defect","a `when: {key: {file: tsconfig.json, at: compilerOptions.strict}}` on a tsconfig.json holding a `//` comment: the condition's strict JSON parse fails (key unknown), while a keys enforcement and the tsc tool config read the same file as JSONC.")

f("DUP","paths-files","PATH's directories","crates/forge-app/src/activate.rs:158",
  ["crates/forge-core/src/world/env.rs:121"],
  "activate re-reads PATH as a UTF-8 string and splits on ':' itself instead of Env::path_dirs (split_paths on the OsStr). Env::get returns None for a non-UTF-8 value, so the whole inherited PATH is dropped.",
  "activate.rs:158 `let path = world.env.get(\"PATH\").unwrap_or(\"\");` then `path.split(':')`",
  "defect","PATH holding one directory with a non-UTF-8 byte and an active environment: `forge activate` prints `export PATH='<venv>/bin'`, wiping every other directory from the agent's shell PATH.")

f("DUP","paths-files","first executable named X on PATH","crates/forge-app/src/apply/ask.rs:40",
  ["crates/forge-core/src/world/env.rs:128","crates/forge-tools/src/runner.rs:36","crates/forge-app/src/exec.rs:112"],
  "Four lookups of a program on PATH. apply's Claude Code version check takes the first file named `claude` (is_file, no execute bit, launchers not skipped); Env::find_executable, SearchPath::find and exec::on_path require an executable.",
  "ask.rs:40 `world.env.path_dirs().into_iter().map(|d| d.join(\"claude\")).find(|p| p.is_file())`",
  "defect","a non-executable file `claude` in an earlier PATH directory and the real claude later: running it fails, `found` is None, and `forge apply` refuses with `Claude Code not found; forge needs claude >= …` although an executable claude is on PATH.")

f("DUP","paths-files","whether a path is an executable file","crates/forge-app/src/exec.rs:123",
  ["crates/forge-core/src/fs.rs:58","crates/forge-guard/src/context.rs:30"],
  "The execute-bit test is copied twice next to forge_core::fs::is_executable, which both crates depend on.",
  "exec.rs:125 and context.rs:32 `std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)` = fs.rs:59",
  "drift")

f("DUP","git-change-turn","directory the repository is found from (CLAUDE_PROJECT_DIR, else cwd)","crates/forge-launcher/src/lib.rs:72",
  ["crates/forge-app/src/project.rs:57","crates/forge-app/src/hook/scope.rs:107"],
  "Three resolutions of the starting directory with different rules: the launcher joins a relative CLAUDE_PROJECT_DIR onto cwd and drops it when cwd is unreadable; project::repository passes it as-is to git; the hook scope puts the envelope's cwd first and falls back to `/`.",
  "lib.rs:73-76 `(Some(dir), Some(cwd)) => Some(cwd.join(dir)), (Some(dir), None) => Some(dir).filter(|d| d.is_absolute())`; project.rs:57 `world.env.claude_project_dir().or_else(|| world.env.cwd()...)`; scope.rs:108-111 `cwd.or_else(claude_project_dir).or_else(env.cwd).unwrap_or(\"/\")`",
  "drift")

f("DUP","project-facts","unit declares one of a tool's packages","crates/forge-model/src/plan.rs:914",
  ["crates/forge-app/src/wiring.rs:263","crates/forge-model/src/facts.rs:267","crates/forge-app/src/hook/cache.rs:249"],
  "Whether a unit depends on a tool's package is computed in three places. wiring::declared counts the unit's project root's declarations (06.20); plan::tool_dep/dep_of and facts.depends_on read the unit alone, so the span checks (06.158, 06.52) do not see the version the resolver runs.",
  "wiring.rs:266 `let units = [unit, facts.units().get(unit).project_root()];`; plan.rs:919 `tool.packages.iter().find_map(|(eco, name)| dep_of(facts, unit, eco, name))`",
  "defect","a workspace member whose project root declares ruff at a version outside ruff.yaml's span, the member itself declaring nothing: the resolver takes the project's ruff (declared via the root), while outside_span/within_codes find no dependency for the member and keep its ruff rules active on that release.")

f("DUP","tool-run","variables a tool invocation is launched with (tool `env`, 06.44)","crates/forge-tools/src/runner.rs:122",
  ["crates/forge-services/src/rpc.rs:107","crates/forge-services/src/mcp/proxy.rs:59"],
  "The tool file's `env` (and the search path) is applied only by ToolRunner::invocation. Server launches of the same tools build their own Invocation and never set it, so 06.44 holds for command lines only.",
  "runner.rs:125 `for (k, v) in &spec.env { inv = inv.env(k, v); }`; rpc.rs:107 `Invocation::new(program).args(args).cwd(&launch.root)`",
  "drift")

f("DUP","tool-run","shell action invocation (sh -c, unit dir, tools PATH)","crates/forge-check/src/exec/filter.rs:36",
  ["crates/forge-check/src/exec/shell.rs:47"],
  "The filter's shell run rebuilds the shell action's invocation instead of sharing it.",
  "filter.rs:36-42 `Invocation::new(\"sh\").arg(\"-c\").arg(&line).cwd(exec.unit_dir(&job.unit.dir)).env(\"PATH\", path_var)`; shell.rs:47 the same chain",
  "drift")

f("DUP","conditions-plan","default timeout of a rule action (08.6)","crates/forge-packs/src/load/items/enforce.rs:249",
  ["crates/forge-check/src/policy.rs:249"],
  "The 300 s default action timeout is declared twice: the loader fills `run.timeout` with DEFAULT_TIMEOUT_SECS, the run policy gives fixes and filters ACTION_TIMEOUT.",
  "enforce.rs:249 `const DEFAULT_TIMEOUT_SECS: u32 = 300;`; policy.rs:249 `const ACTION_TIMEOUT: Duration = Duration::from_secs(300);`",
  "drift")

f("DUP","hooks-session","hook entry timeouts","crates/forge-app/src/host/hooks.rs:53",
  ["crates/forge-app/src/hook/budgets.rs:91","crates/forge-app/src/hook/budgets.rs:93"],
  "The pre-tool (180) and post-tool (60) entry timeouts that apply writes are literals in the ROWS table, and the session's budgets re-declare them (review budget, post_tool_wait).",
  "hooks.rs:53 `row(\"PreToolUse\", ..., \"pre-tool\", Levels::Both, 180)`; budgets.rs:91 `const PRE_TOOL_TIMEOUT: Duration = Duration::from_secs(180);` `/// The pre-tool entry's timeout`",
  "drift")

f("ERR","report-status","an invalid FORGE_ASK_REVIEW / FORGE_EDIT_TYPECHECK / FORGE_SNAPSHOT_TIMEOUT value","crates/forge-core/src/world/env.rs:242",
  ["crates/forge-app/src/hook/mod.rs:61","crates/forge-app/src/hook/mod.rs:62","crates/forge-app/src/hook/mod.rs:95"],
  "Env returns a typed EnvError (name, value, expected) that every caller discards with unwrap_or/if let Ok; the error type and its message are never rendered anywhere.",
  "hook/mod.rs:61 `env.ask_review().unwrap_or(Forced::Auto)`; :95 `if let Ok(Some(d)) = world.env.snapshot_timeout()`",
  "smell")

f("DRIFT","hooks-session","FORGE_SNAPSHOT_TIMEOUT parsed as decimal digits alone (09.53)","crates/forge-core/src/world/env.rs:266",
  ["spec/09-session.md:237"],
  "09.53 accepts only 'a whole number of seconds written in decimal digits alone'; `u64::from_str` also accepts a leading `+`.",
  "env.rs:266 `v.parse::<u64>().map(|s| Some(Duration::from_secs(s)))`",
  "defect","FORGE_SNAPSHOT_TIMEOUT=+5: the snapshot budget becomes 5 s; the spec says the value is ignored and the budget stays 3 s.")

f("DUP","paths-files","state root (install marker location)","install.sh:101",
  ["crates/forge-core/src/world/home.rs:111"],
  "install.sh recomputes the state root of 12.42 but takes any non-empty FORGE_HOME / XDG_STATE_HOME, while Home::from_env ignores relative values (12.43).",
  "install.sh:101-105 `if [ -n \"${FORGE_HOME:-}\" ]; then state=$FORGE_HOME/state elif [ -n \"${XDG_STATE_HOME:-}\" ] ...`; env.rs:180 `self.absolute_path(\"FORGE_HOME\")`",
  "defect","`FORGE_HOME=forge sh install.sh`: the marker is written to ./forge/state/install.toml, Forge reads ~/.local/state/forge/install.toml, and `forge self update` cannot tell the install method.")

f("DRIFT","docs-ci","FORGE_DOWNLOAD_URL redirects stay on HTTPS (12.10)","install.sh:53",
  ["install.sh:51","spec/12-distribution.md:55"],
  "The curl path restricts protocols and redirects (`--proto`, `--proto-redir`); the wget fallback restricts neither, so with wget a redirect to plain HTTP is followed.",
  "install.sh:51 `curl --proto \"$proto\" --proto-redir \"$proto\" ...`; :53 `fetch() { wget -q -T 15 -O \"$2\" \"$1\"; }`",
  "defect","a machine without curl and an https mirror answering 302 to http://…: wget downloads over plain HTTP, which 12.10 forbids.")

f("DUP","paths-files","home-relative path expansion (`~/`)","crates/forge-app/src/environments.rs:332",
  ["crates/forge-core/src/relpath.rs:33"],
  "An environment's `machine` input expands `~/` itself with `home_dir().unwrap_or_default()`, giving a relative path when HOME is unset or relative; relpath::resolve answers None there, and also knows `~` alone and `$HOME`.",
  "environments.rs:334 `let home = env.home_dir().unwrap_or_default();` ... `Some(rest) => home.join(rest)`",
  "drift")

f("DUP","paths-files","the home directory (HOME)","crates/forge-ecosystems/src/docker/socket.rs:44",
  ["crates/forge-core/src/world/env.rs:164"],
  "Pack code reads HOME raw through Ports::var (any non-empty value), while every engine reader goes through Env::home_dir (absolute only).",
  "socket.rs:44 `.or_else(|| ports.var(\"HOME\").map(|h| Path::new(h).join(\".docker\")))`; env.rs:165 `self.absolute_path(\"HOME\")`",
  "smell")

f("DUP","sdk","environment variable read with empty as unset","crates/forge-sdk/src/ports.rs:36",
  ["crates/forge-core/src/world/env.rs:97"],
  "Ports::var re-applies the empty filter Env::get already applies.",
  "ports.rs:36 `self.env.get(name).filter(|v| !v.is_empty())`; env.rs:98 `.filter(|v| !v.is_empty())`",
  "smell")

f("DUP","hooks-session","CLAUDE_CODE_ENTRYPOINT values","crates/forge-app/src/hook/review.rs:95",
  ["crates/forge-app/src/hook/mod.rs:51"],
  "The entrypoint is interpreted twice with `sdk-cli` written in two constants (UNATTENDED and PRINT_ENTRYPOINT), both outside the host module that INV7 reserves for Claude Code knowledge.",
  "review.rs:95 `const UNATTENDED: &[&str] = &[\"sdk-cli\", ...]`; mod.rs:51 `const PRINT_ENTRYPOINT: &str = \"sdk-cli\";`",
  "drift")

f("DUP","cli-composition","which command a Forge argument list is (exempt, apply --upgrade)","crates/forge-launcher/src/command.rs:38",
  ["crates/forge-cli/src/cli.rs:275"],
  "The launcher classifies argv with its own word scan (first non-flag word, `--upgrade` anywhere) beside clap's parse in forge-cli; adding a command or flag needs both.",
  "command.rs:41-43 `Some(\"exec\" | \"internal\" | \"serve\" | \"types\" | \"self\") => Command::Exempt, ... Some(\"apply\") if args.iter().any(|a| a == \"--upgrade\")`",
  "drift")

f("DUP","project-facts","a unit's declared dependencies by ecosystem","crates/forge-app/src/pipeline.rs:324",
  ["crates/forge-check/src/run/unit_data.rs:49"],
  "The setup request and the check's unit data build the same name→version map by ecosystem with copied code.",
  "pipeline.rs:324-330 and unit_data.rs:50-56 `facts.deps(..).all().map(|(eco, deps)| (eco.as_str().to_owned(), deps.iter().map(|(n, d)| (n.clone(), d.version.to_string())).collect()))`",
  "drift")

f("DUP","documents-config","a pack's settings when forge.yaml has no section","crates/forge-app/src/pipeline.rs:331",
  ["crates/forge-check/src/exec/action/code.rs:165","crates/forge-check/src/run/unit_data.rs:33","crates/forge-check/src/exec/shell.rs:187"],
  "The missing section is defaulted in several places: pipeline and code.rs to Value::Null, unit_data keeps Option, shell treats None as empty text.",
  "pipeline.rs:331 `.get(code.pack()).cloned().unwrap_or(Value::Null)`; code.rs:165 `unit.settings.clone().unwrap_or(Value::Null)`",
  "drift")

f("DR1","documents-config","shape of the personal file","crates/forge-packs/src/model/project.rs:289",
  ["crates/forge-packs/src/wire/project.rs:53"],
  "The personal file's shape is checked twice: a hand-written walk over the raw value (only `decisions`, each `personal`), then the serde wire type PersonalFile that encodes the same rules.",
  "project.rs:291 `if v.as_str() != Some(\"personal\")` and :297 `map.keys().filter(|k| *k != \"decisions\")`; wire PersonalFile `decisions: Option<IndexMap<String, PersonalWord>>` with deny_unknown_fields",
  "smell")

f("DUP","state-cache","path of a level's record (forge-user.lock, shared and machine records)","crates/forge-app/src/hook/scope.rs:124",
  ["crates/forge-app/src/hook/runtime/planning.rs:170","crates/forge-app/src/hook/runtime/mod.rs:470","crates/forge-apply/src/place.rs:203"],
  "The session joins CLAUDE_CONFIG_DIR with USER_RECORD (and root with SHARED_RECORD) in three places instead of asking forge-apply's Bases; scope.rs then takes 'applied' from the files' existence (DR9).",
  "scope.rs:125 `Some(d) if d.join(USER_RECORD).is_file() => Applied::Yes`; scope.rs:117 `root.join(SHARED_RECORD).is_file() || world.home.machine_record(&repo).is_file()`",
  "drift")

f("DUP","report-status","no-home error message","crates/forge-app/src/exit.rs:86",
  ["crates/forge-core/src/world/home.rs:19"],
  "AppError::NoHome repeats HomeError's text instead of wrapping it.",
  "both `#[error(\"cannot find a home directory: set HOME or FORGE_HOME to an absolute path\")]`",
  "smell")

f("DOC","state-cache","variables Forge reads go through typed Env accessors","crates/forge-core/src/world/debug.rs:10",
  ["crates/forge-core/src/world/env.rs:3"],
  "env.rs says every variable has a typed accessor there; FORGE_DEBUG is read by name in debug.rs.",
  "debug.rs:10 `env.absolute_path(\"FORGE_DEBUG\")`",
  "smell")

f("ERR","tool-resolution-provision","download mirror refusal message","crates/forge-core/src/world/http.rs:167",
  ["crates/forge-core/src/world/http.rs:85"],
  "The mirror is refused with 'only https:// URLs are allowed', but transport() also accepts plain http to the loopback host (12.54).",
  "http.rs:166-167 `if transport(&format!(\"{mirror}/\")).is_none() { ... \"only https:// URLs are allowed\"`",
  "smell")

f("DUP","tool-resolution-provision","FORGE_NO_DOWNLOAD applied to a run","crates/forge-app/src/apply/mod.rs:203",
  ["crates/forge-tools/src/provision.rs:76","crates/forge-app/src/self_update.rs:69","crates/forge-launcher/src/lib.rs:188"],
  "The downloads switch is read in four places, each with its own message; apply checks it itself before a resolver whose NetPolicy::decide already applies it.",
  "apply/mod.rs:203 `if ctx.world.env.downloads() == Switch::Off`; provision.rs:78 `Switch::Off => NetPolicy::CacheOnly(Offline::Disabled)`",
  "smell")

f("DUP","servers","where the type service lives (Place::of with TMPDIR)","crates/forge-services/src/serve.rs:84",
  ["crates/forge-app/src/servers.rs:117","crates/forge-app/src/types.rs:17","crates/forge-app/src/pack/judge.rs:90","crates/forge-app/src/report/sources/machine.rs:192","crates/forge-app/src/hook/runtime/types.rs:44","crates/forge-services/src/types/running.rs:29"],
  "Every caller passes `world.env.tmpdir()` to Place::of again; the socket-directory fallback is the callers' job instead of Place's.",
  "`Place::of(&world.home, root, &ServerName::Types, &world.env.tmpdir())` at each site",
  "smell")

f("DUP","servers","starting the type service (FORGE_SERVERS, start lock, spawn)","crates/forge-app/src/hook/runtime/types.rs:91",
  ["crates/forge-services/src/start.rs:118"],
  "SessionStart starts the type service with its own spawn-under-lock code instead of Starter::ensure; it checks FORGE_SERVERS itself and leaves no supervision record.",
  "types.rs:93 `if world.env.servers() == Switch::Off || ...`; :99 `Invocation::new(live.planning.ctx.exe).args(ServerName::Types.serve_args())`; start.rs:129 `if self.servers == Switch::Off { sup.step(Event::SwitchedOff, ...)`",
  "drift")

items=[
 {"item":"Env accessors (env.rs) and their consumers","verdict":"fine","why":"one snapshot. Every FORGE_* and CLAUDE_* variable is read through its accessor except FORGE_DEBUG (finding)"},
 {"item":"FORGE_HOME / XDG_CACHE_HOME / XDG_STATE_HOME / XDG_CONFIG_HOME in Home::from_env","verdict":"fine","why":"one owner, follows 12.41-12.43 and 12.49"},
 {"item":"XDG_CONFIG_HOME in environments::machine_path","verdict":"fine","why":"answers another question (a third-party tool's config dir, {config_dir}), not Forge's config root"},
 {"item":"TMPDIR in temp_dirs vs tmpdir","verdict":"fine","why":"spec 11 table gives both roles: scratch search (CLAUDE_CODE_TMPDIR, TMPDIR) and socket directory (TMPDIR else /tmp)"},
 {"item":"FORGE_CAPABILITIES","verdict":"fine","why":"read at the hook selection (runtime/mod.rs:414) and in the status report only"},
 {"item":"FORGE_REVIEW_MODEL/EFFORT defaults","verdict":"fine","why":"one place (pipeline.rs:49-50), match 10.37"},
 {"item":"HTTPS_PROXY/ALL_PROXY/NO_PROXY","verdict":"fine","why":"read once into Http"},
 {"item":"downloads.yaml mirror","verdict":"fine","why":"one reader in Http. Only its message is off (finding)"},
 {"item":"selector.yaml path","verdict":"fine","why":"Home::selector_configuration with SelectorConfig::load at all three sites"},
 {"item":"key_variable of selector config","verdict":"fine","why":"read only by apply --user (ask.rs:99), as spec 11 says"},
 {"item":"forge.yaml packs.add/remove","verdict":"fine","why":"parsed once, consumed by Activation only"},
 {"item":"forge.yaml decisions / personal takes","verdict":"fine","why":"consumed by Decisions; project.rs:242 reads Off for display"},
 {"item":"forge.yaml accept","verdict":"fine","why":"consumed through Decisions::accepts"},
 {"item":"forge.yaml roles","verdict":"fine","why":"consumed in forge-model roles.rs only"},
 {"item":"rule severity/mode/ignore_case/fail_on_warnings defaults","verdict":"fine","why":"defaulted once at load (enforce.rs, rule.rs)"},
 {"item":"rule when_changed / config_files","verdict":"fine","why":"one interpreter, jobs.rs with matches_patterns"},
 {"item":"rule unmet/hint/review","verdict":"fine","why":"single consumers"},
 {"item":"capability threshold","verdict":"fine","why":"default 0.7 in select::threshold only"},
 {"item":"tool config.personal arg/env","verdict":"fine","why":"the hook tells the session the variable (env preferred); ops appends arg to Forge's own invocations; apply writes layers for either: different questions"},
 {"item":"tool versions.verified / oldest","verdict":"fine","why":"accessor on Tool"},
 {"item":"tool usage / errors","verdict":"fine","why":"single consumers (ops.rs, Tool::failure)"},
 {"item":"tool provided","verdict":"fine","why":"provided.rs/resolve.rs consume. The `environment.` prefix test is repeated in ops.rs:322 and launch.rs:117 (same answer)"},
 {"item":"DepSource strict/replaces","verdict":"fine","why":"defaulted once at eco.rs:385"},
 {"item":"FORGE_TOOL_CACHE layers","verdict":"fine","why":"Home::tool_cache_layers used by launcher, resolver and provisioner"},
 {"item":"test harness FORGE_TEST_* knobs","verdict":"fine","why":"harness-only, documented in forge-tests paths.rs; Forge reads none"},
 {"item":"FORGE_DOWNLOAD_URL plain http (install.sh vs launcher)","verdict":"fine","why":"spec 12.10 allows it for the script, 12.35 forbids it for Forge"}
]
out={"modality":"Value flow: forge config options, tool/rule-file fields and environment variables traced from parse to every use; a field interpreted in more than one place or with different defaults","findings":F,"items":items}
json.dump(out,open("/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/sweep-r2-0.json","w"),indent=1)
print(len(F),len(items))
