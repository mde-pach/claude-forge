import json
F=[]
def f(**k):
    k.setdefault("verdict","confirmed"); k.setdefault("others",[]); F.append(k)
f(code="DUP",family="tool-run",concept="may this run download",at="crates/forge-check/src/policy.rs:323",others=["crates/forge-tools/src/provision.rs:76","crates/forge-check/src/exec/action/code.rs:179","crates/forge-extensions/src/kubernetes/helm/lint.rs:81","crates/forge-app/src/apply/mod.rs:203","crates/forge-app/src/self_update.rs:69","crates/forge-launcher/src/lib.rs:98"],
  what="FORGE_NO_DOWNLOAD is folded into the tool resolver's NetPolicy (NetPolicy::decide) but not into RunPolicy.downloads, which is handed to extensions as req.downloads; two answers to 'may this run download'. Four more sites test env.downloads() themselves.",
  evidence="policy.rs:323 `downloads: Downloads::Allowed,` (Stop/commit policy, env never consulted); provision.rs:76 `Switch::Off => NetPolicy::CacheOnly(Offline::Disabled)`; helm/lint.rs:81 `match call.req.downloads { Downloads::Allowed => { ... kubeconform validate`",
  severity="defect",input="FORGE_NO_DOWNLOAD=1, a Stop run with kubernetes/helm/lint active: req.downloads is Allowed, so kubeconform validate runs and downloads its schemas (12.34: nothing is downloaded); the tool resolver of the same run is CacheOnly(Disabled).")
f(code="GAP",family="pack-data",concept="python untyped-packages setting",at="packs/python/pack.yaml:88",others=["spec/07-decisions.md:145","crates/forge-ecosystems/README.md:21","crates/forge-packs/src/model/project.rs:215"],
  what="The python pack declares the setting untyped-packages (any|source) and spec 07 shows it; forge.yaml's value is validated against the shape and stored, but no code or pack data reads it (the README says it was not ported).",
  evidence="pack.yaml: `untyped-packages: ... enum: [any, source]`; `grep -rn untyped-packages crates` -> no reader",
  severity="defect",input="forge.yaml `settings: {python: {untyped-packages: source}}`: accepted, no effect on the types engine.")
f(code="DUP",family="extensions",concept="pack settings handed to code",at="crates/forge-check/src/run/unit_data.rs:33",others=["crates/forge-app/src/pipeline.rs:331","crates/forge-check/src/exec/action/code.rs:165","crates/forge-check/src/run/unit_data.rs:122"],
  what="Which pack's forge.yaml settings code receives is answered twice: a rule's extension/function gets the settings of the RULE's pack (pack_of(rule); none for a project rule), a setup action gets the settings of the CODE's pack (code.pack()).",
  evidence="unit_data.rs:33 `settings: pack_of(rule).and_then(|p| self.settings.get(p)).cloned()`; pipeline.rs:331 `self.loaded.config.settings.get(code.pack()).cloned().unwrap_or(Value::Null)`",
  severity="defect",input="a project rule (.forge/rules/x.yaml, Owner::Project) or a project-pack rule running `whole: {extension: testcontainers-advice}` with forge.yaml `settings: {docker/compose: {not-dependencies: [mock-api]}}`: the extension gets settings Null and counts mock-api; the compose-services setup action (same pack's code) gets [mock-api].")
f(code="INV2",family="units-placement",concept="setup decided off",at="crates/forge-app/src/project.rs:240",others=["crates/forge-model/src/decisions.rs:122","crates/forge-app/src/pipeline.rs:178","crates/forge-app/src/report/sources/machine.rs:129"],
  what="Loaded::setup_off reads forge.yaml decisions by the setup's own id only; Decisions::binding (the owner, 07.10/07.11) also looks up each enclosing pack. Include proposals and the status note are gated by setup_off.",
  evidence="project.rs:242 `matches!(self.config.decisions.get(&id), Some(...Decision::Off(_)))`; decisions.rs:124 `entries(item, owner)`: its id, then each enclosing pack",
  severity="defect",input="forge.yaml `decisions: {python/ruff: {off: \"no\"}}`: binding of python/ruff's include setup is Off (07.11), setup_off is false, so apply proposes and writes ruff's include and status shows no declined note.")
