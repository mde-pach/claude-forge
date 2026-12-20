import json
base='/private/tmp/claude-503/s/086674814698/scratchpad/inv/close/'
F=[json.loads(l) for l in open(base+'c09-errtypes.findings.jsonl')]
notes={
0:("confirmed","crates/forge-core/src/world/git.rs:119 `Err(GitError::Failed { .. }) => Err(GitError::NotARepository(dir.to_path_buf()))`; crates/forge-app/src/project.rs:59 `world.git.toplevel(&cwd).map_err(|_| AppError::NotInRepository)`","Any non-zero rev-parse (dubious ownership, corrupt .git) becomes 'not inside a git repository'; pack/mod.rs:36 then silently falls back to bundled packs."),
1:("confirmed","crates/forge-app/src/hook/error.rs:48 `Repository {`; grep -rnw Repository crates/forge-app/src/hook finds only ScopePath::Repository","Never constructed."),
2:("confirmed","crates/forge-sdk/src/error.rs:52 `Json {`; grep -rnw Json crates/forge-sdk/src finds only the definition","Never constructed."),
3:("confirmed","crates/forge-app/src/exit.rs:44 `#[error(\"stdout is closed\")] StdoutClosed` and port.rs:14 `#[error(\"stdout is closed\")] pub struct StdoutClosed;` bridged by exit.rs:115 From impl","Two types, one failure, same text."),
4:("confirmed","crates/forge-core/src/world/home.rs:19 and crates/forge-app/src/exit.rs:86 same text; crates/forge-cli/src/main.rs:77 `say(&AppError::NoHome.to_string())` in the `let Ok(world) = World::from_process() else` branch","Typed HomeError is dropped and re-said through a copy. Also see missed finding: project.rs:64 reuses NoHome for a different failure."),
5:("confirmed","crates/forge-app/src/project.rs:56 `world.git.executable().map_err(|_| AppError::NoGit)?`; git.rs:65 executable only ever returns NotInstalled","Drift, not defect: today the only error is NotInstalled."),
6:("confirmed","crates/forge-app/src/project.rs:114 `AppError::Packs(issues.into_vec())`; planning.rs:59 `issues.errors().take(3)...join(\"; \")`; load/mod.rs:301 returns all settled issues incl. warnings from items.rs:218 lint","CLI prints warnings among error lines, hook keeps first 3 errors; difference real."),
7:("confirmed","planning.rs:79 `HookError::Config(i.to_string())` (Issues Display = all issues) vs project.rs:104 `issues.errors()`; model/project.rs has no warn() calls","Same today, nothing keeps it so."),
8:("confirmed","project.rs:221 `.map_err(|e| AppError::Facts(e.to_string()))`; hook/error.rs:39 `Facts(#[from] forge_model::FactsError)`",""),
9:("confirmed","pipeline.rs:173,175 and remove.rs:86 `.map_err(|e| AppError::Desired(e.to_string()))`",""),
10:("confirmed","grep -rn AppError::Other crates/*/src = 16 sites, e.g. self_update.rs:81 `background_download(world, &version).map_err(|e| AppError::Other(e.to_string()))`",""),
11:("confirmed","planning.rs:49-50 `fn kept<T>(cell: &OnceCell<Result<T, String>> ...) ... map_err(|e| HookError::Plan(e.clone()))`; planning.rs:165 NoPlan inside kept(session)","No caller matches NoPlan today (grep), so drift as rated."),
12:("confirmed","servers.rs:63 `let unavailable = |e: AppError| ServiceError::Unavailable(e.to_string());`; servers.rs:189 PrepareError stringified","Unavailable's doc says 'A server's executable is not available' but carries any AppError (packs not loading)."),
13:("confirmed","forge-services/src/error.rs:95-97 `pub(crate) fn state(path, why: impl ToString)`","Also ServiceError::Bind (socket.rs:62) has the same pattern and was judged fine; see missed."),
14:("confirmed","types/client.rs:64-71 From<CallError> restates NotRunning/Timeout/Unreadable and turns Closed into Failed(String)",""),
15:("confirmed","forge-sdk/src/lsp.rs:52 and forge-ecosystems/src/typescript/tsserver.rs:70 identical closure","Also hand-rendered at forge-services/src/types/service/mod.rs:199,205 (missed others; see missed finding on Refusal rendering)."),
16:("confirmed","forge-sdk/src/types.rs:315 vs forge-ecosystems/src/lsp.rs:50","Two defaults, two texts."),
17:("confirmed","forge-ecosystems/src/type_server.rs:206-208 `pub(crate) fn failed(e: impl std::fmt::Display) -> ServerError`; 16 ServerError::Failed( sites","rpc.rs:193 even reports a timeout as Failed(\"... got no answer in time\")."),
18:("confirmed","forge-packs/src/ids.rs:43-52 NameError{dotted: bool}; forge-core/src/ids.rs:84-92 IdError{problem: IdProblem}; both define is_segment","Empty string: IdError Empty vs NameError 'it must match [a-z][a-z0-9-]*'."),
19:("confirmed","#[error(\"cannot write {}: {source}\")] at core/fs.rs:10, capabilities/error.rs:85, core/world/http.rs:50, launcher/download.rs:56; capabilities/store.rs:123 `.map_err(|e| StoreError::Write { path: e.path, source: e.source })`",""),
20:("confirmed","#[error(\"cannot read {}: {source}\")] at apply/actual.rs:11, capabilities/error.rs:31,76, launcher/pin.rs:22; sdk/error.rs:43 'could not read'",""),
21:("confirmed","exit.rs:78, hook/error.rs:11, apply/write.rs:51 `#[error(\"{}: {source}\", path.display())]`","5 occurrences of that format in total (also HookError::Stored, Repository)."),
22:("confirmed","launcher/download.rs:78 `lock.lock().map_err(|e| io_error(&dest, e))?`; :90 same; lock is at lock_path (download.rs:96)","Path named is the binary, not the lock."),
23:("confirmed","launcher/note.rs:59, app/self_update.rs:70, tools/provision.rs:127","A fourth wording exists: crates/forge-app/src/apply/mod.rs:206 'Forge's tools were not installed: downloads are turned off (FORGE_NO_DOWNLOAD)'."),
24:("confirmed","launcher/download.rs:27 NoPlatform; tools/provision.rs:117 NoPlatform{tool,version,platform}",""),
25:("confirmed","apply/write.rs:36 `#[error(\"forge: stopped. Re-run ...\")]`; app/writing.rs:93 `ctx.out.tell(\"stopped. Re-run ...\")`","Correction: the printed lines agree because cli terminal.rs:53 person_lines adds 'forge: '; the #[error] text carries the edge's prefix and would print 'forge: forge: stopped' if ever displayed. Drift stands."),
26:("confirmed","extensions/support/mod.rs:75 `format!(\"{tool} is unavailable: {why}\")` vs sdk/error.rs:62 `\"the tool {tool} is unavailable: {why}\"`","Texts already differ ('the tool' prefix)."),
27:("confirmed","tools/config/dialect.rs:381 `JsonDoc::parse(Some(text)).map_err(|e| DialectError::Parse(e.to_string()))`; core/json_edit.rs:78 `_ => Err(JsonEditError::Shape(\"it is not a JSON object\"...))`; dialect.rs:52 `#[error(\"it does not parse: {0}\")]`","Top-level array gives 'it does not parse: it is not a JSON object'."),
28:("confirmed","forge-ecosystems/src/typescript/mod.rs:92 `forge_core::jsonc::parse(text).map_err(|e| Unreadable(e.to_string()))?`",""),
29:("confirmed","forge-sdk/src/ecosystem.rs:224 `.map_err(|e| forge_model::ports::CodeFailure { message: e.to_string() })`",""),
30:("confirmed","forge-model/src/units.rs:284 `FactsError::Manifest { file: ..., message: e.to_string() }`",""),
31:("confirmed","forge-services/src/types/config.rs:256 `PrepareError::Code { tool: ..., why: e.to_string() }`",""),
32:("confirmed","forge-tools/src/runner.rs:134 `RunFailure::CouldNotStart { tool: tool.clone(), error: e.to_string() }`; runner.rs:53 `#[error(\"skipped: {tool} could not run: {error}\")]`","Same pattern at provision.rs:560 (missed)."),
33:("confirmed","forge-apply/src/record.rs:375 `RecordError::Unreadable { path: ..., message: e.to_string() }`",""),
34:("confirmed","forge-packs/src/issues.rs:149-161 hand Display + `impl std::error::Error for Issues {}`",""),
35:("confirmed","grep Result<_, String> crates/forge-tests/src = 4; forge-tests Cargo.toml has [lib] and no thiserror","Smell only: forge-tests is test harness; DR16 applies to its lib target literally."),
}
for i in range(36,46):
    notes[i]=("confirmed","count rerun: `grep -rnE 'Result<[^;{]*, String>' crates/<crate>/src | wc -l` gives forge-app 34, forge-check 34, forge-packs 21, forge-services 8, forge-apply 6, forge-tools 4, forge-core 3, forge-sdk 3, forge-extensions 2, forge-capabilities 1","Counts match. These are coded DR16 while the closer's crate items say DR7; both rules are broken by String failures in a library crate.")