f(code="DR9",family="documents-config",concept="the forge key of forge.lock",at="crates/forge-launcher/src/pin.rs:89",others=["crates/forge-apply/src/record.rs:162","crates/forge-app/src/apply/ask.rs:66"],
  what="forge.lock's `forge` key has two readers: the launcher's line reader (first key only, exact ReleaseVersion, single quotes, BOM, comments) and forge-apply's TOML record (any string, any position before tables). forge-app uses both (ask.rs uses the launcher's, report uses applied_with).",
  evidence="pin.rs: `This is deliberately not forge-apply's record reader`; record.rs:162 `forge: Option<String>`",
  severity="defect",input="forge.lock whose first key is `claude_code_min = \"2.0\"` then `forge = \"0.9.0\"`, or `forge = \"0.9\"`: the record reads it (status shows applied with 0.9.0 / 0.9), the launcher says Unreadable (NoPin / NotExact).")
f(code="DUP",family="cli-composition",concept="project root of a command",at="crates/forge-app/src/project.rs:55",others=["crates/forge-app/src/hook/scope.rs:107","crates/forge-launcher/src/pin.rs:74","crates/forge-launcher/src/lib.rs:72"],
  what="Where the project is, from CLAUDE_PROJECT_DIR/cwd, is answered three ways: CLI = git toplevel (11.36); hook = nearest dir holding forge.lock else forge.yaml up to the git root (09); launcher = nearest forge.lock up to a dir holding .git. Each also resolves the start directory itself (launcher joins a relative CLAUDE_PROJECT_DIR to cwd, the others use it as is; the hook puts the envelope cwd first).",
  evidence="project.rs:57 `world.env.claude_project_dir().or_else(|| world.env.cwd()...)` then `git.toplevel`; scope.rs:109-120 nearest(PROJECT_FILES); launcher lib.rs:72 `(Some(dir), Some(cwd)) => Some(cwd.join(dir))`",
  severity="defect",input="monorepo with forge.yaml only in packages/app (no forge.lock): the hook reads packages/app/forge.yaml as the project's config; `forge check` from packages/app reads the toplevel (absent) forge.yaml.")
f(code="DUP",family="hooks-session",concept="activation shell lines",at="crates/forge-app/src/activate.rs:37",others=["crates/forge-app/src/activate.rs:150","crates/forge-app/src/hook/decide/mod.rs:127"],
  what="The shell lines that activate an environment are rendered twice: Activated::exports (SessionStart without CLAUDE_ENV_FILE) writes the bin dir unquoted; activate::lines (forge activate) quotes it.",
  evidence="activate.rs:38 `format!(\"export PATH={}:$PATH\", self.bin.display())`; activate.rs:160 `format!(\"export PATH={}\", quoted(Path::new(&dirs.join(\":\"))))`",
  severity="defect",input="repository at '/Users/a/My Project' with .venv: the SessionStart export is `export PATH=/Users/a/My Project/.venv/bin:$PATH`, which a shell splits (PATH=/Users/a/My, then an invalid identifier); forge activate prints it quoted.")
f(code="DUP",family="paths-files",concept="executable on PATH",at="crates/forge-app/src/apply/ask.rs:40",others=["crates/forge-core/src/world/env.rs:127","crates/forge-app/src/exec.rs:111","crates/forge-app/src/exec.rs:123","crates/forge-core/src/fs.rs:58","crates/forge-guard/src/context.rs:30"],
  what="Finding a program on PATH is implemented four times; claude_code_refusal takes the first file named claude (is_file), Env::find_executable and exec::on_path the first executable one; exec.rs and forge-guard keep private copies of forge_core::fs::is_executable.",
  evidence="ask.rs:40 `.map(|d| d.join(\"claude\")).find(|p| p.is_file())`; env.rs:128 `.find(|p| is_executable(p))`; exec.rs:123 `fn is_executable(p: &Path) -> bool { ... & 0o111 != 0)`",
  severity="defect",input="PATH=/a:/b with /a/claude a non-executable file and /b/claude a recent Claude Code: forge apply fails 'Claude Code not found' (running /a/claude fails); find_executable would pick /b/claude.")
f(code="DUP",family="paths-files",concept="PATH directories",at="crates/forge-app/src/activate.rs:158",others=["crates/forge-core/src/world/env.rs:121","crates/forge-app/src/wiring.rs:300","crates/forge-app/src/exec.rs:114"],
  what="activate.rs reads PATH raw and splits on ':' instead of Env::path_dirs; 'PATH without Forge's launchers' is filtered separately in wiring.rs and exec.rs.",
  evidence="activate.rs:158 `let path = world.env.get(\"PATH\").unwrap_or(\"\"); ... path.split(':')`; wiring.rs:300 and exec.rs:116 both `.filter(|d| !d.starts_with(&launchers))`",
  severity="drift")
f(code="DUP",family="paths-files",concept="home-relative path",at="crates/forge-app/src/environments.rs:332",others=["crates/forge-core/src/relpath.rs:33","crates/forge-core/src/world/home.rs:116"],
  what="An ecosystem `machine` input's `~/` is expanded by its own code with `home_dir().unwrap_or_default()`; relpath::resolve answers None without a home. {config_dir} is a third config-dir rule beside Home's config root.",
  evidence="environments.rs:334 `let home = env.home_dir().unwrap_or_default();` ... `Some(rest) => home.join(rest)`",
  severity="defect",input="HOME unset or relative, poetry machine input `{config_dir}/pypoetry/config.toml` on Linux without XDG_CONFIG_HOME: the path becomes relative `.config/pypoetry/config.toml`, read against the process cwd; relpath::resolve gives None.")
f(code="DUP",family="ecosystems",concept="HOME directory",at="crates/forge-ecosystems/src/docker/socket.rs:44",others=["crates/forge-core/src/world/env.rs:164","crates/forge-ecosystems/src/docker/mod.rs:101"],
  what="Pack code reads HOME (and sandbox-values `under: HOME`) through Ports::var, which accepts a relative value; Env::home_dir, the owner, takes only an absolute HOME (12.43).",
  evidence="socket.rs:44 `.or_else(|| ports.var(\"HOME\").map(|h| Path::new(h).join(\".docker\")))`; env.rs:165 `self.absolute_path(\"HOME\")`",
  severity="defect",input="HOME=relhome: Forge has no home (cache/state roots fail or fall back) while the docker socket search looks in relhome/.docker and relhome/.local/share/... relative to cwd.")
f(code="DUP",family="sdk",concept="environment variable value",at="crates/forge-sdk/src/ports.rs:35",others=["crates/forge-core/src/world/env.rs:96"],
  what="Ports::var re-applies the empty-as-unset filter Env::get already applies.",
  evidence="ports.rs:36 `self.env.get(name).filter(|v| !v.is_empty())`; env.rs:97 `.filter(|v| !v.is_empty())`",severity="smell")
f(code="DEAD",family="conditions-plan",concept="env atom seen",at="crates/forge-model/src/eval/atoms.rs:253",others=["crates/forge-model/src/ports.rs:173","crates/forge-model/src/eval.rs:212"],
  what="EnvSeen::Empty is unreachable: the only Machine (ThisMachine) reads through Env::get, which drops empty values, so a set-but-empty variable is reported 'unset'.",
  evidence="atoms.rs:253 `Some(v) if v.is_empty() => EnvSeen::Empty`; ports.rs:174 `self.env.get(var).map(str::to_owned)`",
  severity="defect",input="FOO= (set, empty), condition `env: {var: FOO}`: the reason says 'unset', never 'empty'.")
f(code="ERR",family="paths-files",concept="environment variable errors",at="crates/forge-core/src/world/env.rs:20",others=["crates/forge-app/src/hook/mod.rs:61","crates/forge-app/src/hook/mod.rs:62","crates/forge-app/src/hook/mod.rs:95"],
  what="EnvError is built for FORGE_ASK_REVIEW, FORGE_EDIT_TYPECHECK and FORGE_SNAPSHOT_TIMEOUT and discarded at every use (unwrap_or / if let Ok): its message is never rendered; the typed failure has no reader.",
  evidence="hook/mod.rs:61 `env.ask_review().unwrap_or(Forced::Auto)`; :95 `if let Ok(Some(d)) = world.env.snapshot_timeout()`",severity="smell")
f(code="DRIFT",family="hooks-session",concept="snapshot budget from FORGE_SNAPSHOT_TIMEOUT",at="crates/forge-core/src/world/env.rs:266",others=["spec/09-session.md:236"],
  what="09.53 takes the value only when written in decimal digits alone; u64::from_str also accepts a leading '+'.",
  evidence="env.rs:266 `v.parse::<u64>()`",severity="defect",input="FORGE_SNAPSHOT_TIMEOUT=+5: Forge uses 5 s; 09.53 says any other value is ignored and the budget stays 3 s.")
f(code="DEAD",family="tool-run",concept="tool usage signature",at="crates/forge-packs/src/model/support.rs:334",others=["crates/forge-tools/src/ops.rs:399","crates/forge-packs/src/load/support/tool.rs:263","crates/forge-packs/src/wire/tool.rs:72"],
  what="Usage::Default ('Forge's default reading applies') and Usage::None (`usage: null`) behave the same: usage_error returns None for both; the `present` deserializer exists only to tell them apart.",
  evidence="ops.rs:399 `let Usage::Signature { exit, pattern } = &self.spec.usage else { return None; };`",severity="smell")