V=[]
for n,f in enumerate(F):
    v,e,w=notes[n]
    V.append({"claim":f"finding {n}: {f['code']} {f['severity']} {f['at']}: {f['what'][:140]}","verdict":v,"evidence":e,"why":w or "Read the code; the claim holds as stated."})
# fine items spot-checked
fine=[
("item 2 AppError.NoWorkingDirectory fine","confirmed","crates/forge-app/src/project.rs:58 `cwd.ok_or(AppError::NoWorkingDirectory)?`","one site"),
("item 6/7 AppError.UnknownIds/UnknownId fine","confirmed","check.rs:83, status.rs:134/141, pack/test.rs:52 `AppError::UnknownId(id...)`","distinct meanings"),
("item 13 AppError.RunByAgent fine","confirmed","check.rs:66 and hook/decide/pre.rs:111 `crate::AppError::RunByAgent.to_string()`","one text source reused"),
("items 31-40 DesiredError/ToolConfigError/DiffError/PathError fine","confirmed","apply/desired/mod.rs:105-112 #[from]; place.rs:24-34; no other 'not a relative path' text in crates","typed and owned"),
("items 49-50 ConfigError.Yaml/Shape fine","confirmed","capabilities/config.rs:81, triggers.rs:172 shape closures","validation messages, origin typed"),
("items 53-59 SelectorError fine","refuted","crates/forge-capabilities/src/selector.rs:125-128 `HttpError::TimedOut => SelectorError::TimedOut(..), other => SelectorError::Unreachable(other.to_string())`; selector.rs:115 `serde_json::to_vec(&body).map_err(|e| SelectorError::Unparsable(e.to_string()))`","Unreachable flattens Insecure/TooLarge/Mirror/Write into 'could not be reached' with note kind Machine; Unparsable is used for a request-serialisation failure. See missed findings."),
("item 60 NotAvailable fine","confirmed","capabilities/use_cmd.rs:9-16","one site"),
("item 61 CheckError.Git fine (cosmetic)","refuted","crates/forge-check/src/error.rs:10 `#[error(\"git: {0}\")] Git(#[from] GitError)` over git.rs:18 'git is not installed' and :24 'git {args} failed'","Renders 'git: git is not installed'; a smell the closer saw and did not record. See missed."),
("items 91-93/204-206 FetchError and ProvisionError.Download/Checksum/Extract fine","refuted","crates/forge-tools/src/provision.rs:511-517 destructures FetchError into four ProvisionError variants; crates/forge-launcher/src/download.rs:48 `Archive { asset, source: FetchError }` wraps it","Two consumers word one failure differently; see missed DUP smell."),
("item 97 EnvError fine","confirmed","core/world/env.rs:18-28, 247","one owner"),
("item 104 HttpError.Mirror fine","refuted","crates/forge-core/src/world/http.rs:161-167 `why(format!(\"cannot be read: {e}\"))`, `is not valid YAML: {e}`, `only https:// URLs are allowed`; :173 `Err(HttpError::Mirror(why.clone()))`","Stringifies io/YamlError/serde errors (DR7, like finding 13) and repeats Insecure's text; see missed."),
("item 105 HttpError.Network fine","confirmed","http.rs:64 `other => HttpError::Network(other.to_string())`","third-party ureq error at the port"),
("items 126-129 GuardError/Problem fine; crate forge-guard fine","confirmed","grep of Result<_, String>/to_string map_err in crates/forge-guard/src: none","typed"),
("item 136 Refusal.PinNewerThanInstalled; items 143-144 LockError fine; crate forge-launcher fine","confirmed","launcher/lib.rs:128-139, pin.rs:20-46; only note.rs:86 to_string at the note edge","typed"),
("item 146 DecisionError.PersonalSetup fine","refuted","crates/forge-model/src/error.rs:23 `#[error(\"forge.yaml: /decisions/{0}: a setup is decided project or off, never personal\")]`","Hand-renders an Issue line (file: pointer: message) that forge-packs issues.rs:72-78 owns, with the file name as a literal; see missed."),
("item 150 NotIsolated fine","confirmed","sdk/ecosystem.rs:141-143","fixed sentences"),
("items 168-175 ServiceError fine","refuted","crates/forge-services/src/socket.rs:62-63 `let bind_error = |why: String| ServiceError::Bind {...}; ... map_err(|e| bind_error(e.to_string()))`","Bind stores a stringified io::Error, the same DR7 pattern finding 13 records for State/Repository/Name; see missed. Disabled, AlreadyServing, Locked, NotReady, Proc confirmed fine."),
("item 189 TypesError.UnknownLanguage fine","confirmed","services/types/client.rs:131","wire failure mapped"),
("item 201 UsageError fine","confirmed","tools/ops.rs:179-182","one owner; 'skipped:' wording noted in finding 32"),
("items 208, 211 ProvisionError.Installer/Cache fine","refuted","crates/forge-tools/src/provision.rs:560 `self.proc.run(&inv).map_err(|e| failed(e.to_string()))?`; :524 `Self::cache_err(pin, \"it is incomplete after its install\")(io::Error::other(\"missing executable\"))`","Installer stringifies a typed ProcError (same as finding 32); Cache fabricates an io::Error for a non-io failure; see missed."),
("crate forge-cli DR16/DR7 fine","confirmed","no anyhow in any crates/*/Cargo.toml; forge-cli/src/internal.rs:44 String at the edge","binary"),
]
for c,v,e,w in fine: V.append({"claim":c,"verdict":v,"evidence":e,"why":w})
V.insert(0,{"claim":"completeness: every error type variant has an item","verdict":"confirmed","evidence":"v09/enum.py over crates/*/src (types named *Error, derive Error, impl Error) gives 210 type/variant keys; all are present among the 233 items (217 + 16 crate rows); closer also lists 7 JsoncProblem variants my parser missed","why":"none missing"})
M=[]
def m(code,fam,concept,at,others,what,ev,sev,inp=""):
    M.append({"code":code,"family":fam,"concept":concept,"at":at,"others":others,"what":what,"evidence":ev,"severity":sev,"input":inp,"verdict":"confirmed","gap":"G9"})