f(code="DUP",family="tool-run",concept="default action timeout",at="crates/forge-packs/src/load/items/enforce.rs:249",others=["crates/forge-check/src/policy.rs:249"],
  what="The 300 s default of a run's timeout is baked in at load (DEFAULT_TIMEOUT_SECS) and again as the run policy's default_timeout (ACTION_TIMEOUT); spec 04 says the default is chapter 08's run policy.",
  evidence="enforce.rs:249 `const DEFAULT_TIMEOUT_SECS: u32 = 300;`; policy.rs:249 `const ACTION_TIMEOUT: Duration = Duration::from_secs(300);`",severity="drift")
f(code="DRIFT",family="servers",concept="tool env of an invocation",at="crates/forge-tools/src/runner.rs:122",others=["crates/forge-services/src/rpc.rs:107","crates/forge-services/src/mcp/proxy.rs:59","crates/forge-tools/src/provision.rs:544","crates/forge-sdk/src/types.rs:389"],
  what="A tool file's `env` and the search path (06.44: every invocation) are applied only in ToolRunner::invocation; a served tool's LSP/types server (ServerLaunch has no env), an MCP server and a provisioning installer are launched without them.",
  evidence="runner.rs:125 `for (k, v) in &spec.env { inv = inv.env(k, v); }`; rpc.rs:107 `Invocation::new(program).args(args).cwd(&launch.root)`",
  severity="drift")
f(code="DUP",family="paths-files",concept="FORGE_LAUNCHED_VERSION name",at="crates/forge-launcher/src/lib.rs:34",others=["crates/forge-core/src/world/env.rs:215"],
  what="The variable the launcher sets and Env reads is spelled twice.",
  evidence="lib.rs:34 `pub const LAUNCHED_VERSION_VAR: &str = \"FORGE_LAUNCHED_VERSION\";`; env.rs:215 `self.get(\"FORGE_LAUNCHED_VERSION\")`",severity="drift")
f(code="DOC",family="paths-files",concept="FORGE_DEBUG accessor",at="crates/forge-core/src/world/debug.rs:10",others=["crates/forge-core/src/world/env.rs:3"],
  what="env.rs says every variable has a typed accessor there; FORGE_DEBUG is read by name in debug.rs.",
  evidence="debug.rs:10 `env.absolute_path(\"FORGE_DEBUG\")`",severity="smell")
f(code="DUP",family="servers",concept="servers switched off",at="crates/forge-app/src/hook/runtime/types.rs:93",others=["crates/forge-services/src/start.rs:111","crates/forge-services/src/serve.rs:90"],
  what="FORGE_SERVERS=off is checked in three places; the hook starts the type service with its own spawn_detached instead of the Starter that carries the switch.",
  evidence="types.rs:93 `if world.env.servers() == Switch::Off || ...`; types.rs:99 `Invocation::new(live.planning.ctx.exe).args(ServerName::Types.serve_args())`",severity="drift")
f(code="DUP",family="capabilities",concept="selector state here",at="crates/forge-app/src/hook/runtime/mod.rs:149",others=["crates/forge-app/src/report/sources/machine.rs:62","crates/forge-app/src/hook/runtime/mod.rs:414"],
  what="Whether the selector is on (FORGE_CAPABILITIES, selector.yaml, consent store) is derived in the hook and again in the report; a config that does not load is NoConsent in the hook and its error in the report.",
  evidence="hook mod.rs:149 `SelectorConfig::load(...).ok()` ... `_ => SelectorHere::Off(OffReason::NoConsent)`; machine.rs:65 `Err(e) => e.to_string()`",severity="drift")
f(code="DUP",family="documents-config",concept="forge.yaml and personal file read",at="crates/forge-app/src/hook/runtime/planning.rs:85",others=["crates/forge-app/src/project.rs:153"],
  what="Reading forge.yaml and the personal file at a root (absent = default, parse, refuse) is written twice, CLI and hook.",
  evidence="planning.rs:91 `match read_optional(&root.join(PROJECT_FILE))? { Some(b) => ProjectConfig::parse(...)`; project.rs:164 same",severity="drift")
f(code="DUP",family="documents-config",concept="decision word in forge.yaml",at="crates/forge-app/src/forge_yaml.rs:35",others=["crates/forge-packs/src/model/project.rs:20","crates/forge-app/src/pack/project.rs:44"],
  what="The YAML form of a decision (project / personal / {off: reason}) and the decisions/packs.add keys are known by the reader (forge-packs) and re-written by two writers in forge-app.",
  evidence="forge_yaml.rs:38 `Entry::Off(id, reason) => format!(\"{id}: {{off: {}}}\", ...)`; pack/project.rs:44 `decisions.entry(rule.id.to_string()).or_insert_with(|| json!(\"project\"))`",severity="drift")