m("ERR","cli-composition","claude code configuration directory","crates/forge-app/src/project.rs:64",["crates/forge-app/src/exit.rs:86","crates/forge-core/src/world/env.rs:170","crates/forge-core/src/world/home.rs:117"],
 "claude_dir reuses AppError::NoHome for a missing Claude config directory. Its text tells the person to set HOME or FORGE_HOME, but FORGE_HOME does not give a Claude config directory: only HOME or CLAUDE_CONFIG_DIR do.",
 "world.env.claude_config_dir().ok_or(AppError::NoHome) / #[error(\"cannot find a home directory: set HOME or FORGE_HOME to an absolute path\")]","defect",
 "FORGE_HOME=/abs/forge, HOME and CLAUDE_CONFIG_DIR unset: World::from_process succeeds (home.rs:117), then forge apply --user says 'set HOME or FORGE_HOME', and setting FORGE_HOME is already done")
m("DUP","servers","rendering of a server start refusal","crates/forge-services/src/types/service/mod.rs:234",["crates/forge-services/src/error.rs:87","crates/forge-services/src/types/service/mod.rs:199","crates/forge-services/src/types/service/mod.rs:205"],
 "The type service renders a lifecycle Refusal into a String by hand, while ServiceError::refused owns that rendering. DIFFERENCE: for GaveUp and Disabled the texts disagree.",
 "Refusal::Disabled => \"servers are switched off\".to_owned(), Refusal::GaveUp(why) | Refusal::Failed(why) => why ... format!(\"{label} did not start: {why}\") / Refusal::GaveUp(why) => ServiceError::GaveUp { .. } #[error(\"{label} stopped too often and is not started again: {why}\")]","defect",
 "a type server that exited too often (Refusal::GaveUp): the type service says '<label> did not start: <why>', forge serve says '<label> stopped too often and is not started again: <why>'; FORGE_SERVERS=off: '<label> did not start: servers are switched off' vs 'servers are switched off (FORGE_SERVERS=off)'")