f(code="DUP",family="tool-resolution-provision",concept="unit declares a tool's package",at="crates/forge-app/src/wiring.rs:263",others=["crates/forge-model/src/plan.rs:914","crates/forge-model/src/facts.rs:267","crates/forge-app/src/hook/cache.rs:249"],
  what="'does the unit depend on the tool's package' is computed in wiring (unit plus its project root, 06.20), in plan (unit only, for spans and codes) and via facts.depends_on; wiring re-implements depends_on inline.",
  evidence="wiring.rs:266 `let units = [unit, facts.units().get(unit).project_root()];`; plan.rs:919 `tool.packages.iter().find_map(|(eco, name)| dep_of(facts, unit, eco, name))`",
  severity="defect",input="workspace member whose project root declares ruff==0.0.200 (outside ruff's span): resolution treats the member as declaring ruff, but outside_span(member) finds no dependency, so ruff's rules stay active in the member.")
f(code="DUP",family="tool-resolution-provision",concept="socket place under TMPDIR",at="crates/forge-services/src/serve.rs:84",others=["crates/forge-app/src/servers.rs:117","crates/forge-app/src/types.rs:17","crates/forge-app/src/pack/judge.rs:90","crates/forge-app/src/report/sources/machine.rs:192","crates/forge-app/src/hook/runtime/types.rs:44","crates/forge-services/src/types/running.rs:29"],
  what="Every caller of Place::of passes world.env.tmpdir() itself (7 sites) instead of Place reading it once from the World.",
  evidence="`Place::of(&world.home, root, &ServerName::Types, &world.env.tmpdir())`",severity="smell")
f(code="DUP",family="guard-commands",concept="CLAUDECODE meaning",at="crates/forge-apply/src/desired/commit.rs:12",others=["crates/forge-core/src/world/env.rs:133"],
  what="'run by Claude Code' is read by Env::caller and again by the generated commit hook's shell test.",
  evidence="commit.rs:12 `[ -z \"$CLAUDECODE\" ] || exit 0`",severity="smell")
for x in F: x["gap"]="value-flow"
items=[
 ("CLAUDE_CODE_ENTRYPOINT","one accessor, read once in hook Settings::of (attendance, rewake)"),
 ("TERM_PROGRAM","one reader, hook Settings::of"),
 ("CLAUDE_ENV_FILE","Settings::of (EnvFile) and runtime/effects.rs:87 write: same accessor"),
 ("CLAUDE_CONFIG_DIR","one accessor claude_config_dir; all users call it"),
 ("FORGE_HOME/XDG_CACHE_HOME/XDG_STATE_HOME","Home::from_env only"),
 ("FORGE_TOOL_CACHE","Home only; layers via tool_cache_layers"),
 ("FORGE_DOWNLOAD_URL","download_url accessor; self_update and launcher download"),
 ("FORGE_REVIEW_MODEL/EFFORT","pipeline.rs with spec defaults inherit/medium; one place"),
 ("FORGE_CAPABILITIES","Switch accessor; see selector state finding"),
 ("HTTPS_PROXY/ALL_PROXY/NO_PROXY","Http::new only"),
 ("PYTHONPATH","python environment.rs get_os; one reader"),
 ("DOCKER_HOST/DOCKER_CONFIG/DOCKER_CONTEXT","docker socket.rs only"),
 ("selector key_variable","apply/ask.rs only (never by hook, 05.42) ok"),
 ("forge.yaml packs.add/remove","Activation via Decisions::added; case_config writer noted"),
 ("forge.yaml accept","Accepts::holding only"),
 ("forge.yaml roles","forge-model roles.rs:155 only"),
 ("forge.yaml settings","see settings finding; validated once at load"),
 ("personal decisions","Decisions::binding only"),
 ("tool label","defaulted once at load to the id"),
 ("tool errors","Errors::failure single reader; shell action uses failure::reason without declaration (not a tool)"),
 ("tool preferred","desugared once at load into moves"),
 ("tool substitutes","resolve.rs + wiring holds cache keyed by condition"),
 ("tool provided","provided.rs/resolve/launch/ops single concept"),
 ("operation stdin/formats","load enforces formats => stdin; usage_error reads stdin"),
 ("rule severity","default at load; rule_severity maps once; settle weights"),
 ("rule timeout","see default timeout finding"),
]
out={"modality":"value flow","findings":F,"items":[{"item":a,"verdict":"fine","why":b} for a,b in items]}
json.dump(out,open("/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/sweep-r0-0.json","w"),indent=1)
print(len(F))