m("ERR","capabilities","selector call failure","crates/forge-capabilities/src/selector.rs:127",["crates/forge-capabilities/src/error.rs:103","crates/forge-capabilities/src/error.rs:126","crates/forge-core/src/world/http.rs:236","crates/forge-capabilities/src/config.rs:84"],
 "Every HttpError other than TimedOut becomes SelectorError::Unreachable(String), so a refused insecure endpoint, a too-large reply or a bad mirror config reads as 'could not be reached' with note kind Machine. The endpoint is not checked for https at config load. It is also DR7, because a typed HttpError is stringified.",
 "other => SelectorError::Unreachable(other.to_string()) / let t = transport(url).ok_or_else(|| HttpError::Insecure(url.to_owned()))?","defect",
 "selector config endpoint 'http://selector.example.com': every call leaves a Machine note 'the capability selector could not be reached (refused to download http://selector.example.com: only https:// URLs are allowed)' instead of a config note")
m("ERR","capabilities","selector call failure","crates/forge-capabilities/src/selector.rs:115",["crates/forge-capabilities/src/error.rs:117"],
 "A failure to serialise Forge's own request body is reported as SelectorError::Unparsable, 'the capability selector's answer does not parse'.",
 "let body = serde_json::to_vec(&body).map_err(|e| SelectorError::Unparsable(e.to_string()))?;","smell")
m("DR7","tool-resolution-provision","tool install failure","crates/forge-tools/src/provision.rs:560",["crates/forge-tools/src/provision.rs:190","crates/forge-tools/src/runner.rs:134"],
 "ProvisionError::Installer.why receives a typed ProcError as a String (the same pattern as RunFailure::CouldNotStart).",
 "let out = self.proc.run(&inv).map_err(|e| failed(e.to_string()))?;","smell")
m("ERR","tool-resolution-provision","tool install failure","crates/forge-tools/src/provision.rs:524",["crates/forge-tools/src/provision.rs:229"],
 "An install left incomplete is forced into the Cache variant (cache not writable) by making up an io::Error.",
 "Self::cache_err(pin, \"it is incomplete after its install\")(io::Error::other(\"missing executable\"))","smell")
m("DR7","tool-resolution-provision","release mirror configuration","crates/forge-core/src/world/http.rs:173",["crates/forge-core/src/world/http.rs:161","crates/forge-core/src/world/http.rs:163","crates/forge-core/src/world/http.rs:167","crates/forge-core/src/world/http.rs:24"],
 "HttpError::Mirror(String) holds stringified io::Error, YamlError and serde errors, cached as text. It also repeats Insecure's text 'only https:// URLs are allowed'.",
 "Err(e) => return Err(why(format!(\"cannot be read: {e}\"))) / Err(why) => Err(HttpError::Mirror(why.clone()))","smell")
m("DR7","servers","socket bind failure","crates/forge-services/src/socket.rs:63",["crates/forge-services/src/error.rs:38"],
 "ServiceError::Bind.why is a stringified io::Error, the same pattern finding 13 records for State, Repository and Name.",
 "let bind_error = |why: String| ServiceError::Bind { path: path.to_path_buf(), why }; std::fs::create_dir_all(dir).map_err(|e| bind_error(e.to_string()))?;","smell")
m("DUP","documents-config","rendering of a load issue line","crates/forge-model/src/error.rs:23",["crates/forge-packs/src/issues.rs:72","crates/forge-app/src/project.rs:203","crates/forge-app/src/hook/runtime/planning.rs:93"],
 "DecisionError::PersonalSetup builds a '<file>: <pointer>: <message>' line by hand, with forge.yaml as a literal. Issue's Display owns that format.",
 "#[error(\"forge.yaml: /decisions/{0}: a setup is decided project or off, never personal\")]","smell")
m("ERR","git-change-turn","git failure in a run","crates/forge-check/src/error.rs:10",["crates/forge-core/src/world/git.rs:18","crates/forge-core/src/world/git.rs:24"],
 "CheckError::Git prefixes 'git: ' to GitError texts that already name git, so the message stutters.",
 "#[error(\"git: {0}\")] Git(#[from] GitError) / #[error(\"git is not installed\")] / #[error(\"git {args} failed ({status:?}): {stderr}\")]","smell")
m("DUP","tool-resolution-provision","release fetch failure","crates/forge-tools/src/provision.rs:511",["crates/forge-launcher/src/download.rs:48","crates/forge-core/src/release.rs:22"],
 "forge-tools takes FetchError apart into four ProvisionError variants that restate it, while forge-launcher wraps it as is. DIFFERENCE: the two say a checksum mismatch in different sentences.",
 "FetchError::Download(HttpError::Checksum { expected, actual }) => ProvisionError::Checksum { .. } / Archive { asset: String, source: FetchError } #[error(\"cannot install {asset}: {source}\")]","smell",
 "a checksum mismatch: launcher 'cannot install <asset>: checksum mismatch: expected X, got Y'; tools 'The downloaded <tool> <v> (<url>) does not match its pinned sha256 X (got Y), so it was not installed'")
json.dump({"verdicts":V,"missed":M},open(base+'c09-errtypes.ver.json','w'),indent=1)
print(len(V),len(M))
